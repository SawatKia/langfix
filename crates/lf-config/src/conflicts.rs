//! Warns when a hotkey collides with a well-known shortcut.

use crate::hotkey::{Key, ModFamily, ModSpec, Side, TapKey, Trigger};
use serde::Deserialize;

/// One-hand presets offered in the tray menu, as (label, hotkey).
pub const PRESETS: [(&str, &str); 8] = [
    ("Shift + Enter", "Shift+Enter"),
    ("Shift + Backspace", "Shift+Backspace"),
    ("Ctrl + Alt (tap)", "Ctrl+Alt:tap"),
    ("Right Alt (tap)", "RAlt:tap"),
    ("Right Ctrl (tap)", "RCtrl:tap"),
    ("Shift twice", "Shift:double"),
    ("Caps Lock", "CapsLock"),
    ("Shift + Space", "Shift+Space"),
];

#[derive(Deserialize)]
struct File {
    shortcut: Vec<Shortcut>,
}

#[derive(Deserialize)]
struct Shortcut {
    keys: String,
    what: String,
}

fn same_press(a: &Trigger, b: &Trigger) -> bool {
    match (a, b) {
        (Trigger::Combo { mods: ma, key: ka }, Trigger::Combo { mods: mb, key: kb }) => {
            ka == kb && ma.overlaps(mb)
        }
        (Trigger::ModTap { mods: ma }, Trigger::ModTap { mods: mb }) => ma.overlaps(mb),
        (Trigger::SingleKey { key: ka }, Trigger::SingleKey { key: kb }) => ka == kb,
        (Trigger::DoubleTap { key: ka }, Trigger::DoubleTap { key: kb }) => match (ka, kb) {
            (TapKey::Mod(fa, sa), TapKey::Mod(fb, sb)) => {
                fa == fb && (sa == sb || *sa == Side::Any || *sb == Side::Any)
            }
            _ => ka == kb,
        },
        _ => false,
    }
}

fn only_shift(mods: &ModSpec) -> bool {
    ModFamily::ALL.into_iter().all(|f| (f == ModFamily::Shift) == mods.get(f).is_some())
}

/// Human-readable warnings for `trigger`. Empty when nothing is known to collide.
pub fn conflicts(trigger: &Trigger) -> Vec<String> {
    let file: File = toml::from_str(include_str!("../../../data/known_shortcuts.toml"))
        .expect("known_shortcuts.toml is checked by a test");
    let mut out: Vec<String> = file
        .shortcut
        .iter()
        .filter(|s| s.keys.parse().is_ok_and(|known| same_press(trigger, &known)))
        .map(|s| s.what.clone())
        .collect();
    let types_text = match trigger {
        Trigger::SingleKey { key } => key.edits_text(),
        Trigger::Combo { mods, key: Key::Pos(_) } => only_shift(mods),
        _ => false,
    };
    if types_text {
        out.push("This key is needed for normal typing".into());
    }
    out
}
