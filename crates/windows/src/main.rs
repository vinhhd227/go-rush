#![cfg_attr(not(test), windows_subsystem = "windows")]

mod apps;
mod browser;
mod hook;
mod inject;
mod keymap;
mod other_ime;
mod settings;
mod theme;
mod tray;
mod update;

use std::cell::{Cell, OnceCell, RefCell};
use std::mem::{size_of, zeroed};
use std::process::Command as Process;
use std::ptr::{null, null_mut};
use std::sync::Once;

use apps::Foreground;
use gorush_app::{Method, Settings};
use tray::{Command, Tray};
use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, SetPriorityClass, SetProcessWorkingSetSize,
    HIGH_PRIORITY_CLASS,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TOGGLE: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
// From the settings window (src/settings) and a second GoRush.exe
const WM_SETTINGS_CHANGED: u32 = WM_APP + 3;
const WM_OPEN_SETTINGS: u32 = WM_APP + 4;
const WM_APP_SWITCHED: u32 = WM_APP + 5;
const WINDOW_CLASS: &str = "GoRushHidden";
const TRAY_RETRY_TIMER: usize = 1;
const HOOK_TIMER: usize = 2;
const UPDATE_TIMER: usize = 3;
/// Not while the computer is still busy starting
const FIRST_UPDATE_CHECK: u32 = 60 * 1000;
/// The check itself sees to it that the server is only asked once a day
const NEXT_UPDATE_CHECKS: u32 = 6 * 60 * 60 * 1000;
/// As in res/gorush.rc
const ICON_APP: u16 = 1;
const SETTINGS_ARGUMENT: &str = "--settings";
const UPDATE_ARGUMENT: &str = "--update";
const CHECK_UPDATE_ARGUMENT: &str = "--check-update";

thread_local! {
    /// The app the user is typing in, `None` when that is no app to remember a choice for
    static APP: RefCell<Option<String>> = const { RefCell::new(None) };
    static TRAY: OnceCell<Tray> = const { OnceCell::new() };
    /// Broadcast when Explorer creates the taskbar: at sign-in, or after it restarts
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn message(text: &str, style: u32) -> i32 {
    // SAFETY: both strings are null-terminated and outlive the call
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            wide("Gõ Rush").as_ptr(),
            style | MB_SETFOREGROUND,
        )
    }
}

fn settings() -> Settings {
    hook::with_session(|session| session.settings().clone())
}

fn change_settings(change: impl FnOnce(&mut Settings)) {
    let (settings, saved) = Settings::update(&Settings::path(), change);
    hook::with_session(|session| session.apply(settings));
    if let Err(error) = saved {
        static TOLD: Once = Once::new();
        TOLD.call_once(|| {
            message(
                &format!("Không lưu được cài đặt, lần mở sau sẽ mất thay đổi này: {error}"),
                MB_ICONWARNING,
            );
        });
    }
}

fn app_switched(window: HWND) {
    let app = match apps::foreground_app() {
        Foreground::App(app) => Some(app),
        Foreground::Unknown => None,
        Foreground::Taskbar => return,
    };
    if let Some(app) = &app {
        let vietnamese = settings().vietnamese_in(app);
        if vietnamese != settings().vietnamese {
            change_settings(|settings| settings.vietnamese = vietnamese);
            refresh_tray(window);
        }
    }
    APP.set(app);
}

/// Everything but typing happens in another process of this exe
fn run_self(argument: &str) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    Process::new(exe).arg(argument).spawn().map(drop)
}

fn open_settings() {
    if let Err(error) = run_self(SETTINGS_ARGUMENT) {
        message(
            &format!("Không mở được cửa sổ cài đặt: {error}"),
            MB_ICONERROR,
        );
    }
}

fn refresh_tray(window: HWND) {
    let shown = TRAY.with(|tray| tray.get().is_some_and(|tray| tray.show(&settings())));
    // SAFETY: plain calls on our own window
    unsafe {
        if shown {
            KillTimer(window, TRAY_RETRY_TIMER);
        } else {
            SetTimer(window, TRAY_RETRY_TIMER, 2000, None);
        }
    }
}

fn run(command: Command, window: HWND) {
    match command {
        Command::Toggle => {
            let vietnamese = !settings().vietnamese;
            let app = APP.with_borrow(Option::clone);
            change_settings(|settings| settings.choose(vietnamese, app.as_deref()));
            if settings().sound {
                // SAFETY: no pointers involved
                unsafe { MessageBeep(MB_OK) };
            }
        }
        Command::Telex => change_settings(|settings| settings.method = Method::Telex),
        Command::Vni => change_settings(|settings| settings.method = Method::Vni),
        Command::Settings => return open_settings(),
        Command::Update => {
            if let Err(error) = run_self(UPDATE_ARGUMENT) {
                message(
                    &format!("Không kiểm tra được bản mới: {error}"),
                    MB_ICONERROR,
                );
            }
            return;
        }
        Command::Quit => {
            // SAFETY: no pointers involved
            unsafe { PostQuitMessage(0) };
            return;
        }
    }
    refresh_tray(window);
}

unsafe extern "system" fn window_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TOGGLE => run(Command::Toggle, window),
        WM_TRAY => match lparam as u32 {
            WM_LBUTTONUP => run(Command::Toggle, window),
            WM_RBUTTONUP => {
                if let Some(command) = TRAY.with(|tray| tray.get()?.menu(&settings())) {
                    run(command, window);
                }
            }
            _ => {}
        },
        WM_SETTINGS_CHANGED => {
            if let Some(settings) = Settings::load(&Settings::path()) {
                hook::with_session(|session| session.apply(settings));
                refresh_tray(window);
            }
        }
        WM_OPEN_SETTINGS => open_settings(),
        WM_APP_SWITCHED => app_switched(window),
        WM_TIMER if wparam == TRAY_RETRY_TIMER => refresh_tray(window),
        WM_TIMER if wparam == HOOK_TIMER => hook::Hooks::check(),
        WM_TIMER if wparam == UPDATE_TIMER => {
            // SAFETY: no pointers involved
            unsafe { SetTimer(window, UPDATE_TIMER, NEXT_UPDATE_CHECKS, None) };
            update::remove_old();
            if settings().check_updates {
                let _ = run_self(CHECK_UPDATE_ARGUMENT);
            }
        }
        WM_CLOSE => run(Command::Quit, window),
        _ if msg != 0 && msg == TASKBAR_CREATED.get() => refresh_tray(window),
        _ => return DefWindowProcW(window, msg, wparam, lparam),
    }
    0
}

/// A hidden top-level window: message-only windows don't get the taskbar broadcast
fn create_window() -> HWND {
    let class = wide(WINDOW_CLASS);
    // SAFETY: `class` outlives both calls and `window_proc` has the required signature
    unsafe {
        TASKBAR_CREATED.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        let instance = GetModuleHandleW(null());
        let mut info: WNDCLASSEXW = zeroed();
        info.cbSize = size_of::<WNDCLASSEXW>() as u32;
        info.lpfnWndProc = Some(window_proc);
        info.hInstance = instance;
        info.lpszClassName = class.as_ptr();
        RegisterClassExW(&info);
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    }
}

/// A second hook would process every key twice. The mutex lives until the process ends.
fn already_running() -> bool {
    // SAFETY: the name is null-terminated and outlives the call
    unsafe {
        let mutex = CreateMutexW(null(), 0, wide("Local\\GoRush.SingleInstance").as_ptr());
        let error = GetLastError();
        if mutex.is_null() {
            error == ERROR_ACCESS_DENIED // Held by an instance running as administrator
        } else {
            error == ERROR_ALREADY_EXISTS
        }
    }
}

fn main() {
    let argument = std::env::args_os().nth(1);
    match argument.as_deref().and_then(|argument| argument.to_str()) {
        Some(SETTINGS_ARGUMENT) => return settings::open(),
        Some(UPDATE_ARGUMENT) => return update::open(false),
        Some(CHECK_UPDATE_ARGUMENT) => return update::open(true),
        _ => {}
    }
    if already_running() {
        // SAFETY: the class name outlives the call; without a window the post just fails
        unsafe {
            AllowSetForegroundWindow(ASFW_ANY);
            let running = FindWindowW(wide(WINDOW_CLASS).as_ptr(), null());
            PostMessageW(running, WM_OPEN_SETTINGS, 0, 0);
        }
        return;
    }
    let test_mode = std::env::var_os("GORUSH_TEST_INPUT").is_some();
    let others = other_ime::running();
    if !test_mode && !others.is_empty() {
        let answer = message(
            &format!(
                "Đang chạy bộ gõ khác: {}.\n\nHai bộ gõ cùng bật tiếng Việt sẽ gõ sai chữ. \
                 Nên thoát bộ gõ kia trước.\n\nVẫn mở Gõ Rush?",
                others.join(", ")
            ),
            MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2,
        );
        if answer != IDYES {
            return;
        }
    }

    // Keys wait for the hook, so it must answer even when the machine is busy
    // SAFETY: the pseudo handle is always valid
    unsafe { SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS) };

    gorush_app::load_dictionaries();
    if let Some(settings) = Settings::load(&Settings::path()) {
        hook::with_session(|session| session.apply(settings));
    }
    let window = create_window();
    let hooks = (!window.is_null())
        .then(|| hook::Hooks::install(window, test_mode))
        .flatten();
    if hooks.is_none() {
        message(
            "Không theo dõi được bàn phím nên chưa gõ được tiếng Việt. Hãy mở lại Gõ Rush.",
            MB_ICONERROR,
        );
        return;
    }
    TRAY.with(|tray| {
        tray.get_or_init(|| Tray::new(window));
    });
    app_switched(window);
    refresh_tray(window);
    // SAFETY: no pointers involved
    unsafe {
        SetTimer(window, HOOK_TIMER, 2000, None);
        if !test_mode {
            SetTimer(window, UPDATE_TIMER, FIRST_UPDATE_CHECK, None);
        }
    }

    // Give back what only starting up needed. Once: after every pause it would slow the next key.
    // SAFETY: the pseudo handle is always valid
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };

    // SAFETY: `msg` is only read after GetMessageW filled it in
    unsafe {
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    drop(hooks);
    inject::finish();
    TRAY.with(|tray| {
        if let Some(tray) = tray.get() {
            tray.remove();
        }
    });
}
