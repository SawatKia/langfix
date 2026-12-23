//! Decides, for every key press, whether it is typing, a hotkey, or neither.

use crate::buffer::{Buffer, Edit, Scope, Stroke};
use crate::event::{KeyEvent, Pressed};
use lf_config::{AppSettings, Key, ModFamily, ModKey, Mods, TapKey, Trigger};
use lf_layout::{KeyPos, LayoutId};
use std::collections::HashSet;

/// Longest a modifier tap may take, first key down to last key up.
pub(crate) const TAP_MS: u32 = 400;
/// Longest between the two presses of a double tap.
pub(crate) const DOUBLE_MS: u32 = 350;
const DOUBLE_CLICK_MS: u32 = 500;
/// Mouse travel that counts as dragging, in pixels.
const DRAG_PX: i32 = 4;

/// What the grave key does on this PC. Thai Windows often uses it to switch input language, and
/// then it types nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraveKey {
    Types,
    SwitchesLanguage,
    Unknown,
}

/// The surroundings of a key press.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Env {
    /// Identifies the focused window. Text typed elsewhere can't be edited from here.
    pub window: isize,
    /// The input language in use, or `None` for one LangFix does not know.
    pub layout: Option<LayoutId>,
    pub caps: bool,
    pub grave: GraveKey,
    /// A password field: never remember what is typed.
    pub secret: bool,
    pub app: AppSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseEvent {
    LeftDown { x: i32, y: i32, time: u32 },
    LeftUp { x: i32, y: i32, window: isize },
    OtherDown,
}

/// What to press for the app when it turns out that there was nothing to convert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reemit {
    pub mods: Mods,
    pub event: KeyEvent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Convert what was just typed. Get the edit from [`Engine::take_edit`].
    Typed(Scope),
    /// There may be selected text: look, convert it, or else press `reemit`.
    Selection { reemit: Option<Reemit> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Outcome {
    /// Hide the event from the app.
    pub swallow: bool,
    pub action: Option<Action>,
}

const PASS: Outcome = Outcome { swallow: false, action: None };
const SWALLOW: Outcome = Outcome { swallow: true, action: None };

/// A run of modifier presses, from the first one down until all are up.
#[derive(Debug, Clone, Copy)]
struct Chord {
    mods: Mods,
    start: u32,
    clean: bool,
}

#[derive(Debug, Default)]
pub struct Engine {
    buffer: Buffer,
    held: Mods,
    down: HashSet<Key>,
    swallowed: HashSet<Key>,
    chord: Option<Chord>,
    last_mod_tap: Option<(ModKey, u32)>,
    last_key_tap: Option<(Key, u32)>,
    window: isize,
    /// Something the user did may have selected text. Checked before LangFix sends Ctrl+C.
    may_have_selection: bool,
    last_click: Option<(i32, i32, u32)>,
}

impl Engine {
    /// Modifiers that are physically down.
    pub fn held(&self) -> Mods {
        self.held
    }

    pub fn window(&self) -> isize {
        self.window
    }

    /// Forgets everything typed.
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.may_have_selection = false;
    }

    /// Corrects modifiers whose release was never seen, e.g. on the lock screen.
    pub fn sync_held(&mut self, really_down: Mods) {
        for key in self.held.iter() {
            if !really_down.has(key) {
                self.held.set(key, false);
                self.chord = None;
            }
        }
    }

    fn enter_window(&mut self, window: isize) {
        if window != self.window {
            self.reset();
            self.window = window;
        }
    }

    pub fn on_mouse(&mut self, ev: MouseEvent) {
        self.buffer.clear();
        self.touch();
        match ev {
            MouseEvent::OtherDown => {}
            MouseEvent::LeftDown { x, y, time } => {
                let double = self.last_click.is_some_and(|(lx, ly, t)| {
                    near(x, y, lx, ly) && time.wrapping_sub(t) <= DOUBLE_CLICK_MS
                });
                self.may_have_selection = double || self.held.has_family(ModFamily::Shift);
                self.last_click = Some((x, y, time));
            }
            MouseEvent::LeftUp { x, y, window } => {
                // The press may have brought this window to the front, so take it as current
                // without forgetting the selection being made in it.
                self.window = window;
                if self.last_click.is_some_and(|(lx, ly, _)| !near(x, y, lx, ly)) {
                    self.may_have_selection = true;
                }
            }
        }
    }

    /// Something other than a modifier happened, so no tap is in progress.
    fn touch(&mut self) {
        if let Some(chord) = &mut self.chord {
            chord.clean = false;
        }
        self.last_mod_tap = None;
        self.last_key_tap = None;
    }

    pub fn on_key(&mut self, ev: KeyEvent, env: &Env) -> Outcome {
        self.enter_window(env.window);
        match (ev.pressed(), ev.down) {
            (Pressed::Mod(m), true) => self.mod_down(m, ev.time),
            (Pressed::Mod(m), false) => self.mod_up(m, ev.time, env),
            (Pressed::Key(k), true) => self.key_down(k, ev, env),
            (Pressed::Key(k), false) => {
                self.down.remove(&k);
                if self.swallowed.remove(&k) {
                    SWALLOW
                } else {
                    PASS
                }
            }
        }
    }

    fn mod_down(&mut self, m: ModKey, time: u32) -> Outcome {
        if !self.held.has(m) {
            if self.held.is_empty() {
                self.chord = Some(Chord { mods: Mods::NONE, start: time, clean: true });
            }
            self.held.set(m, true);
            if let Some(chord) = &mut self.chord {
                chord.mods.set(m, true);
            }
            self.last_key_tap = None;
        }
        PASS
    }

    fn mod_up(&mut self, m: ModKey, time: u32, env: &Env) -> Outcome {
        self.held.set(m, false);
        if !self.held.is_empty() {
            return PASS;
        }
        let Some(chord) = self.chord.take() else { return PASS };
        let previous = self.last_mod_tap.take();
        if !chord.clean || time.wrapping_sub(chord.start) > TAP_MS {
            return PASS;
        }
        let mut double = None;
        if chord.mods.count() == 1 {
            match previous {
                Some((p, t)) if p == m && chord.start.wrapping_sub(t) <= DOUBLE_MS => {
                    double = Some(m)
                }
                _ => self.last_mod_tap = Some((m, chord.start)),
            }
        }
        let hit = |t: &Trigger| match t {
            Trigger::ModTap { mods } => mods.matches(chord.mods),
            Trigger::DoubleTap { key: TapKey::Mod(family, side) } => double.is_some_and(|d| {
                d.family == *family && (*side == lf_config::Side::Any || *side == d.side())
            }),
            _ => false,
        };
        match self.fire(env, hit, None) {
            // Releasing Alt or Win on its own opens a menu. The injector releases them for us
            // in a way that does not.
            Some(action) => Outcome {
                swallow: matches!(m.family, ModFamily::Alt | ModFamily::Win),
                action: Some(action),
            },
            None => PASS,
        }
    }

    fn key_down(&mut self, key: Key, ev: KeyEvent, env: &Env) -> Outcome {
        if self.swallowed.contains(&key) {
            return SWALLOW; // Auto-repeat of a hotkey: one press converts once.
        }
        let repeat = !self.down.insert(key);
        let previous = self.last_key_tap;
        self.touch();
        if !repeat {
            let held = self.held;
            let double =
                previous.is_some_and(|(k, t)| k == key && ev.time.wrapping_sub(t) <= DOUBLE_MS);
            if !double {
                self.last_key_tap = Some((key, ev.time));
            }
            let hit = |t: &Trigger| match t {
                Trigger::Combo { mods, key: k } => *k == key && mods.matches(held),
                Trigger::SingleKey { key: k } => *k == key && held.is_empty(),
                Trigger::DoubleTap { key: TapKey::Key(k) } => *k == key && double,
                _ => false,
            };
            // Caps Lock as a hotkey stops being Caps Lock, even with nothing to convert.
            // Shift+Caps Lock still toggles it.
            let is_caps = key == Key::CAPS_LOCK;
            let reemit = (!is_caps).then_some(Reemit { mods: held, event: ev });
            if let Some(action) = self.fire(env, hit, reemit) {
                self.swallowed.insert(key);
                return Outcome { swallow: true, action: Some(action) };
            }
            if is_caps && triggers(env).any(|(t, _)| hit(&t)) {
                self.swallowed.insert(key);
                return SWALLOW;
            }
        }
        self.typed(key, env);
        PASS
    }

    /// The action for a matched trigger, or `None` when nothing matches or there is nothing
    /// to do. In that case the app must get the key press as usual.
    fn fire(
        &mut self,
        env: &Env,
        hit: impl Fn(&Trigger) -> bool,
        reemit: Option<Reemit>,
    ) -> Option<Action> {
        let (_, scope) = triggers(env).find(|(t, _)| hit(t))?;
        self.drop_language_switch(env);
        if self.buffer.can_convert() {
            Some(Action::Typed(scope))
        } else if self.may_have_selection && env.app.selection && !env.secret {
            Some(Action::Selection { reemit })
        } else {
            None
        }
    }

    /// If the last grave key press switched the input language, it typed nothing.
    fn drop_language_switch(&mut self, env: &Env) {
        if env.grave != GraveKey::Unknown {
            return;
        }
        if let Some(Stroke::Key { pos: KeyPos::Grave, shift: false, layout, .. }) =
            self.buffer.last()
        {
            if env.layout.is_some_and(|now| now != layout) {
                self.buffer.pop();
            }
        }
    }

    /// Follows what an ordinary key press does to the text before the caret.
    fn typed(&mut self, key: Key, env: &Env) {
        let shift = self.held.has_family(ModFamily::Shift);
        let command = [ModFamily::Ctrl, ModFamily::Alt, ModFamily::Win]
            .into_iter()
            .any(|f| self.held.has_family(f));
        match key {
            // Win+Space switches the input language. Copy and save leave the text alone.
            Key::Pos(KeyPos::Space) if self.held.has_family(ModFamily::Win) => {}
            Key::Pos(KeyPos::C | KeyPos::S)
                if command && self.held.has_family(ModFamily::Ctrl) && self.held.count() == 1 => {}
            Key::Pos(pos) if command => {
                self.reset();
                self.may_have_selection = pos == KeyPos::A && self.held.has_family(ModFamily::Ctrl);
            }
            Key::Pos(KeyPos::Grave) if !shift && env.grave == GraveKey::SwitchesLanguage => {}
            Key::Pos(pos) => {
                self.drop_language_switch(env);
                self.may_have_selection = false;
                match env.layout {
                    Some(layout) if !env.secret => {
                        self.buffer.push(Stroke::Key { pos, shift, caps: env.caps, layout })
                    }
                    _ => self.reset(),
                }
            }
            Key::BACKSPACE if !command && !self.may_have_selection => self.buffer.pop(),
            // Arrows, Home, End, Page Up, Page Down: with Shift they select.
            Key::Vk(0x21..=0x28) => {
                self.reset();
                self.may_have_selection = shift;
            }
            // Lock keys, Print Screen, volume and media keys, and keys with no meaning.
            Key::Vk(0x14 | 0x90 | 0x91 | 0x2C | 0xA6..=0xB7 | 0xE8 | 0xFF) => {}
            _ => self.reset(),
        }
    }

    /// Converts what was typed and returns the edit to make in the document.
    pub fn take_edit(&mut self, scope: Scope) -> Option<Edit> {
        self.buffer.convert(scope)
    }

    /// A selection was replaced by `text`, which reads as typed on `layout`.
    pub fn selection_replaced(&mut self, text: &str, layout: LayoutId) {
        self.may_have_selection = false;
        self.buffer.adopt(text, layout);
    }

    /// What LangFix believes stands before the caret. For tests.
    pub fn typed_text(&self) -> String {
        self.buffer.text()
    }
}

fn triggers(env: &Env) -> impl Iterator<Item = (Trigger, Scope)> {
    let app = env.app;
    [(app.main, Scope::LastWord), (app.convert_line, Scope::Line)]
        .into_iter()
        .filter(move |_| app.enabled)
        .filter_map(|(t, s)| t.map(|t| (t, s)))
}

fn near(x: i32, y: i32, x2: i32, y2: i32) -> bool {
    (x - x2).abs() <= DRAG_PX && (y - y2).abs() <= DRAG_PX
}
