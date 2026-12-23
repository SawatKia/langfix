//! LangFix: fixes text typed with the wrong keyboard language. Lives in the tray.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod icon;
#[cfg(windows)]
mod settings_file;
#[cfg(windows)]
mod start;
#[cfg(windows)]
mod start_dialog;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod worker;

#[cfg(windows)]
fn main() {
    let arg = std::env::args().nth(1);
    if arg.as_deref() == Some("--quit") {
        // For the scripts: closes the running LangFix and waits until it is gone.
        std::process::exit(if tray::quit_running() { 0 } else { 1 });
    }
    let scheduled = arg.as_deref() == Some(lf_config::SCHEDULED_ARG);
    if let Err(message) = tray::run(scheduled) {
        tray::show_error(&message);
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("LangFix runs on Windows only. `lf-cli convert` works everywhere.");
    std::process::exit(1);
}
