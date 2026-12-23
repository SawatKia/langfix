//! Borrowing the clipboard: save everything on it, use it, put everything back.

use std::fmt;
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{CopyEnhMetaFileW, DeleteEnhMetaFile, HENHMETAFILE};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardFormatNameW, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};

const CF_METAFILEPICT: u32 = 3;
const CF_BITMAP: u32 = 2;
const CF_PALETTE: u32 = 9;
const CF_UNICODETEXT: u32 = 13;
const CF_ENHMETAFILE: u32 = 14;
/// Beyond this, borrowing the clipboard would be slow, so LangFix leaves it alone.
const MAX_BYTES: usize = 100 << 20;
const COPY_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipError {
    Busy,
    TooBig,
    Failed,
}

impl fmt::Display for ClipError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            ClipError::Busy => "Another program is using the clipboard",
            ClipError::TooBig => "The clipboard holds too much to set aside",
            ClipError::Failed => "The clipboard can't be used right now",
        })
    }
}

enum Item {
    Bytes(u32, Vec<u8>),
    Picture(HENHMETAFILE),
}

/// Everything that was on the clipboard.
pub(crate) struct Saved(Vec<Item>);

impl Drop for Saved {
    fn drop(&mut self) {
        for item in &self.0 {
            if let Item::Picture(h) = item {
                // SAFETY: our own copy, freed once.
                unsafe {
                    let _ = DeleteEnhMetaFile(Some(*h));
                }
            }
        }
    }
}

struct Open;

impl Open {
    fn new(owner: isize) -> Result<Open, ClipError> {
        for _ in 0..20 {
            // SAFETY: closed again when `Open` is dropped.
            if unsafe { OpenClipboard(Some(HWND(owner as *mut _))) }.is_ok() {
                return Ok(Open);
            }
            sleep(Duration::from_millis(10));
        }
        Err(ClipError::Busy)
    }

    fn formats(&self) -> Vec<u32> {
        let mut out = vec![];
        let mut format = 0;
        loop {
            // SAFETY: the clipboard is open.
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                return out;
            }
            out.push(format);
        }
    }

    fn bytes(&self, format: u32) -> Option<Vec<u8>> {
        // SAFETY: the clipboard is open, and the memory is locked while it is read.
        unsafe {
            let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
            let size = GlobalSize(memory);
            let p = GlobalLock(memory);
            if p.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(p.cast::<u8>(), size).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        }
    }

    fn put(&self, format: u32, bytes: &[u8]) -> Result<(), ClipError> {
        // SAFETY: the clipboard is open. It takes over the memory only when it accepts it.
        unsafe {
            let memory =
                GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).map_err(|_| ClipError::Failed)?;
            let p = GlobalLock(memory);
            if p.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(ClipError::Failed);
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast(), bytes.len());
            let _ = GlobalUnlock(memory);
            if SetClipboardData(format, Some(HANDLE(memory.0))).is_err() {
                let _ = GlobalFree(Some(memory));
                return Err(ClipError::Failed);
            }
        }
        Ok(())
    }

    fn empty(&self) -> Result<(), ClipError> {
        // SAFETY: the clipboard is open.
        unsafe { EmptyClipboard() }.map_err(|_| ClipError::Failed)
    }

    /// Keeps what LangFix puts here out of clipboard history and cloud sync.
    fn mark_private(&self) {
        let no = 0u32.to_le_bytes();
        for name in [
            w!("ExcludeClipboardContentFromMonitorProcessing"),
            w!("CanIncludeInClipboardHistory"),
            w!("CanUploadToCloudClipboard"),
        ] {
            // SAFETY: a static string. Zero means it failed.
            let format = unsafe { RegisterClipboardFormatW(name) };
            if format != 0 {
                let _ = self.put(format, &no);
            }
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by `new`.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

pub(crate) fn sequence() -> u32 {
    // SAFETY: no arguments.
    unsafe { GetClipboardSequenceNumber() }
}

/// Formats whose data is not a plain block of memory. Windows makes the bitmap ones again from
/// the formats that are saved.
fn is_handle(format: u32) -> bool {
    matches!(format, CF_BITMAP | CF_METAFILEPICT | CF_PALETTE | 0x80..=0x8E | 0x200..=0x3FF)
}

pub(crate) fn save(owner: isize) -> Result<Saved, ClipError> {
    let clip = Open::new(owner)?;
    let mut saved = Saved(vec![]);
    let mut total = 0;
    for format in clip.formats() {
        if format == CF_ENHMETAFILE {
            // SAFETY: the clipboard is open and keeps its own handle. The copy is ours.
            let copy = unsafe {
                GetClipboardData(format)
                    .map(|h| CopyEnhMetaFileW(HENHMETAFILE(h.0), PCWSTR::null()))
            };
            if let Ok(h) = copy {
                if !h.is_invalid() {
                    saved.0.push(Item::Picture(h));
                }
            }
        } else if !is_handle(format) {
            if let Some(bytes) = clip.bytes(format) {
                total += bytes.len();
                if total > MAX_BYTES {
                    return Err(ClipError::TooBig);
                }
                saved.0.push(Item::Bytes(format, bytes));
            }
        }
    }
    Ok(saved)
}

pub(crate) fn restore(owner: isize, saved: &Saved) -> Result<(), ClipError> {
    let clip = Open::new(owner)?;
    clip.empty()?;
    let mut result = Ok(());
    for item in &saved.0 {
        match item {
            Item::Bytes(format, bytes) => result = result.and(clip.put(*format, bytes)),
            Item::Picture(h) => {
                // SAFETY: the clipboard takes over this second copy.
                unsafe {
                    let copy = CopyEnhMetaFileW(*h, PCWSTR::null());
                    if SetClipboardData(CF_ENHMETAFILE, Some(HANDLE(copy.0))).is_err() {
                        let _ = DeleteEnhMetaFile(Some(copy));
                    }
                }
            }
        }
    }
    clip.mark_private();
    result
}

/// Puts text on the clipboard and returns the sequence number that says it is still there.
pub(crate) fn put_text(owner: isize, text: &str) -> Result<u32, ClipError> {
    let clip = Open::new(owner)?;
    clip.empty()?;
    let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    clip.put(CF_UNICODETEXT, &bytes)?;
    clip.mark_private();
    drop(clip);
    Ok(sequence())
}

pub(crate) fn wait_for_change(before: u32) -> bool {
    let start = Instant::now();
    while sequence() == before {
        if start.elapsed() > COPY_TIMEOUT {
            return false;
        }
        sleep(Duration::from_millis(5));
    }
    // Apps empty the clipboard first and fill it right after.
    sleep(Duration::from_millis(20));
    true
}

/// The text the app copied, or `None` when it was not a selection.
pub(crate) fn read_copied(owner: isize) -> Result<Option<String>, ClipError> {
    let clip = Open::new(owner)?;
    let formats = clip.formats();
    if !formats.contains(&CF_UNICODETEXT) {
        return Ok(None);
    }
    // VS Code copies the whole line when nothing is selected, and says so on the side.
    let mark: Vec<u8> =
        "\"isFromEmptySelection\":true".encode_utf16().flat_map(u16::to_le_bytes).collect();
    for &format in &formats {
        let mut name = [0u16; 128];
        // SAFETY: the buffer carries its length.
        let len = unsafe { GetClipboardFormatNameW(format, &mut name) }.max(0) as usize;
        if String::from_utf16_lossy(&name[..len]) == "Chromium Web Custom MIME Data Format" {
            let data = clip.bytes(format).unwrap_or_default();
            if data.windows(mark.len()).any(|w| w == mark) {
                return Ok(None);
            }
        }
    }
    let bytes = clip.bytes(CF_UNICODETEXT).ok_or(ClipError::Failed)?;
    let units: Vec<u16> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&unit| unit != 0)
        .collect();
    let text = String::from_utf16_lossy(&units);
    Ok((!text.is_empty()).then_some(text))
}
