//! How the app in the foreground wants its text

use std::mem::{size_of, zeroed};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Waits between the parts of a replacement, for apps that lose or reorder parts of a burst
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pace {
    pub backspace: Duration,
    pub before_text: Duration,
    pub character: Duration,
}

impl Pace {
    const fn millis(backspace: u64, before_text: u64, character: u64) -> Self {
        Self {
            backspace: Duration::from_millis(backspace),
            before_text: Duration::from_millis(before_text),
            character: Duration::from_millis(character),
        }
    }

    pub fn is_burst(self) -> bool {
        self == Self::default()
    }
}

/// Where the app completes what is typed and keeps the completion selected, so that the first
/// Backspace only removes that: "tungf" gives "tuùng"
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Completes {
    #[default]
    Nowhere,
    /// The address bar of a browser
    OutsidePages,
    /// The cells of a spreadsheet, from those above
    Everywhere,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub pace: Pace,
    pub completes: Completes,
}

/// They read keys once per frame
const TERMINAL: Pace = Pace::millis(8, 25, 8);
/// Shells take a whole burst, but programs that read keys themselves (OpenCode, Claude Code) would
/// get the Backspaces and the text in one read, and may take that for a paste. With 4, 12, 4 a
/// program that needs 16 ms to redraw still got them apart every time, with every core busy too.
const WINDOWS_TERMINAL: Pace = Pace::millis(4, 16, 4);
/// Pages with their own editor handle each key in JavaScript
const WEB: Pace = Pace::millis(3, 8, 3);

const TERMINALS: &[&str] = &[
    "openconsole.exe",
    "conhost.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "warp.exe",
    "wezterm-gui.exe",
    "alacritty.exe",
    "rio.exe",
    "mintty.exe",
    "conemu.exe",
    "conemu64.exe",
    "tabby.exe",
    "hyper.exe",
    "termius.exe",
    // Editors with a built-in terminal
    "code.exe",
    "code - insiders.exe",
    "cursor.exe",
    "windsurf.exe",
    "antigravity.exe",
    "antigravity ide.exe",
    "zed.exe",
];

const CHROMIUM: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "chromium.exe",
    "thorium.exe",
    "arc.exe",
    "comet.exe",
];

const FIREFOX: &[&str] = &[
    "firefox.exe",
    "librewolf.exe",
    "waterfox.exe",
    "floorp.exe",
    "zen.exe",
];

/// `path`: the app's exe. `window_class`: its main window. `focus_class`: the window inside it
/// that has the keyboard focus.
fn style_of(path: &str, window_class: &str, focus_class: &str) -> Style {
    let path = path.to_lowercase();
    let exe = path.rsplit('\\').next().unwrap_or_default();
    // Cốc Cốc and Yandex share this name with unrelated apps
    let named_browser =
        exe == "browser.exe" && (path.contains("\\coccoc\\") || path.contains("\\yandex\\"));

    if exe == "windowsterminal.exe" {
        Style {
            pace: WINDOWS_TERMINAL,
            ..Default::default()
        }
    } else if TERMINALS.contains(&exe) {
        Style {
            pace: TERMINAL,
            ..Default::default()
        }
    } else if CHROMIUM.contains(&exe) || FIREFOX.contains(&exe) || named_browser {
        Style {
            pace: WEB,
            completes: Completes::OutsidePages,
        }
    } else if exe == "excel.exe" {
        Style {
            pace: WEB,
            completes: Completes::Everywhere,
        }
    } else if window_class.starts_with("Chrome_") || focus_class.starts_with("Chrome_") {
        // Electron (Zalo, Slack, Discord...) and WebView2
        Style {
            pace: WEB,
            ..Default::default()
        }
    } else {
        Style::default()
    }
}

/// The exe of the app in the foreground, if the user can be typing there
pub enum Foreground {
    App(String),
    /// The taskbar, on the way to our tray icon for example: still about the app before it
    Taskbar,
    /// Our own settings, or an app that won't tell
    Unknown,
}

pub fn foreground_app() -> Foreground {
    // SAFETY: no pointers involved
    let window = unsafe { GetForegroundWindow() };
    app_of(&exe_path(window), &class_name(window))
}

fn app_of(path: &str, window_class: &str) -> Foreground {
    let exe = path.rsplit('\\').next().unwrap_or_default();
    match (exe.to_lowercase().as_str(), window_class) {
        ("" | "gorush.exe", _) => Foreground::Unknown,
        ("explorer.exe", class) if !matches!(class, "CabinetWClass" | "Progman" | "WorkerW") => {
            Foreground::Taskbar
        }
        _ => Foreground::App(exe.to_owned()),
    }
}

pub fn foreground_style() -> Style {
    // SAFETY: no pointers involved
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return Style::default();
    }
    let style = style_of(
        &exe_path(window),
        &class_name(window),
        &class_name(focused_window(window)),
    );
    #[cfg(feature = "tune")]
    let style = Style {
        pace: tuned_pace().unwrap_or(style.pace),
        ..style
    };
    style
}

/// Three numbers of milliseconds, read again every time so that a test can change them
#[cfg(feature = "tune")]
fn tuned_pace() -> Option<Pace> {
    let file = std::fs::read_to_string(std::env::var_os("GORUSH_TEST_PACE")?).ok()?;
    let mut waits = file.split_whitespace().filter_map(|n| n.parse().ok());
    Some(Pace::millis(waits.next()?, waits.next()?, waits.next()?))
}

/// Whether Alt shows letters to press one after the other: Alt, E, S, V
pub fn has_key_tips() -> bool {
    const OFFICE: &[&str] = &[
        "excel.exe",
        "winword.exe",
        "powerpnt.exe",
        "outlook.exe",
        "onenote.exe",
        "msaccess.exe",
        "visio.exe",
    ];
    // SAFETY: no pointers involved
    let path = exe_path(unsafe { GetForegroundWindow() }).to_lowercase();
    OFFICE.contains(&path.rsplit('\\').next().unwrap_or_default())
}

fn focused_window(window: HWND) -> HWND {
    // SAFETY: `info` has its size set as required and outlives the call
    unsafe {
        let mut info: GUITHREADINFO = zeroed();
        info.cbSize = size_of::<GUITHREADINFO>() as u32;
        let thread = GetWindowThreadProcessId(window, std::ptr::null_mut());
        GetGUIThreadInfo(thread, &mut info);
        info.hwndFocus
    }
}

fn class_name(window: HWND) -> String {
    let mut name = [0u16; 256];
    // SAFETY: the length passed is the buffer's; a null window only makes the call fail
    let len = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..len as usize])
}

fn exe_path(window: HWND) -> String {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: `len` starts as the buffer's length, and the process handle is closed once
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return String::new();
        }
        if QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) == 0 {
            len = 0;
        }
        CloseHandle(process);
    }
    String::from_utf16_lossy(&path[..len as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDGE: &str = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
    const COCCOC: &str = r"C:\Program Files\CocCoc\Browser\Application\browser.exe";
    const FRAME: &str = "Chrome_WidgetWin_1";

    #[test]
    fn ordinary_apps_get_one_burst() {
        let style = style_of(r"C:\Windows\notepad.exe", "Notepad", "RichEditD2DPT");
        assert_eq!(style, Style::default());
        assert!(style.pace.is_burst());
        assert_eq!(style_of("", "", ""), Style::default());
    }

    #[test]
    fn terminals_are_the_slowest() {
        let pace = |path| style_of(path, FRAME, FRAME).pace;
        assert_eq!(pace(r"C:\x\Code.exe"), TERMINAL);
        let windows_terminal = r"C:\Program Files\WindowsApps\x\WindowsTerminal.exe";
        assert_eq!(pace(windows_terminal), WINDOWS_TERMINAL);
    }

    #[test]
    fn browsers_have_an_address_bar_and_electron_apps_do_not() {
        let style = |path| style_of(path, FRAME, FRAME);
        for path in [EDGE, r"C:\x\firefox.exe", COCCOC] {
            assert_eq!(style(path).pace, WEB);
            assert_eq!(style(path).completes, Completes::OutsidePages);
        }
        let zalo = style(r"C:\x\Zalo.exe");
        assert_eq!(zalo.pace, WEB);
        assert_eq!(zalo.completes, Completes::Nowhere);
    }

    #[test]
    fn excel_completes_in_every_cell() {
        let style = style_of(r"C:\x\EXCEL.EXE", "XLMAIN", "EXCEL7");
        assert_eq!(style.completes, Completes::Everywhere);
        // The placeholder is not part of a burst
        assert!(!style.pace.is_burst());
    }

    #[test]
    fn the_taskbar_and_our_own_windows_are_no_apps() {
        let app = |path, class| match app_of(path, class) {
            Foreground::App(name) => name,
            Foreground::Taskbar => "taskbar".to_owned(),
            Foreground::Unknown => "unknown".to_owned(),
        };
        const EXPLORER: &str = r"C:\Windows\explorer.exe";
        assert_eq!(app(r"C:\x\Zalo.exe", FRAME), "Zalo.exe");
        assert_eq!(app(EXPLORER, "CabinetWClass"), "explorer.exe");
        assert_eq!(app(EXPLORER, "Shell_TrayWnd"), "taskbar");
        assert_eq!(app(EXPLORER, "XamlExplorerHostIslandWindow"), "taskbar");
        assert_eq!(app(r"C:\x\GoRush.exe", "Window Class"), "unknown");
        assert_eq!(app("", ""), "unknown");
    }

    #[test]
    fn browser_exe_needs_a_known_folder() {
        assert_eq!(style_of(r"C:\x\browser.exe", "Qt", "Qt"), Style::default());
    }
}
