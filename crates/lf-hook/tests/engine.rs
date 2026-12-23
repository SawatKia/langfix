use lf_config::{Config, Key, ModFamily, ModKey, Trigger};
use lf_hook::*;
use lf_layout::{KeyPos, LayoutId};
use proptest::prelude::*;

const EN: LayoutId = LayoutId::EnUs;
const TH: LayoutId = LayoutId::ThKedmanee;

/// A keyboard, a user, and a text field that does what the engine asks.
struct Desk {
    engine: Engine,
    env: Env,
    now: u32,
    doc: String,
    actions: Vec<Action>,
}

fn modkey(name: &str) -> Option<ModKey> {
    let (family, right) = match name {
        "Shift" | "LShift" => (ModFamily::Shift, false),
        "RShift" => (ModFamily::Shift, true),
        "Ctrl" => (ModFamily::Ctrl, false),
        "RCtrl" => (ModFamily::Ctrl, true),
        "Alt" => (ModFamily::Alt, false),
        "RAlt" => (ModFamily::Alt, true),
        "Win" => (ModFamily::Win, false),
        _ => return None,
    };
    Some(ModKey { family, right })
}

fn event(name: &str, down: bool, time: u32) -> KeyEvent {
    if let Some(m) = modkey(name) {
        return KeyEvent { vk: m.vk(), scan: 0, extended: m.right, down, time };
    }
    let trigger: Trigger = name.parse().unwrap();
    let Trigger::SingleKey { key } = trigger else { panic!("{name}") };
    match key {
        Key::Pos(pos) => KeyEvent { vk: 0x41, scan: pos.scan(), extended: false, down, time },
        Key::Vk(vk) => KeyEvent { vk, scan: 0, extended: true, down, time },
    }
}

impl Desk {
    fn new(main: &str) -> Desk {
        let config = format!("[hotkeys]\nmain = \"{main}\"");
        Desk {
            engine: Engine::default(),
            env: Env {
                window: 1,
                layout: Some(EN),
                caps: false,
                grave: GraveKey::Types,
                secret: false,
                app: Config::parse(&config).unwrap().app("notepad.exe"),
            },
            now: 1000,
            doc: String::new(),
            actions: vec![],
        }
    }

    fn send(&mut self, name: &str, down: bool) -> bool {
        self.now += 20;
        let out = self.engine.on_key(event(name, down, self.now), &self.env);
        if let Some(action) = out.action {
            self.actions.push(action);
            if let Action::Typed(scope) = action {
                let edit = self.engine.take_edit(scope).expect("an action has an edit");
                for _ in 0..edit.replaced.chars().count() {
                    self.doc.pop().expect("never deletes more than was typed");
                }
                self.doc.push_str(&edit.insert);
                self.env.layout = Some(edit.to);
            }
        }
        out.swallow
    }

    /// Presses e.g. `Shift+Enter`. Returns whether the app saw the last key.
    fn press(&mut self, keys: &str) -> bool {
        let keys: Vec<&str> = keys.split('+').collect();
        let mut swallowed = false;
        for k in &keys {
            swallowed = self.send(k, true);
        }
        for k in keys.iter().rev() {
            self.send(k, false);
        }
        !swallowed
    }

    fn tap(&mut self, keys: &str) -> usize {
        let before = self.actions.len();
        self.press(keys);
        self.actions.len() - before
    }

    /// Types physical keys, written as their US characters.
    fn type_keys(&mut self, keys: &str) {
        for c in keys.chars() {
            let (pos, shift) = EN.key_of(c).unwrap();
            if shift {
                self.send("Shift", true);
            }
            self.now += 20;
            for down in [true, false] {
                let ev =
                    KeyEvent { vk: 0x41, scan: pos.scan(), extended: false, down, time: self.now };
                assert!(!self.engine.on_key(ev, &self.env).swallow);
            }
            if shift {
                self.send("Shift", false);
            }
            if let Some(layout) = self.env.layout {
                self.doc.push(layout.render(pos, shift, self.env.caps));
            }
        }
    }

    fn backspace(&mut self) {
        assert!(self.press("Backspace"));
        self.doc.pop();
    }
}

#[test]
fn converts_and_flips_back() {
    let mut d = Desk::new("Shift+Enter");
    d.type_keys("l;ylfu");
    assert_eq!(d.doc, "l;ylfu");
    assert!(!d.press("Shift+Enter"));
    assert_eq!(d.doc, "สวัสดี");
    assert_eq!(d.env.layout, Some(TH));
    assert!(!d.press("Shift+Enter"));
    assert_eq!(d.doc, "l;ylfu");
    assert_eq!(d.env.layout, Some(EN));
}

#[test]
fn converts_thai_to_english() {
    let mut d = Desk::new("Shift+Enter");
    d.env.layout = Some(TH);
    d.type_keys("Hello");
    d.press("Shift+Enter");
    assert_eq!(d.doc, "Hello");
}

#[test]
fn only_the_last_word_with_its_spaces() {
    let mut d = Desk::new("Shift+Enter");
    d.type_keys("good l;ylfu  ");
    d.press("Shift+Enter");
    assert_eq!(d.doc, "good สวัสดี  ");
    // Flipping again covers the same text, not one word more.
    d.press("Shift+Enter");
    assert_eq!(d.doc, "good l;ylfu  ");
}

#[test]
fn keeps_typing_after_a_conversion() {
    let mut d = Desk::new("Shift+Enter");
    d.type_keys("l;y");
    d.press("Shift+Enter");
    d.type_keys("lfu");
    assert_eq!(d.doc, "สวัสดี");
    d.press("Shift+Enter");
    assert_eq!(d.doc, "l;ylfu");
}

#[test]
fn stops_at_a_change_of_input_language() {
    let mut d = Desk::new("Shift+Enter");
    d.env.layout = Some(TH);
    d.type_keys("l;ylfu");
    d.env.layout = Some(EN);
    d.type_keys("8iy[");
    d.press("Shift+Enter");
    assert_eq!(d.doc, "สวัสดีครับ");
}

#[test]
fn line_scope_covers_all_words() {
    let mut d = Desk::new("Shift+Enter");
    d.env.app.convert_line = Some("Ctrl+Enter".parse().unwrap());
    d.env.layout = Some(TH);
    d.type_keys("what is this");
    d.press("Ctrl+Enter");
    assert_eq!(d.doc, "what is this");
    d.press("Ctrl+Enter");
    assert_eq!(d.doc, lf_layout::convert("what is this", EN, TH));
}

#[test]
fn passes_through_with_nothing_to_convert() {
    let mut d = Desk::new("Shift+Enter");
    assert!(d.press("Shift+Enter"));
    d.type_keys("   ");
    assert!(d.press("Shift+Enter"));
    d.type_keys("abc");
    d.press("Enter");
    assert!(d.press("Shift+Enter"), "Enter ends the word for good");
    assert_eq!(d.actions, vec![]);
}

#[test]
fn caret_moves_forget_the_word() {
    for key in ["Left", "Home", "Tab", "Esc", "Delete", "Ctrl+V", "Ctrl+Z", "Ctrl+Backspace", "F5"]
    {
        let mut d = Desk::new("RCtrl:tap");
        d.type_keys("abc");
        d.press(key);
        assert_eq!(d.tap("RCtrl"), 0, "{key}");
    }
    for key in ["Ctrl+C", "Ctrl+S", "CapsLock", "Win+Space", "Shift"] {
        let mut d = Desk::new("RCtrl:tap");
        d.type_keys("abc");
        d.press(key);
        assert_eq!(d.tap("RCtrl"), 1, "{key}");
    }
}

#[test]
fn another_window_forgets_the_word() {
    let mut d = Desk::new("Shift+Enter");
    d.type_keys("abc");
    d.env.window = 2;
    assert!(d.press("Shift+Enter"));
}

#[test]
fn a_click_forgets_the_word() {
    let mut d = Desk::new("Shift+Enter");
    d.type_keys("abc");
    d.engine.on_mouse(MouseEvent::LeftDown { x: 5, y: 5, time: d.now });
    d.engine.on_mouse(MouseEvent::LeftUp { x: 5, y: 5, window: 1 });
    assert!(d.press("Shift+Enter"));
}

#[test]
fn looks_for_a_selection_only_after_a_selecting_gesture() {
    let drag = |d: &mut Desk, window| {
        d.engine.on_mouse(MouseEvent::LeftDown { x: 5, y: 5, time: d.now });
        d.engine.on_mouse(MouseEvent::LeftUp { x: 90, y: 5, window });
    };
    let click = |d: &mut Desk| {
        d.engine.on_mouse(MouseEvent::LeftDown { x: 5, y: 5, time: d.now });
        d.engine.on_mouse(MouseEvent::LeftUp { x: 5, y: 5, window: 1 });
    };
    let selects = |d: &mut Desk| {
        let passed = d.press("Shift+Enter");
        let looked = matches!(d.actions.pop(), Some(Action::Selection { reemit: Some(_) }));
        assert_eq!(passed, !looked);
        looked
    };
    let mut d = Desk::new("Shift+Enter");
    drag(&mut d, 1);
    assert!(selects(&mut d));

    let mut d = Desk::new("Shift+Enter");
    click(&mut d);
    assert!(!selects(&mut d));
    click(&mut d);
    click(&mut d);
    assert!(selects(&mut d), "double click");

    for keys in ["Shift+Left", "Shift+End", "Ctrl+A"] {
        let mut d = Desk::new("Shift+Enter");
        d.press(keys);
        assert!(selects(&mut d), "{keys}");
        d.press("Left");
        assert!(!selects(&mut d), "{keys} then Left");
    }

    // The drag itself brought the window to the front.
    let mut d = Desk::new("Shift+Enter");
    d.type_keys("abc");
    drag(&mut d, 2);
    d.env.window = 2;
    assert!(selects(&mut d));

    // Typing replaces the selection.
    let mut d = Desk::new("Shift+Enter");
    drag(&mut d, 1);
    d.type_keys("abc");
    d.press("Shift+Enter");
    assert_eq!(d.actions, vec![Action::Typed(Scope::LastWord)]);
    assert_eq!(d.doc, "ฟิแ");

    // Terminals: never send Ctrl+C.
    let mut d = Desk::new("Shift+Enter");
    d.env.app = Config::default().app("WindowsTerminal.exe");
    drag(&mut d, 1);
    assert!(!selects(&mut d));
}

#[test]
fn a_replaced_selection_can_be_flipped_back() {
    let mut d = Desk::new("Shift+Enter");
    d.press("Ctrl+A");
    d.doc = "ไ้ฟะ é ้ำพำ".into();
    d.press("Shift+Enter");
    assert!(matches!(d.actions.pop(), Some(Action::Selection { .. })));
    let new = lf_layout::convert(&d.doc, TH, EN);
    assert_eq!(new, "what é here");
    d.engine.selection_replaced(&new, EN);
    d.doc = new;
    d.press("Shift+Enter");
    assert_eq!(d.doc, "ไ้ฟะ é ้ำพำ");
    // Emoji and line breaks: Backspace counts are not certain, so no flipping.
    d.engine.selection_replaced("a🙂", EN);
    assert!(d.press("Shift+Enter"));
    d.engine.selection_replaced("a\nb", EN);
    assert!(d.press("Shift+Enter"));
}

#[test]
fn password_fields_and_unknown_layouts_are_never_remembered() {
    for i in 0..2 {
        let mut d = Desk::new("Shift+Enter");
        d.type_keys("ab");
        if i == 0 {
            d.env.secret = true;
        } else {
            d.env.layout = None;
        }
        d.type_keys("hunter");
        assert_eq!(d.engine.typed_text(), "");
        assert!(d.press("Shift+Enter"));
    }
}

#[test]
fn switched_off_app_gets_every_key() {
    let mut d = Desk::new("CapsLock");
    d.env.app.enabled = false;
    d.type_keys("abc");
    assert!(d.press("CapsLock"));
}

#[test]
fn holding_the_hotkey_converts_once() {
    let mut d = Desk::new("Shift+Enter");
    d.type_keys("abc");
    d.send("Shift", true);
    assert!(d.send("Enter", true));
    for _ in 0..5 {
        assert!(d.send("Enter", true), "auto-repeat must not reach the app");
    }
    assert!(d.send("Enter", false));
    assert_eq!(d.actions.len(), 1);
    // Shift is still down: pressing Enter again flips.
    assert!(d.send("Enter", true));
    assert_eq!(d.doc, "abc");
}

#[test]
fn modifier_taps() {
    let mut d = Desk::new("Ctrl+Alt:tap");
    d.type_keys("abc");
    assert_eq!(d.tap("Ctrl+Alt"), 1);
    assert_eq!(d.tap("Alt+Ctrl"), 1);
    assert_eq!(d.tap("Ctrl"), 0);
    // Used as part of a shortcut.
    d.type_keys("abc");
    assert_eq!(d.tap("Ctrl+Alt+F9"), 0);
    // Held too long.
    d.type_keys("abc");
    d.send("Ctrl", true);
    d.send("Alt", true);
    d.now += 500;
    d.send("Alt", false);
    d.send("Ctrl", false);
    assert_eq!(d.actions.len(), 2);
}

#[test]
fn a_mouse_click_breaks_a_tap() {
    let mut d = Desk::new("RCtrl:tap");
    d.type_keys("abc");
    d.send("RCtrl", true);
    d.engine.on_mouse(MouseEvent::OtherDown);
    d.type_keys("");
    d.send("RCtrl", false);
    assert_eq!(d.actions, vec![]);
}

#[test]
fn releasing_alt_is_hidden_only_when_it_converts() {
    let mut d = Desk::new("RAlt:tap");
    d.send("RAlt", true);
    assert!(!d.send("RAlt", false));
    d.type_keys("abc");
    d.send("RAlt", true);
    assert!(d.send("RAlt", false));
    assert_eq!(d.tap("Alt"), 0, "left Alt is another key");
}

#[test]
fn double_taps() {
    let mut d = Desk::new("Shift:double");
    d.type_keys("abc");
    assert_eq!(d.tap("Shift"), 0);
    assert_eq!(d.tap("Shift"), 1);
    assert_eq!(d.tap("Shift"), 0, "the third tap starts over");
    d.now += 400;
    assert_eq!(d.tap("Shift"), 0, "too late");
    d.now += 400;
    // Capital letters typed quickly are not a double tap.
    d.type_keys("AB");
    assert_eq!(d.tap("Shift"), 0);
    assert_eq!(d.tap("RShift"), 0, "left then right is not the same key twice");

    let mut d = Desk::new("F8:double");
    d.press("F8");
    d.type_keys("abc");
    d.env.app.main = Some("Pause:double".parse().unwrap());
    // Pause itself forgets the word, like any key LangFix does not know.
    d.press("Pause");
    assert_eq!(d.tap("Pause"), 0);
}

#[test]
fn caps_lock_as_hotkey_never_toggles_caps() {
    let mut d = Desk::new("CapsLock");
    assert!(!d.press("CapsLock"));
    d.type_keys("abc");
    assert!(!d.press("CapsLock"));
    assert_eq!(d.actions.len(), 1);
    assert!(d.press("Shift+CapsLock"), "still available with Shift");
}

#[test]
fn caps_lock_text_converts_by_key() {
    let mut d = Desk::new("Shift+Enter");
    d.env.caps = true;
    d.type_keys("abc1");
    assert_eq!(d.doc, "ABC1");
    d.press("Shift+Enter");
    assert_eq!(d.doc, "ฤฺฉ+");
    d.press("Shift+Enter");
    assert_eq!(d.doc, "ABC1");
}

/// On Thai Windows the grave key often switches the input language and types nothing.
#[test]
fn grave_key_as_language_switch() {
    for grave in [GraveKey::SwitchesLanguage, GraveKey::Unknown] {
        let mut d = Desk::new("Shift+Enter");
        d.env.grave = grave;
        d.type_keys("abc l;ylfu");
        assert!(d.press("`"));
        d.env.layout = Some(TH);
        d.press("Shift+Enter");
        assert_eq!(d.doc, "abc สวัสดี", "{grave:?}");

        let mut d = Desk::new("Shift+Enter");
        d.env.grave = grave;
        d.type_keys("l;ylfu");
        d.press("`");
        d.env.layout = Some(TH);
        d.type_keys("abc");
        assert_eq!(d.engine.typed_text(), "l;ylfuฟิแ", "{grave:?}");
    }
    let mut d = Desk::new("Shift+Enter");
    d.type_keys("a`");
    d.press("Shift+Enter");
    assert_eq!(d.doc, "ฟ_");
}

#[test]
fn a_modifier_released_unseen_is_corrected() {
    let mut d = Desk::new("Shift+Enter");
    d.send("Win", true);
    d.type_keys("abc");
    d.press("Shift+Enter");
    assert_eq!(d.actions, vec![], "Win looks held");
    d.engine.sync_held(Default::default());
    d.doc.clear();
    d.type_keys("abc");
    d.press("Shift+Enter");
    assert_eq!(d.doc, "ฟิแ");
}

#[test]
fn recorder() {
    let record = |steps: &[&str]| {
        let mut r = Recorder::default();
        let mut now = 1000;
        for step in steps {
            let keys: Vec<&str> = step.split('+').collect();
            for (k, down) in
                keys.iter().map(|k| (k, true)).chain(keys.iter().rev().map(|k| (k, false)))
            {
                now += 30;
                if let Some(done) = r.on_key(event(k, down, now)) {
                    return Some(done);
                }
            }
        }
        r.on_tick(now + 1000)
    };
    for (steps, want) in [
        (&["Shift+Enter"][..], "Shift+Enter"),
        (&["RCtrl+;"], "Ctrl+;"),
        (&["RAlt"], "RAlt:tap"),
        (&["Ctrl+Alt"], "LCtrl+LAlt:tap"),
        (&["Shift", "Shift"], "LShift:double"),
        (&["Pause"], "Pause"),
        (&["F8", "F8"], "F8:double"),
        (&["CapsLock"], "CapsLock"),
        (&["`"], "`"),
    ] {
        let got = record(steps);
        let Some(Recorded::Trigger(t)) = got else { panic!("{steps:?}: {got:?}") };
        assert_eq!(t.to_string(), want);
        assert_eq!(want.parse(), Ok(t), "a recorded hotkey can be saved");
    }
    assert_eq!(record(&["Esc"]), Some(Recorded::Cancelled));
    assert_eq!(record(&["LShift+RShift"]), None);
}

#[derive(Debug, Clone)]
enum Op {
    Type(char),
    Back,
    Hotkey,
    LineHotkey,
    Switch,
    Grave,
    Left,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        8 => prop::sample::select("abcXYZ;'[]/1 ".chars().collect::<Vec<_>>()).prop_map(Op::Type),
        2 => Just(Op::Back),
        2 => Just(Op::Hotkey),
        1 => Just(Op::LineHotkey),
        1 => Just(Op::Switch),
        1 => Just(Op::Grave),
        1 => Just(Op::Left),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    /// Whatever the user does, what LangFix believes is before the caret really is there, and a
    /// conversion never touches anything else.
    #[test]
    fn never_edits_text_it_did_not_see(ops in prop::collection::vec(op(), 0..60)) {
        let mut d = Desk::new("Shift+Enter");
        d.env.grave = GraveKey::SwitchesLanguage;
        d.env.app.convert_line = Some("Ctrl+Enter".parse().unwrap());
        // Text from before LangFix started watching.
        d.doc = "เดิม old ".into();
        let mut untouched = d.doc.chars().count();
        for op in ops {
            let head: String = d.doc.chars().take(untouched).collect();
            match op {
                Op::Type(c) => d.type_keys(&c.to_string()),
                Op::Back => {
                    d.backspace();
                    untouched = untouched.min(d.doc.chars().count());
                }
                Op::Hotkey => { d.press("Shift+Enter"); }
                Op::LineHotkey => { d.press("Ctrl+Enter"); }
                Op::Switch => d.env.layout = d.env.layout.map(LayoutId::other),
                Op::Grave => {
                    d.press("`");
                    d.env.layout = d.env.layout.map(LayoutId::other);
                }
                Op::Left => {
                    // Model it as "everything so far is behind us".
                    d.press("Left");
                    untouched = d.doc.chars().count();
                }
            }
            let kept: String = head.chars().take(untouched).collect();
            prop_assert!(d.doc.starts_with(&kept));
            prop_assert!(d.doc.ends_with(&d.engine.typed_text()));
        }
    }
}

#[test]
fn key_positions_do_not_depend_on_language() {
    // The Thai layout reports the same scan code with whatever virtual key it likes.
    let ev = KeyEvent { vk: 0xBA, scan: 0x27, extended: false, down: true, time: 0 };
    assert_eq!(ev.pressed(), Pressed::Key(Key::Pos(KeyPos::Semicolon)));
    // Numpad divide shares its scan code with `/` and differs only by the prefix.
    let ev = KeyEvent { vk: 0x6F, scan: 0x35, extended: true, down: true, time: 0 };
    assert_eq!(ev.pressed(), Pressed::Key(Key::Vk(0x6F)));
}

#[test]
fn counts_only_what_arrived() {
    let count = |replaced: &str, before: &str| {
        Edit { replaced: replaced.into(), insert: String::new(), to: EN }.count_before(before)
    };
    assert_eq!(count("้ำสสน", "้ำสสน"), 5);
    assert_eq!(count("้ำสสน", "สสน"), 3);
    assert_eq!(count("ไ้ฟะ ", "hi ไฟะ "), 4);
    assert_eq!(count("้", "ก "), 0);
    assert_eq!(count("สวัสดี", ""), 0);
}

proptest! {
    /// Whichever characters the text box ignored, exactly the others are removed.
    #[test]
    fn removes_what_arrived_and_nothing_else(
        keys in prop::collection::vec((prop::sample::select(KeyPos::ALL), any::<bool>()), 0..20),
    ) {
        let typed = keys.iter().filter(|(p, _)| *p != KeyPos::Space);
        let typed: Vec<char> = typed.map(|&(p, _)| TH.char_at(p, false)).collect();
        let arrived: String =
            typed.iter().zip(&keys).filter(|(_, (_, kept))| *kept).map(|(c, _)| c).collect();
        let edit = Edit { replaced: typed.iter().collect(), insert: String::new(), to: EN };
        let before = format!("เดิม {arrived}");
        prop_assert_eq!(edit.count_before(&before), arrived.chars().count());
    }
}
