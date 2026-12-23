//! Settings file, hotkey grammar and hotkey conflict check. No Windows code here.

mod conflicts;
mod hotkey;
mod settings;
mod start;

pub use conflicts::{conflicts, PRESETS};
pub use hotkey::{HotkeyError, Key, ModFamily, ModKey, ModSpec, Mods, Side, TapKey, Trigger};
pub use settings::{
    set_value, AppSettings, Config, ConfigError, General, Hotkeys, InjectMethod, DEFAULT_CONFIG,
};
pub use start::{Date, Start, Time, SCHEDULED_ARG};
pub use toml_edit::Value;
