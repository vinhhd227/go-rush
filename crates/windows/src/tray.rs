//! Notification area icon and its menu

use std::mem::{size_of, zeroed};
use std::ptr::null;

use gorush_app::{Method, Settings};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::{wide, WM_TRAY};

const ICON_VIETNAMESE: u16 = 2;
const ICON_ENGLISH: u16 = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Toggle = 1,
    Telex,
    Vni,
    Settings,
    Update,
    Quit,
}

pub struct Tray {
    window: HWND,
    vietnamese: HICON,
    english: HICON,
}

impl Tray {
    pub fn new(window: HWND) -> Self {
        Self {
            window,
            vietnamese: load_icon(ICON_VIETNAMESE),
            english: load_icon(ICON_ENGLISH),
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        // SAFETY: all-zero is a valid NOTIFYICONDATAW
        let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.window;
        data.uID = 1;
        data
    }

    /// Shows the icon, or updates the one already there. Fails while there is no taskbar yet.
    pub fn show(&self, settings: &Settings) -> bool {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = if settings.vietnamese {
            self.vietnamese
        } else {
            self.english
        };
        let mode = if settings.vietnamese {
            format!("Tiếng Việt ({})", settings.method.name())
        } else {
            "Tiếng Anh".to_owned()
        };
        let tip = wide(&format!(
            "Gõ Rush - {mode}\nNhấn để chuyển · {}",
            settings.hotkey.name()
        ));
        data.szTip[..tip.len()].copy_from_slice(&tip);
        // SAFETY: `data` is filled in and outlives the calls
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &data) != 0 || Shell_NotifyIconW(NIM_ADD, &data) != 0
        }
    }

    pub fn menu(&self, settings: &Settings) -> Option<Command> {
        let check = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
        // SAFETY: the menu is created, used and destroyed here; the strings outlive the calls
        let chosen = unsafe {
            let menu = CreatePopupMenu();
            let add = |flags: u32, command: Command, label: &str| {
                AppendMenuW(
                    menu,
                    MF_STRING | flags,
                    command as usize,
                    wide(label).as_ptr(),
                );
            };
            let separator = || {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            };
            add(
                check(settings.vietnamese),
                Command::Toggle,
                &format!("Gõ tiếng Việt\t{}", settings.hotkey.name()),
            );
            separator();
            add(
                check(settings.method == Method::Telex),
                Command::Telex,
                "Telex",
            );
            add(check(settings.method == Method::Vni), Command::Vni, "VNI");
            separator();
            add(0, Command::Settings, "Cài đặt…");
            add(0, Command::Update, "Kiểm tra bản mới…");
            add(0, Command::Quit, "Thoát");

            let mut at: POINT = zeroed();
            GetCursorPos(&mut at);
            // Otherwise the menu stays open when the user clicks elsewhere
            SetForegroundWindow(self.window);
            let chosen = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN,
                at.x,
                at.y,
                0,
                self.window,
                null(),
            );
            DestroyMenu(menu);
            chosen
        };
        [
            Command::Toggle,
            Command::Telex,
            Command::Vni,
            Command::Settings,
            Command::Update,
            Command::Quit,
        ]
        .into_iter()
        .find(|&command| command as i32 == chosen)
    }

    pub fn remove(&self) {
        // SAFETY: removes the icon added by `show`; fails harmlessly if there is none
        unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data()) };
    }
}

fn load_icon(id: u16) -> HICON {
    // SAFETY: a resource id in place of the name, as MAKEINTRESOURCE does
    let icon = unsafe {
        let size = GetSystemMetrics(SM_CXSMICON);
        LoadImageW(
            GetModuleHandleW(null()),
            id as usize as *const u16,
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        )
    };
    debug_assert!(!icon.is_null());
    icon
}
