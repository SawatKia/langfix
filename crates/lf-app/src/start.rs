//! Makes Windows start LangFix by itself: a Run entry for sign-in, a scheduled task for a time.
//! Neither needs an administrator.

use lf_config::{Date, Start, Time, SCHEDULED_ARG};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::{env, fs};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// Name of the Run entry and of the scheduled task. The scripts use it too.
const NAME: &str = "LangFix";
/// Lets the end-to-end test use another name, so it leaves an installed LangFix alone.
const NAME_VARIABLE: &str = "LANGFIX_START_NAME";
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn now() -> (Date, Time) {
    // SAFETY: no arguments. Always Gregorian, whatever the region settings.
    let t = unsafe { GetLocalTime() };
    (
        Date { year: t.wYear, month: t.wMonth, day: t.wDay },
        Time { hour: t.wHour, minute: t.wMinute },
    )
}

/// Sets Windows up so that it starts this program as `start` says, and in no other way.
pub fn apply(start: Start) -> Result<(), String> {
    apply_as(&env::var(NAME_VARIABLE).unwrap_or(NAME.into()), start)
}

fn apply_as(name: &str, start: Start) -> Result<(), String> {
    if let Start::Once(date, time) = start {
        if (date, time) <= now() {
            return Err(format!("{date} {time} has already passed"));
        }
    }
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy();
    match start.task_xml(&exe, now().0) {
        Some(xml) => {
            create_task(name, &xml)?;
            delete_run_entry(name)
        }
        None => {
            if start == Start::LogOn {
                set_run_entry(name, &format!("\"{exe}\" {SCHEDULED_ARG}"))?;
            } else {
                delete_run_entry(name)?;
            }
            delete_task(name)
        }
    }
}

fn check(status: WIN32_ERROR) -> Result<(), String> {
    status.ok().map_err(|e| e.message())
}

fn set_run_entry(name: &str, command: &str) -> Result<(), String> {
    let data: Vec<u16> = command.encode_utf16().chain([0]).collect();
    // SAFETY: the data outlives the call and its size is in bytes.
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            &HSTRING::from(name),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            size_of_val(&data[..]) as u32,
        )
    })
}

fn delete_run_entry(name: &str) -> Result<(), String> {
    // SAFETY: strings outlive the call.
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, &HSTRING::from(name)) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        status => check(status),
    }
}

fn schtasks(args: &[&str]) -> Result<bool, String> {
    Command::new("schtasks.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|out| out.status.success())
        .map_err(|e| format!("Windows Task Scheduler didn't start: {e}"))
}

fn create_task(name: &str, xml: &str) -> Result<(), String> {
    let path = env::temp_dir().join(format!("langfix-task-{}.xml", std::process::id()));
    let bytes: Vec<u8> =
        "\u{FEFF}".encode_utf16().chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let created = schtasks(&["/Create", "/TN", name, "/XML", &path.to_string_lossy(), "/F"]);
    let _ = fs::remove_file(&path);
    if created? {
        Ok(())
    } else {
        Err("Windows Task Scheduler refused the task".into())
    }
}

fn delete_task(name: &str) -> Result<(), String> {
    if !schtasks(&["/Query", "/TN", name])? || schtasks(&["/Delete", "/TN", name, "/F"])? {
        Ok(())
    } else {
        Err("Windows Task Scheduler didn't remove the old task".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(program: &str, args: &[&str]) -> Option<String> {
        let out = Command::new(program).args(args).output().unwrap();
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).replace('\0', ""))
    }

    /// Uses a name of its own, so it leaves an installed LangFix alone.
    #[test]
    #[ignore = "changes the scheduled tasks and Run entries of this PC, then removes them"]
    fn windows_gets_exactly_one_way_to_start() {
        let name = format!("LangFix test {}", std::process::id());
        let run_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let run = || output("reg", &["query", run_key, "/v", &name]);
        let task = || output("schtasks", &["/Query", "/TN", &name, "/XML"]);
        let time = Time { hour: 8, minute: 30 };
        let date = Date { year: 2199, month: 12, day: 31 };

        apply_as(&name, Start::Off).unwrap();
        assert_eq!((run(), task()), (None, None));

        apply_as(&name, Start::LogOn).unwrap();
        assert!(run().unwrap().contains(SCHEDULED_ARG));
        assert_eq!(task(), None);

        apply_as(&name, Start::Daily(time)).unwrap();
        assert_eq!(run(), None);
        let xml = task().unwrap();
        assert!(xml.contains("T08:30:00") && xml.contains(SCHEDULED_ARG), "{xml}");
        assert!(xml.contains("<DaysInterval>1</DaysInterval>"), "{xml}");

        apply_as(&name, Start::Once(date, time)).unwrap();
        let xml = task().unwrap();
        assert!(xml.contains("2199-12-31T08:30:00") && !xml.contains("DaysInterval"), "{xml}");

        // A time that has passed changes nothing.
        let past = Date { year: 2020, month: 1, day: 1 };
        assert!(apply_as(&name, Start::Once(past, time)).unwrap_err().contains("passed"));
        assert!(task().is_some());

        apply_as(&name, Start::LogOn).unwrap();
        assert_eq!(task(), None);
        apply_as(&name, Start::Off).unwrap();
        assert_eq!((run(), task()), (None, None));
    }
}
