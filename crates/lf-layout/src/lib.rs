//! Keyboard layouts by physical key, and conversion of text between them.
//!
//! A character is converted by asking which physical key (and shift level) produces it in the
//! source layout, then which character that same key produces in the target layout.

use std::collections::HashMap;
use std::sync::OnceLock;

macro_rules! key_positions {
    ($($name:ident = $scan:literal),+ $(,)?) => {
        /// A typing key on an ANSI keyboard, named after its US legend.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum KeyPos { $($name),+ }

        impl KeyPos {
            pub const ALL: &'static [KeyPos] = &[$(KeyPos::$name),+];

            /// PC set-1 scan code of the key.
            pub fn scan(self) -> u16 {
                match self { $(KeyPos::$name => $scan),+ }
            }

            pub fn from_scan(scan: u16) -> Option<KeyPos> {
                match scan { $($scan => Some(KeyPos::$name),)+ _ => None }
            }
        }
    };
}

key_positions! {
    Grave = 0x29, Digit1 = 0x02, Digit2 = 0x03, Digit3 = 0x04, Digit4 = 0x05, Digit5 = 0x06,
    Digit6 = 0x07, Digit7 = 0x08, Digit8 = 0x09, Digit9 = 0x0A, Digit0 = 0x0B, Minus = 0x0C,
    Equal = 0x0D, Q = 0x10, W = 0x11, E = 0x12, R = 0x13, T = 0x14, Y = 0x15, U = 0x16,
    I = 0x17, O = 0x18, P = 0x19, LBracket = 0x1A, RBracket = 0x1B, Backslash = 0x2B, A = 0x1E,
    S = 0x1F, D = 0x20, F = 0x21, G = 0x22, H = 0x23, J = 0x24, K = 0x25, L = 0x26,
    Semicolon = 0x27, Quote = 0x28, Z = 0x2C, X = 0x2D, C = 0x2E, V = 0x2F, B = 0x30, N = 0x31,
    M = 0x32, Comma = 0x33, Period = 0x34, Slash = 0x35, Space = 0x39,
}

impl KeyPos {
    /// The US legend, e.g. `;` or `a`. Used by the hotkey grammar.
    pub fn us_char(self) -> char {
        LayoutId::EnUs.char_at(self, false)
    }

    pub fn from_us_char(c: char) -> Option<KeyPos> {
        match LayoutId::EnUs.key_of(c.to_ascii_lowercase()) {
            Some((pos, false)) => Some(pos),
            _ => None,
        }
    }

    pub fn is_letter(self) -> bool {
        self.us_char().is_ascii_alphabetic()
    }
}

/// What Caps Lock does in a layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapsMode {
    /// Inverts Shift on A-Z only.
    Letters,
    /// Inverts Shift on every key.
    All,
}

pub(crate) struct Table {
    caps: CapsMode,
    keys: &'static [(KeyPos, char, char)],
}

include!(concat!(env!("OUT_DIR"), "/tables.rs"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LayoutId {
    EnUs,
    ThKedmanee,
}

struct Index {
    by_key: HashMap<KeyPos, (char, char)>,
    by_char: HashMap<char, (KeyPos, bool)>,
}

impl Index {
    fn build(table: &Table) -> Index {
        let mut by_key = HashMap::new();
        let mut by_char = HashMap::new();
        for &(pos, plain, shifted) in table.keys {
            by_key.insert(pos, (plain, shifted));
            by_char.entry(plain).or_insert((pos, false));
            by_char.entry(shifted).or_insert((pos, true));
        }
        Index { by_key, by_char }
    }
}

impl LayoutId {
    pub const ALL: [LayoutId; 2] = [LayoutId::EnUs, LayoutId::ThKedmanee];

    fn table(self) -> &'static Table {
        match self {
            LayoutId::EnUs => &EN_US,
            LayoutId::ThKedmanee => &TH_KEDMANEE,
        }
    }

    fn index(self) -> &'static Index {
        static EN: OnceLock<Index> = OnceLock::new();
        static TH: OnceLock<Index> = OnceLock::new();
        let cell = match self {
            LayoutId::EnUs => &EN,
            LayoutId::ThKedmanee => &TH,
        };
        cell.get_or_init(|| Index::build(self.table()))
    }

    /// The layout this one gets converted to.
    pub fn other(self) -> LayoutId {
        match self {
            LayoutId::EnUs => LayoutId::ThKedmanee,
            LayoutId::ThKedmanee => LayoutId::EnUs,
        }
    }

    /// Short name used on the command line and in config.
    pub fn code(self) -> &'static str {
        match self {
            LayoutId::EnUs => "en",
            LayoutId::ThKedmanee => "th",
        }
    }

    pub fn from_code(code: &str) -> Option<LayoutId> {
        Self::ALL.into_iter().find(|l| l.code() == code)
    }

    pub fn caps_mode(self) -> CapsMode {
        self.table().caps
    }

    /// The character a key produces.
    pub fn char_at(self, pos: KeyPos, shifted: bool) -> char {
        // Every table covers every KeyPos (checked by a test).
        let (plain, shift) = self.index().by_key[&pos];
        if shifted {
            shift
        } else {
            plain
        }
    }

    /// The character a key press produces, with the state of Shift and Caps Lock.
    pub fn render(self, pos: KeyPos, shift: bool, caps: bool) -> char {
        let caps_applies = caps
            && match self.caps_mode() {
                CapsMode::All => true,
                CapsMode::Letters => pos.is_letter(),
            };
        self.char_at(pos, shift ^ caps_applies)
    }

    /// The key and shift level that produce `c`, if this layout can type it.
    pub fn key_of(self, c: char) -> Option<(KeyPos, bool)> {
        self.index().by_char.get(&c).copied()
    }
}

/// Converts text typed on `from` to what the same keys give on `to`.
/// Characters `from` cannot type pass through unchanged.
pub fn convert(s: &str, from: LayoutId, to: LayoutId) -> String {
    s.chars()
        .map(|c| match from.key_of(c) {
            Some((pos, shifted)) => to.char_at(pos, shifted),
            None => c,
        })
        .collect()
}

/// Guesses which layout produced `s` from its script. `None` when there is no letter to go by,
/// or as many of one script as of the other.
pub fn detect_layout_of(s: &str) -> Option<LayoutId> {
    let thai = s.chars().filter(|c| ('\u{0E01}'..='\u{0E5B}').contains(c)).count();
    let latin = s.chars().filter(char::is_ascii_alphabetic).count();
    match thai.cmp(&latin) {
        std::cmp::Ordering::Greater => Some(LayoutId::ThKedmanee),
        std::cmp::Ordering::Less => Some(LayoutId::EnUs),
        std::cmp::Ordering::Equal => None,
    }
}
