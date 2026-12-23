//! Hotkey triggers and their text form, e.g. `Shift+Enter`, `Ctrl+Alt:tap`, `RShift:double`.

use lf_layout::KeyPos;
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModFamily {
    Ctrl,
    Alt,
    Shift,
    Win,
}

impl ModFamily {
    pub const ALL: [ModFamily; 4] =
        [ModFamily::Ctrl, ModFamily::Alt, ModFamily::Shift, ModFamily::Win];

    fn name(self) -> &'static str {
        match self {
            ModFamily::Ctrl => "Ctrl",
            ModFamily::Alt => "Alt",
            ModFamily::Shift => "Shift",
            ModFamily::Win => "Win",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Any,
    Left,
    Right,
}

/// One physical modifier key. `right` is false for the left one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModKey {
    pub family: ModFamily,
    pub right: bool,
}

impl ModKey {
    pub const ALL: [ModKey; 8] = {
        const fn k(family: ModFamily, right: bool) -> ModKey {
            ModKey { family, right }
        }
        [
            k(ModFamily::Ctrl, false),
            k(ModFamily::Ctrl, true),
            k(ModFamily::Alt, false),
            k(ModFamily::Alt, true),
            k(ModFamily::Shift, false),
            k(ModFamily::Shift, true),
            k(ModFamily::Win, false),
            k(ModFamily::Win, true),
        ]
    };

    fn bit(self) -> u8 {
        1 << (self.family as u8 * 2 + self.right as u8)
    }

    /// Windows virtual-key code.
    pub fn vk(self) -> u16 {
        match (self.family, self.right) {
            (ModFamily::Shift, false) => 0xA0,
            (ModFamily::Shift, true) => 0xA1,
            (ModFamily::Ctrl, false) => 0xA2,
            (ModFamily::Ctrl, true) => 0xA3,
            (ModFamily::Alt, false) => 0xA4,
            (ModFamily::Alt, true) => 0xA5,
            (ModFamily::Win, false) => 0x5B,
            (ModFamily::Win, true) => 0x5C,
        }
    }

    pub fn from_vk(vk: u16) -> Option<ModKey> {
        ModKey::ALL.into_iter().find(|m| m.vk() == vk)
    }

    pub fn side(self) -> Side {
        if self.right {
            Side::Right
        } else {
            Side::Left
        }
    }
}

/// The set of modifier keys that are down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Mods(u8);

impl Mods {
    pub const NONE: Mods = Mods(0);

    pub fn set(&mut self, key: ModKey, down: bool) {
        if down {
            self.0 |= key.bit();
        } else {
            self.0 &= !key.bit();
        }
    }

    pub fn has(self, key: ModKey) -> bool {
        self.0 & key.bit() != 0
    }

    pub fn has_family(self, family: ModFamily) -> bool {
        self.0 & (0b11 << (family as u8 * 2)) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn count(self) -> u32 {
        self.0.count_ones()
    }

    pub fn iter(self) -> impl Iterator<Item = ModKey> {
        ModKey::ALL.into_iter().filter(move |&k| self.has(k))
    }
}

/// Which modifiers a trigger wants. A family that is `None` must be up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct ModSpec([Option<Side>; 4]);

impl ModSpec {
    pub fn with(mut self, family: ModFamily, side: Side) -> ModSpec {
        self.0[family as usize] = Some(side);
        self
    }

    pub fn get(&self, family: ModFamily) -> Option<Side> {
        self.0[family as usize]
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    pub fn len(&self) -> usize {
        self.0.iter().flatten().count()
    }

    /// Exactly these modifiers are held, no more and no fewer.
    pub fn matches(&self, held: Mods) -> bool {
        ModFamily::ALL.into_iter().all(|family| {
            let left = held.has(ModKey { family, right: false });
            let right = held.has(ModKey { family, right: true });
            match self.get(family) {
                None => !left && !right,
                Some(Side::Any) => left || right,
                Some(Side::Left) => left && !right,
                Some(Side::Right) => right && !left,
            }
        })
    }

    /// Some set of held keys satisfies both.
    pub fn overlaps(&self, other: &ModSpec) -> bool {
        self.0.iter().zip(&other.0).all(|(a, b)| match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => a == b || *a == Side::Any || *b == Side::Any,
            _ => false,
        })
    }
}

/// A key that is not a modifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// A typing key, by position, so it means the same key in every input language.
    Pos(KeyPos),
    /// Any other key, by Windows virtual-key code.
    Vk(u16),
}

const NAMED: [(&str, u16); 20] = [
    ("Enter", 0x0D),
    ("Backspace", 0x08),
    ("Tab", 0x09),
    ("Esc", 0x1B),
    ("CapsLock", 0x14),
    ("Pause", 0x13),
    ("ScrollLock", 0x91),
    ("NumLock", 0x90),
    ("PrintScreen", 0x2C),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Menu", 0x5D),
];

impl Key {
    pub const ENTER: Key = Key::Vk(0x0D);
    pub const BACKSPACE: Key = Key::Vk(0x08);
    pub const TAB: Key = Key::Vk(0x09);
    pub const ESC: Key = Key::Vk(0x1B);
    pub const CAPS_LOCK: Key = Key::Vk(0x14);

    /// The key puts text into the document or removes it.
    pub fn edits_text(self) -> bool {
        matches!(self, Key::Pos(_) | Key::ENTER | Key::BACKSPACE | Key::TAB | Key::Vk(0x2E))
    }

    fn parse(name: &str) -> Option<Key> {
        if name.eq_ignore_ascii_case("space") {
            return Some(Key::Pos(KeyPos::Space));
        }
        let mut chars = name.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            return KeyPos::from_us_char(c).map(Key::Pos);
        }
        if let Some((_, vk)) = NAMED.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
            return Some(Key::Vk(*vk));
        }
        let digits = name.strip_prefix(['F', 'f'])?;
        let n: u16 = digits.parse().ok().filter(|n| (1..=24).contains(n))?;
        (n.to_string() == digits).then_some(Key::Vk(0x6F + n))
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Key::Pos(KeyPos::Space) => f.write_str("Space"),
            Key::Pos(pos) => write!(f, "{}", pos.us_char().to_ascii_uppercase()),
            Key::Vk(vk @ 0x70..=0x87) => write!(f, "F{}", vk - 0x6F),
            Key::Vk(vk) => match NAMED.iter().find(|(_, v)| *v == vk) {
                Some((name, _)) => f.write_str(name),
                None => write!(f, "VK{vk:02X}"),
            },
        }
    }
}

/// The key of a double tap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TapKey {
    Mod(ModFamily, Side),
    Key(Key),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Trigger {
    /// Modifiers held while a key goes down.
    Combo { mods: ModSpec, key: Key },
    /// Modifiers pressed and released with nothing in between.
    ModTap { mods: ModSpec },
    /// The same key twice with nothing in between.
    DoubleTap { key: TapKey },
    /// One key with no modifier.
    SingleKey { key: Key },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyError(pub String);

impl fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HotkeyError {}

fn parse_mod(name: &str) -> Option<(ModFamily, Side)> {
    let lower = name.to_ascii_lowercase();
    let family = |s: &str| match s {
        "ctrl" => Some(ModFamily::Ctrl),
        "alt" => Some(ModFamily::Alt),
        "shift" => Some(ModFamily::Shift),
        "win" => Some(ModFamily::Win),
        _ => None,
    };
    if let Some(f) = family(&lower) {
        return Some((f, Side::Any));
    }
    if let Some(f) = lower.strip_prefix('l').and_then(family) {
        return Some((f, Side::Left));
    }
    lower.strip_prefix('r').and_then(family).map(|f| (f, Side::Right))
}

impl FromStr for Trigger {
    type Err = HotkeyError;

    fn from_str(s: &str) -> Result<Trigger, HotkeyError> {
        let err = |msg: String| Err(HotkeyError(format!("hotkey \"{s}\": {msg}")));
        // `:` alone would be ambiguous, but the `;` key is written `;`, so a colon is a suffix.
        let (keys, kind) = match s.trim().split_once(':') {
            Some((keys, kind)) => (keys, Some(kind.trim().to_ascii_lowercase())),
            None => (s.trim(), None),
        };
        let mut mods = ModSpec::default();
        let mut key = None;
        for part in keys.split('+').map(str::trim) {
            if part.is_empty() {
                return err("a key name is missing. The + key is written \"=\"".into());
            }
            if let Some((family, side)) = parse_mod(part) {
                if key.is_some() {
                    return err("put Ctrl, Alt, Shift and Win before the key".into());
                }
                if mods.get(family).is_some() {
                    return err(format!("{} appears twice", family.name()));
                }
                mods = mods.with(family, side);
            } else if key.is_some() {
                return err("only one key besides Ctrl, Alt, Shift and Win".into());
            } else {
                match Key::parse(part) {
                    Some(k) => key = Some(k),
                    None => return err(format!("unknown key \"{part}\"")),
                }
            }
        }
        match (kind.as_deref(), key) {
            (None, Some(key)) if mods.is_empty() => Ok(Trigger::SingleKey { key }),
            (None, Some(key)) => Ok(Trigger::Combo { mods, key }),
            (None, None) => err("needs a key, or \":tap\" at the end".into()),
            (Some("tap"), None) if mods.len() <= 2 => Ok(Trigger::ModTap { mods }),
            (Some("tap"), None) => err("a tap takes one or two modifiers".into()),
            (Some("tap"), Some(_)) => {
                err("\":tap\" is for Ctrl, Alt, Shift and Win only. Drop it for other keys".into())
            }
            (Some("double"), None) if mods.len() == 1 => {
                let (family, side) = ModFamily::ALL
                    .into_iter()
                    .find_map(|f| mods.get(f).map(|side| (f, side)))
                    .expect("one modifier");
                Ok(Trigger::DoubleTap { key: TapKey::Mod(family, side) })
            }
            (Some("double"), Some(key)) if mods.is_empty() => {
                if key.edits_text() {
                    // Both taps would already have changed the text by the time it is recognised.
                    return err(format!("{key} changes the text, so it can't be a double tap"));
                }
                Ok(Trigger::DoubleTap { key: TapKey::Key(key) })
            }
            (Some("double"), _) => err("a double tap takes exactly one key".into()),
            (Some(other), _) => err(format!("unknown \":{other}\", use :tap or :double")),
        }
    }
}

fn write_mods(f: &mut fmt::Formatter, mods: &ModSpec) -> Result<bool, fmt::Error> {
    let mut any = false;
    for family in ModFamily::ALL {
        if let Some(side) = mods.get(family) {
            if any {
                f.write_str("+")?;
            }
            write_mod(f, family, side)?;
            any = true;
        }
    }
    Ok(any)
}

fn write_mod(f: &mut fmt::Formatter, family: ModFamily, side: Side) -> fmt::Result {
    let prefix = match side {
        Side::Any => "",
        Side::Left => "L",
        Side::Right => "R",
    };
    write!(f, "{prefix}{}", family.name())
}

/// The canonical text form. Parsing it gives the same trigger back.
impl fmt::Display for Trigger {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Trigger::Combo { mods, key } => {
                write_mods(f, mods)?;
                write!(f, "+{key}")
            }
            Trigger::ModTap { mods } => {
                write_mods(f, mods)?;
                f.write_str(":tap")
            }
            Trigger::DoubleTap { key: TapKey::Mod(family, side) } => {
                write_mod(f, *family, *side)?;
                f.write_str(":double")
            }
            Trigger::DoubleTap { key: TapKey::Key(key) } => write!(f, "{key}:double"),
            Trigger::SingleKey { key } => write!(f, "{key}"),
        }
    }
}
