//! Looks for a new version, shows what changed, and installs it only when the user says so. Runs in
//! a process of its own, so that neither the network nor this window can hold up typing.

mod install;
mod net;

use std::cell::{Cell, OnceCell, RefCell};
use std::io;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{SystemTime, UNIX_EPOCH};

use gorush_app::update::{find, Checks, Update, Version};
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub use install::remove_old;

use crate::{settings, theme, wide};

/// Another address, on this computer, can be built in to test all this
const RELEASES: &str = match option_env!("GORUSH_TEST_RELEASES") {
    Some(address) => address,
    None => "https://api.github.com/repos/vinhhd227/go-rush/releases?per_page=30",
};
const DOWNLOAD_PAGE: &str = "https://github.com/vinhhd227/go-rush/releases";
const FILE_SUFFIX: &str = "-win-x64.zip";

/// As in res/update.rc, like the ids below
const TITLE: &str = "Cập nhật Gõ Rush";
const DIALOG_UPDATE: u16 = 110;
const HEADLINE: i32 = 800;
const CHANGES: i32 = 801;
const PROGRESS: i32 = 802;
const SKIP: i32 = 803;
const INSTALL: i32 = 804;

/// Something is waiting in `events`
const WM_EVENT: u32 = WM_APP;

thread_local! {
    static WINDOW: OnceCell<UpdateWindow> = const { OnceCell::new() };
    static STARTS_WITH: RefCell<Option<State>> = const { RefCell::new(None) };
}

enum Event {
    Checked(io::Result<Option<Update>>),
    Progress(u32),
    Downloaded(io::Result<PathBuf>),
}

enum State {
    Checking,
    UpToDate,
    Found(Update),
    Downloading(Update),
    Failed(String),
}

/// `automatic`: nobody asked, so only show up with news, at most once a day
pub fn open(automatic: bool) {
    // SAFETY: the strings outlive the call
    let open = unsafe { FindWindowW(wide("#32770").as_ptr(), wide(TITLE).as_ptr()) };
    if !open.is_null() {
        if !automatic {
            // SAFETY: a stale handle only makes the call fail
            unsafe { SetForegroundWindow(open) };
        }
        return;
    }
    let state = if automatic {
        let mut checks = Checks::load();
        if !checks.due(now()) {
            return;
        }
        // Without a connection for example: the next try is in a few hours
        let Ok(found) = check() else {
            return;
        };
        checks.checked(now());
        let _ = checks.save();
        match found.filter(|update| !checks.is_skipped(&update.version)) {
            Some(update) => State::Found(update),
            None => return,
        }
    } else {
        State::Checking
    };
    STARTS_WITH.set(Some(state));
    show(automatic);
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("a version that Cargo accepts")
}

fn check() -> io::Result<Option<Update>> {
    let releases = net::get(RELEASES, |_| {})?;
    find(&releases, &current_version(), FILE_SUFFIX)
        .map_err(|_| io::Error::other("không hiểu câu trả lời của máy chủ"))
}

/// Returns when the window is closed
fn show(automatic: bool) {
    // SAFETY: `classes` has its size set, `dialog_proc` has the required signature, and `msg` is
    // only read after GetMessageW filled it in
    unsafe {
        let classes = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_PROGRESS_CLASS | ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&classes);
        let window = CreateDialogParamW(
            GetModuleHandleW(null()),
            DIALOG_UPDATE as usize as *const u16,
            null_mut(),
            Some(dialog_proc),
            automatic as LPARAM,
        );
        if window.is_null() {
            return;
        }
        if automatic {
            // Without taking the keyboard: the user may be in the middle of a word, and the next
            // space would press a button
            ShowWindow(window, SW_SHOWNOACTIVATE);
            let flash = FLASHWINFO {
                cbSize: size_of::<FLASHWINFO>() as u32,
                hwnd: window,
                dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
                uCount: 3,
                dwTimeout: 0,
            };
            FlashWindowEx(&flash);
        } else {
            ShowWindow(window, SW_SHOW);
            SetForegroundWindow(window);
        }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(window, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

unsafe extern "system" fn dialog_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    if msg == WM_INITDIALOG {
        settings::set_icons(window);
        theme::apply(window);
        WINDOW.with(|cell| {
            let this = cell.get_or_init(|| UpdateWindow::new(window));
            this.enter(STARTS_WITH.take().unwrap_or(State::Checking));
            // Setting the focus would also bring the window to the front and take the keyboard
            let automatic = lparam != 0;
            if automatic {
                this.focus_once_active.set(true);
            } else {
                this.focus_on_later();
            }
        });
        return 0; // The focus is set
    }
    if let Some(brush) = theme::answer(window, msg, wparam) {
        return brush;
    }
    WINDOW.with(|cell| {
        let Some(this) = cell.get() else {
            return 0;
        };
        match msg {
            WM_EVENT => {
                while let Ok(event) = this.events.try_recv() {
                    this.handle(event);
                }
            }
            WM_COMMAND => this.command((wparam & 0xffff) as i32),
            WM_ACTIVATE => {
                if wparam & 0xffff != 0 && this.focus_once_active.take() {
                    let later = this.item(IDCANCEL) as usize;
                    // After what Windows does about the focus by itself
                    // SAFETY: a stale window handle only makes the call fail
                    unsafe { PostMessageW(window, WM_NEXTDLGCTL, later, 1) };
                }
                return 0;
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => theme::system_changed(window),
            // SAFETY: no pointers involved
            WM_CLOSE => unsafe {
                DestroyWindow(window);
            },
            // SAFETY: no pointers involved
            WM_DESTROY => unsafe { PostQuitMessage(0) },
            _ => return 0,
        }
        1
    })
}

struct UpdateWindow {
    window: HWND,
    state: RefCell<State>,
    events: Receiver<Event>,
    sender: Sender<Event>,
    percent: Cell<u32>,
    /// Shown behind the app in use: no button has the focus yet
    focus_once_active: Cell<bool>,
}

/// Tells the window what happened, from another thread
struct Reporter {
    window: isize,
    sender: Sender<Event>,
}

impl Reporter {
    fn tell(&self, event: Event) {
        if self.sender.send(event).is_ok() {
            // SAFETY: a stale window handle only makes the call fail
            unsafe { PostMessageW(self.window as HWND, WM_EVENT, 0, 0) };
        }
    }
}

impl UpdateWindow {
    fn new(window: HWND) -> Self {
        let (sender, events) = channel();
        Self {
            window,
            state: RefCell::new(State::Checking),
            events,
            sender,
            percent: Cell::new(0),
            focus_once_active: Cell::new(false),
        }
    }

    fn reporter(&self) -> Reporter {
        Reporter {
            window: self.window as isize,
            sender: self.sender.clone(),
        }
    }

    fn enter(&self, state: State) {
        match &state {
            State::Checking => {
                let reporter = self.reporter();
                std::thread::spawn(move || reporter.tell(Event::Checked(check())));
            }
            State::Downloading(update) => {
                let (reporter, update) = (self.reporter(), update.clone());
                self.percent.set(0);
                std::thread::spawn(move || {
                    let progress = |percent| reporter.tell(Event::Progress(percent));
                    let result = install::download(&update, progress);
                    reporter.tell(Event::Downloaded(result));
                });
            }
            _ => {}
        }
        self.state.replace(state);
        self.show_state();
    }

    fn handle(&self, event: Event) {
        match event {
            Event::Checked(Ok(found)) => {
                let mut checks = Checks::load();
                checks.checked(now());
                let _ = checks.save();
                self.enter(found.map_or(State::UpToDate, State::Found));
            }
            Event::Checked(Err(error)) => {
                self.enter(State::Failed(format!(
                    "Không kiểm tra được bản mới: {error}."
                )));
            }
            Event::Progress(percent) => {
                if self.percent.replace(percent) != percent {
                    self.send(PROGRESS, PBM_SETPOS, percent as usize, 0);
                }
            }
            Event::Downloaded(result) => {
                match result.and_then(|new| install::install(&new)) {
                    // SAFETY: no pointers involved
                    Ok(()) => unsafe {
                        DestroyWindow(self.window);
                    },
                    Err(error) => {
                        self.enter(State::Failed(format!("Cập nhật chưa xong: {error}.")))
                    }
                }
            }
        }
    }

    fn command(&self, id: i32) {
        match id {
            // SAFETY: no pointers involved
            IDCANCEL => unsafe {
                DestroyWindow(self.window);
            },
            SKIP => {
                if let State::Found(update) = &*self.state.borrow() {
                    let mut checks = Checks::load();
                    checks.skip(&update.version);
                    let _ = checks.save();
                }
                // SAFETY: no pointers involved
                unsafe { DestroyWindow(self.window) };
            }
            INSTALL => {
                let update = match &*self.state.borrow() {
                    State::Found(update) if !install::belongs_to_winget() => update.clone(),
                    State::Failed(_) => return settings::open_page(DOWNLOAD_PAGE),
                    _ => return,
                };
                self.enter(State::Downloading(update));
                self.focus_on_later();
            }
            _ => {}
        }
    }

    fn show_state(&self) {
        let current = current_version();
        let winget = install::belongs_to_winget();
        // As in scripts/package.ps1
        let winget_id = if current.is_final() {
            "vinhhd227.GoRush"
        } else {
            "vinhhd227.GoRush.Beta"
        };
        let state = self.state.borrow();
        let headline = match &*state {
            State::Checking => "Đang kiểm tra bản mới…".to_owned(),
            State::UpToDate => format!("Bạn đang dùng bản mới nhất, {current}."),
            State::Found(update) if winget => format!(
                "Có bản {}. Bạn đang dùng {current}, cài bằng WinGet.\n\
                 Để cập nhật: thoát Gõ Rush ở khay, rồi chạy winget upgrade --id {winget_id}",
                update.version
            ),
            State::Found(update) => format!(
                "Có bản {}. Bạn đang dùng {current}.\n\
                 Xem thay đổi bên dưới, rồi chọn có cập nhật hay không.",
                update.version
            ),
            State::Downloading(update) => format!(
                "Đang tải bản {}…\nXong thì Gõ Rush tự mở lại, cài đặt của bạn được giữ nguyên.",
                update.version
            ),
            State::Failed(reason) => reason.clone(),
        };
        self.set_text(HEADLINE, &headline);
        if let State::Found(update) = &*state {
            self.set_text(CHANGES, &update.changes.replace('\n', "\r\n"));
        }
        let found = matches!(*state, State::Found(_));
        let failed = matches!(*state, State::Failed(_));
        let downloading = matches!(*state, State::Downloading(_));
        self.set_text(
            INSTALL,
            if failed {
                "Mở trang tải"
            } else {
                "Cập nhật"
            },
        );
        self.set_text(
            IDCANCEL,
            match *state {
                State::Found(_) => "Để sau",
                State::Downloading(_) => "Hủy",
                _ => "Đóng",
            },
        );
        self.show_item(CHANGES, found || downloading);
        self.show_item(PROGRESS, downloading);
        self.show_item(SKIP, found);
        self.show_item(INSTALL, (found && !winget) || failed);
        self.send(PROGRESS, PBM_SETPOS, 0, 0);
    }

    fn item(&self, id: i32) -> HWND {
        // SAFETY: no pointers involved
        unsafe { GetDlgItem(self.window, id) }
    }

    fn send(&self, id: i32, msg: u32, wparam: usize, lparam: isize) {
        // SAFETY: only used without pointers
        unsafe { SendMessageW(self.item(id), msg, wparam, lparam) };
    }

    fn set_text(&self, id: i32, text: &str) {
        // SAFETY: the text outlives the call
        unsafe { SetWindowTextW(self.item(id), wide(text).as_ptr()) };
    }

    fn show_item(&self, id: i32, show: bool) {
        // SAFETY: no pointers involved
        unsafe { ShowWindow(self.item(id), if show { SW_SHOW } else { SW_HIDE }) };
    }

    /// The button that changes nothing
    fn focus_on_later(&self) {
        // SAFETY: no pointers involved
        unsafe { SendMessageW(self.window, WM_NEXTDLGCTL, self.item(IDCANCEL) as usize, 1) };
    }
}
