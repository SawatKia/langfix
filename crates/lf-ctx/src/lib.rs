//! What is around the caret: the focused app, its input language, and whether LangFix may type
//! there. Windows only.
#![cfg(windows)]

use lf_layout::{CapsMode, KeyPos, LayoutId};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::{w, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Controls::{EM_GETLINE, EM_GETSEL, EM_LINEFROMCHAR, EM_LINEINDEX};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardLayoutList, MapVirtualKeyExW, ToUnicodeEx, HKL,
    MAPVK_VSC_TO_VK_EX, VK_CAPITAL, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongW, GetWindowThreadProcessId,
    PostMessageW, SendMessageTimeoutW, ES_PASSWORD, GUITHREADINFO, GWL_STYLE, SMTO_ABORTIFHUNG,
    WM_INPUTLANGCHANGEREQUEST,
};

/// The window that gets the user's key presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    /// The top-level window.
    pub window: isize,
    /// The control inside it, or the window itself when that is unknown.
    pub control: isize,
    pub thread: u32,
    pub process: u32,
}

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut _)
}

pub fn foreground_window() -> isize {
    // SAFETY: no arguments, returns null when nothing is in front.
    unsafe { GetForegroundWindow() }.0 as isize
}

pub fn focus() -> Option<Focus> {
    let window = foreground_window();
    if window == 0 {
        return None;
    }
    // SAFETY: plain queries. A window that closes meanwhile makes them fail, not crash.
    unsafe {
        let mut process = 0;
        let mut thread = GetWindowThreadProcessId(hwnd(window), Some(&mut process));
        let mut info =
            GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let mut control = window;
        if GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndFocus.is_invalid() {
            control = info.hwndFocus.0 as isize;
            // The focused control can belong to another thread, with its own input language.
            thread = GetWindowThreadProcessId(info.hwndFocus, None);
        }
        (thread != 0).then_some(Focus { window, control, thread, process })
    }
}

/// File name of a process, e.g. `notepad.exe`. Empty when Windows does not tell.
pub fn exe_name(process: u32) -> String {
    // SAFETY: the handle is closed below and the buffer length is passed along.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else {
            return String::new();
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        if ok.is_err() {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().unwrap_or_default().to_string()
    }
}

unsafe fn is_elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
    let mut elevation = TOKEN_ELEVATION::default();
    let mut len = 0;
    let ok = GetTokenInformation(
        token,
        TokenElevation,
        Some((&raw mut elevation).cast()),
        size_of::<TOKEN_ELEVATION>() as u32,
        &mut len,
    );
    let _ = CloseHandle(token);
    ok.ok().map(|_| elevation.TokenIsElevated != 0)
}

/// The process runs as administrator and LangFix does not, so Windows drops what LangFix types.
pub fn is_out_of_reach(process: u32) -> bool {
    // SAFETY: handles are closed, and the pseudo-handle of this process needs no closing.
    unsafe {
        if is_elevated(GetCurrentProcess()) == Some(true) {
            return false;
        }
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else {
            return true;
        };
        let elevated = is_elevated(handle);
        let _ = CloseHandle(handle);
        // Not being allowed to ask is itself a sign of a more privileged process.
        elevated.unwrap_or(true)
    }
}

fn class_name(control: isize) -> String {
    let mut class = [0u16; 64];
    // SAFETY: the buffer carries its length.
    let len = unsafe { GetClassNameW(hwnd(control), &mut class) };
    String::from_utf16_lossy(&class[..len.max(0) as usize]).to_ascii_lowercase()
}

/// A classic Windows password box. Password fields in browsers and in apps that draw their own
/// controls are not recognised until P6.2.
pub fn is_password_box(focus: &Focus) -> bool {
    // SAFETY: a plain query on a window handle.
    let style = unsafe { GetWindowLongW(hwnd(focus.control), GWL_STYLE) };
    style & ES_PASSWORD != 0 && class_name(focus.control).contains("edit")
}

/// Sends a message to a control of another program, which may be hanging.
fn ask(control: isize, message: u32, wparam: usize, lparam: isize) -> Option<usize> {
    let mut result = 0;
    // SAFETY: Windows copies the buffers of these standard messages between programs.
    let ok = unsafe {
        SendMessageTimeoutW(
            hwnd(control),
            message,
            WPARAM(wparam),
            LPARAM(lparam),
            SMTO_ABORTIFHUNG,
            200,
            Some(&mut result),
        )
    };
    (ok.0 != 0).then_some(result)
}

/// At least `want` characters before the caret, or all there are. `None` when the control is not
/// a standard Windows text box, or has text selected.
pub fn text_before_caret(focus: &Focus, want: usize) -> Option<String> {
    const LINE: usize = 2048;
    let control = focus.control;
    if !class_name(control).contains("edit") {
        return None;
    }
    let (mut start, mut end) = (0u32, 0u32);
    ask(control, EM_GETSEL, &raw mut start as usize, &raw mut end as isize)?;
    if start != end {
        return None;
    }
    let mut line = ask(control, EM_LINEFROMCHAR, start as usize, 0)?;
    let mut column = (start as usize).checked_sub(ask(control, EM_LINEINDEX, line, 0)?)?;
    let mut text = String::new();
    // A long word can be wrapped over several lines.
    loop {
        let mut buf = [0u16; LINE];
        buf[0] = LINE as u16; // The size goes in where the text comes out.
        let len = ask(control, EM_GETLINE, line, buf.as_mut_ptr() as isize)?.min(LINE);
        let part = String::from_utf16_lossy(&buf[..len.min(column)]);
        text.insert_str(0, part.trim_end_matches(['\r', '\n']));
        if line == 0 || text.chars().count() >= want {
            return Some(text);
        }
        line -= 1;
        column = LINE;
    }
}

/// How well an installed keyboard matches one of the built-in tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// Keys Windows gave an answer for, out of all keys with and without Shift.
    pub answered: usize,
    pub mismatches: Vec<(KeyPos, bool, char)>,
    /// What Caps Lock does to a digit key, when Windows answered.
    pub caps: Option<CapsMode>,
}

fn key_char(hkl: HKL, pos: KeyPos, shift: bool, caps: bool) -> Option<char> {
    let mut state = [0u8; 256];
    state[VK_SHIFT.0 as usize] = if shift { 0x80 } else { 0 };
    state[VK_CAPITAL.0 as usize] = caps as u8;
    let mut out = [0u16; 8];
    // SAFETY: buffers outlive the calls. Flag 4 leaves the user's keyboard state alone.
    let n = unsafe {
        let vk = MapVirtualKeyExW(pos.scan() as u32, MAPVK_VSC_TO_VK_EX, Some(hkl));
        ToUnicodeEx(vk, pos.scan() as u32, &state, &mut out, 4, Some(hkl))
    };
    (n == 1).then(|| char::from_u32(out[0] as u32)).flatten()
}

fn probe(hkl: HKL, layout: LayoutId) -> Probe {
    let mut p = Probe { answered: 0, mismatches: vec![], caps: None };
    for &pos in KeyPos::ALL {
        for shift in [false, true] {
            if let Some(c) = key_char(hkl, pos, shift, false) {
                p.answered += 1;
                if c != layout.char_at(pos, shift) {
                    p.mismatches.push((pos, shift, c));
                }
            }
        }
    }
    p.caps = key_char(hkl, KeyPos::Digit4, false, true).map(|c| {
        if c == layout.char_at(KeyPos::Digit4, true) {
            CapsMode::All
        } else {
            CapsMode::Letters
        }
    });
    p
}

fn candidate(hkl: HKL) -> Option<LayoutId> {
    // The low byte of the language id is the primary language.
    match hkl.0 as usize & 0xFF {
        0x09 => Some(LayoutId::EnUs),
        0x1E => Some(LayoutId::ThKedmanee),
        _ => None,
    }
}

fn identify(hkl: HKL) -> Option<LayoutId> {
    let layout = candidate(hkl)?;
    let p = probe(hkl, layout);
    // A few keys differ between English keyboards (UK, India). Many differing keys mean another
    // arrangement, such as Pattachote or Dvorak, that LangFix would only garble.
    (p.mismatches.len() * 8 <= p.answered).then_some(layout)
}

thread_local! {
    static KNOWN: RefCell<HashMap<isize, Option<LayoutId>>> = RefCell::default();
}

/// The input language of the focused control, or `None` for one LangFix has no table for.
pub fn input_layout(focus: &Focus) -> Option<LayoutId> {
    // SAFETY: a thread that is gone gives a null layout.
    let hkl = unsafe { GetKeyboardLayout(focus.thread) };
    KNOWN.with_borrow_mut(|known| *known.entry(hkl.0 as isize).or_insert_with(|| identify(hkl)))
}

fn installed() -> Vec<HKL> {
    // SAFETY: the first call only asks for the count.
    unsafe {
        let n = GetKeyboardLayoutList(None).max(0) as usize;
        let mut list = vec![HKL::default(); n];
        let n = GetKeyboardLayoutList(Some(&mut list)).max(0) as usize;
        list.truncate(n);
        list
    }
}

/// Asks the focused control to switch to an installed keyboard for `layout`.
/// Returns false when there is none.
pub fn switch_input_layout(focus: &Focus, layout: LayoutId) -> bool {
    if input_layout(focus) == Some(layout) {
        return true;
    }
    let Some(hkl) = installed().into_iter().find(|&h| identify(h) == Some(layout)) else {
        return false;
    };
    // SAFETY: posting to a window that is gone only fails.
    unsafe {
        PostMessageW(
            Some(hwnd(focus.control)),
            WM_INPUTLANGCHANGEREQUEST,
            WPARAM(0),
            LPARAM(hkl.0 as isize),
        )
    }
    .is_ok()
}

/// For the diagnose command: every installed keyboard, by its Windows id.
pub fn installed_layouts() -> Vec<(usize, Option<(LayoutId, Probe)>)> {
    installed()
        .into_iter()
        .map(|h| (h.0 as usize & 0xFFFF_FFFF, candidate(h).map(|l| (l, probe(h, l)))))
        .collect()
}

/// Whether the grave key switches the input language, from the user's Windows settings.
/// `None` when the setting is not there.
pub fn grave_key_switches_language() -> Option<bool> {
    let mut buf = [0u16; 8];
    let mut len = size_of_val(&buf) as u32;
    // SAFETY: the buffer size is passed in bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Keyboard Layout\\Toggle"),
            w!("Language Hotkey"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    // 1 = Alt+Shift, 2 = Ctrl+Shift, 3 = none, 4 = grave.
    status.is_ok().then_some(buf[0] == b'4' as u16)
}
