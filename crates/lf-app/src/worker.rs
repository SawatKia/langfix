//! Carries out what the hook decided: gets the text, converts it, types it.

use lf_config::InjectMethod;
use lf_hook::win::Shared;
use lf_hook::{Action, Reemit, Scope};
use lf_inject::{press, InjectError, Injector};
use lf_layout::{convert, detect_layout_of, LayoutId};
use std::sync::mpsc::Receiver;
use std::sync::Arc;

pub struct Worker {
    pub shared: Arc<Shared>,
    /// Owns the clipboard while LangFix borrows it. Its thread must handle messages.
    pub window: isize,
    pub notify: Box<dyn Fn(&str) + Send>,
}

impl Worker {
    pub fn run(self, actions: Receiver<Action>) {
        for action in actions {
            self.shared.set_typing(true);
            let result = match action {
                Action::Typed(scope) => self.typed(scope),
                Action::Selection { reemit } => self.selection(reemit),
            };
            self.shared.set_typing(false);
            if let Err(e) = result {
                // The document may not match what LangFix remembers any more.
                self.shared.with_engine(|e| e.reset());
                (self.notify)(&e.to_string());
            }
        }
    }

    fn typed(&self, scope: Scope) -> Result<(), InjectError> {
        let Some(focus) = lf_ctx::focus() else { return Ok(()) };
        let (_, app) = self.shared.app(&focus);
        if self.out_of_reach(&focus) {
            return Ok(());
        }
        let edit = self.shared.with_engine(|e| {
            // Another window came to the front since the key press.
            (e.window() == focus.window).then(|| e.take_edit(scope)).flatten()
        });
        let Some(edit) = edit else { return Ok(()) };
        let typed = edit.replaced.chars().count();
        // Only Thai can have been typed without arriving.
        let delete = match edit.to {
            LayoutId::ThKedmanee => typed,
            LayoutId::EnUs => lf_ctx::text_before_caret(&focus, typed)
                .map_or(typed, |before| edit.count_before(&before)),
        };
        let held = || self.shared.held();
        let injector = Injector { owner: self.window, held: &held };
        injector.replace_typed(delete, &edit.insert, app.inject)?;
        self.done(&focus, edit.to);
        Ok(())
    }

    fn selection(&self, reemit: Option<Reemit>) -> Result<(), InjectError> {
        let Some(focus) = lf_ctx::focus() else { return Ok(()) };
        let (_, app) = self.shared.app(&focus);
        if self.out_of_reach(&focus) {
            return Ok(());
        }
        let held = || self.shared.held();
        let injector = Injector { owner: self.window, held: &held };
        let Some(text) = injector.copy_selection()? else {
            // Nothing was selected, so the key press was meant for the app.
            return match reemit {
                Some(Reemit { mods, event }) => {
                    self.shared.with_engine(|e| e.reset());
                    press(event.vk, event.scan, event.extended, mods)
                }
                None => Ok(()),
            };
        };
        let from = detect_layout_of(&text).or_else(|| lf_ctx::input_layout(&focus));
        let Some(from) = from else { return Ok(()) };
        let new = convert(&text, from, from.other());
        if new == text {
            return Ok(());
        }
        injector.replace_selection(&new, app.inject)?;
        let typed = app.inject == InjectMethod::SendInput;
        self.shared.with_engine(|e| {
            e.reset();
            if typed && e.window() == focus.window {
                e.selection_replaced(&new, from.other());
            }
        });
        self.done(&focus, from.other());
        Ok(())
    }

    fn out_of_reach(&self, focus: &lf_ctx::Focus) -> bool {
        let out = lf_ctx::is_out_of_reach(focus.process);
        if out {
            (self.notify)("Can't edit windows that run as administrator");
        }
        out
    }

    fn done(&self, focus: &lf_ctx::Focus, to: LayoutId) {
        let general = self.shared.config().general;
        if general.switch_layout {
            lf_ctx::switch_input_layout(focus, to);
        }
        if general.notify_on_convert {
            (self.notify)(match to {
                LayoutId::ThKedmanee => "Converted to Thai",
                LayoutId::EnUs => "Converted to English",
            });
        }
    }
}
