//! Draws check boxes as switches, and radio buttons in the same colors. They stay ordinary ones in
//! every other way, for the keyboard and for screen readers.

use std::mem::{size_of, zeroed};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{COLORREF, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowTextW, SendMessageW, BM_GETCHECK, WM_GETFONT,
};

use crate::theme::{self, Colors};

/// Answers NM_CUSTOMDRAW: the text on the left and the switch on the right, or for a `radio` button
/// the circle on the left
pub fn draw(request: &NMCUSTOMDRAW, radio: bool) -> u32 {
    if request.dwDrawStage != CDDS_PREPAINT {
        return CDRF_DODEFAULT;
    }
    let (control, dc, area) = (request.hdr.hwndFrom, request.hdc, request.rc);
    let is = |state: u32| request.uItemState & state != 0;
    let colors = theme::colors();
    // SAFETY: the control and its device context are valid during this message, and every buffer
    // outlives the call it is passed to
    unsafe {
        let on = SendMessageW(control, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
        let scale = GetDpiForWindow(control) as f32 / 96.0;
        theme::erase(control, dc, &area);

        let (width, height) = if radio { (14.0, 14.0) } else { (40.0, 20.0) };
        let (width, height) = ((width * scale) as i32, (height * scale) as i32);
        let left = if radio { area.left } else { area.right - width };
        let track = RECT {
            left,
            top: (area.top + area.bottom - height) / 2,
            right: left + width,
            bottom: (area.top + area.bottom - height) / 2 + height,
        };
        draw_switch(
            dc,
            &track,
            scale,
            &colors,
            on,
            is(CDIS_HOT),
            is(CDIS_DISABLED),
        );

        let mut text = [0u16; 256];
        let len = GetWindowTextW(control, text.as_mut_ptr(), text.len() as i32);
        let font = SendMessageW(control, WM_GETFONT, 0, 0) as HGDIOBJ;
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(
            dc,
            if is(CDIS_DISABLED) {
                colors.faint
            } else {
                colors.text
            },
        );
        let mut line = if radio {
            RECT {
                left: track.right + (4.0 * scale) as i32,
                ..area
            }
        } else {
            RECT {
                right: track.left - (8.0 * scale) as i32,
                ..area
            }
        };
        let format = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
        DrawTextW(dc, text.as_mut_ptr(), len, &mut line, format);
        SelectObject(dc, old_font);
        if is(CDIS_FOCUS) && is(CDIS_SHOWKEYBOARDCUES) {
            SetTextColor(dc, colors.text);
            DrawFocusRect(dc, &area);
        }
    }
    CDRF_SKIPDEFAULT
}

/// GDI has no smooth curves, so mix the colors here, over what is already there. A square `track`
/// makes a radio button: the knob has nowhere to go, and is not there when off.
unsafe fn draw_switch(
    dc: HDC,
    track: &RECT,
    scale: f32,
    colors: &Colors,
    on: bool,
    hot: bool,
    disabled: bool,
) {
    let (width, height) = (track.right - track.left, track.bottom - track.top);
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = -height; // The first row on top
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bitmap.is_null() {
        return;
    }
    let memory = CreateCompatibleDC(dc);
    let old = SelectObject(memory, bitmap);
    BitBlt(
        memory, 0, 0, width, height, dc, track.left, track.top, SRCCOPY,
    );
    GdiFlush();
    let pixels = std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), (width * height) as usize);

    let strength = if disabled { 0.4 } else { 1.0 };
    let (track_color, knob_color) = if on {
        (colors.accent, colors.on_accent)
    } else {
        (colors.faint, colors.faint)
    };
    let (w, h) = (width as f32, height as f32);
    let radius = h / 2.0;
    let knob_x = if on { w - radius } else { radius };
    let knob_radius = match (width == height, on) {
        (true, true) => 3.0,
        (true, false) => -1.0,
        (false, _) => 6.0,
    };
    let grown = if hot && !disabled { 1.0 } else { 0.0 };
    let knob_radius = (knob_radius + grown) * scale;
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let x = (index as i32 % width) as f32 + 0.5;
        let y = (index as i32 / width) as f32 + 0.5 - radius;
        let past_middle = ((x - w / 2.0).abs() - (w / 2.0 - radius)).max(0.0);
        let from_edge = past_middle.hypot(y) - radius;
        let mut track_cover = covered(from_edge);
        if !on {
            track_cover -= covered(from_edge + scale); // Only the outline
        }
        mix(pixel, track_color, track_cover * strength);
        let knob_cover = covered((x - knob_x).hypot(y) - knob_radius);
        mix(
            pixel,
            knob_color,
            knob_cover * if on { 1.0 } else { strength },
        );
    }
    BitBlt(
        dc, track.left, track.top, width, height, memory, 0, 0, SRCCOPY,
    );
    SelectObject(memory, old);
    DeleteDC(memory);
    DeleteObject(bitmap);
}

/// How much of a pixel is inside a shape whose edge is this far from its middle
fn covered(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

fn mix(pixel: &mut [u8; 4], color: COLORREF, amount: f32) {
    let [red, green, blue, _] = color.to_le_bytes();
    for (old, new) in pixel.iter_mut().zip([blue, green, red]) {
        *old = (*old as f32 + (new as f32 - *old as f32) * amount).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_in_the_order_of_a_bitmap() {
        let mut pixel = [0, 0, 0, 9];
        mix(&mut pixel, 0x00_30_20_10, 1.0); // Blue, green, red
        assert_eq!(pixel, [0x30, 0x20, 0x10, 9]);
        mix(&mut pixel, 0, 0.5);
        assert_eq!(pixel, [0x18, 0x10, 0x08, 9]);
        assert_eq!([covered(-3.0), covered(0.0), covered(3.0)], [1.0, 0.5, 0.0]);
    }
}
