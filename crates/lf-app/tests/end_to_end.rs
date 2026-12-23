//! Runs the real langfix.exe against a real edit box, with real key events.
//!
//! It takes over the keyboard focus and the clipboard of the desktop it runs on, so it only runs
//! when asked: `cargo test -p lf-app --test end_to_end -- --ignored`. Don't touch the keyboard
//! meanwhile.
#![cfg(windows)]

use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use std::{env, fs};
use windows::core::{s, w, HSTRING};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Name of the Run entry and scheduled task made by the test.
const START_NAME: &str = "LangFix end-to-end test";
const CF_UNICODETEXT: u32 = 13;

/// name, virtual key, scan code, extended
const KEYS: &[(&str, u16, u16, bool)] = &[
    ("Shift", 0xA0, 0x2A, false),
    ("RCtrl", 0xA3, 0x1D, true),
    ("RAlt", 0xA5, 0x38, true),
    ("Enter", 0x0D, 0x1C, false),
    ("Backspace", 0x08, 0x0E, false),
    ("CapsLock", 0x14, 0x3A, false),
    ("Home", 0x24, 0x47, true),
    ("Left", 0x25, 0x4B, true),
    ("End", 0x23, 0x4F, true),
];

fn key(name: &str, down: bool) {
    let found = KEYS.iter().find(|k| k.0 == name).copied();
    let (vk, scan, extended) = match found {
        Some((_, vk, scan, ext)) => (vk, scan, ext),
        None => {
            let c = name.chars().next().unwrap();
            let pos = lf_layout::KeyPos::from_us_char(c).unwrap();
            // SAFETY: plain lookup, in the current input language.
            let vk = unsafe { MapVirtualKeyW(pos.scan() as u32, MAPVK_VSC_TO_VK) } as u16;
            (vk, pos.scan(), false)
        }
    };
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    let ki =
        KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
    // SAFETY: one well-formed event.
    assert_eq!(unsafe { SendInput(&[input], size_of::<INPUT>() as i32) }, 1);
    pump(5);
}

fn press(keys: &str) {
    let keys: Vec<&str> = keys.split('+').collect();
    keys.iter().for_each(|k| key(k, true));
    keys.iter().rev().for_each(|k| key(k, false));
}

fn type_keys(text: &str) {
    for c in text.chars() {
        let name = c.to_string();
        key(&name, true);
        key(&name, false);
    }
}

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        let mut msg = MSG::default();
        // SAFETY: an ordinary message loop for this thread's windows.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if Instant::now() >= end {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !ok() {
        assert!(Instant::now() < end, "timed out: {what}");
        pump(10);
    }
}

fn edit_box(parent: HWND, y: i32, style: i32) -> HWND {
    // SAFETY: a standard control in our own window.
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            None,
            WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(style as u32),
            0,
            y,
            500,
            150,
            Some(parent),
            None,
            None,
            None,
        )
        .unwrap()
    }
}

fn text(edit: HWND) -> String {
    let mut buf = [0u16; 1000];
    // SAFETY: the buffer carries its length.
    let n = unsafe { GetWindowTextW(edit, &mut buf) };
    String::from_utf16_lossy(&buf[..n as usize])
}

struct Desk {
    app: Child,
    config: PathBuf,
    edit: HWND,
    secret: HWND,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self.app.kill();
    }
}

impl Desk {
    fn start() -> Desk {
        // SAFETY: standard controls, and queries on our own windows.
        let (window, edit, secret) = unsafe {
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("LangFix test"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                50,
                50,
                520,
                400,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let edit = edit_box(window, 0, ES_MULTILINE | ES_WANTRETURN);
            let secret = edit_box(window, 160, ES_PASSWORD);
            let _ = SetForegroundWindow(window);
            (window, edit, secret)
        };
        wait_until("window in front", || unsafe { GetForegroundWindow() } == window);

        let home = env::temp_dir().join(format!("langfix-e2e-{}", std::process::id()));
        fs::create_dir_all(home.join("LangFix")).unwrap();
        let config = home.join("LangFix").join("config.toml");
        let mut desk = Desk {
            app: Command::new("cmd").args(["/c", "exit"]).spawn().unwrap(),
            config,
            edit,
            secret,
        };
        desk.write_config("main = \"Shift+Enter\"", "");
        desk.app = Command::new(env!("CARGO_BIN_EXE_langfix"))
            .env("APPDATA", &home)
            .env("LANGFIX_START_NAME", START_NAME)
            .spawn()
            .expect("langfix.exe starts");
        pump(1500);
        assert!(desk.app.try_wait().unwrap().is_none(), "langfix.exe keeps running");
        desk
    }

    fn write_config(&self, hotkeys: &str, rest: &str) {
        let text =
            format!("[general]\naccept_injected_keys = true\n[hotkeys]\n{hotkeys}\n{rest}\n");
        fs::write(&self.config, text).unwrap();
    }

    fn use_config(&self, hotkeys: &str, rest: &str) {
        self.write_config(hotkeys, rest);
        pump(2600); // LangFix looks at the file every 2 seconds.
    }

    fn clear(&self) {
        self.focus(self.edit);
        // SAFETY: our own control.
        unsafe { SetWindowTextW(self.edit, w!("")) }.unwrap();
        press("Left"); // Tells LangFix that the caret moved.
        pump(20);
    }

    fn focus(&self, control: HWND) {
        // SAFETY: our own control.
        unsafe {
            let window = GetParent(control).unwrap();
            if GetForegroundWindow() != window {
                // Windows only lets the user bring a window to the front, so click it.
                eprintln!("  (another window had come to the front)");
                let mut r = RECT::default();
                GetWindowRect(control, &mut r).unwrap();
                SetCursorPos(r.left + 200, r.top + 50).unwrap();
                for flags in [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
                    let mi = MOUSEINPUT { dwFlags: flags, ..Default::default() };
                    let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
                    SendInput(&[input], size_of::<INPUT>() as i32);
                    pump(50);
                }
                assert!(GetForegroundWindow() == window, "the test window is in front again");
            }
            let _ = SetFocus(Some(control));
        }
        pump(20);
    }

    fn expect(&self, want: &str) {
        let end = Instant::now() + Duration::from_secs(3);
        while text(self.edit) != want && Instant::now() < end {
            pump(10);
        }
        pump(50);
        assert_eq!(text(self.edit), want);
        for (name, vk, ..) in &KEYS[..3] {
            // SAFETY: takes a key code.
            let down = unsafe { GetAsyncKeyState(*vk as i32) } < 0;
            assert!(!down, "{name} is stuck");
        }
    }
}

fn open_tray_menu() {
    // SAFETY: LangFix's own window, and the message its tray icon sends on a right click.
    unsafe {
        let tray = FindWindowW(w!("LangFix"), None).unwrap();
        // A real click on the icon would allow LangFix to come to the front.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(Some(tray), WM_APP + 1, WPARAM(0), LPARAM(WM_RBUTTONUP as isize)).unwrap();
        pump(300);
        assert!(FindWindowW(w!("#32768"), None).is_ok(), "the menu is open");
        assert!(GetForegroundWindow() == tray, "the menu gets the keyboard");
    }
}

/// Wine's schtasks.exe hangs, so what needs it is only tested on Windows.
fn is_wine() -> bool {
    // SAFETY: ntdll is always loaded, and the name is a static string.
    unsafe {
        GetModuleHandleW(w!("ntdll.dll"))
            .is_ok_and(|ntdll| GetProcAddress(ntdll, s!("wine_get_version")).is_some())
    }
}

fn succeeds(program: &str, args: &[&str]) -> bool {
    Command::new(program).args(args).output().unwrap().status.success()
}

fn set_clipboard(items: &[(u32, Vec<u8>)]) {
    // SAFETY: opened and closed here. The clipboard takes over the memory.
    unsafe {
        OpenClipboard(None).unwrap();
        EmptyClipboard().unwrap();
        CloseClipboard().unwrap();
        let owner = GetForegroundWindow();
        OpenClipboard(Some(owner)).unwrap();
        EmptyClipboard().unwrap();
        for (format, bytes) in items {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(memory).cast(), bytes.len());
            let _ = GlobalUnlock(memory);
            SetClipboardData(*format, Some(HANDLE(memory.0))).unwrap();
        }
        CloseClipboard().unwrap();
    }
}

fn get_clipboard(format: u32, len: usize) -> Vec<u8> {
    // SAFETY: opened and closed here, and `len` bytes were put there by the test.
    unsafe {
        OpenClipboard(None).unwrap();
        let memory = HGLOBAL(GetClipboardData(format).expect("format is still there").0);
        let bytes = std::slice::from_raw_parts(GlobalLock(memory).cast::<u8>(), len).to_vec();
        let _ = GlobalUnlock(memory);
        CloseClipboard().unwrap();
        bytes
    }
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

// One test: there is only one keyboard.
#[test]
#[ignore = "takes over the keyboard and clipboard"]
fn end_to_end() {
    let d = Desk::start();
    let step = |name: &str| eprintln!("- {name}");

    // SAFETY: a static string.
    let custom = unsafe { RegisterClipboardFormatW(&HSTRING::from("LangFix test format")) };
    let clipboard = [(CF_UNICODETEXT, utf16("ของเดิม")), (custom, vec![1, 2, 3, 250])];
    set_clipboard(&clipboard);
    let clipboard_is_intact = || {
        for (format, bytes) in &clipboard {
            assert_eq!(&get_clipboard(*format, bytes.len()), bytes);
        }
    };

    step("converts the last word and flips back");
    d.clear();
    type_keys("hi l;ylfu");
    d.expect("hi l;ylfu");
    press("Shift+Enter");
    d.expect("hi สวัสดี");
    press("Shift+Enter");
    d.expect("hi l;ylfu");

    step("Shift stays down for the user who holds it");
    d.clear();
    type_keys("abc");
    key("Shift", true);
    press("Enter");
    pump(200);
    press("Enter");
    pump(200);
    key("Shift", false);
    d.expect("abc");
    pump(50);

    step("Shift+Enter is a new line when there is nothing to convert");
    d.clear();
    press("Shift+Enter");
    d.expect("\r\n");

    step("converts a selection and gives the clipboard back");
    d.clear();
    type_keys("l;ylfu 8iy[");
    press("Shift+Home");
    press("Shift+Enter");
    d.expect("สวัสดี ครับ");
    clipboard_is_intact();
    press("Shift+Enter");
    d.expect("l;ylfu 8iy[");

    step("a gesture that selected nothing still ends in a new line");
    d.clear();
    press("Shift+Left");
    press("Shift+Enter");
    d.expect("\r\n");
    clipboard_is_intact();

    step("pastes instead of typing where told to");
    let exe = env::current_exe().unwrap();
    let exe = exe.file_name().unwrap().to_str().unwrap();
    d.use_config("main = \"RCtrl:tap\"", &format!("[apps.\"{exe}\"]\ninject = \"clipboard\""));
    d.clear();
    type_keys("hi l;ylfu ");
    press("RCtrl");
    d.expect("hi สวัสดี ");
    pump(400);
    clipboard_is_intact();
    type_keys("abc");
    press("Shift+Home");
    press("RCtrl");
    pump(800);
    clipboard_is_intact();

    step("Alt tap");
    d.use_config("main = \"RAlt:tap\"", "");
    d.clear();
    type_keys("abc");
    press("RAlt");
    d.expect("ฟิแ");
    press("RAlt");
    d.expect("abc");

    step("Caps Lock as the hotkey leaves Caps Lock off");
    d.use_config("main = \"CapsLock\"", "");
    d.clear();
    type_keys("abc");
    press("CapsLock");
    d.expect("ฟิแ");
    // SAFETY: takes a key code.
    assert_eq!(unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1, 0);

    step("a mistake in the settings file keeps the last good settings");
    d.use_config("main = \"Banana\"", "");
    d.clear();
    type_keys("abc");
    press("CapsLock");
    d.expect("ฟิแ");

    step("password boxes are left alone");
    d.focus(d.secret);
    type_keys("abc");
    press("CapsLock");
    pump(300);
    assert_eq!(text(d.secret), "abc");

    step("records a hotkey from the tray menu");
    open_tray_menu();
    press("h"); // Hotkey
    pump(100);
    press("r"); // Record another...
    pump(300);
    press("RCtrl");
    press("RCtrl");
    pump(300);
    let saved = fs::read_to_string(&d.config).unwrap();
    assert!(saved.contains("main = \"RCtrl:double\""), "{saved}");
    d.clear();
    type_keys("abc");
    press("RCtrl");
    press("RCtrl");
    d.expect("ฟิแ");

    if !is_wine() {
        step("chooses from the tray menu when to start by itself");
        let run_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let in_run = || succeeds("reg", &["query", run_key, "/v", START_NAME]);
        let in_tasks = || succeeds("schtasks", &["/Query", "/TN", START_NAME]);
        for (key, saved, run, task) in [
            ("s", "when = \"logon\"", true, false),
            ("e", "when = \"daily\"", false, true),
            ("d", "when = \"off\"", false, false),
        ] {
            open_tray_menu();
            press("t"); // Start by itself...
            pump(700);
            press(key);
            press("Enter");
            wait_until(saved, || fs::read_to_string(&d.config).unwrap().contains(saved));
            assert_eq!((in_run(), in_tasks()), (run, task), "{saved}");
        }
    }

    if !is_wine() {
        step("knows the Thai keyboard of Windows");
        // SAFETY: static strings. Thai comes with every Windows, and this loads it until sign-out.
        let (english, thai) = unsafe {
            (
                LoadKeyboardLayoutW(w!("00000409"), KLF_ACTIVATE).unwrap(),
                LoadKeyboardLayoutW(w!("0000041e"), KLF_NOTELLSHELL).unwrap(),
            )
        };
        let layouts = lf_ctx::installed_layouts();
        for layout in lf_layout::LayoutId::ALL {
            let found = layouts.iter().filter_map(|(_, l)| l.as_ref()).find(|(l, _)| *l == layout);
            let (_, probe) = found.unwrap_or_else(|| panic!("{layout:?} is installed"));
            assert_eq!((probe.answered, &probe.mismatches), (96, &vec![]), "{layout:?}");
            assert_eq!(probe.caps, Some(layout.caps_mode()), "{layout:?}");
        }

        step("switches the input language along with the text");
        // SAFETY: asks about this thread.
        let language = || unsafe { GetKeyboardLayout(0) };
        d.use_config("main = \"RCtrl:tap\"", "");
        d.clear();
        assert_eq!(language(), english);
        type_keys("l;ylfu");
        press("RCtrl");
        d.expect("สวัสดี");
        wait_until("the keyboard is Thai", || language() == thai);
        type_keys("8iy[ ");
        d.expect("สวัสดีครับ ");
        press("RCtrl");
        d.expect("l;ylfu8iy[ ");
        wait_until("the keyboard is English", || language() == english);
        press("RCtrl");
        d.expect("สวัสดีครับ ");
        wait_until("the keyboard is Thai again", || language() == thai);

        step("English typed on the Thai keyboard");
        d.clear();
        type_keys("hello what");
        // The text box ignores the letters that Thai doesn't allow there.
        d.expect("สสน ไฟะ");
        press("RCtrl");
        d.expect("สสน what");
        wait_until("the keyboard is English", || language() == english);
        press("RCtrl");
        d.expect("สสน ไฟะ");
        press("RCtrl");
        d.expect("สสน what");

        step("Caps Lock and Shift on the Thai keyboard");
        // SAFETY: a loaded layout.
        unsafe { ActivateKeyboardLayout(thai, KLF_ACTIVATE) }.unwrap();
        d.clear();
        press("Shift+l");
        press("CapsLock");
        type_keys("l4");
        press("CapsLock");
        d.expect("ศศ๓");
        press("RCtrl");
        d.expect("LL4");
        press("RCtrl");
        d.expect("ศศ๓");
        // SAFETY: a loaded layout.
        unsafe { ActivateKeyboardLayout(english, KLF_ACTIVATE) }.unwrap();
    }

    step("types nothing after it is switched off");
    d.write_config("main = \"Shift+Enter\"", "");
    let off =
        fs::read_to_string(&d.config).unwrap().replace("[general]", "[general]\nenabled = false");
    fs::write(&d.config, off).unwrap();
    pump(2600);
    d.clear();
    type_keys("abc");
    press("Shift+Enter");
    d.expect("abc\r\n");
}
