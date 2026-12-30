//! Other Vietnamese input methods that hook the keyboard too

use std::mem::{size_of, zeroed};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;

fn name_of(exe: &str) -> Option<&'static str> {
    match exe.to_ascii_lowercase().as_str() {
        "gonhanh.exe" => Some("Gõ Nhanh"),
        "unikey.exe" | "unikeynt.exe" => Some("UniKey"),
        "evkey.exe" | "evkey32.exe" | "evkey64.exe" => Some("EVKey"),
        "openkey.exe" | "openkey32.exe" | "openkey64.exe" => Some("OpenKey"),
        "gotiengviet.exe" => Some("GoTiengViet"),
        "vkey.exe" | "vkeyclassic.exe" => Some("VKey"),
        "funput.exe" => Some("Funput"),
        "ngosen-tray.exe" => Some("Ngó Sen"),
        _ => None,
    }
}

pub fn running() -> Vec<&'static str> {
    let mut found = Vec::new();
    // SAFETY: `entry` has its size set as required, and the snapshot is closed once
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let end = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            if let Some(name) = name_of(&String::from_utf16_lossy(&entry.szExeFile[..end])) {
                if !found.contains(&name) {
                    found.push(name);
                }
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    found
}
