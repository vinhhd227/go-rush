//! Light or dark, and the accent color, as chosen in the settings of Windows. Its classic controls
//! only know light by themselves: some have a dark look to ask for, the others are drawn here.
//! High contrast themes come with system colors that every control follows, so they are left alone.

use std::cell::{Cell, OnceCell};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::wide;

#[derive(Clone, Copy, PartialEq)]
pub struct Colors {
    dark: bool,
    pub accent: COLORREF,
    pub on_accent: COLORREF,
    pub text: COLORREF,
    /// Of disabled controls, and the outline of what is off
    pub faint: COLORREF,
    window: COLORREF,
    page: COLORREF,
    field: COLORREF,
    line: COLORREF,
}

/// From winuser.h
const SS_TYPEMASK: u32 = 0x1f;
const SS_ETCHEDHORZ: u32 = 0x10;
/// What Windows makes of the one above
const SS_ETCHEDFRAME: u32 = 0x12;

/// What `draw` takes over
const GROUP: usize = 1;
const LINE: usize = 2;
const TABS: usize = 3;
const LIST: usize = 4;
const TEXT_BOX: usize = 5;

thread_local! {
    static SYSTEM: OnceCell<Option<UISettings>> = const { OnceCell::new() };
    static COLORS: Cell<Option<Colors>> = const { Cell::new(None) };
}

pub fn colors() -> Colors {
    COLORS.get().unwrap_or_else(|| {
        let colors = read();
        COLORS.set(Some(colors));
        colors
    })
}

fn read() -> Colors {
    // SAFETY: no pointers involved
    let system = |index| unsafe { GetSysColor(index) };
    let plain = Colors {
        dark: false,
        accent: system(COLOR_HIGHLIGHT),
        on_accent: system(COLOR_HIGHLIGHTTEXT),
        text: system(COLOR_WINDOWTEXT),
        faint: system(COLOR_GRAYTEXT),
        window: system(COLOR_3DFACE),
        page: system(COLOR_WINDOW),
        field: system(COLOR_WINDOW),
        line: system(COLOR_3DSHADOW),
    };
    if high_contrast() {
        return plain;
    }
    let chosen = |kind| {
        SYSTEM.with(|cell| {
            let settings = cell.get_or_init(|| UISettings::new().ok()).as_ref()?;
            let color = settings.GetColorValue(kind).ok()?;
            Some(u32::from_le_bytes([color.R, color.G, color.B, 0]))
        })
    };
    if is_dark(chosen(UIColorType::Background)) {
        // The shades that Windows 11 itself uses on dark and on light
        Colors {
            dark: true,
            accent: chosen(UIColorType::AccentLight2).unwrap_or(0xff_c2_4c),
            on_accent: 0,
            text: 0xff_ff_ff,
            faint: 0x9a_9a_9a,
            window: 0x20_20_20,
            page: 0x2b_2b_2b,
            field: 0x38_38_38,
            line: 0x4d_4d_4d,
        }
    } else {
        Colors {
            accent: chosen(UIColorType::AccentDark1).unwrap_or(plain.accent),
            on_accent: 0xff_ff_ff,
            ..plain
        }
    }
}

fn is_dark(background: Option<COLORREF>) -> bool {
    // A file that says "dark" or not can be built in, to test both
    match option_env!("GORUSH_TEST_THEME") {
        Some(file) => std::fs::read_to_string(file).is_ok_and(|theme| theme.trim() == "dark"),
        None => background == Some(0),
    }
}

fn high_contrast() -> bool {
    // SAFETY: the structure has its size set and outlives the call
    unsafe {
        let mut state: HIGHCONTRASTW = zeroed();
        state.cbSize = size_of::<HIGHCONTRASTW>() as u32;
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            state.cbSize,
            (&raw mut state).cast(),
            0,
        ) != 0
            && state.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}

/// Dresses a window and everything on it
pub fn apply(window: HWND) {
    let dark = colors().dark as BOOL;
    // SAFETY: the value outlives the call, and `dress` has the required signature
    unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&raw const dark).cast(),
            size_of::<BOOL>() as u32,
        );
        EnumChildWindows(window, Some(dress), 0);
        RedrawWindow(
            window,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        );
    }
}

/// For the messages of a top-level window that may tell about another theme
pub fn system_changed(window: HWND) {
    let new = read();
    if COLORS.replace(Some(new)) != Some(new) {
        apply(window);
    }
}

unsafe extern "system" fn dress(control: HWND, _: LPARAM) -> BOOL {
    let colors = colors();
    let style = GetWindowLongPtrW(control, GWL_STYLE) as u32;
    let mut class = [0u16; 32];
    let len = GetClassNameW(control, class.as_mut_ptr(), class.len() as i32);
    let class = String::from_utf16_lossy(&class[..len as usize]);
    // Names that Windows doesn't know, such as an older one, leave the control light
    let look = |name: &str| {
        let name = wide(name);
        let name = if colors.dark { name.as_ptr() } else { null() };
        SetWindowTheme(control, name, null());
    };
    let draws = |kind| {
        SetWindowSubclass(control, Some(draw), kind, 0);
    };
    match &*class {
        "Button" if style & BS_TYPEMASK as u32 == BS_GROUPBOX as u32 => draws(GROUP),
        "Button" => look("DarkMode_Explorer"),
        "Edit" if style & ES_MULTILINE as u32 != 0 => {
            look("DarkMode_Explorer");
            draws(TEXT_BOX);
        }
        "Edit" | "ComboBox" => look("DarkMode_CFD"),
        "Static" if matches!(style & SS_TYPEMASK, SS_ETCHEDHORZ | SS_ETCHEDFRAME) => draws(LINE),
        WC_TAB => draws(TABS),
        WC_LIST => {
            look("DarkMode_Explorer");
            draws(LIST);
            SendMessageW(control, LVM_SETBKCOLOR, 0, colors.field as isize);
            SendMessageW(control, LVM_SETTEXTBKCOLOR, 0, colors.field as isize);
            SendMessageW(control, LVM_SETTEXTCOLOR, 0, colors.text as isize);
        }
        "SysHeader32" => look("DarkMode_ItemsView"),
        "msctls_progress32" => look("DarkMode_CopyEngine"),
        // A page
        "#32770" => {
            EnableThemeDialogTexture(
                control,
                if colors.dark {
                    ETDT_DISABLE
                } else {
                    ETDT_ENABLE | ETDT_USETABTEXTURE
                },
            );
        }
        _ => {}
    }
    1
}

const WC_TAB: &str = "SysTabControl32";
const WC_LIST: &str = "SysListView32";

/// What a dialog answers when one of its controls, or itself, asks for its colors. `None` for those
/// Windows has.
pub fn answer(dialog: HWND, msg: u32, wparam: WPARAM) -> Option<isize> {
    let colors = colors();
    let field = matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX);
    let asked = field || matches!(msg, WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN);
    if !asked || !colors.dark {
        return None;
    }
    // SAFETY: with these messages wparam is a device context, valid while they are handled
    unsafe {
        let back = if field {
            colors.field
        } else {
            behind(dialog, &colors)
        };
        let dc = wparam as HDC;
        SetTextColor(dc, colors.text);
        SetBkColor(dc, back);
        Some(brush(dc, back) as isize)
    }
}

/// The background of a control that is drawn in full
///
/// # Safety
/// The device context must be valid.
pub unsafe fn erase(control: HWND, dc: HDC, area: &RECT) {
    let colors = colors();
    if colors.dark {
        FillRect(dc, area, brush(dc, behind(GetParent(control), &colors)));
    } else {
        DrawThemeParentBackground(control, dc, area);
    }
}

/// The one brush of a device context, which needs no deleting
unsafe fn brush(dc: HDC, color: COLORREF) -> HBRUSH {
    SetDCBrushColor(dc, color);
    GetStockObject(DC_BRUSH)
}

unsafe fn behind(dialog: HWND, colors: &Colors) -> COLORREF {
    if GetWindowLongPtrW(dialog, GWL_STYLE) as u32 & WS_CHILD != 0 {
        colors.page
    } else {
        colors.window
    }
}

unsafe extern "system" fn draw(
    control: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    kind: usize,
    _: usize,
) -> LRESULT {
    let colors = colors();
    if !colors.dark {
        return DefSubclassProc(control, msg, wparam, lparam);
    }
    match (msg, kind) {
        (WM_NOTIFY, LIST) => {
            // The names of the columns stay black otherwise
            let request = &*(lparam as *const NMCUSTOMDRAW);
            if request.hdr.code == NM_CUSTOMDRAW {
                return match request.dwDrawStage {
                    CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW as isize,
                    CDDS_ITEMPREPAINT => {
                        SetTextColor(request.hdc, colors.text);
                        CDRF_DODEFAULT as isize
                    }
                    _ => CDRF_DODEFAULT as isize,
                };
            }
        }
        // These are all border, which Windows only draws in light colors
        (WM_NCPAINT, LINE | TEXT_BOX) => {
            if kind == TEXT_BOX {
                DefSubclassProc(control, msg, wparam, lparam); // The scroll bar
            }
            let mut area: RECT = zeroed();
            GetWindowRect(control, &mut area);
            OffsetRect(&mut area, -area.left, -area.top);
            let dc = GetWindowDC(control);
            let back = behind(GetParent(control), &colors);
            if kind == LINE {
                FillRect(dc, &area, brush(dc, back));
                area.bottom = area.top + 1;
                FillRect(dc, &area, brush(dc, colors.line));
            } else {
                FrameRect(dc, &area, brush(dc, colors.line));
                InflateRect(&mut area, -1, -1);
                FrameRect(dc, &area, brush(dc, back));
            }
            ReleaseDC(control, dc);
            return 0;
        }
        (WM_ERASEBKGND, GROUP | LINE | TABS) => return 1,
        (WM_PAINT, GROUP | TABS) => {
            let mut paint: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(control, &mut paint);
            let mut area: RECT = zeroed();
            GetClientRect(control, &mut area);
            let old_font = SelectObject(dc, SendMessageW(control, WM_GETFONT, 0, 0) as HGDIOBJ);
            SetTextColor(dc, colors.text);
            if kind == GROUP {
                draw_group(control, dc, area, &colors);
            } else {
                draw_tabs(control, dc, area, &colors);
            }
            SelectObject(dc, old_font);
            EndPaint(control, &paint);
            return 0;
        }
        _ => {}
    }
    DefSubclassProc(control, msg, wparam, lparam)
}

unsafe fn draw_group(control: HWND, dc: HDC, area: RECT, colors: &Colors) {
    let mut name = [0u16; 128];
    let len = GetWindowTextW(control, name.as_mut_ptr(), name.len() as i32);
    let mut line = area;
    let format = DT_SINGLELINE | DT_NOPREFIX;
    DrawTextW(dc, name.as_mut_ptr(), len, &mut line, format | DT_CALCRECT);
    let frame = RECT {
        top: area.top + line.bottom / 2,
        ..area
    };
    FrameRect(dc, &frame, brush(dc, colors.line));
    let indent = line.bottom / 2;
    OffsetRect(&mut line, indent, 0);
    SetBkColor(dc, behind(GetParent(control), colors));
    DrawTextW(dc, name.as_mut_ptr(), len, &mut line, format);
}

unsafe fn draw_tabs(control: HWND, dc: HDC, area: RECT, colors: &Colors) {
    let scale = |size: i32| size * GetDpiForWindow(control) as i32 / 96;
    let tab_area = |index: usize| {
        let mut tab: RECT = zeroed();
        SendMessageW(control, TCM_GETITEMRECT, index, &raw mut tab as isize);
        tab
    };
    let chosen = SendMessageW(control, TCM_GETCURSEL, 0, 0) as usize;
    FillRect(dc, &area, brush(dc, colors.window));
    let page = RECT {
        top: tab_area(chosen).bottom,
        ..area
    };
    FillRect(dc, &page, brush(dc, colors.page));
    FrameRect(dc, &page, brush(dc, colors.line));

    SetBkMode(dc, TRANSPARENT as _);
    for index in 0..SendMessageW(control, TCM_GETITEMCOUNT, 0, 0) as usize {
        let mut tab = tab_area(index);
        if index == chosen {
            tab.top -= scale(2);
            tab.bottom += 1; // Over the line above the page
            FillRect(dc, &tab, brush(dc, colors.line));
            let inside = RECT {
                left: tab.left + 1,
                right: tab.right - 1,
                ..tab
            };
            FillRect(dc, &inside, brush(dc, colors.page));
            let mark = RECT {
                bottom: tab.top + scale(2),
                ..tab
            };
            FillRect(dc, &mark, brush(dc, colors.accent));
        }
        let mut name = [0u16; 64];
        let mut item: TCITEMW = zeroed();
        item.mask = TCIF_TEXT;
        item.pszText = name.as_mut_ptr();
        item.cchTextMax = name.len() as i32;
        SendMessageW(control, TCM_GETITEMW, index, &raw mut item as isize);
        let format = DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX;
        DrawTextW(dc, name.as_mut_ptr(), -1, &mut tab, format);
        let cues = SendMessageW(control, WM_QUERYUISTATE, 0, 0) as u32;
        if index == chosen && GetFocus() == control && cues & UISF_HIDEFOCUS == 0 {
            InflateRect(&mut tab, -scale(3), -scale(3));
            DrawFocusRect(dc, &tab);
        }
    }
}
