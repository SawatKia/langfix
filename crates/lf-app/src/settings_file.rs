//! `%APPDATA%\LangFix\config.toml` on disk.

use lf_config::{set_value, Config, ConfigError, DEFAULT_CONFIG};
use std::path::PathBuf;
use std::time::SystemTime;
use std::{env, fs, io};

pub struct SettingsFile {
    pub path: PathBuf,
    seen: Option<SystemTime>,
}

fn io_error(what: &str, e: io::Error) -> ConfigError {
    ConfigError { line: None, message: format!("can't {what} config.toml: {e}") }
}

impl SettingsFile {
    /// Finds the file, and writes the default one on first run.
    pub fn open() -> Result<SettingsFile, ConfigError> {
        let base = env::var_os("APPDATA")
            .ok_or_else(|| ConfigError { line: None, message: "%APPDATA% is not set".into() })?;
        let dir = PathBuf::from(base).join("LangFix");
        let path = dir.join("config.toml");
        fs::create_dir_all(&dir).map_err(|e| io_error("create the folder of", e))?;
        if !path.exists() {
            // Windows line endings, so any editor shows it well.
            fs::write(&path, DEFAULT_CONFIG.replace("\r\n", "\n").replace('\n', "\r\n"))
                .map_err(|e| io_error("write", e))?;
        }
        Ok(SettingsFile { path, seen: None })
    }

    fn modified(&self) -> Option<SystemTime> {
        fs::metadata(&self.path).and_then(|m| m.modified()).ok()
    }

    /// The file changed since it was last read.
    pub fn changed(&self) -> bool {
        self.modified() != self.seen
    }

    pub fn read(&mut self) -> Result<Config, ConfigError> {
        self.seen = self.modified();
        let text = fs::read_to_string(&self.path).map_err(|e| io_error("read", e))?;
        Config::parse(&text)
    }

    /// Changes settings in one section, keeping the rest of the file and its comments.
    pub fn set(
        &mut self,
        section: &str,
        values: Vec<(&str, lf_config::Value)>,
    ) -> Result<Config, ConfigError> {
        let mut new = fs::read_to_string(&self.path).map_err(|e| io_error("read", e))?;
        for (key, value) in values {
            new = set_value(&new, section, key, value)?;
        }
        let config = Config::parse(&new)?;
        // Write beside it and swap, so a crash can't leave half a file.
        let temp = self.path.with_extension("toml.tmp");
        fs::write(&temp, new).map_err(|e| io_error("write", e))?;
        fs::rename(&temp, &self.path).map_err(|e| io_error("write", e))?;
        self.seen = self.modified();
        Ok(config)
    }
}
