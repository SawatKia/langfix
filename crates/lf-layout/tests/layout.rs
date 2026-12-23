use lf_layout::{convert, detect_layout_of, KeyPos, LayoutId};
use proptest::prelude::*;

const EN: LayoutId = LayoutId::EnUs;
const TH: LayoutId = LayoutId::ThKedmanee;

#[test]
fn every_layout_covers_every_key_once() {
    for layout in LayoutId::ALL {
        let mut seen = std::collections::HashSet::new();
        for &pos in KeyPos::ALL {
            assert_eq!(KeyPos::from_scan(pos.scan()), Some(pos));
            for shifted in [false, true] {
                let c = layout.char_at(pos, shifted);
                if pos != KeyPos::Space {
                    assert!(seen.insert(c), "{layout:?}: {c:?} is on two keys");
                    assert_eq!(layout.key_of(c), Some((pos, shifted)));
                }
            }
        }
    }
}

#[test]
fn golden_file() {
    let mut n = 0;
    for line in include_str!("golden.tsv").lines().filter(|l| !l.starts_with('#')) {
        let (en, th) = line.split_once('\t').expect("two columns");
        assert_eq!(convert(en, EN, TH), th, "{en}");
        assert_eq!(convert(th, TH, EN), en, "{th}");
        n += 1;
    }
    assert!(n >= 5);
}

#[test]
fn digit_row_and_punctuation() {
    assert_eq!(convert("1234567890-=", EN, TH), "ๅ/-ภถุึคตจขช");
    assert_eq!(convert("!@#$%^&*()_+", EN, TH), "+๑๒๓๔ู฿๕๖๗๘๙");
    assert_eq!(convert("[]\\;',./", EN, TH), "บลฃวงมใฝ");
    assert_eq!(convert("{}|:\"<>?", EN, TH), "ฐ,ฅซ.ฒฬฦ");
    // The same character sits on different keys in each layout, so direction matters.
    assert_eq!(convert(".", EN, TH), "ใ");
    assert_eq!(convert(".", TH, EN), "\"");
}

#[test]
fn unmapped_characters_pass_through() {
    assert_eq!(convert("a\né🙂\tb", EN, TH), "ฟ\né🙂\tิ");
    assert_eq!(convert("กabc", TH, EN), "dabc");
}

#[test]
fn caps_lock() {
    assert_eq!(EN.render(KeyPos::A, false, true), 'A');
    assert_eq!(EN.render(KeyPos::A, true, true), 'a');
    assert_eq!(EN.render(KeyPos::Digit1, false, true), '1');
    assert_eq!(TH.render(KeyPos::A, false, true), 'ฤ');
    assert_eq!(TH.render(KeyPos::Digit4, false, true), '๓');
}

#[test]
fn detects_layout_by_script() {
    assert_eq!(detect_layout_of("l;ylfu"), Some(EN));
    assert_eq!(detect_layout_of("ไ้ฟะ"), Some(TH));
    assert_eq!(detect_layout_of("123 !?"), None);
    assert_eq!(detect_layout_of(""), None);
}

fn typed_on(layout: LayoutId) -> impl Strategy<Value = String> {
    prop::collection::vec((prop::sample::select(KeyPos::ALL), any::<bool>()), 0..40)
        .prop_map(move |keys| keys.iter().map(|&(p, s)| layout.char_at(p, s)).collect())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    #[test]
    fn round_trip_from_english(s in typed_on(EN)) {
        prop_assert_eq!(convert(&convert(&s, EN, TH), TH, EN), s);
    }

    #[test]
    fn round_trip_from_thai(s in typed_on(TH)) {
        prop_assert_eq!(convert(&convert(&s, TH, EN), EN, TH), s);
    }
}
