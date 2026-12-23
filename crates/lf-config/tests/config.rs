use lf_config::*;

const FIXTURE_KEYS: &str = include_str!("../../../data/known_shortcuts.toml");

fn t(s: &str) -> Trigger {
    s.parse().unwrap_or_else(|e| panic!("{e}"))
}

fn fails(s: &str) -> String {
    s.parse::<Trigger>().unwrap_err().to_string()
}

#[test]
fn parses_each_kind() {
    let shift = ModSpec::default().with(ModFamily::Shift, Side::Any);
    assert_eq!(t("Shift+Enter"), Trigger::Combo { mods: shift, key: Key::ENTER });
    assert_eq!(
        t("LCtrl+;"),
        Trigger::Combo {
            mods: ModSpec::default().with(ModFamily::Ctrl, Side::Left),
            key: Key::Pos(lf_layout::KeyPos::Semicolon),
        }
    );
    assert_eq!(
        t("Ctrl+Alt:tap"),
        Trigger::ModTap {
            mods: ModSpec::default()
                .with(ModFamily::Ctrl, Side::Any)
                .with(ModFamily::Alt, Side::Any)
        }
    );
    assert_eq!(
        t("RShift:double"),
        Trigger::DoubleTap { key: TapKey::Mod(ModFamily::Shift, Side::Right) }
    );
    assert_eq!(t("CapsLock"), Trigger::SingleKey { key: Key::CAPS_LOCK });
    assert_eq!(t("F8:double"), Trigger::DoubleTap { key: TapKey::Key(Key::Vk(0x77)) });
}

#[test]
fn text_form_is_canonical() {
    for (input, canonical) in [
        ("shift + enter", "Shift+Enter"),
        ("alt+ctrl:TAP", "Ctrl+Alt:tap"),
        ("lctrl+a", "LCtrl+A"),
        ("ctrl+space", "Ctrl+Space"),
        ("f12", "F12"),
        ("ctrl+=", "Ctrl+="),
        ("`", "`"),
        ("rwin:double", "RWin:double"),
    ] {
        assert_eq!(t(input).to_string(), canonical);
        assert_eq!(t(canonical), t(input));
    }
}

#[test]
fn rejects_with_a_reason() {
    assert!(fails("").contains("missing"));
    assert!(fails("Shift").contains(":tap"));
    assert!(fails("Ctrl++").contains("\"=\""));
    assert!(fails("Shift+Banana").contains("Banana"));
    assert!(fails("A+B").contains("only one key"));
    assert!(fails("Enter+Shift").contains("before the key"));
    assert!(fails("LShift+RShift:tap").contains("twice"));
    assert!(fails("Ctrl+Alt+Shift:tap").contains("one or two"));
    assert!(fails("Enter:tap").contains(":tap"));
    assert!(fails("A:double").contains("changes the text"));
    assert!(fails("F25").contains("unknown key"));
    assert!(fails("Shift:triple").contains("triple"));
}

#[test]
fn modifiers_must_match_exactly() {
    let left = ModKey { family: ModFamily::Shift, right: false };
    let right = ModKey { family: ModFamily::Shift, right: true };
    let ctrl = ModKey { family: ModFamily::Ctrl, right: false };
    let held = |keys: &[ModKey]| {
        let mut m = Mods::NONE;
        keys.iter().for_each(|&k| m.set(k, true));
        m
    };
    let any = ModSpec::default().with(ModFamily::Shift, Side::Any);
    let right_only = ModSpec::default().with(ModFamily::Shift, Side::Right);
    assert!(any.matches(held(&[left])) && any.matches(held(&[left, right])));
    assert!(!any.matches(held(&[left, ctrl])) && !any.matches(Mods::NONE));
    assert!(right_only.matches(held(&[right])));
    assert!(!right_only.matches(held(&[left])) && !right_only.matches(held(&[left, right])));
}

#[test]
fn presets_and_known_shortcuts_parse() {
    for (label, keys) in PRESETS {
        assert_eq!(t(keys).to_string(), keys, "{label}");
    }
    let mut n = 0;
    for line in FIXTURE_KEYS.lines().filter_map(|l| l.strip_prefix("keys = ")) {
        t(line.trim_matches('"'));
        n += 1;
    }
    assert!(n > 10);
}

#[test]
fn warns_about_conflicts() {
    assert!(conflicts(&t("Shift+Enter"))[0].contains("LINE"));
    assert!(conflicts(&t("RShift+Enter"))[0].contains("LINE"));
    assert!(conflicts(&t("LAlt+LShift:tap"))[0].contains("switch input language"));
    assert!(conflicts(&t("`")).len() == 2);
    assert!(conflicts(&t("Shift+A"))[0].contains("normal typing"));
    for free in ["RCtrl:tap", "Pause", "Shift+Backspace", "CapsLock"] {
        assert_eq!(conflicts(&t(free)), Vec::<String>::new(), "{free}");
    }
}

#[test]
fn default_file_equals_built_in_defaults() {
    assert_eq!(Config::parse(DEFAULT_CONFIG).unwrap(), Config::default());
    assert_eq!(Config::parse("").unwrap(), Config::default());
}

#[test]
fn per_app_settings() {
    let c = Config::parse(
        r#"
        [hotkeys]
        main = "CapsLock"
        [apps."LINE.exe"]
        main = "off"
        [apps."word.exe"]
        main = "RAlt:tap"
        inject = "clipboard"
        [apps."game.exe"]
        enabled = false
        [apps."cmd.exe"]
        inject = "clipboard"
        "#,
    )
    .unwrap();
    assert_eq!(c.app("notepad.exe").main, Some(t("CapsLock")));
    assert_eq!(c.app("line.EXE").main, None);
    assert_eq!(c.app("WORD.exe").main, Some(t("RAlt:tap")));
    assert_eq!(c.app("WORD.exe").inject, InjectMethod::Clipboard);
    assert!(!c.app("game.exe").enabled);
    // A user entry for a terminal keeps the built-in "no selection probe".
    assert!(!c.app("cmd.exe").selection);
    assert_eq!(c.app("cmd.exe").inject, InjectMethod::Clipboard);
    assert!(!c.app("WindowsTerminal.exe").selection);
    assert!(c.app("notepad.exe").selection);
}

#[test]
fn switched_off_globally_is_off_in_every_app() {
    let c = Config::parse("[general]\nenabled = false\n[apps.\"a.exe\"]\nenabled = true").unwrap();
    assert!(!c.app("a.exe").enabled);
}

#[test]
fn errors_name_the_line() {
    let e = Config::parse("[hotkeys]\n\nmain = \"Shift+Banana\"\n").unwrap_err();
    assert_eq!(e.line, Some(3), "{e}");
    assert!(e.message.contains("Banana"));
    let e = Config::parse("[general]\nenabledd = true\n").unwrap_err();
    assert_eq!(e.line, Some(2), "{e}");
    assert!(Config::parse("[general\n").unwrap_err().line.is_some());
}

#[test]
fn byte_order_mark_is_ignored() {
    assert!(!Config::parse("\u{FEFF}[general]\nenabled = false").unwrap().general.enabled);
}

#[test]
fn set_value_keeps_comments() {
    let new = set_value(DEFAULT_CONFIG, "hotkeys", "main", "RCtrl:tap").unwrap();
    assert_eq!(new, DEFAULT_CONFIG.replace("main = \"Shift+Enter\"\n", "main = \"RCtrl:tap\"\n"));
    assert_eq!(Config::parse(&new).unwrap().hotkeys.main, Some(t("RCtrl:tap")));
    let windows = DEFAULT_CONFIG.replace('\n', "\r\n");
    let new = set_value(&windows, "hotkeys", "main", "RCtrl:tap").unwrap();
    assert_eq!(
        new.replace("\r\n", "\n"),
        DEFAULT_CONFIG.replace("Shift+Enter\"\n", "RCtrl:tap\"\n")
    );
    let new = set_value("", "general", "enabled", false).unwrap();
    assert!(!Config::parse(&new).unwrap().general.enabled);
    let new = set_value("[general]\nenabled = true # mine\n", "general", "enabled", false).unwrap();
    assert_eq!(new, "[general]\nenabled = false # mine\n");
}

#[test]
fn start_settings() {
    let start = |s: &str| Config::parse(&format!("[start]\n{s}")).map(|c| c.start);
    let time = Time { hour: 8, minute: 5 };
    let date = Date { year: 2028, month: 2, day: 29 };
    for (text, want) in [
        ("", Start::Off),
        ("when = \"Logon\"", Start::LogOn),
        ("when = \"daily\"\ntime = \"8:05\"", Start::Daily(time)),
        ("when = \"once\"\ntime = \"08:05\"\ndate = \"2028-02-29\"", Start::Once(date, time)),
    ] {
        assert_eq!(start(text).unwrap(), want);
        // What the tray writes reads back the same.
        let mut file = DEFAULT_CONFIG.to_string();
        for (key, value) in want.settings() {
            file = set_value(&file, "start", key, value).unwrap();
        }
        assert_eq!(Config::parse(&file).unwrap().start, want);
    }
    for (text, reason) in [
        ("when = \"weekly\"", "weekly"),
        ("when = \"daily\"", "is not a time"),
        ("when = \"daily\"\ntime = \"24:00\"", "is not a time"),
        ("when = \"daily\"\ntime = \"8:+5\"", "is not a time"),
        ("when = \"once\"\ntime = \"08:00\"\ndate = \"2027-02-29\"", "no date"),
        ("when = \"once\"\ntime = \"08:00\"\ndate = \"2570-01-01\"", "Write 2027"),
        ("when = \"once\"\ntime = \"08:00\"\ndate = \"1/2/2027\"", "is not a date"),
    ] {
        let message = start(text).unwrap_err().message;
        assert!(message.contains(reason), "{text}: {message}");
    }
}

#[test]
fn scheduled_task() {
    let today = Date { year: 2026, month: 12, day: 23 };
    let time = Time { hour: 8, minute: 30 };
    let exe = r"C:\Tools & Co\langfix.exe";
    assert_eq!(Start::Off.task_xml(exe, today), None);
    assert_eq!(Start::LogOn.task_xml(exe, today), None);
    let daily = Start::Daily(time).task_xml(exe, today).unwrap();
    assert!(daily.contains("<StartBoundary>2026-12-23T08:30:00</StartBoundary>"));
    assert!(daily.contains("<DaysInterval>1</DaysInterval>"));
    assert!(daily.contains(r"<Command>C:\Tools &amp; Co\langfix.exe</Command>"));
    let date = Date { year: 2027, month: 1, day: 5 };
    let once = Start::Once(date, time).task_xml(exe, today).unwrap();
    assert!(once.contains("<TimeTrigger><StartBoundary>2027-01-05T08:30:00<"));
}
