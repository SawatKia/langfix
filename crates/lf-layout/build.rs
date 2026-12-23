//! Turns `layouts/*.toml` into Rust tables, so no layout is ever written by hand in code.

use std::fmt::Write as _;
use std::{env, fs, path::Path};

const LAYOUTS: [(&str, &str); 2] = [("EN_US", "en-us"), ("TH_KEDMANEE", "th-kedmanee")];

fn main() {
    println!("cargo:rerun-if-changed=layouts");
    let mut out = String::new();
    for (konst, file) in LAYOUTS {
        let path = format!("layouts/{file}.toml");
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let table: toml::Table = text.parse().unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(table["id"].as_str(), Some(file), "{path}: id must match the file name");
        let caps = match table["caps"].as_str() {
            Some("letters") => "CapsMode::Letters",
            Some("all") => "CapsMode::All",
            other => panic!("{path}: bad caps mode {other:?}"),
        };
        let keys = table["keys"].as_table().expect("[keys] table");
        writeln!(out, "pub(crate) static {konst}: Table = Table {{ caps: {caps}, keys: &[")
            .unwrap();
        for (key, pair) in keys {
            let pair = pair.as_array().filter(|a| a.len() == 2);
            let pair = pair.unwrap_or_else(|| panic!("{path}: {key} needs [plain, shifted]"));
            let one = |i: usize| {
                let s = pair[i].as_str().unwrap_or_default();
                let mut it = s.chars();
                match (it.next(), it.next()) {
                    (Some(c), None) => c,
                    _ => panic!("{path}: {key}[{i}] must be exactly one character"),
                }
            };
            // An unknown key name becomes a compile error in the generated code.
            writeln!(out, "    (KeyPos::{key}, {:?}, {:?}),", one(0), one(1)).unwrap();
        }
        out.push_str("] };\n");
    }
    let dest = Path::new(&env::var("OUT_DIR").unwrap()).join("tables.rs");
    fs::write(dest, out).unwrap();
}
