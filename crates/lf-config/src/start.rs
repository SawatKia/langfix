//! When LangFix starts by itself, and the Windows scheduled task that makes it so.

use serde::Deserialize;
use std::fmt;
use std::str::FromStr;

/// The argument Windows starts LangFix with. A second copy started this way leaves quietly.
pub const SCHEDULED_ARG: &str = "--scheduled";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time {
    pub hour: u16,
    pub minute: u16,
}

/// A date in the Gregorian calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: u16,
    pub month: u16,
    pub day: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Start {
    /// Only when the user opens it.
    #[default]
    Off,
    /// When the user signs in to Windows.
    LogOn,
    /// Every day at a time.
    Daily(Time),
    /// Once, at a date and time.
    Once(Date, Time),
}

fn numbers<const N: usize>(s: &str, separator: char, widths: [usize; N]) -> Option<[u16; N]> {
    let mut out = [0; N];
    let mut parts = s.trim().split(separator);
    for (slot, width) in out.iter_mut().zip(widths) {
        let part = parts.next()?;
        if part.len() > width || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

impl FromStr for Time {
    type Err = String;

    fn from_str(s: &str) -> Result<Time, String> {
        match numbers(s, ':', [2, 2]) {
            Some([hour @ 0..=23, minute @ 0..=59]) => Ok(Time { hour, minute }),
            _ => Err(format!("\"{s}\" is not a time. Write it like \"08:30\"")),
        }
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

impl FromStr for Date {
    type Err = String;

    fn from_str(s: &str) -> Result<Date, String> {
        let Some([year, month, day]) = numbers(s, '-', [4, 2, 2]) else {
            return Err(format!("\"{s}\" is not a date. Write it like \"2027-01-31\""));
        };
        if year >= 2500 {
            return Err(format!("{year} looks like a Buddhist year. Write {}", year - 543));
        }
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => 0,
        };
        if year < 2000 || day == 0 || day > days {
            return Err(format!("there is no date \"{s}\""));
        }
        Ok(Date { year, month, day })
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// The `[start]` table of the settings file.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Table {
    when: String,
    time: String,
    date: String,
}

impl Default for Table {
    fn default() -> Self {
        Table { when: "off".into(), time: String::new(), date: String::new() }
    }
}

impl TryFrom<Table> for Start {
    type Error = String;

    fn try_from(t: Table) -> Result<Start, String> {
        Ok(match t.when.trim().to_ascii_lowercase().as_str() {
            "off" => Start::Off,
            "logon" => Start::LogOn,
            "daily" => Start::Daily(t.time.parse()?),
            "once" => Start::Once(t.date.parse()?, t.time.parse()?),
            other => {
                return Err(format!(
                    "\"{other}\" is not one of \"off\", \"logon\", \"daily\", \"once\""
                ))
            }
        })
    }
}

impl Start {
    /// The settings that say the same, as `(key, value)`. Keys that don't matter are left out.
    pub fn settings(&self) -> Vec<(&'static str, String)> {
        match self {
            Start::Off => vec![("when", "off".into())],
            Start::LogOn => vec![("when", "logon".into())],
            Start::Daily(time) => vec![("when", "daily".into()), ("time", time.to_string())],
            Start::Once(date, time) => vec![
                ("when", "once".into()),
                ("time", time.to_string()),
                ("date", date.to_string()),
            ],
        }
    }

    /// The definition for Windows Task Scheduler, or `None` when no task is needed.
    ///
    /// Written as XML because the command line of `schtasks` reads dates in the format of the
    /// user's region, which on Thai Windows also means another calendar.
    pub fn task_xml(&self, exe: &str, today: Date) -> Option<String> {
        let trigger = match self {
            Start::Off | Start::LogOn => return None,
            Start::Daily(time) => format!(
                "<CalendarTrigger><StartBoundary>{today}T{time}:00</StartBoundary>\
                 <ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay></CalendarTrigger>"
            ),
            Start::Once(date, time) => {
                format!(
                    "<TimeTrigger><StartBoundary>{date}T{time}:00</StartBoundary></TimeTrigger>"
                )
            }
        };
        let exe = exe.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        Some(format!(
            r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts LangFix. Change it from the LangFix tray menu.</Description></RegistrationInfo>
  <Triggers>{trigger}</Triggers>
  <Principals><Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>{SCHEDULED_ARG}</Arguments></Exec></Actions>
</Task>
"#
        ))
    }
}

/// For the tray menu.
impl fmt::Display for Start {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Start::Off => f.write_str("off"),
            Start::LogOn => f.write_str("when I sign in"),
            Start::Daily(time) => write!(f, "every day at {time}"),
            Start::Once(date, time) => write!(f, "once, on {date} at {time}"),
        }
    }
}
