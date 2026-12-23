//! Low-level keyboard and mouse hooks that feed the [`Engine`].
//!
//! Windows calls the hook before any app sees a key, and drops the hook if it is slow. So the
//! callbacks only look and decide. The work itself is done by whoever receives the [`Action`].

use crate::engine::{Action, Engine, Env, GraveKey, MouseEvent};
use crate::event::KeyEvent;
use crate::recorder::{Recorded, Recorder};
use lf_config::{AppSettings, Config, ModKey, Mods};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, VK_CAPITAL};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetTimer, SetWindowsHookExW,
    UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED,
    LLKHF_UP, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_TIMER, WM_XBUTTONDOWN,
};

/// How often the hooks are put back, in case Windows dropped them.
const REHOOK_MS: u32 = 60_000;

/// The settings that apply in the window in front.
struct Current {
    window: isize,
    exe: String,
    app: AppSettings,
}

struct Recording {
    recorder: Recorder,
    /// Keys pressed since recording began. Only their releases are hidden from apps.
    down: HashSet<u16>,
}

struct State {
    engine: Engine,
    config: Config,
    grave: GraveKey,
    current: Option<Current>,
    recording: Option<Recording>,
}

/// Shared between the hook, the thread that types, and the tray.
pub struct Shared {
    state: Mutex<State>,
    /// LangFix is typing, so the modifiers apps see are not the ones the user holds.
    typing: AtomicBool,
    actions: Sender<Action>,
    recorded: Box<dyn Fn(Recorded) + Send + Sync>,
    ignore_mark: usize,
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

fn grave_key() -> GraveKey {
    match lf_ctx::grave_key_switches_language() {
        Some(true) => GraveKey::SwitchesLanguage,
        Some(false) => GraveKey::Types,
        None => GraveKey::Unknown,
    }
}

impl Shared {
    /// `ignore_mark` is the extra info on key presses LangFix makes itself. `recorded` is called
    /// from inside the hook, so it must return at once.
    pub fn new(
        config: Config,
        actions: Sender<Action>,
        ignore_mark: usize,
        recorded: impl Fn(Recorded) + Send + Sync + 'static,
    ) -> Arc<Shared> {
        Arc::new(Shared {
            state: Mutex::new(State {
                engine: Engine::default(),
                config,
                grave: grave_key(),
                current: None,
                recording: None,
            }),
            typing: AtomicBool::new(false),
            actions,
            recorded: Box::new(recorded),
            ignore_mark,
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Never call this while sending input: the hook needs the engine too.
    pub fn with_engine<T>(&self, f: impl FnOnce(&mut Engine) -> T) -> T {
        f(&mut self.lock().engine)
    }

    pub fn held(&self) -> Mods {
        self.lock().engine.held()
    }

    pub fn set_typing(&self, on: bool) {
        self.typing.store(on, Ordering::SeqCst);
    }

    pub fn config(&self) -> Config {
        self.lock().config.clone()
    }

    pub fn set_config(&self, config: Config) {
        let mut state = self.lock();
        state.config = config;
        state.grave = grave_key();
        state.current = None;
    }

    /// The .exe name and settings of the app in front.
    pub fn app(&self, focus: &lf_ctx::Focus) -> (String, AppSettings) {
        let mut state = self.lock();
        let current = state.current(focus);
        (current.exe.clone(), current.app)
    }

    pub fn start_recording(&self) {
        let mut state = self.lock();
        state.engine.reset();
        state.recording = Some(Recording { recorder: Recorder::default(), down: HashSet::new() });
    }

    pub fn stop_recording(&self) {
        self.lock().recording = None;
    }

    /// Call every 100 ms or so while recording.
    pub fn recording_tick(&self) {
        let mut state = self.lock();
        // SAFETY: no arguments. The same clock as key event times.
        let now = unsafe { GetTickCount() };
        if let Some(done) = state.recording.as_mut().and_then(|r| r.recorder.on_tick(now)) {
            state.recording = None;
            drop(state);
            (self.recorded)(done);
        }
    }

    fn on_key(&self, ev: KeyEvent) -> bool {
        let mut state = self.lock();
        let State { engine, recording, .. } = &mut *state;
        if let Some(r) = recording {
            let ours = if ev.down { r.down.insert(ev.vk) || true } else { r.down.remove(&ev.vk) };
            if let Some(done) = r.recorder.on_key(ev) {
                *recording = None;
                engine.reset();
                drop(state);
                (self.recorded)(done);
            }
            return ours;
        }
        let Some(focus) = lf_ctx::focus() else { return false };
        if ev.down && !self.typing.load(Ordering::SeqCst) {
            engine.sync_held(really_down());
        }
        let grave = state.grave;
        let app = state.current(&focus).app;
        let env = Env {
            window: focus.window,
            layout: lf_ctx::input_layout(&focus),
            // SAFETY: takes a key code. The low bit is the toggle state.
            caps: unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0,
            grave,
            secret: lf_ctx::is_password_box(&focus),
            app,
        };
        let out = state.engine.on_key(ev, &env);
        if let Some(action) = out.action {
            let _ = self.actions.send(action);
        }
        out.swallow
    }
}

impl State {
    fn current(&mut self, focus: &lf_ctx::Focus) -> &Current {
        if self.current.as_ref().is_none_or(|c| c.window != focus.window) {
            let exe = lf_ctx::exe_name(focus.process);
            let app = self.config.app(&exe);
            self.current = Some(Current { window: focus.window, exe, app });
        }
        self.current.as_ref().expect("just set")
    }
}

fn really_down() -> Mods {
    let mut mods = Mods::NONE;
    for key in ModKey::ALL {
        // SAFETY: takes a key code.
        mods.set(key, unsafe { GetAsyncKeyState(key.vk() as i32) } < 0);
    }
    mods
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        if let Some(shared) = SHARED.get() {
            // SAFETY: Windows passes this struct with HC_ACTION.
            let k = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
            let down = !k.flags.contains(LLKHF_UP);
            if k.dwExtraInfo != shared.ignore_mark {
                let injected = k.flags.contains(LLKHF_INJECTED);
                if injected && !shared.lock().config.general.accept_injected_keys {
                    // Another program types. The text before the caret is no longer known.
                    if down && ModKey::from_vk(k.vkCode as u16).is_none() {
                        shared.with_engine(Engine::reset);
                    }
                } else {
                    let ev = KeyEvent {
                        vk: k.vkCode as u16,
                        scan: k.scanCode as u16,
                        extended: k.flags.contains(LLKHF_EXTENDED),
                        down,
                        time: k.time,
                    };
                    if shared.on_key(ev) {
                        return LRESULT(1);
                    }
                }
            }
        }
    }
    // SAFETY: passes the arguments on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        if let Some(shared) = SHARED.get() {
            // SAFETY: Windows passes this struct with HC_ACTION.
            let m = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
            let (x, y, time) = (m.pt.x, m.pt.y, m.time);
            let ev = match wparam.0 as u32 {
                WM_LBUTTONDOWN => Some(MouseEvent::LeftDown { x, y, time }),
                WM_LBUTTONUP => {
                    Some(MouseEvent::LeftUp { x, y, window: lf_ctx::foreground_window() })
                }
                WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => Some(MouseEvent::OtherDown),
                _ => None,
            };
            if let Some(ev) = ev {
                shared.with_engine(|e| e.on_mouse(ev));
            }
        }
    }
    // SAFETY: passes the arguments on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Both hooks, removed on drop.
struct Hooks([HHOOK; 2]);

impl Hooks {
    fn install() -> windows::core::Result<Hooks> {
        // SAFETY: the callbacks live as long as the program.
        unsafe {
            let module = Some(GetModuleHandleW(None)?.into());
            let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0)?;
            match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0) {
                Ok(mouse) => Ok(Hooks([keyboard, mouse])),
                Err(e) => {
                    let _ = UnhookWindowsHookEx(keyboard);
                    Err(e)
                }
            }
        }
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        for h in self.0 {
            // SAFETY: our own hook. Fails harmlessly if Windows already dropped it.
            unsafe {
                let _ = UnhookWindowsHookEx(h);
            }
        }
    }
}

/// Installs the hooks and serves them. Needs a thread of its own and returns only on failure.
/// `ready` is called once the hooks work.
pub fn run(shared: Arc<Shared>, ready: impl FnOnce()) -> windows::core::Result<()> {
    let _ = SHARED.set(shared);
    let mut hooks = Hooks::install()?;
    ready();
    let mut msg = MSG::default();
    // SAFETY: an ordinary message loop on this thread.
    unsafe {
        SetTimer(None, 0, REHOOK_MS, None);
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_TIMER {
                if let Ok(new) = Hooks::install() {
                    hooks = new;
                }
            } else {
                DispatchMessageW(&msg);
            }
        }
    }
    drop(hooks);
    Ok(())
}
