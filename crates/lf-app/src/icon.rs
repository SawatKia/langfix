//! The tray icon, drawn in code: ก on a rounded square, blue when on and grey when off.

use windows::core::{w, Result};
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

const SIZE: i32 = 32;
const RADIUS: i32 = 7;

/// COLORREF is 0x00BBGGRR.
const ON: COLORREF = COLORREF(0x00E0_7A2A);
const OFF: COLORREF = COLORREF(0x0088_8888);
const WHITE: COLORREF = COLORREF(0x00FF_FFFF);

/// Whether a pixel is outside the rounded corners.
fn outside(x: i32, y: i32) -> bool {
    let from_edge = |v: i32| (RADIUS - v).max(v - (SIZE - 1 - RADIUS)).max(0);
    let (dx, dy) = (from_edge(x), from_edge(y));
    dx * dx + dy * dy > RADIUS * RADIUS
}

pub fn draw(on: bool) -> Result<HICON> {
    // SAFETY: every GDI object made here is released here. `bits` points at SIZE * SIZE pixels
    // that live as long as `color`, and is only used after GdiFlush.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIZE,
                biHeight: -SIZE,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let old_bitmap = SelectObject(dc, color.into());

        let mut rect = RECT { left: 0, top: 0, right: SIZE, bottom: SIZE };
        let brush = CreateSolidBrush(if on { ON } else { OFF });
        FillRect(dc, &rect, brush);
        let font = CreateFontW(
            26,
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Leelawadee UI"),
        );
        let old_font = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, WHITE);
        let mut text: Vec<u16> = "ก".encode_utf16().collect();
        DrawTextW(dc, &mut text, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP);
        let _ = GdiFlush();

        // GDI leaves alpha at zero.
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (SIZE * SIZE) as usize);
        for (i, p) in pixels.iter_mut().enumerate() {
            let i = i as i32;
            *p = if outside(i % SIZE, i / SIZE) { 0 } else { *p | 0xFF00_0000 };
        }

        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(brush.into());
        let mask = CreateBitmap(SIZE, SIZE, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            hbmColor: color,
            hbmMask: mask,
            ..Default::default()
        });
        let _ = DeleteObject(mask.into());
        let _ = DeleteObject(color.into());
        let _ = DeleteDC(dc);
        icon
    }
}
