//! What the settings window asks of Windows and of the typing process

use std::env::current_exe;
use std::ffi::OsString;
use std::io;
use std::mem::{size_of, size_of_val, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HWND};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, PostMessageW, SW_SHOWNORMAL, WM_CLOSE,
};

use crate::{wide, WINDOW_CLASS, WM_SETTINGS_CHANGED};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "GoRush";

pub fn typing_window() -> Option<HWND> {
    // SAFETY: the class name outlives the call
    let window = unsafe { FindWindowW(wide(WINDOW_CLASS).as_ptr(), null()) };
    (!window.is_null()).then_some(window)
}

fn tell_typing_window(message: u32) {
    if let Some(window) = typing_window() {
        // SAFETY: a stale window handle only makes the call fail
        unsafe { PostMessageW(window, message, 0, 0) };
    }
}

pub fn running() -> bool {
    typing_window().is_some()
}

pub fn start() -> io::Result<()> {
    Command::new(current_exe()?).spawn().map(drop)
}

pub fn quit() {
    tell_typing_window(WM_CLOSE);
}

pub fn settings_changed() {
    tell_typing_window(WM_SETTINGS_CHANGED);
}

/// A text value that is the same for every user
pub fn machine_text(key: &str, name: &str) -> Option<String> {
    let mut text = [0u16; 128];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the size passed is the buffer's
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let len = text.iter().position(|&c| c == 0)?;
    (status == 0).then(|| String::from_utf16_lossy(&text[..len]))
}

pub fn machine_number(key: &str, name: &str) -> Option<u32> {
    let mut number = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the size passed is that of the number
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut number).cast(),
            &mut size,
        )
    };
    (status == 0).then_some(number)
}

pub fn starts_with_system() -> bool {
    // SAFETY: the names outlive the call; no data is asked for
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide(RUN_NAME).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    status == 0
}

pub fn set_starts_with_system(on: bool) -> io::Result<()> {
    let (key, name) = (wide(RUN_KEY), wide(RUN_NAME));
    let status = if on {
        let exe = current_exe()?;
        let mut command = vec![b'"' as u16];
        command.extend(exe.as_os_str().encode_wide());
        command.extend([b'"' as u16, 0]);
        // SAFETY: the size passed is that of `command`, terminator included
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                size_of_val(command.as_slice()) as u32,
            )
        }
    } else {
        // SAFETY: the names outlive the call
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) }
    };
    match status {
        0 => Ok(()),
        ERROR_FILE_NOT_FOUND if !on => Ok(()),
        error => Err(io::Error::from_raw_os_error(error as i32)),
    }
}

/// In Notepad: few computers know what to open a .toml file with
pub fn edit_file(path: &Path) -> io::Result<()> {
    Command::new("notepad.exe").arg(path).spawn().map(drop)
}

pub fn open_page(url: &str) {
    // SAFETY: the strings outlive the call
    unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(url).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
}

/// Asks for a table of shortcuts to read
pub fn file_to_open(owner: HWND) -> Option<PathBuf> {
    ask_file(owner, "Chọn bảng gõ tắt", "", |dialog| {
        dialog.Flags |= OFN_FILEMUSTEXIST;
        // SAFETY: `ask_file` keeps everything in it alive
        unsafe { GetOpenFileNameW(dialog) != 0 }
    })
}

/// Asks where to write a table of shortcuts
pub fn file_to_save(owner: HWND) -> Option<PathBuf> {
    ask_file(owner, "Lưu bảng gõ tắt", "ukmacro.txt", |dialog| {
        dialog.Flags |= OFN_OVERWRITEPROMPT;
        // SAFETY: `ask_file` keeps everything in it alive
        unsafe { GetSaveFileNameW(dialog) != 0 }
    })
}

fn ask_file(
    owner: HWND,
    title: &str,
    name: &str,
    ask: impl FnOnce(&mut OPENFILENAMEW) -> bool,
) -> Option<PathBuf> {
    let title = wide(title);
    let filter = wide("Bảng gõ tắt (*.txt)\0*.txt\0Mọi tệp (*.*)\0*.*\0");
    let extension = wide("txt");
    let mut file = vec![0u16; 32 * 1024];
    let name = wide(name);
    file[..name.len()].copy_from_slice(&name);

    // SAFETY: all-zero is a valid OPENFILENAMEW
    let mut dialog: OPENFILENAMEW = unsafe { zeroed() };
    dialog.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = owner;
    dialog.lpstrTitle = title.as_ptr();
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrDefExt = extension.as_ptr();
    dialog.lpstrFile = file.as_mut_ptr();
    dialog.nMaxFile = file.len() as u32;
    dialog.Flags = OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
    ask(&mut dialog).then(|| {
        let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
        OsString::from_wide(&file[..len]).into()
    })
}
