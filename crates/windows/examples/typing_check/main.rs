//! Types into real apps through a running GoRush.exe and checks what comes out.
//!
//!     cargo build --release -p gorush-windows
//!     cargo run --release -p gorush-windows --example typing_check -- target/release/GoRush.exe
//!
//! Then optionally: `box`, `options`, `terminal`, `edge`, `firefox` (default `box`), and the milliseconds
//! between keys (default 5).
//!
//! `tune-terminal`, `tune-edge` and `tune-firefox` count what survives with shorter and shorter
//! waits; `tune-terminal:Bash` or `tune-edge:monaco` tries only that one. They need a GoRush.exe
//! built with `--features tune`.
//!
//! Exit other Vietnamese input methods first: they would change the text too, most visibly in the
//! Ctrl+Space case.
//!
//! Takes the keyboard focus and moves the mouse for a while. Stops as soon as the window under
//! test loses the focus, so that no key ends up in another app.

mod browser;
mod input;
mod options;
mod terminal;
mod text_box;
mod tune;

use std::mem::zeroed;
use std::process::{exit, Command};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::INPUT;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const KEYS: &str = "Tieengs Vieetj cos daaus raats ddepj, gox nhanh khoong bij maats chuwx. ";
const TEXT: &str = "Tiếng Việt có dấu rất đẹp, gõ nhanh không bị mất chữ. ";

#[derive(Default)]
struct Report {
    failed: usize,
}

impl Report {
    fn compare(&mut self, name: &str, text: &str, expected: &str) {
        if text == expected {
            println!("ĐẠT   {name}");
        } else {
            println!("HỎNG  {name}\n      cần {expected:?}\n      ra  {text:?}");
            self.failed += 1;
        }
    }
}

/// The window the keys are for
struct Target {
    window: HWND,
    delay: Duration,
}

impl Target {
    fn focus(window: HWND, delay: Duration) -> Result<Self, String> {
        // Windows only lets the program that sent the last input take the foreground. An
        // unassigned key: Alt would open the window's menu, which then eats the first letters.
        input::send(&input::tap(0xE8));
        // SAFETY: a stale window handle only makes the call fail
        unsafe { SetForegroundWindow(window) };
        pump(Duration::from_millis(500));
        let target = Self { window, delay };
        target.send(&[])?;
        Ok(target)
    }

    fn send(&self, inputs: &[INPUT]) -> Result<(), String> {
        // SAFETY: no pointers involved
        let foreground = unsafe { GetForegroundWindow() };
        if foreground != self.window {
            return Err(format!(
                "focus chuyển sang cửa sổ {:?}, quanh con trỏ: {:?}",
                title(foreground),
                browser::focused_names()
            ));
        }
        input::send(inputs);
        pump(self.delay);
        Ok(())
    }

    fn click_middle(&self) -> Result<(), String> {
        // SAFETY: the structs outlive the calls
        unsafe {
            let (mut area, mut before): (RECT, POINT) = (zeroed(), zeroed());
            GetWindowRect(self.window, &mut area);
            GetCursorPos(&mut before);
            SetCursorPos((area.left + area.right) / 2, (area.top + area.bottom) / 2);
            let clicked = self.send(&input::click());
            pump(Duration::from_millis(50));
            SetCursorPos(before.x, before.y);
            clicked
        }
    }

    fn type_keys(&self, keys: &str) -> Result<(), String> {
        keys.chars()
            .try_for_each(|c| self.send(&input::character(c)))
    }
}

/// Waits, while our own windows keep working
fn pump(time: Duration) {
    let end = Instant::now() + time;
    // SAFETY: `msg` is only read after PeekMessageW filled it in
    unsafe {
        let mut msg: MSG = zeroed();
        loop {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if Instant::now() >= end {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

fn wait_for<T>(mut ready: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let found = ready();
        if found.is_some() || Instant::now() >= end {
            return found;
        }
        pump(Duration::from_millis(100));
    }
}

fn window_titled(start: &str) -> Option<HWND> {
    struct Search<'a> {
        start: &'a str,
        found: HWND,
    }
    unsafe extern "system" fn visit(window: HWND, search: LPARAM) -> i32 {
        // SAFETY: `search` is the pointer passed to EnumWindows below, valid until it returns
        unsafe {
            let search = &mut *(search as *mut Search);
            if IsWindowVisible(window) != 0 && title(window).starts_with(search.start) {
                search.found = window;
                return 0;
            }
        }
        1
    }
    let mut search = Search {
        start,
        found: null_mut(),
    };
    // SAFETY: `visit` only runs during the call
    unsafe { EnumWindows(Some(visit), &mut search as *mut Search as LPARAM) };
    (!search.found.is_null()).then_some(search.found)
}

fn title(window: HWND) -> String {
    let mut title = [0u16; 512];
    // SAFETY: the length passed is the buffer's
    let len = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
    String::from_utf16_lossy(&title[..len as usize])
}

fn close(window: HWND) {
    // SAFETY: a stale window handle only makes the call fail
    unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
}

fn app_window() -> Option<HWND> {
    let class = wide("GoRushHidden");
    // SAFETY: `class` outlives the call
    let window = unsafe { FindWindowW(class.as_ptr(), null()) };
    (!window.is_null()).then_some(window)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let exe = args.next().expect("đường dẫn GoRush.exe");
    let (mut targets, mut delay) = (Vec::new(), 5);
    for arg in args {
        match arg.parse() {
            Ok(millis) => delay = millis,
            Err(_) => targets.push(arg),
        }
    }
    if targets.is_empty() {
        targets.push("box".to_owned());
    }
    let delay = Duration::from_millis(delay);

    if app_window().is_some() {
        eprintln!("Gõ Rush đang chạy, hãy thoát trước khi kiểm tra.");
        exit(2);
    }
    // The defaults, whatever the user has set
    let settings = std::env::temp_dir().join("gorush-typing-check.toml");
    let _ = std::fs::remove_file(&settings);
    let pace = std::env::temp_dir().join("gorush-typing-pace.txt");
    let _ = std::fs::remove_file(&pace);
    let mut app = Command::new(exe)
        .env("GORUSH_TEST_INPUT", "1")
        .env("GORUSH_SETTINGS", &settings)
        .env("GORUSH_TEST_PACE", &pace)
        .spawn()
        .expect("mở GoRush.exe");
    wait_for(app_window).expect("GoRush.exe không khởi động");
    pump(Duration::from_millis(300));

    let mut report = Report::default();
    for target in &targets {
        let result = match target.as_str() {
            "box" => text_box::check(delay, &mut report),
            "options" => options::check(&settings, delay, &mut report),
            "terminal" => terminal::check(delay, &mut report),
            "edge" | "firefox" => browser::check(target, delay, &mut report),
            _ => match target.split_once(':').unwrap_or((target, "")) {
                ("tune-terminal", shell) => {
                    tune::terminal(Some(shell).filter(|s| !s.is_empty()), &pace, delay)
                }
                (name @ ("tune-edge" | "tune-firefox"), field) => tune::browser(
                    name.trim_start_matches("tune-"),
                    Some(field).filter(|f| !f.is_empty()),
                    &pace,
                    delay,
                ),
                _ => Err("không có mục này".to_owned()),
            },
        };
        if let Err(reason) = result {
            println!("DỪNG  {target}: {reason}");
            report.failed += 1;
        }
    }

    if let Some(window) = app_window() {
        close(window);
    }
    let status = app.wait().expect("chờ GoRush.exe thoát");
    println!("Gõ Rush thoát: {status}");
    let _ = std::fs::remove_file(&settings);
    let _ = std::fs::remove_file(&pace);
    exit(if report.failed == 0 && status.success() {
        0
    } else {
        1
    });
}
