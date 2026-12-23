//! `lf-cli`: convert text, and check a PC's keyboard setup.

use lf_layout::{convert, LayoutId};
use std::io::Read;
use std::process::ExitCode;

const USAGE: &str = "\
Usage:
  lf-cli convert --from <en|th> --to <en|th> [TEXT]   TEXT, or standard input when left out
  lf-cli diagnose                                     check this PC's keyboard setup (Windows)";

fn run_convert(args: &[String]) -> Result<String, String> {
    let (mut from, mut to, mut text) = (None, None, None);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let slot = match arg.as_str() {
            "--from" => &mut from,
            "--to" => &mut to,
            _ if text.is_none() => {
                text = Some(arg.clone());
                continue;
            }
            _ => return Err("put TEXT in quotes".into()),
        };
        let code = args.next().ok_or(format!("{arg} needs a value"))?;
        *slot = Some(LayoutId::from_code(code).ok_or(format!("unknown layout \"{code}\""))?);
    }
    let (Some(from), Some(to)) = (from, to) else {
        return Err("--from and --to are both needed".into());
    };
    match text {
        Some(text) => Ok(convert(&text, from, to) + "\n"),
        None => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text).map_err(|e| e.to_string())?;
            Ok(convert(&text, from, to))
        }
    }
}

#[cfg(windows)]
fn run_diagnose() -> Result<String, String> {
    use std::fmt::Write;
    let mut out = String::from("Installed keyboards:\n");
    let mut found = vec![];
    for (id, probe) in lf_ctx::installed_layouts() {
        let _ = match probe {
            None => writeln!(out, "  {id:08X}  not Thai or English, ignored"),
            Some((layout, p)) => {
                found.push(layout);
                let keys = p.mismatches.iter().map(|(pos, shift, c)| {
                    format!("{}{pos:?} gives {c:?}", if *shift { "Shift+" } else { "" })
                });
                writeln!(
                    out,
                    "  {id:08X}  {}: {} of {} keys match. Caps Lock: {:?}, expected {:?}. {}",
                    layout.code(),
                    p.answered - p.mismatches.len(),
                    p.answered,
                    p.caps,
                    layout.caps_mode(),
                    keys.collect::<Vec<_>>().join(", ")
                )
            }
        };
    }
    for layout in LayoutId::ALL.into_iter().filter(|l| !found.contains(l)) {
        let _ = writeln!(out, "  No {} keyboard is installed", layout.code());
    }
    let grave = match lf_ctx::grave_key_switches_language() {
        Some(true) => "switches input language",
        Some(false) => "types as usual",
        None => "unknown, no setting found",
    };
    let _ = writeln!(out, "Grave key (`): {grave}");
    Ok(out)
}

#[cfg(not(windows))]
fn run_diagnose() -> Result<String, String> {
    Err("diagnose works on Windows only".into())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("convert") => run_convert(&args[1..]),
        Some("diagnose") => run_diagnose(),
        _ => Err(String::new()),
    };
    match result {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            if !e.is_empty() {
                eprintln!("error: {e}");
            }
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
