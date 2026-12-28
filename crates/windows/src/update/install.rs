//! Puts a downloaded version in the place of the running one

use std::env::current_exe;
use std::ffi::OsString;
use std::mem::zeroed;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null;
use std::{fs, io};

use gorush_app::update::Update;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject, CREATE_NO_WINDOW,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
};

use super::net;
use crate::{settings, wide, WINDOW_CLASS};

const EXE: &str = "GoRush.exe";

/// Downloads and unpacks, without touching the installed version. Returns the new exe.
pub fn download(update: &Update, progress: impl Fn(u32)) -> io::Result<PathBuf> {
    let zip = net::get(&update.url, progress)?;
    if net::sha256(&zip)? != update.sha256 {
        return Err(io::Error::other("tệp tải về không đúng bản gốc"));
    }
    let folder = std::env::temp_dir().join(format!("GoRush-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir(&folder)?;
    fs::write(folder.join("GoRush.zip"), zip)?;
    // Part of Windows since 10 version 1803
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let unpacked = Command::new(Path::new(&windows).join(r"System32\tar.exe"))
        .args(["-xf", "GoRush.zip", EXE])
        .current_dir(&folder)
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    let exe = folder.join(EXE);
    if !unpacked.success() || !fs::read(&exe)?.starts_with(b"MZ") {
        return Err(io::Error::other("không giải nén được bản mới"));
    }
    Ok(exe)
}

/// Replaces this exe and starts the new one if the old one was typing. A running exe can't be
/// overwritten, but it can be renamed.
pub fn install(new: &Path) -> io::Result<()> {
    let exe = current_exe()?;
    // Asked before renaming, which would change the answer
    let typing = typing_process(&exe);
    let (staged, old) = (exe.with_extension("new.exe"), old_exe(&exe));
    // First onto the same drive: from there on nothing is copied, so nothing can stop halfway
    fs::copy(new, &staged)?;
    let _ = fs::remove_file(&old);
    let replaced = fs::rename(&exe, &old).and_then(|()| {
        fs::rename(&staged, &exe).inspect_err(|_| {
            let _ = fs::rename(&old, &exe);
        })
    });
    if replaced.is_err() {
        let _ = fs::remove_file(&staged);
        return replaced;
    }
    if let Some(folder) = new.parent() {
        let _ = fs::remove_dir_all(folder);
    }
    settings::close_open_window();
    if let Some((window, process)) = typing {
        if !stop(window, process) {
            return Err(io::Error::other(
                "đã cài bản mới, nhưng bản cũ chưa thoát. Hãy thoát Gõ Rush ở khay rồi mở lại",
            ));
        }
        Command::new(&exe).spawn()?;
    }
    Ok(())
}

/// Left by the last update, which was still running from it
pub fn remove_old() {
    if let Ok(exe) = current_exe() {
        let _ = fs::remove_file(old_exe(&exe));
    }
}

fn old_exe(exe: &Path) -> PathBuf {
    exe.with_extension("old.exe")
}

/// WinGet keeps track of what it installed, so only WinGet may replace it
pub fn belongs_to_winget() -> bool {
    current_exe().is_ok_and(|exe| in_winget_folder(&exe))
}

fn in_winget_folder(exe: &Path) -> bool {
    let path = exe.to_string_lossy().to_lowercase();
    path.contains(r"\winget\packages\")
}

/// The window and the id of the typing process, if that is this very exe and not another copy
fn typing_process(exe: &Path) -> Option<(HWND, u32)> {
    // SAFETY: the class name and the buffers outlive the calls; the handle is closed once
    unsafe {
        let window = FindWindowW(wide(WINDOW_CLASS).as_ptr(), null());
        let mut id = 0;
        if window.is_null() || GetWindowThreadProcessId(window, &mut id) == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return None;
        }
        let mut path: [u16; 1024] = zeroed();
        let mut len = path.len() as u32;
        let known = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0;
        CloseHandle(process);
        let path = PathBuf::from(OsString::from_wide(&path[..len as usize]));
        let same = known && fs::canonicalize(path).ok()? == fs::canonicalize(exe).ok()?;
        same.then_some((window, id))
    }
}

/// The new version refuses to start as long as the old one is there
fn stop(window: HWND, process: u32) -> bool {
    // SAFETY: a stale window handle only makes the call fail; the process handle is closed once
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, process);
        if process.is_null() {
            return true; // Gone already
        }
        PostMessageW(window, WM_CLOSE, 0, 0);
        let stopped = WaitForSingleObject(process, 10_000) == WAIT_OBJECT_0;
        CloseHandle(process);
        stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_winget_installed() {
        let path =
            r"C:\Users\x\AppData\Local\Microsoft\WinGet\Packages\vinhhd227.GoRush_y\GoRush.exe";
        assert!(in_winget_folder(Path::new(path)));
        assert!(!in_winget_folder(Path::new(r"D:\winget\GoRush.exe")));
    }
}
