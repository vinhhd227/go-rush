//! A plain Windows text box of our own

use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::input::{click, ctrl, tap};
use crate::{pump, wide, Report, Target};

enum Step {
    Type(&'static str),
    CapsLock,
    ToggleHotkey,
    /// Click before the first character
    ClickAtStart,
}
use Step::*;

const CASES: &[(&str, &[Step], &str)] = &[
    ("câu Telex", &[Type(crate::KEYS)], crate::TEXT),
    ("dấu câu ngắt từ", &[Type("xin,chaof")], "xin,chào"),
    ("trả lại tiếng Anh, dấu phẩy", &[Type("expect,")], "expect,"),
    (
        "trả lại tiếng Anh, Enter",
        &[Type("expect\nas")],
        "expect\r\ná",
    ),
    ("chữ hoa", &[Type("DDAATS Nuwowcs")], "ĐẤT Nước"),
    ("Caps Lock", &[CapsLock, Type("as AS"), CapsLock], "Á á"),
    (
        "xóa lùi",
        &[Type("vieetj\u{8}\u{8}eetj hoa \u{8}f")],
        "việt hoà",
    ),
    (
        "nhấp chuột bắt đầu từ mới",
        &[Type("a"), ClickAtStart, Type("s")],
        "sa",
    ),
    (
        "Ctrl+Space",
        &[ToggleHotkey, Type("as "), ToggleHotkey, Type("as")],
        "as á",
    ),
];

pub fn check(delay: Duration, report: &mut Report) -> Result<(), String> {
    let text_box = TextBox::open(delay)?;
    let target = &text_box.target;
    for (name, steps, expected) in CASES {
        // Clearing the box tells Gõ Rush nothing, so end the previous word with a key
        target.send(&tap(VK_HOME))?;
        for step in *steps {
            match step {
                Type(keys) => target.type_keys(keys)?,
                CapsLock => target.send(&tap(VK_CAPITAL))?,
                ToggleHotkey => {
                    target.send(&ctrl(VK_SPACE))?;
                    pump(Duration::from_millis(50));
                }
                ClickAtStart => text_box.click_at_start()?,
            }
        }
        report.compare(name, &text_box.take_text(), expected);
    }
    Ok(())
}

pub struct TextBox {
    pub target: Target,
    edit: HWND,
}

impl TextBox {
    pub fn open(delay: Duration) -> Result<Self, String> {
        let (window, edit) = open();
        let target = Target::focus(window, delay)?;
        // SAFETY: no pointers involved
        unsafe { SetFocus(edit) };
        Ok(Self { target, edit })
    }

    fn click_at_start(&self) -> Result<(), String> {
        // SAFETY: the points outlive the calls
        unsafe {
            let mut before: POINT = zeroed();
            GetCursorPos(&mut before);
            let mut at = POINT { x: 1, y: 5 };
            ClientToScreen(self.edit, &mut at);
            SetCursorPos(at.x, at.y);
            let clicked = self.target.send(&click());
            pump(Duration::from_millis(50));
            SetCursorPos(before.x, before.y);
            clicked
        }
    }

    /// And empties the box
    pub fn take_text(&self) -> String {
        pump(Duration::from_millis(100));
        let mut buffer = [0u16; 1024];
        // SAFETY: the length passed is the buffer's, and the string outlives the call
        let len = unsafe {
            let len = GetWindowTextW(self.edit, buffer.as_mut_ptr(), buffer.len() as i32);
            SetWindowTextW(self.edit, wide("").as_ptr());
            len
        };
        String::from_utf16_lossy(&buffer[..len as usize])
    }
}

impl Drop for TextBox {
    fn drop(&mut self) {
        // SAFETY: our own window
        unsafe { DestroyWindow(self.target.window) };
    }
}

fn open() -> (HWND, HWND) {
    // SAFETY: every string outlives the call it is passed to
    unsafe {
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            wide("STATIC").as_ptr(),
            wide("Gõ Rush: đang kiểm tra, đừng chạm bàn phím").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            200,
            200,
            760,
            200,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        let edit = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE | (ES_MULTILINE | ES_WANTRETURN) as u32,
            0,
            0,
            740,
            150,
            window,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        (window, edit)
    }
}
