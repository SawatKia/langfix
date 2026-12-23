//! Tray icon, menu and notifications, and the program's main loop.

use crate::settings_file::SettingsFile;
use crate::worker::Worker;
use crate::{icon, start, start_dialog};
use lf_config::{conflicts, Config, ConfigError, Start, Trigger, Value, PRESETS};
use lf_hook::win::Shared;
use lf_hook::Recorded;
use std::cell::RefCell;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WAIT_OBJECT_0,
    WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 1;
/// Another thread left a message in `INBOX`.
const WM_INBOX: u32 = WM_APP + 2;

const TIMER_FILE: usize = 1;
const TIMER_RECORD: usize = 2;
const FILE_MS: u32 = 2_000;
const RECORD_MS: u32 = 100;
/// Recording gives up after this many ticks (10 seconds).
const RECORD_TICKS: u32 = 100;

const ID_ENABLED: usize = 1;
const ID_AUTO: usize = 2;
const ID_NOTIFY: usize = 3;
const ID_OPEN: usize = 4;
const ID_QUIT: usize = 5;
const ID_RECORD: usize = 6;
const ID_START: usize = 7;
const ID_PRESET: usize = 100;

enum Message {
    Notify(String),
    Recorded(Recorded),
    Start(Start),
    HookFailed(String),
}

/// Messages from other threads. Windows messages can't carry strings.
static INBOX: Mutex<Vec<Message>> = Mutex::new(Vec::new());

fn post(window: isize, message: Message) {
    INBOX.lock().unwrap_or_else(|e| e.into_inner()).push(message);
    // SAFETY: posting to a window that is gone only fails.
    unsafe {
        let _ = PostMessageW(Some(HWND(window as *mut _)), WM_INBOX, WPARAM(0), LPARAM(0));
    }
}

struct Tray {
    window: HWND,
    shared: Arc<Shared>,
    file: SettingsFile,
    /// What Windows was last told about starting LangFix.
    start: Start,
    icons: [HICON; 2],
    record_ticks: u32,
    taskbar_created: u32,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

pub fn show_error(message: &str) {
    // SAFETY: strings outlive the call.
    unsafe {
        MessageBoxW(None, &HSTRING::from(message), w!("LangFix"), MB_OK | MB_ICONERROR);
    }
}

fn copy_into(dest: &mut [u16], text: &str) {
    let units: Vec<u16> = text.encode_utf16().take(dest.len() - 1).collect();
    dest[..units.len()].copy_from_slice(&units);
    dest[units.len()] = 0;
}

fn hotkey_name(trigger: Option<Trigger>) -> String {
    trigger.map_or("no hotkey".into(), |t| t.to_string())
}

impl Tray {
    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            ..Default::default()
        }
    }

    fn refresh(&self, message: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE) {
        let config = self.shared.config();
        let on = config.general.enabled;
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = self.icons[on as usize];
        let tip = if on {
            format!("LangFix: {}", hotkey_name(config.hotkeys.main))
        } else {
            "LangFix: off".into()
        };
        copy_into(&mut data.szTip, &tip);
        // SAFETY: the struct outlives the call.
        unsafe {
            let _ = Shell_NotifyIconW(message, &data);
        }
    }

    fn notify(&self, text: &str) {
        let mut data = self.data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        copy_into(&mut data.szInfoTitle, "LangFix");
        copy_into(&mut data.szInfo, text);
        // SAFETY: the struct outlives the call.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }

    fn apply(&mut self, result: Result<Config, ConfigError>) {
        match result {
            Ok(config) => {
                let start = config.start;
                self.shared.set_config(config);
                self.refresh(NIM_MODIFY);
                if start != self.start {
                    // Edited in the file. The tray menu tells Windows before it saves.
                    self.start = start;
                    if let Err(e) = start::apply(start) {
                        self.notify(&format!("Can't start LangFix {start}: {e}"));
                    }
                }
            }
            Err(e) => self.notify(&format!("config.toml not loaded, {e}. The last settings stay.")),
        }
    }

    fn set(&mut self, section: &str, key: &str, value: impl Into<Value>) {
        let result = self.file.set(section, vec![(key, value.into())]);
        self.apply(result);
    }

    fn set_start(&mut self, start: Start) {
        if let Err(e) = start::apply(start) {
            self.notify(&format!("Nothing changed: {e}"));
            return;
        }
        self.start = start;
        let values = start.settings().into_iter().map(|(k, v)| (k, v.into())).collect();
        let result = self.file.set("start", values);
        self.apply(result);
        self.notify(&match start {
            Start::Off => "LangFix starts only when you open it".to_string(),
            _ => format!("Windows starts LangFix {start}"),
        });
    }

    fn set_hotkey(&mut self, trigger: Trigger) {
        self.set("hotkeys", "main", trigger.to_string());
        if self.shared.config().hotkeys.main == Some(trigger) {
            let mut text = format!("Hotkey is now {trigger}");
            for what in conflicts(&trigger) {
                text.push_str("\nAlso used by ");
                text.push_str(&what);
            }
            self.notify(&text);
        }
    }

    /// Shows the menu and returns the chosen item.
    ///
    /// Not a method: the menu handles messages while it is open, and those need the tray.
    fn menu(window: HWND, config: &Config) -> usize {
        let check = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
        // SAFETY: the menu and its submenu are destroyed below. Strings are copied by Windows.
        unsafe {
            let (Ok(menu), Ok(keys)) = (CreatePopupMenu(), CreatePopupMenu()) else { return 0 };
            let main = config.hotkeys.main;
            let mut is_preset = false;
            for (i, (label, keys_text)) in PRESETS.iter().enumerate() {
                let current = main.is_some_and(|t| t.to_string() == *keys_text);
                is_preset |= current;
                let _ = AppendMenuW(keys, check(current), ID_PRESET + i, &HSTRING::from(*label));
            }
            let _ = AppendMenuW(keys, MF_SEPARATOR, 0, PCWSTR::null());
            let record = match main {
                Some(t) if !is_preset => format!("&Record another… (now {t})"),
                _ => "&Record another…".into(),
            };
            let _ = AppendMenuW(keys, check(!is_preset), ID_RECORD, &HSTRING::from(record));

            let general = &config.general;
            let _ = AppendMenuW(menu, check(general.enabled), ID_ENABLED, w!("&On"));
            let _ =
                AppendMenuW(menu, MF_GRAYED, ID_AUTO, w!("Convert &automatically (not built yet)"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_POPUP, keys.0 as usize, w!("&Hotkey"));
            let _ = AppendMenuW(
                menu,
                check(general.notify_on_convert),
                ID_NOTIFY,
                w!("&Notify after converting"),
            );
            let start = format!("S&tart by itself: {}…", config.start);
            let _ = AppendMenuW(menu, MF_STRING, ID_START, &HSTRING::from(start));
            let _ = AppendMenuW(menu, MF_STRING, ID_OPEN, w!("Open &settings file"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, ID_QUIT, w!("&Quit"));

            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            // Without this the menu stays open when the user clicks elsewhere.
            let _ = SetForegroundWindow(window);
            let picked = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                at.x,
                at.y,
                None,
                window,
                None,
            );
            let _ = DestroyMenu(menu);
            picked.0 as usize
        }
    }

    fn command(&mut self, id: usize) {
        let general = self.shared.config().general;
        match id {
            ID_ENABLED => self.set("general", "enabled", !general.enabled),
            ID_NOTIFY => self.set("general", "notify_on_convert", !general.notify_on_convert),
            ID_OPEN => self.open_settings(),
            ID_START => {
                let window = self.window.0 as isize;
                let done = move |start| post(window, Message::Start(start));
                if let Err(e) = start_dialog::show(self.start, start::now(), done) {
                    self.notify(&e.message());
                }
            }
            ID_RECORD => {
                self.record_ticks = 0;
                self.shared.start_recording();
                // SAFETY: our own window.
                unsafe { SetTimer(Some(self.window), TIMER_RECORD, RECORD_MS, None) };
                self.notify("Press the hotkey you want. Esc cancels.");
            }
            // SAFETY: ends the loop in `run`.
            ID_QUIT => unsafe { PostQuitMessage(0) },
            _ => {
                let preset = id.checked_sub(ID_PRESET).and_then(|i| PRESETS.get(i));
                if let Some(trigger) = preset.and_then(|(_, keys)| keys.parse().ok()) {
                    self.set_hotkey(trigger);
                }
            }
        }
    }

    fn open_settings(&self) {
        let path = HSTRING::from(self.file.path.as_os_str());
        // SAFETY: strings outlive the call.
        let result = unsafe {
            // .toml often has no program assigned, so name one that is always there.
            ShellExecuteW(None, w!("open"), w!("notepad.exe"), &path, None, SW_SHOWNORMAL)
        };
        // Values up to 32 are errors.
        if result.0 as usize <= 32 {
            self.notify(&format!(
                "Open {} yourself, Notepad didn't start",
                self.file.path.display()
            ));
        }
    }

    fn timer(&mut self, id: usize) {
        match id {
            TIMER_FILE if self.file.changed() => {
                let result = self.file.read();
                self.apply(result);
            }
            TIMER_RECORD => {
                self.record_ticks += 1;
                self.shared.recording_tick();
                if self.record_ticks >= RECORD_TICKS {
                    self.stop_recording();
                    self.notify("No key pressed, so the hotkey stays as it was");
                }
            }
            _ => {}
        }
    }

    fn stop_recording(&mut self) {
        self.shared.stop_recording();
        // SAFETY: our own timer.
        unsafe {
            let _ = KillTimer(Some(self.window), TIMER_RECORD);
        }
    }

    fn inbox(&mut self) {
        let messages = std::mem::take(&mut *INBOX.lock().unwrap_or_else(|e| e.into_inner()));
        for message in messages {
            match message {
                Message::Notify(text) => self.notify(&text),
                Message::Recorded(done) => {
                    self.stop_recording();
                    match done {
                        Recorded::Trigger(t) => self.set_hotkey(t),
                        Recorded::Cancelled => self.notify("The hotkey stays as it was"),
                    }
                }
                Message::Start(start) => self.set_start(start),
                Message::HookFailed(e) => {
                    self.notify(&format!("LangFix can't see the keyboard: {e}"));
                }
            }
        }
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Windows can call back in while the tray is busy (inside a menu or a shell call). Those
    // messages get the default treatment.
    let handled = TRAY.with(|cell| {
        let Ok(mut tray) = cell.try_borrow_mut() else { return false };
        let Some(tray) = tray.as_mut() else { return false };
        match message {
            WM_TIMER => tray.timer(wparam.0),
            WM_INBOX => tray.inbox(),
            m if m == tray.taskbar_created => tray.refresh(NIM_ADD),
            _ => return false,
        }
        true
    });
    if handled {
        return LRESULT(0);
    }
    if message == WM_TRAY && matches!(lparam.0 as u32, WM_RBUTTONUP | WM_LBUTTONUP) {
        let config = TRAY.with_borrow(|t| t.as_ref().map(|t| t.shared.config()));
        if let Some(config) = config {
            let picked = Tray::menu(window, &config);
            TRAY.with_borrow_mut(|t| {
                if let Some(tray) = t {
                    tray.command(picked);
                }
            });
        }
        return LRESULT(0);
    }
    if message == WM_CLOSE {
        // From `langfix.exe --quit`. SAFETY: ends the loop in `run`.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: passes the arguments on unchanged.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Asks a running LangFix to quit. Returns true once none is running.
pub fn quit_running() -> bool {
    // SAFETY: plain calls. The handle is closed.
    unsafe {
        let Ok(window) = FindWindowW(w!("LangFix"), None) else { return true };
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, false, process);
        let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        let Ok(handle) = handle else { return false };
        let gone = WaitForSingleObject(handle, 5_000) == WAIT_OBJECT_0;
        let _ = CloseHandle(handle);
        gone
    }
}

/// `scheduled`: Windows started this copy, so it gives way without a word to a running one.
pub fn run(scheduled: bool) -> Result<(), String> {
    let text = |e: windows::core::Error| e.message();
    // SAFETY: the mutex lives until the process ends, which is its purpose.
    let _only_one = unsafe {
        let mutex = CreateMutexW(None, false, w!("LangFix.SingleInstance")).map_err(text)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if scheduled {
                return Ok(());
            }
            return Err("LangFix is already running. Look for its icon in the tray.".into());
        }
        mutex
    };

    let mut file = SettingsFile::open().map_err(|e| e.to_string())?;
    let (config, problem) = match file.read() {
        Ok(config) => (config, None),
        Err(e) => (Config::default(), Some(e)),
    };

    // SAFETY: the class name and callback live as long as the program.
    let window = unsafe {
        let module = GetModuleHandleW(None).map_err(text)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module.into(),
            lpszClassName: w!("LangFix"),
            ..Default::default()
        };
        RegisterClassW(&class);
        // A hidden ordinary window. A message-only one would miss "TaskbarCreated".
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("LangFix"),
            w!("LangFix"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        )
        .map_err(text)?
    };
    let raw = window.0 as isize;

    let start = config.start;
    let (send, receive) = mpsc::channel();
    let shared = Shared::new(config, send, lf_inject::MAGIC, move |done| {
        post(raw, Message::Recorded(done));
    });
    let worker = Worker {
        shared: shared.clone(),
        window: raw,
        notify: Box::new(move |t| post(raw, Message::Notify(t.into()))),
    };
    thread::spawn(move || worker.run(receive));
    let for_hook = shared.clone();
    thread::spawn(move || {
        if let Err(e) = lf_hook::win::run(for_hook, || {}) {
            post(raw, Message::HookFailed(e.message()));
        }
    });

    let tray = Tray {
        window,
        shared,
        file,
        start,
        icons: [icon::draw(false).map_err(text)?, icon::draw(true).map_err(text)?],
        record_ticks: 0,
        // SAFETY: a static string.
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
    };
    tray.refresh(NIM_ADD);
    match problem {
        Some(e) => tray.notify(&format!("config.toml has a mistake, {e}. Using the defaults.")),
        None => tray.notify(&format!(
            "Running. Typed in the wrong language? Press {}",
            hotkey_name(tray.shared.config().hotkeys.main)
        )),
    }
    TRAY.set(Some(tray));

    // SAFETY: an ordinary message loop.
    unsafe {
        SetTimer(Some(window), TIMER_FILE, FILE_MS, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if !start_dialog::handles(&msg) {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    if let Some(tray) = TRAY.take() {
        // SAFETY: the struct outlives the call.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &tray.data());
        }
    }
    Ok(())
}
