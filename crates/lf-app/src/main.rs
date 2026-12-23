//! LangFix: fixes text typed with the wrong keyboard language. Lives in the tray.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod icon;
#[cfg(windows)]
mod settings_file;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod worker;

#[cfg(windows)]
fn main() {
    if let Err(message) = tray::run() {
        tray::show_error(&message);
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("LangFix runs on Windows only. `lf-cli convert` works everywhere.");
    std::process::exit(1);
}
