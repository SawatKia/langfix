//! `config.toml`: parsing, per-app lookup, and edits that keep the user's comments.

use crate::hotkey::Trigger;
use crate::start::{self, Start};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use std::fmt;

/// Written to disk on first run. Parses to the same values as an empty file.
pub const DEFAULT_CONFIG: &str = include_str!("../../../data/default_config.toml");
const APP_DEFAULTS: &str = include_str!("../../../data/app_defaults.toml");

#[derive(Debug, Clone, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub general: General,
    pub hotkeys: Hotkeys,
    #[serde(deserialize_with = "start_table")]
    pub start: Start,
    apps: BTreeMap<String, AppTable>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    pub enabled: bool,
    pub notify_on_convert: bool,
    pub switch_layout: bool,
    pub accept_injected_keys: bool,
}

impl Default for General {
    fn default() -> Self {
        General {
            enabled: true,
            notify_on_convert: false,
            switch_layout: true,
            accept_injected_keys: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Hotkeys {
    #[serde(deserialize_with = "trigger_or_off")]
    pub main: Option<Trigger>,
    #[serde(deserialize_with = "trigger_or_off")]
    pub convert_line: Option<Trigger>,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Hotkeys { main: Some("Shift+Enter".parse().expect("valid default")), convert_line: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum InjectMethod {
    #[default]
    SendInput,
    Clipboard,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct AppTable {
    enabled: Option<bool>,
    #[serde(deserialize_with = "some_trigger_or_off")]
    main: Option<Option<Trigger>>,
    inject: Option<InjectMethod>,
    selection: Option<bool>,
}

/// The settings in force in one app, after defaults and overrides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppSettings {
    pub enabled: bool,
    pub main: Option<Trigger>,
    pub convert_line: Option<Trigger>,
    pub inject: InjectMethod,
    pub selection: bool,
}

fn trigger_or_off<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Trigger>, D::Error> {
    let s = String::deserialize(d)?;
    if s.trim().is_empty() || s.trim().eq_ignore_ascii_case("off") {
        return Ok(None);
    }
    s.parse().map(Some).map_err(serde::de::Error::custom)
}

fn start_table<'de, D: Deserializer<'de>>(d: D) -> Result<Start, D::Error> {
    start::Table::deserialize(d)?.try_into().map_err(serde::de::Error::custom)
}

fn some_trigger_or_off<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Option<Option<Trigger>>, D::Error> {
    trigger_or_off(d).map(Some)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    /// 1-based line in the file, when known.
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {line}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for ConfigError {}

fn line_of(text: &str, offset: usize) -> usize {
    1 + text.as_bytes()[..offset.min(text.len())].iter().filter(|b| **b == b'\n').count()
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, ConfigError> {
        // Notepad may save a UTF-8 byte order mark.
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        toml::from_str(text).map_err(|e| ConfigError {
            line: e.span().map(|s| line_of(text, s.start)),
            message: e.message().to_string(),
        })
    }

    /// The settings for an app, by its .exe name (any letter case).
    pub fn app(&self, exe: &str) -> AppSettings {
        let find = |apps: &BTreeMap<String, AppTable>| {
            apps.iter().find(|(name, _)| name.eq_ignore_ascii_case(exe)).map(|(_, t)| t.clone())
        };
        let built_in: Config = toml::from_str(APP_DEFAULTS).expect("checked by a test");
        let base = find(&built_in.apps).unwrap_or_default();
        let user = find(&self.apps).unwrap_or_default();
        AppSettings {
            enabled: self.general.enabled && user.enabled.or(base.enabled).unwrap_or(true),
            main: user.main.or(base.main).unwrap_or(self.hotkeys.main),
            convert_line: self.hotkeys.convert_line,
            inject: user.inject.or(base.inject).unwrap_or_default(),
            selection: user.selection.or(base.selection).unwrap_or(true),
        }
    }
}

/// Sets `[section] key = value` in the config text and leaves everything else as it was,
/// comments included.
pub fn set_value(
    text: &str,
    section: &str,
    key: &str,
    value: impl Into<toml_edit::Value>,
) -> Result<String, ConfigError> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut doc: toml_edit::DocumentMut =
        text.parse().map_err(|e: toml_edit::TomlError| ConfigError {
            line: e.span().map(|s| line_of(text, s.start)),
            message: e.message().to_string(),
        })?;
    let table =
        doc.entry(section).or_insert_with(toml_edit::table).as_table_like_mut().ok_or_else(
            || ConfigError { line: None, message: format!("[{section}] is not a table") },
        )?;
    let mut value = value.into();
    // Replace the value in place: inserting the key again would drop the comments above it.
    match table.get_mut(key).and_then(|item| item.as_value_mut()) {
        Some(old) => {
            *value.decor_mut() = old.decor().clone();
            *old = value;
        }
        None => {
            table.insert(key, toml_edit::Item::Value(value));
        }
    }
    Ok(doc.to_string())
}
