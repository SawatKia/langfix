//! The small window for choosing when LangFix starts by itself.

use lf_config::{Date, Start, Time};
use std::cell::RefCell;
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, SYSTEMTIME, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, COLOR_BTNFACE, DEFAULT_GUI_FONT, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, BST_CHECKED, BST_UNCHECKED, DATETIMEPICK_CLASSW, DTM_GETSYSTEMTIME,
    DTM_SETFORMATW, DTM_SETSYSTEMTIME, DTS_TIMEFORMAT, ICC_DATE_CLASSES, INITCOMMONCONTROLSEX,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;

const ID_OFF: i32 = 101;
const ID_ONCE: i32 = 104;
const CHOICES: [PCWSTR; 4] = [
    w!("&Don't start by itself"),
    w!("When I &sign in to Windows"),
    w!("&Every day at the time below"),
    w!("&Once, on the date and time below"),
];

struct Dialog {
    window: HWND,
    choices: [HWND; 4],
    date: HWND,
    time: HWND,
    done: Box<dyn Fn(Start)>,
}

thread_local! {
    static DIALOG: RefCell<Option<Dialog>> = const { RefCell::new(None) };
}

fn checked(button: HWND) -> bool {
    // SAFETY: our own control.
    unsafe { SendMessageW(button, BM_GETCHECK, None, None) }.0 == BST_CHECKED.0 as isize
}

/// What a date or time picker shows. Always Gregorian, also when it displays Buddhist years.
fn picked(picker: HWND) -> SYSTEMTIME {
    let mut t = SYSTEMTIME::default();
    // SAFETY: our own control, which writes into `t` before the call returns.
    unsafe {
        SendMessageW(picker, DTM_GETSYSTEMTIME, None, Some(LPARAM(&raw mut t as isize)));
    }
    t
}

impl Dialog {
    fn chosen(&self) -> Start {
        let (d, t) = (picked(self.date), picked(self.time));
        let date = Date { year: d.wYear, month: d.wMonth, day: d.wDay };
        let time = Time { hour: t.wHour, minute: t.wMinute };
        match self.choices.iter().position(|&b| checked(b)) {
            Some(1) => Start::LogOn,
            Some(2) => Start::Daily(time),
            Some(3) => Start::Once(date, time),
            _ => Start::Off,
        }
    }

    fn enable_pickers(&self) {
        let start = self.chosen();
        // SAFETY: our own controls.
        unsafe {
            let _ = EnableWindow(self.date, matches!(start, Start::Once(..)));
            let _ = EnableWindow(self.time, matches!(start, Start::Once(..) | Start::Daily(_)));
        }
    }
}

/// Opens the window, or brings it to the front. `done` gets the choice when OK is pressed.
pub fn show(current: Start, now: (Date, Time), done: impl Fn(Start) + 'static) -> Result<()> {
    if let Some(window) = DIALOG.with_borrow(|d| d.as_ref().map(|d| d.window)) {
        // SAFETY: our own window.
        unsafe {
            let _ = SetForegroundWindow(window);
        }
        return Ok(());
    }
    // SAFETY: standard controls in our own window. Strings and structs outlive each call.
    unsafe {
        let controls = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_DATE_CLASSES,
        };
        let _ = InitCommonControlsEx(&controls);
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _),
            lpszClassName: w!("LangFixStart"),
            ..Default::default()
        };
        RegisterClassW(&class); // Fails harmlessly the second time.

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let (width, height) = (320, 236);
        let window = CreateWindowExW(
            WS_EX_DLGMODALFRAME | WS_EX_TOPMOST,
            w!("LangFixStart"),
            w!("Start LangFix"),
            style,
            (GetSystemMetrics(SM_CXSCREEN) - width) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - height) / 2,
            width,
            height,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        let font = GetStockObject(DEFAULT_GUI_FONT);
        let add = |class: PCWSTR, text: PCWSTR, style: u32, id: i32, r: [i32; 4]| -> Result<HWND> {
            let control = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                text,
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                r[0],
                r[1],
                r[2],
                r[3],
                Some(window),
                Some(HMENU(id as usize as *mut _)),
                None,
                None,
            )?;
            SendMessageW(control, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            Ok(control)
        };
        let tab = WS_TABSTOP.0;
        let mut choices = [HWND::default(); 4];
        for (i, text) in CHOICES.into_iter().enumerate() {
            let first = if i == 0 { WS_GROUP.0 | tab } else { 0 };
            let rect = [16, 12 + 24 * i as i32, 280, 22];
            let style = BS_AUTORADIOBUTTON as u32 | first;
            choices[i] = add(w!("BUTTON"), text, style, ID_OFF + i as i32, rect)?;
        }
        let picker = |style, id, rect| add(DATETIMEPICK_CLASSW, PCWSTR::null(), style, id, rect);
        let date = picker(tab | WS_GROUP.0, 0, [32, 116, 130, 24])?;
        let time = picker(tab | DTS_TIMEFORMAT, 0, [172, 116, 90, 24])?;
        SendMessageW(time, DTM_SETFORMATW, None, Some(LPARAM(w!("HH:mm").as_ptr() as isize)));
        let ok = BS_DEFPUSHBUTTON as u32 | tab;
        add(w!("BUTTON"), w!("OK"), ok, IDOK.0, [128, 158, 80, 26])?;
        add(w!("BUTTON"), w!("Cancel"), tab, IDCANCEL.0, [216, 158, 80, 26])?;

        let (index, d, t) = match current {
            Start::Off => (0, now.0, now.1),
            Start::LogOn => (1, now.0, now.1),
            Start::Daily(t) => (2, now.0, t),
            Start::Once(d, t) => (3, d, t),
        };
        let shown = SYSTEMTIME {
            wYear: d.year,
            wMonth: d.month,
            wDay: d.day,
            wHour: t.hour,
            wMinute: t.minute,
            ..Default::default()
        };
        for p in [date, time] {
            SendMessageW(p, DTM_SETSYSTEMTIME, None, Some(LPARAM(&raw const shown as isize)));
        }
        for (i, &b) in choices.iter().enumerate() {
            let state = if i == index { BST_CHECKED } else { BST_UNCHECKED };
            SendMessageW(b, BM_SETCHECK, Some(WPARAM(state.0 as usize)), None);
        }
        let dialog = Dialog { window, choices, date, time, done: Box::new(done) };
        dialog.enable_pickers();
        DIALOG.set(Some(dialog));
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        let _ = SetFocus(Some(choices[index]));
    }
    Ok(())
}

/// Tab, arrow keys, Enter and Esc. Returns whether the message was one of those.
pub fn handles(msg: &MSG) -> bool {
    let window = DIALOG.with_borrow(|d| d.as_ref().map(|d| d.window));
    // SAFETY: our own window.
    window.is_some_and(|w| unsafe { IsDialogMessageW(w, msg) }.as_bool())
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            if (ID_OFF..=ID_ONCE).contains(&id) {
                DIALOG.with_borrow(|d| d.iter().for_each(Dialog::enable_pickers));
            } else if id == IDOK.0 || id == IDCANCEL.0 {
                // Taken out first: closing the window calls back in here.
                if let Some(dialog) = DIALOG.take() {
                    if id == IDOK.0 {
                        (dialog.done)(dialog.chosen());
                    }
                }
                // SAFETY: our own window.
                unsafe {
                    let _ = DestroyWindow(window);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            DIALOG.set(None);
            // SAFETY: our own window.
            unsafe {
                let _ = DestroyWindow(window);
            }
            LRESULT(0)
        }
        // SAFETY: passes the arguments on unchanged.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
