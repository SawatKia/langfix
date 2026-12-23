use crate::InjectError;
use lf_config::{ModFamily, ModKey, Mods};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY,
};

/// Marks key presses made by LangFix ("LFIX").
pub const MAGIC: usize = 0x4C46_4958;

pub(crate) const VK_C: (u16, u16) = (0x43, 0x2E);
pub(crate) const VK_V: (u16, u16) = (0x56, 0x2F);
const VK_CTRL: (u16, u16) = (0xA2, 0x1D);
const VK_BACKSPACE: (u16, u16) = (0x08, 0x0E);
/// A key code nothing uses. Pressing it while Alt or Win is down stops the menu that would open
/// when they are released on their own.
const VK_NOTHING: (u16, u16) = (0xE8, 0);

fn raw(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

fn tap(batch: &mut Vec<INPUT>, (vk, scan): (u16, u16)) {
    batch.push(raw(vk, scan, KEYBD_EVENT_FLAGS(0)));
    batch.push(raw(vk, scan, KEYEVENTF_KEYUP));
}

fn modifier(key: ModKey, up: bool) -> INPUT {
    let (scan, extended) = match (key.family, key.right) {
        (ModFamily::Shift, false) => (0x2A, false),
        (ModFamily::Shift, true) => (0x36, false),
        (ModFamily::Ctrl, right) => (0x1D, right),
        (ModFamily::Alt, right) => (0x38, right),
        (ModFamily::Win, false) => (0x5B, true),
        (ModFamily::Win, true) => (0x5C, true),
    };
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    raw(key.vk(), scan, flags)
}

fn opens_menu(key: ModKey) -> bool {
    matches!(key.family, ModFamily::Alt | ModFamily::Win)
}

/// The modifiers that apps see as down.
fn seen_down() -> Mods {
    let mut mods = Mods::NONE;
    for key in ModKey::ALL {
        // SAFETY: takes a key code, reads global state.
        mods.set(key, unsafe { GetAsyncKeyState(key.vk() as i32) } < 0);
    }
    mods
}

pub(crate) fn release(batch: &mut Vec<INPUT>, key: ModKey) {
    batch.push(modifier(key, true));
}

pub(crate) fn release_modifiers() -> Vec<INPUT> {
    let mut batch = vec![];
    let down = seen_down();
    if down.iter().any(opens_menu) {
        tap(&mut batch, VK_NOTHING);
    }
    for key in down.iter() {
        release(&mut batch, key);
    }
    batch
}

pub(crate) fn hold(batch: &mut Vec<INPUT>, mods: Mods) {
    for key in mods.iter() {
        batch.push(modifier(key, false));
    }
    if mods.iter().any(opens_menu) {
        tap(batch, VK_NOTHING);
    }
}

pub(crate) fn backspaces(batch: &mut Vec<INPUT>, n: usize) {
    for _ in 0..n {
        tap(batch, VK_BACKSPACE);
    }
}

pub(crate) fn text(batch: &mut Vec<INPUT>, text: &str) {
    for unit in text.encode_utf16() {
        batch.push(raw(0, unit, KEYEVENTF_UNICODE));
        batch.push(raw(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
}

pub(crate) fn ctrl(batch: &mut Vec<INPUT>, key: (u16, u16)) {
    batch.push(raw(VK_CTRL.0, VK_CTRL.1, KEYBD_EVENT_FLAGS(0)));
    tap(batch, key);
    batch.push(raw(VK_CTRL.0, VK_CTRL.1, KEYEVENTF_KEYUP));
}

pub(crate) fn send(batch: &[INPUT]) -> Result<(), InjectError> {
    // SAFETY: the slice carries its length, and the size is that of its element.
    let sent = unsafe { SendInput(batch, size_of::<INPUT>() as i32) };
    if sent as usize == batch.len() {
        Ok(())
    } else {
        Err(InjectError::Blocked)
    }
}

/// Presses a key as the user had pressed it: with exactly `mods`, even if they have since been
/// released. Shift+Enter must never arrive as a plain Enter, which sends a chat message.
pub fn press(vk: u16, scan: u16, extended: bool, mods: Mods) -> Result<(), InjectError> {
    let down = seen_down();
    let missing: Vec<ModKey> = mods.iter().filter(|&k| !down.has(k)).collect();
    let flags = if extended { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
    let mut batch: Vec<INPUT> = missing.iter().map(|&k| modifier(k, false)).collect();
    batch.push(raw(vk, scan, flags));
    batch.push(raw(vk, scan, flags | KEYEVENTF_KEYUP));
    batch.extend(missing.iter().map(|&k| modifier(k, true)));
    send(&batch)
}
