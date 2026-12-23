//! "Press the key(s) you want": turns the next key presses into a [`Trigger`].

use crate::engine::{DOUBLE_MS, TAP_MS};
use crate::event::{KeyEvent, Pressed};
use lf_config::{Key, ModFamily, ModSpec, Mods, Side, TapKey, Trigger};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    Trigger(Trigger),
    Cancelled,
}

/// A tap that becomes a double tap if the same key comes again in time.
#[derive(Debug, Clone, Copy)]
struct Pending {
    single: Trigger,
    key: Pressed,
    time: u32,
}

#[derive(Debug, Default)]
pub struct Recorder {
    held: Mods,
    chord: Mods,
    chord_start: u32,
    pending: Option<Pending>,
}

impl Recorder {
    pub fn on_key(&mut self, ev: KeyEvent) -> Option<Recorded> {
        if let Some(done) = self.on_tick(ev.time) {
            return Some(done);
        }
        let pressed = ev.pressed();
        match pressed {
            Pressed::Mod(m) if ev.down => {
                if self.held.is_empty() {
                    self.chord = Mods::NONE;
                    self.chord_start = ev.time;
                }
                self.held.set(m, true);
                self.chord.set(m, true);
                None
            }
            Pressed::Mod(m) => {
                let was_held = self.held.has(m);
                self.held.set(m, false);
                if !was_held || !self.held.is_empty() {
                    return None;
                }
                if ev.time.wrapping_sub(self.chord_start) > TAP_MS {
                    return None; // Too slow to work as a tap later, so don't record it.
                }
                let mods =
                    self.chord.iter().fold(ModSpec::default(), |s, k| s.with(k.family, k.side()));
                // Left and right of the same key can't be written as one hotkey.
                if mods.len() != self.chord.count() as usize || mods.len() > 2 {
                    return None;
                }
                let single = Trigger::ModTap { mods };
                if mods.len() == 2 {
                    return Some(Recorded::Trigger(single));
                }
                let double = Trigger::DoubleTap { key: TapKey::Mod(m.family, m.side()) };
                self.tap(single, double, pressed, self.chord_start)
            }
            Pressed::Key(_) if !ev.down => None,
            Pressed::Key(key) if self.held.is_empty() => {
                if key == Key::ESC {
                    return Some(Recorded::Cancelled);
                }
                let single = Trigger::SingleKey { key };
                if key.edits_text() {
                    return Some(Recorded::Trigger(single));
                }
                let double = Trigger::DoubleTap { key: TapKey::Key(key) };
                self.tap(single, double, pressed, ev.time)
            }
            Pressed::Key(key) => {
                let mods = ModFamily::ALL
                    .into_iter()
                    .filter(|&f| self.held.has_family(f))
                    .fold(ModSpec::default(), |s, f| s.with(f, Side::Any));
                Some(Recorded::Trigger(Trigger::Combo { mods, key }))
            }
        }
    }

    fn tap(
        &mut self,
        single: Trigger,
        double: Trigger,
        key: Pressed,
        time: u32,
    ) -> Option<Recorded> {
        match self.pending.take() {
            Some(p) if p.key == key => Some(Recorded::Trigger(double)),
            _ => {
                self.pending = Some(Pending { single, key, time });
                None
            }
        }
    }

    /// Call now and then: a single tap is only certain once no second one follows.
    pub fn on_tick(&mut self, now: u32) -> Option<Recorded> {
        let p = self.pending?;
        // While a modifier is down it may still turn into the second tap.
        if self.held.is_empty() && now.wrapping_sub(p.time) > DOUBLE_MS {
            self.pending = None;
            return Some(Recorded::Trigger(p.single));
        }
        None
    }
}
