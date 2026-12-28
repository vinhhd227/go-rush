//! A browser with an empty profile of its own, on a page served from here

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationValuePattern, UIA_ValuePatternId,
};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_L, VK_RETURN, VK_TAB};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::input::{ctrl, literal, tap};
use crate::{close, pump, title, wait_for, window_titled, Report, Target};

pub const TITLE: &str = "GoRushBrowserCheck";
/// Shows the focused field in the title: reading it through accessibility would change how the
/// browser behaves
const PAGE: &str = "<!doctype html><meta charset=utf-8><title>GoRushBrowserCheck</title>\
    <textarea style='position:fixed;inset:0;width:100%'></textarea><input maxlength=3>\
    <script>oninput = onfocusin = e => document.title = `GoRushBrowserCheck[${e.target.value}]`</script>";

/// No welcome screens over the page
const FIREFOX_PREFS: &str = r#"
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.preonboarding.enabled", false);
user_pref("termsofuse.bypassNotification", true);
user_pref("datareporting.policy.dataSubmissionPolicyBypassNotification", true);
user_pref("browser.shell.checkDefaultBrowser", false);
"#;

pub fn check(name: &str, delay: Duration, report: &mut Report) -> Result<(), String> {
    let server = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = server.local_addr().map_err(|e| e.to_string())?.port();
    std::thread::spawn(move || serve(server));
    let browser = Browser::open(name, port)?;
    let target = Target::focus(browser.window, delay)?;
    type_all(name, &target, port, report)
}

pub struct Browser {
    pub window: HWND,
    profile: PathBuf,
}

impl Browser {
    /// Shows the page at this port, whose title has to start with `TITLE`
    pub fn open(name: &str, port: u16) -> Result<Self, String> {
        let profile = std::env::temp_dir().join(format!("gorush-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
        let mut command = match name {
            "edge" => {
                let mut edge =
                    Command::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe");
                edge.arg(format!("--user-data-dir={}", profile.display()))
                    .args([
                        "--no-first-run",
                        "--new-window",
                        "--disable-extensions",
                        "--disable-sync",
                    ]);
                edge
            }
            _ => {
                std::fs::write(profile.join("user.js"), FIREFOX_PREFS)
                    .map_err(|e| e.to_string())?;
                let mut firefox = Command::new("firefox.exe");
                firefox.args(["-no-remote", "-profile"]).arg(&profile);
                firefox
            }
        };
        command
            .arg(format!("http://127.0.0.1:{port}/"))
            .spawn()
            .map_err(|error| format!("mở {name}: {error}"))?;
        let window =
            wait_for(|| window_titled(TITLE)).ok_or(format!("không thấy cửa sổ {name}"))?;
        let browser = Self { window, profile };
        pump(Duration::from_secs(4));
        browser.close_dialogs()?;
        Ok(browser)
    }

    /// A new Edge profile greets with a dialog, sometimes late and more than once: close them
    /// until the window has kept the focus for a while
    fn close_dialogs(&self) -> Result<(), String> {
        let mut quiet = 0;
        for _ in 0..30 {
            // SAFETY: no pointers involved
            let foreground = unsafe { GetForegroundWindow() };
            if foreground == self.window {
                quiet += 1;
            } else {
                quiet = 0;
                // Only to a dialog of this browser. The window class doesn't tell: Zalo and other
                // Electron apps have the same.
                if process_of(foreground) == process_of(self.window) {
                    crate::input::send(&tap(VK_ESCAPE));
                } else {
                    // Somebody is using the computer
                    return Err(format!("đang dùng cửa sổ {:?}", title(foreground)));
                }
            }
            if quiet == 5 {
                return Ok(());
            }
            pump(Duration::from_millis(400));
        }
        Err(format!("hộp thoại không đóng được: {:?}", focused_names()))
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        close(self.window);
        pump(Duration::from_secs(3));
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

fn process_of(window: HWND) -> u32 {
    let mut id = 0;
    // SAFETY: the out pointer is a local
    unsafe { GetWindowThreadProcessId(window, &mut id) };
    id
}

/// What is around the focus, to tell which dialog is in the way
pub fn focused_names() -> Vec<String> {
    let read = || -> windows::core::Result<Vec<String>> {
        // SAFETY: plain COM calls on this thread, initialized first
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let walker = automation.ControlViewWalker()?;
            let mut names = Vec::new();
            let mut element = automation.GetFocusedElement()?;
            for _ in 0..8 {
                names.push(String::from_utf16_lossy(&element.CurrentName()?));
                element = walker.GetParentElement(&element)?;
            }
            Ok(names)
        }
    };
    read().unwrap_or_default()
}
fn type_all(name: &str, target: &Target, port: u16, report: &mut Report) -> Result<(), String> {
    let settle = || pump(Duration::from_millis(600));

    target.click_middle()?;
    settle();
    target.type_keys(crate::KEYS)?;
    report.compare(
        &format!("{name}: câu Telex trong trang"),
        &field(target, crate::TEXT),
        crate::TEXT,
    );

    // The field is full once "a" is typed: it refuses anything typed before the Backspace
    target.send(&tap(VK_TAB))?;
    settle();
    target.type_keys("x as")?;
    report.compare(
        &format!("{name}: ô đã đủ số ký tự"),
        &field(target, "x á"),
        "x á",
    );

    // Visit an address by typing it, so that the browser completes "tung" to it from now on
    for _ in 0..2 {
        target.send(&ctrl(VK_L))?;
        settle();
        target.send(&literal(&format!("tunglam.localhost:{port}")))?;
        target.send(&tap(VK_RETURN))?;
        pump(Duration::from_secs(2));
    }
    target.send(&ctrl(VK_L))?;
    settle();
    target.type_keys("tung")?;
    settle();
    // Firefox completes nothing in a new profile
    let completion = if focused_value()? == "tung" {
        "không có gợi ý"
    } else {
        "có gợi ý"
    };
    target.type_keys("f")?;
    settle();
    report.compare(
        &format!("{name}: thanh địa chỉ, {completion}"),
        &focused_value()?,
        "tùng",
    );
    Ok(())
}

/// Slow typing goes on for a while after the last key: gives `expected` time to appear, then
/// a wrong extra change time to spoil it
fn field(target: &Target, expected: &str) -> String {
    let read = || {
        let title = title(target.window);
        let value = title
            .strip_prefix(TITLE)
            .and_then(|rest| rest.strip_prefix('['))
            .and_then(|rest| rest.rsplit_once(']'));
        value.map_or(title.clone(), |(value, _)| value.to_owned())
    };
    let _ = wait_for(|| (read() == expected).then_some(()));
    pump(Duration::from_millis(600));
    read()
}

/// The address bar isn't part of the page
fn focused_value() -> Result<String, String> {
    let read = || -> windows::core::Result<String> {
        // SAFETY: plain COM calls on this thread, initialized first
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let pattern: IUIAutomationValuePattern = automation
                .GetFocusedElement()?
                .GetCurrentPatternAs(UIA_ValuePatternId)?;
            Ok(String::from_utf16_lossy(&pattern.CurrentValue()?))
        }
    };
    wait_for(|| read().ok()).ok_or("không đọc được thanh địa chỉ".to_owned())
}

fn serve(server: TcpListener) {
    for mut stream in server.incoming().flatten() {
        std::thread::spawn(move || {
            let _ = stream.read(&mut [0; 4096]);
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{PAGE}",
                PAGE.len()
            );
        });
    }
}
