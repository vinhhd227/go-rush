//! Sends keys and clicks the way a keyboard and mouse would

use std::mem::size_of;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub fn key(vk: u16, flags: u32) -> INPUT {
    // SAFETY: no pointers involved
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    keyboard(vk, scan, flags)
}

fn keyboard(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub fn tap(vk: u16) -> [INPUT; 2] {
    [key(vk, 0), key(vk, KEYEVENTF_KEYUP)]
}

pub fn ctrl(vk: u16) -> [INPUT; 4] {
    let [down, up] = tap(vk);
    [
        key(VK_CONTROL, 0),
        down,
        up,
        key(VK_CONTROL, KEYEVENTF_KEYUP),
    ]
}

/// The key that types `c` on the current layout, with Shift if needed
pub fn character(c: char) -> Vec<INPUT> {
    let c = if c == '\n' { '\r' } else { c };
    // SAFETY: no pointers involved
    let scan = unsafe { VkKeyScanW(c as u16) } as u16;
    let mut inputs = tap(scan & 0xFF).to_vec();
    if scan & 0x100 != 0 {
        inputs.insert(0, key(VK_SHIFT, 0));
        inputs.push(key(VK_SHIFT, KEYEVENTF_KEYUP));
    }
    inputs
}

/// Text no input method changes
pub fn literal(text: &str) -> Vec<INPUT> {
    text.encode_utf16()
        .flat_map(|unit| [0, KEYEVENTF_KEYUP].map(|up| keyboard(0, unit, KEYEVENTF_UNICODE | up)))
        .collect()
}

pub fn click() -> [INPUT; 2] {
    [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP].map(|flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    })
}

pub fn send(inputs: &[INPUT]) {
    // SAFETY: the pointer and count describe `inputs`
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
}
