//! Changes the settings file while Gõ Rush runs, the way the settings window does

use std::path::Path;
use std::time::Duration;

use gorush_app::{Hotkey, Method, Settings, Shortcut};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::input::{key, tap};
use crate::text_box::TextBox;
use crate::{app_window, pump, Report};

/// As in src/main.rs
const WM_SETTINGS_CHANGED: u32 = WM_APP + 3;

pub fn check(file: &Path, delay: Duration, report: &mut Report) -> Result<(), String> {
    let text_box = TextBox::open(delay)?;
    let target = &text_box.target;

    change(file, |settings| settings.method = Method::Vni)?;
    target.type_keys("Vie65t")?;
    report.compare("đổi sang VNI", &text_box.take_text(), "Việt");

    change(file, |settings| {
        settings.method = Method::Telex;
        settings.shortcuts = vec![Shortcut::new("ko", "không").unwrap()];
    })?;
    target.send(&tap(VK_HOME))?;
    target.type_keys("ko, Ko\n")?;
    report.compare("gõ tắt", &text_box.take_text(), "không, Không\r\n");

    change(file, |settings| settings.hotkey = Hotkey::CtrlShift)?;
    let toggle = [
        key(VK_LCONTROL, 0),
        key(VK_LSHIFT, 0),
        key(VK_LSHIFT, KEYEVENTF_KEYUP),
        key(VK_LCONTROL, KEYEVENTF_KEYUP),
    ];
    target.send(&tap(VK_HOME))?;
    target.send(&toggle)?;
    pump(Duration::from_millis(100));
    target.type_keys("as ")?;
    let saved = Settings::load(file).is_some_and(|settings| !settings.vietnamese);
    target.send(&toggle)?;
    pump(Duration::from_millis(100));
    target.type_keys("as")?;
    report.compare("Ctrl+Shift", &text_box.take_text(), "as á");
    report.compare(
        "nhớ đã tắt tiếng Việt",
        if saved { "đã lưu" } else { "chưa lưu" },
        "đã lưu",
    );

    change(file, |settings| settings.hotkey = Hotkey::AltZ)?;
    let toggle = [
        key(VK_LMENU, 0),
        key(VK_Z, 0),
        key(VK_Z, KEYEVENTF_KEYUP),
        key(VK_LMENU, KEYEVENTF_KEYUP),
    ];
    target.send(&tap(VK_HOME))?;
    target.send(&toggle)?;
    pump(Duration::from_millis(100));
    // Lost if the Alt key had opened the window's menu
    target.type_keys("as ")?;
    target.send(&toggle)?;
    pump(Duration::from_millis(100));
    target.type_keys("as")?;
    report.compare("Alt+Z", &text_box.take_text(), "as á");
    drop(text_box);

    let app = std::env::current_exe().map_err(|error| error.to_string())?;
    let app = app.file_name().unwrap_or_default().to_string_lossy();
    let remembered = Settings::load(file).and_then(|settings| settings.apps.get(&*app).copied());
    report.compare(
        "nhớ lựa chọn của ứng dụng",
        &format!("{remembered:?}"),
        "Some(true)",
    );
    change(file, |settings| {
        settings.apps.insert(app.to_string(), false);
    })?;
    // Coming back to the app
    let text_box = TextBox::open(delay)?;
    text_box.target.type_keys("as")?;
    report.compare("quay lại ứng dụng đã tắt", &text_box.take_text(), "as");
    change(file, |settings| *settings = Settings::default())
}

fn change(file: &Path, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
    Settings::update(file, change)
        .1
        .map_err(|error| error.to_string())?;
    let window = app_window().ok_or("Gõ Rush đã thoát")?;
    // SAFETY: a stale window handle only makes the call fail
    unsafe { PostMessageW(window, WM_SETTINGS_CHANGED, 0, 0) };
    pump(Duration::from_millis(100));
    Ok(())
}
