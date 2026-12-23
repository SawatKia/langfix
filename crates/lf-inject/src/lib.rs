//! Puts text into the focused app. Windows only.
//!
//! Everything sent from here carries [`MAGIC`], so that LangFix's own hook ignores it.
#![cfg(windows)]

mod clipboard;
mod keys;

pub use clipboard::ClipError;
pub use keys::{press, MAGIC};

use lf_config::{InjectMethod, Mods};
use std::fmt;

/// Longest selection that is typed out. Longer ones are pasted.
const TYPE_LIMIT: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjectError {
    /// Windows took none or only some of the key presses.
    Blocked,
    Clipboard(ClipError),
}

impl fmt::Display for InjectError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            InjectError::Blocked => f.write_str("Windows blocked typing into this app"),
            InjectError::Clipboard(e) => e.fmt(f),
        }
    }
}

impl From<ClipError> for InjectError {
    fn from(e: ClipError) -> Self {
        InjectError::Clipboard(e)
    }
}

/// Types into the focused app.
pub struct Injector<'a> {
    /// A window of this process whose thread handles messages. Owns the clipboard meanwhile.
    pub owner: isize,
    /// The modifiers the user is physically holding right now.
    pub held: &'a dyn Fn() -> Mods,
}

impl Injector<'_> {
    /// Removes `delete` characters before the caret and puts `text` there.
    pub fn replace_typed(
        &self,
        delete: usize,
        text: &str,
        method: InjectMethod,
    ) -> Result<(), InjectError> {
        match method {
            InjectMethod::SendInput => {
                // One batch, so nothing the user types can land in the middle.
                let mut batch = keys::release_modifiers();
                keys::backspaces(&mut batch, delete);
                keys::text(&mut batch, text);
                self.send_and_restore(batch)
            }
            InjectMethod::Clipboard => {
                let saved = clipboard::save(self.owner)?;
                let mut batch = keys::release_modifiers();
                keys::backspaces(&mut batch, delete);
                keys::send(&batch)?;
                self.paste(text, saved)
            }
        }
    }

    /// Copies the selected text through the clipboard and puts the clipboard back.
    pub fn copy_selection(&self) -> Result<Option<String>, InjectError> {
        let saved = clipboard::save(self.owner)?;
        let before = clipboard::sequence();
        let mut batch = keys::release_modifiers();
        keys::ctrl(&mut batch, keys::VK_C);
        self.send_and_restore(batch)?;
        if !clipboard::wait_for_change(before) {
            return Ok(None);
        }
        let copied = clipboard::read_copied(self.owner);
        clipboard::restore(self.owner, &saved)?;
        Ok(copied?)
    }

    /// Replaces the selected text.
    pub fn replace_selection(&self, text: &str, method: InjectMethod) -> Result<(), InjectError> {
        let one_line = !text.contains(['\n', '\r']);
        if method == InjectMethod::SendInput && one_line && text.chars().count() <= TYPE_LIMIT {
            let mut batch = keys::release_modifiers();
            // Editors wrap a selection when a bracket or quote is typed over it, so remove it
            // first.
            keys::backspaces(&mut batch, 1);
            keys::text(&mut batch, text);
            self.send_and_restore(batch)
        } else {
            let saved = clipboard::save(self.owner)?;
            self.paste(text, saved)
        }
    }

    fn paste(&self, text: &str, saved: clipboard::Saved) -> Result<(), InjectError> {
        let ours = clipboard::put_text(self.owner, text)?;
        let mut batch = keys::release_modifiers();
        keys::ctrl(&mut batch, keys::VK_V);
        let sent = self.send_and_restore(batch);
        // The app reads the clipboard some time after it gets Ctrl+V.
        std::thread::sleep(std::time::Duration::from_millis(250));
        // If something else was copied since, that is the user's clipboard now.
        if clipboard::sequence() == ours {
            clipboard::restore(self.owner, &saved)?;
        }
        sent
    }

    /// Sends a batch that starts by releasing modifiers, and presses again the ones the user is
    /// still holding.
    fn send_and_restore(
        &self,
        mut batch: Vec<windows::Win32::UI::Input::KeyboardAndMouse::INPUT>,
    ) -> Result<(), InjectError> {
        let holding = (self.held)();
        keys::hold(&mut batch, holding);
        let sent = keys::send(&batch);
        // A key let go in the instant between looking and sending would now be stuck.
        let still = (self.held)();
        let mut release = vec![];
        for key in holding.iter().filter(|&k| !still.has(k)) {
            keys::release(&mut release, key);
        }
        if !release.is_empty() {
            keys::send(&release)?;
        }
        sent
    }
}
