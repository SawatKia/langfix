use lf_config::{Key, ModKey};
use lf_layout::KeyPos;

/// A key going down or up, as reported by the OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub vk: u16,
    pub scan: u16,
    /// The scan code has the E0 prefix (right-hand modifiers, arrows, numpad Enter and `/`).
    pub extended: bool,
    pub down: bool,
    /// Milliseconds, wrapping.
    pub time: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pressed {
    Mod(ModKey),
    Key(Key),
}

impl KeyEvent {
    pub fn pressed(&self) -> Pressed {
        if let Some(m) = ModKey::from_vk(self.vk) {
            return Pressed::Mod(m);
        }
        if !self.extended {
            if let Some(pos) = KeyPos::from_scan(self.scan) {
                return Pressed::Key(Key::Pos(pos));
            }
        }
        Pressed::Key(Key::Vk(self.vk))
    }
}
