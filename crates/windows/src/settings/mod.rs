//! The settings window: standard Windows controls, laid out in res/settings.rc. It runs in a process
//! of its own (`GoRush.exe --settings`) and shares the settings file with the typing process.

mod checkup;
mod switch;
mod system;

use std::cell::{Cell, OnceCell, RefCell};
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::SystemTime;
use std::{fs, io};

use gorush_app::{unikey, Hotkey, Method, Settings, Shortcut, ShortcutError};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, SetFocus, VK_DELETE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub use system::open_page;

use crate::{message, run_self, theme, wide, UPDATE_ARGUMENT};

/// As in res/settings.rc, like all the ids below
const TITLE: &str = "Cài đặt Gõ Rush";
/// The class of every dialog
const DIALOG_CLASS: &str = "#32770";
const HOME_PAGE_URL: &str = "https://github.com/vinhhd227/go-rush";
const NEWS_URL: &str = "https://github.com/vinhhd227/go-rush/releases";
const SOURCE_PAGE_URL: &str = "https://github.com/bamboo-vi/bamboo-core";
const PROBLEMS_URL: &str = "https://github.com/vinhhd227/go-rush/issues/new";

const DIALOG_MAIN: u16 = 100;
const DIALOG_CHECKUP: u16 = 106;
const PAGES: [(u16, &str); 6] = [
    (101, "Cơ bản"),
    (102, "Gõ tắt"),
    (103, "Ứng dụng"),
    (104, "Nâng cao"),
    (DIALOG_CHECKUP, "Kiểm tra máy"),
    (105, "Giới thiệu"),
];

const VIETNAMESE: i32 = 201;
const TABS: i32 = 202;
const STATUS: i32 = 203;
const STATUS_ACTION: i32 = 204;

const HOTKEY: i32 = 304;
const START_WITH_SYSTEM: i32 = 305;

const EXPAND_IN_ENGLISH: i32 = 401;
const TRIGGER: i32 = 402;
const TEXT_FIELD: i32 = 403;
const SAVE: i32 = 404;
const SHORTCUTS: i32 = 405;
const REMOVE: i32 = 406;
const IMPORT: i32 = 407;
const EXPORT: i32 = 408;

const APPS: i32 = 501;
const APP_VIETNAMESE: i32 = 502;
const APP_ENGLISH: i32 = 503;
const APP_FORGET: i32 = 504;

const RESTORE_ENGLISH: i32 = 601;
const W_TYPES_U: i32 = 604;
const BRACKETS: i32 = 605;
const RESET: i32 = 606;
const OPEN_FILE: i32 = 607;
const QUIT: i32 = 608;

const VERSION_TEXT: i32 = 700;
const SOURCE_PAGE: i32 = 701;
const UPDATE: i32 = 702;
const LOGO: i32 = 703;
const NAME: i32 = 704;
const HOME_PAGE: i32 = 705;
const NEWS: i32 = 706;

const FINDINGS: i32 = 900;
const CHECK_AGAIN: i32 = 901;
const COPY_REPORT: i32 = 902;
const REPORT_PROBLEM: i32 = 903;

/// A check box and the option it changes
type Switch = (i32, fn(&mut Settings) -> &mut bool);

const SWITCHES: [Switch; 15] = [
    (VIETNAMESE, |settings| &mut settings.vietnamese),
    (306, |settings| &mut settings.capitalize_sentences),
    (307, |settings| &mut settings.sound),
    (308, |settings| &mut settings.check_updates),
    (400, |settings| &mut settings.expand_shortcuts),
    (EXPAND_IN_ENGLISH, |settings| {
        &mut settings.shortcuts_in_english
    }),
    (500, |settings| &mut settings.remember_apps),
    (600, |settings| &mut settings.check_spelling),
    (RESTORE_ENGLISH, |settings| &mut settings.restore_english),
    (602, |settings| &mut settings.foreign_consonants),
    (603, |settings| &mut settings.esc_restores_keys),
    (W_TYPES_U, |settings| &mut settings.w_types_u_horn),
    (BRACKETS, |settings| &mut settings.brackets_type_vowels),
    (609, |settings| &mut settings.accept_sent_keys),
    (610, |settings| &mut settings.backspace_takes_back),
];

/// A radio button and what it chooses
type Choice = (i32, fn(&mut Settings));

const CHOICES: [Choice; 4] = [
    (300, |settings| settings.method = Method::Telex),
    (301, |settings| settings.method = Method::Vni),
    (302, |settings| settings.modern_tone = true),
    (303, |settings| settings.modern_tone = false),
];

fn is_switch(id: i32) -> bool {
    id == START_WITH_SYSTEM || SWITCHES.iter().any(|(switch, _)| *switch == id)
}

const REFRESH_TIMER: usize = 1;
/// How soon a switch made elsewhere, with the hotkey for example, shows up here
const REFRESH_MILLISECONDS: u32 = 250;
/// After the dialog has scaled itself for another screen
const WM_RESCALED: u32 = WM_APP;

thread_local! {
    static WINDOW: OnceCell<SettingsWindow> = const { OnceCell::new() };
}

/// Shows the window, or the one already open, and returns when it is closed
pub fn open() {
    if show_open_window() {
        return;
    }
    // SAFETY: `classes` has its size set, and `main_proc` has the required signature
    let result = unsafe {
        let classes = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_TAB_CLASSES | ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&classes);
        DialogBoxParamW(
            GetModuleHandleW(null()),
            DIALOG_MAIN as usize as *const u16,
            null_mut(),
            Some(main_proc),
            0,
        )
    };
    if result == -1 {
        let error = io::Error::last_os_error();
        message(
            &format!("Không mở được cửa sổ cài đặt: {error}"),
            MB_ICONERROR,
        );
    }
}

fn open_window() -> HWND {
    // SAFETY: the strings outlive the call
    unsafe { FindWindowW(wide(DIALOG_CLASS).as_ptr(), wide(TITLE).as_ptr()) }
}

/// It belongs to the version being replaced
pub fn close_open_window() {
    // SAFETY: a stale or null handle only makes the call fail
    unsafe { PostMessageW(open_window(), WM_CLOSE, 0, 0) };
}

pub fn set_icons(window: HWND) {
    for (size, kind) in [(SM_CXSMICON, ICON_SMALL), (SM_CXICON, ICON_BIG)] {
        // SAFETY: a resource id in place of the name, as MAKEINTRESOURCE does
        unsafe {
            let size = GetSystemMetrics(size);
            let icon = LoadImageW(
                GetModuleHandleW(null()),
                crate::ICON_APP as usize as *const u16,
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            );
            SendMessageW(window, WM_SETICON, kind as usize, icon as isize);
        }
    }
}

fn show_open_window() -> bool {
    let window = open_window();
    // SAFETY: a stale handle only makes the calls fail
    unsafe {
        if window.is_null() || IsWindowVisible(window) == 0 {
            return false;
        }
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
        true
    }
}

unsafe extern "system" fn main_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    if msg == WM_INITDIALOG {
        WINDOW.with(|cell| {
            let _ = cell.set(SettingsWindow::new(window));
            if let Some(this) = cell.get() {
                this.fill_in();
            }
        });
        return 1; // Focus on the first control
    }
    if let Some(brush) = theme::answer(window, msg, wparam) {
        return brush;
    }
    WINDOW.with(|cell| {
        // Windows sends some messages before WM_INITDIALOG
        let Some(this) = cell.get() else {
            return 0;
        };
        match msg {
            WM_COMMAND => this.command((wparam & 0xffff) as i32, (wparam >> 16) as u32),
            // SAFETY: lparam points to an NMHDR for the length of this message
            WM_NOTIFY => this.notified(unsafe { &*(lparam as *const NMHDR) }, lparam),
            WM_TIMER if wparam == REFRESH_TIMER => this.refresh(),
            WM_DPICHANGED => {
                // SAFETY: no pointers involved
                unsafe { PostMessageW(window, WM_RESCALED, 0, 0) };
                return 0;
            }
            WM_RESCALED => this.scale(),
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => theme::system_changed(window),
            // SAFETY: no pointers involved
            WM_CLOSE => unsafe {
                EndDialog(window, 0);
            },
            _ => return 0,
        }
        1
    })
}

/// Draws the switches of a page, and hands what happens on it to the window around it
unsafe extern "system" fn page_proc(page: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    if msg == WM_NOTIFY {
        // SAFETY: lparam points to an NMHDR, which with this code begins an NMCUSTOMDRAW
        unsafe {
            let header = &*(lparam as *const NMHDR);
            let id = header.idFrom as i32;
            let radio = CHOICES.iter().any(|(choice, _)| *choice == id);
            if header.code == NM_CUSTOMDRAW && (radio || is_switch(id)) {
                let answer = switch::draw(&*(lparam as *const NMCUSTOMDRAW), radio);
                SetWindowLongPtrW(page, DWLP_MSGRESULT as _, answer as isize);
                return 1;
            }
        }
    }
    match msg {
        // SAFETY: the pointers in the message stay valid while it is being handled
        WM_COMMAND | WM_NOTIFY => unsafe { SendMessageW(GetParent(page), msg, wparam, lparam) },
        _ => theme::answer(page, msg, wparam).unwrap_or(0),
    }
}

struct SettingsWindow {
    window: HWND,
    pages: [HWND; PAGES.len()],
    path: PathBuf,
    /// What the window shows
    shown: RefCell<Settings>,
    /// When the file shown was written
    seen: Cell<Option<SystemTime>>,
    /// The typing process is there to use all this
    running: Cell<bool>,
    before_reset: RefCell<Option<Settings>>,
    problem: RefCell<String>,
    /// How the last import, export or reset went
    notice: RefCell<String>,
    /// A list is being filled in, so what it selects is not the user's doing
    filling: Cell<bool>,
}

impl SettingsWindow {
    fn new(window: HWND) -> Self {
        let path = Settings::path();
        let pages = PAGES.map(|(template, _)| {
            // SAFETY: `page_proc` has the required signature
            unsafe {
                CreateDialogParamW(
                    GetModuleHandleW(null()),
                    template as usize as *const u16,
                    window,
                    Some(page_proc),
                    0,
                )
            }
        });
        Self {
            window,
            pages,
            shown: RefCell::new(Settings::load(&path).unwrap_or_default()),
            seen: Cell::new(modified(&path)),
            path,
            running: Cell::new(system::running()),
            before_reset: RefCell::default(),
            problem: RefCell::default(),
            notice: RefCell::default(),
            filling: Cell::new(false),
        }
    }

    fn fill_in(&self) {
        set_icons(self.window);
        for (index, (_, name)) in PAGES.into_iter().enumerate() {
            let mut name = wide(name);
            // SAFETY: all-zero is a valid TCITEMW; the name outlives the message
            unsafe {
                let mut tab: TCITEMW = zeroed();
                tab.mask = TCIF_TEXT;
                tab.pszText = name.as_mut_ptr();
                self.send(TABS, TCM_INSERTITEMW, index, &raw const tab as isize);
            }
        }
        for name in Hotkey::ALL.map(Hotkey::name) {
            self.send(HOTKEY, CB_ADDSTRING, 0, wide(name).as_ptr() as isize);
        }
        for (list, columns) in [
            (SHORTCUTS, ["Chữ tắt", "Nội dung"]),
            (APPS, ["Ứng dụng", "Đang nhớ"]),
        ] {
            let style = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP;
            self.send(list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, style as isize);
            for (index, name) in columns.into_iter().enumerate() {
                let mut name = wide(name);
                // SAFETY: all-zero is a valid LVCOLUMNW; the name outlives the message
                unsafe {
                    let mut column: LVCOLUMNW = zeroed();
                    column.mask = LVCF_TEXT;
                    column.pszText = name.as_mut_ptr();
                    self.send(list, LVM_INSERTCOLUMNW, index, &raw const column as isize);
                }
            }
        }
        self.set_text(
            VERSION_TEXT,
            concat!("Phiên bản ", env!("CARGO_PKG_VERSION")),
        );
        theme::apply(self.window);
        self.scale();
        self.show_page();
        self.show_options();
        self.show_shortcuts();
        self.show_apps();
        self.check(START_WITH_SYSTEM, system::starts_with_system());
        self.show_running();
        // SAFETY: no pointers involved
        unsafe { SetTimer(self.window, REFRESH_TIMER, REFRESH_MILLISECONDS, None) };
    }

    /// Whatever depends on the size of the screen's pixels and isn't scaled by Windows
    fn scale(&self) {
        // SAFETY: every rectangle outlives the calls it is passed to
        unsafe {
            let tabs = self.item(TABS);
            let mut area: RECT = zeroed();
            GetWindowRect(tabs, &mut area);
            MapWindowPoints(null_mut(), self.window, (&raw mut area).cast(), 2);
            self.send(TABS, TCM_ADJUSTRECT, 0, &raw mut area as isize);
            for page in self.pages {
                // Right after the tabs, also for the Tab key
                SetWindowPos(
                    page,
                    tabs,
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    SWP_NOACTIVATE,
                );
            }

            for list in [SHORTCUTS, APPS] {
                let mut inside: RECT = zeroed();
                GetClientRect(self.item(list), &mut inside);
                // Room for a scroll bar
                let width = inside.right - GetSystemMetrics(SM_CXVSCROLL);
                let first = if list == SHORTCUTS {
                    width / 4
                } else {
                    width * 2 / 3
                };
                self.send(list, LVM_SETCOLUMNWIDTH, 0, first as isize);
                self.send(list, LVM_SETCOLUMNWIDTH, 1, (width - first) as isize);
            }

            let mut font: LOGFONTW = zeroed();
            let normal = self.send(VERSION_TEXT, WM_GETFONT, 0, 0) as HGDIOBJ;
            let size = size_of::<LOGFONTW>() as i32;
            if GetObjectW(normal, size, (&raw mut font).cast()) != 0 {
                font.lfHeight = font.lfHeight * 5 / 3;
                font.lfWeight = FW_SEMIBOLD as i32;
                self.send(NAME, WM_SETFONT, CreateFontIndirectW(&font) as usize, 1);
            }
            let size = 48 * GetDpiForWindow(self.window) as i32 / 96;
            let logo = LoadImageW(
                GetModuleHandleW(null()),
                crate::ICON_APP as usize as *const u16,
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            );
            self.send(LOGO, STM_SETICON, logo as usize, 0);
        }
    }

    /// A control on the window itself or on any page
    fn item(&self, id: i32) -> HWND {
        [self.window]
            .into_iter()
            .chain(self.pages)
            // SAFETY: no pointers involved
            .map(|parent| unsafe { GetDlgItem(parent, id) })
            .find(|item| !item.is_null())
            .unwrap_or(null_mut())
    }

    /// Pointers in `lparam` must be valid for this message
    fn send(&self, id: i32, msg: u32, wparam: usize, lparam: isize) -> isize {
        // SAFETY: up to the caller
        unsafe { SendMessageW(self.item(id), msg, wparam, lparam) }
    }

    fn text(&self, id: i32) -> String {
        let item = self.item(id);
        // SAFETY: the length passed is the buffer's
        unsafe {
            let mut text = vec![0u16; GetWindowTextLengthW(item) as usize + 1];
            let len = GetWindowTextW(item, text.as_mut_ptr(), text.len() as i32);
            String::from_utf16_lossy(&text[..len as usize])
        }
    }

    /// Leaves the control alone when it says so already, or it would flicker
    fn set_text(&self, id: i32, text: &str) {
        if self.text(id) != text {
            // SAFETY: the text outlives the call
            unsafe { SetWindowTextW(self.item(id), wide(text).as_ptr()) };
        }
    }

    fn enable(&self, id: i32, on: bool) {
        // SAFETY: no pointers involved
        unsafe { EnableWindow(self.item(id), on as i32) };
    }

    fn check(&self, id: i32, on: bool) {
        self.send(id, BM_SETCHECK, on as usize, 0);
    }

    fn checked(&self, id: i32) -> bool {
        self.send(id, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
    }

    fn focus(&self, id: i32) {
        // SAFETY: no pointers involved
        unsafe { SetFocus(self.item(id)) };
    }

    fn has_focus(&self, id: i32) -> bool {
        // SAFETY: no pointers involved
        unsafe { GetFocus() == self.item(id) }
    }

    fn command(&self, id: i32, code: u32) {
        if let Some((_, field)) = SWITCHES.iter().find(|(switch, _)| *switch == id) {
            let on = self.checked(id);
            return self.update(|settings| *field(settings) = on);
        }
        if let Some((_, choose)) = CHOICES.iter().find(|(choice, _)| *choice == id) {
            // Windows also says so when the button only gets the focus
            if !self.is_chosen(*choose) {
                self.update(choose);
            }
            return;
        }
        match (id, code) {
            // Enter, wherever the focus is
            (IDOK, _) if self.has_focus(TRIGGER) => self.focus(TEXT_FIELD),
            (IDOK, _) if self.has_focus(TEXT_FIELD) => self.save_shortcut(),
            // SAFETY: no pointers involved
            (IDCANCEL, _) => unsafe {
                EndDialog(self.window, 0);
            },
            (HOTKEY, CBN_SELCHANGE) => {
                let chosen = self.send(HOTKEY, CB_GETCURSEL, 0, 0) as usize;
                if let Some(&hotkey) = Hotkey::ALL.get(chosen) {
                    self.update(|settings| settings.hotkey = hotkey);
                }
            }
            (STATUS_ACTION, _) => self.act_on_status(),
            (TRIGGER, EN_CHANGE) => self.name_save_button(),
            (SAVE, _) => self.save_shortcut(),
            (REMOVE, _) => self.remove_shortcut(),
            (IMPORT, _) => self.import(),
            (EXPORT, _) => self.export(),
            (APP_VIETNAMESE | APP_ENGLISH, _) => {
                if let Some(app) = self.selected_app() {
                    self.update(|settings| {
                        settings.apps.insert(app, id == APP_VIETNAMESE);
                    });
                }
            }
            (APP_FORGET, _) => self.forget_app(),
            (START_WITH_SYSTEM, _) => {
                let result = system::set_starts_with_system(self.checked(START_WITH_SYSTEM));
                self.check(START_WITH_SYSTEM, system::starts_with_system());
                self.report("Không đổi được việc khởi động cùng máy tính", result);
            }
            (RESET, _) => {
                let before = self.shown.borrow().clone();
                self.update(Settings::reset);
                self.notice("Đã về mặc định, trừ bảng gõ tắt và các ứng dụng đã nhớ.".to_owned());
                self.before_reset.replace(Some(before));
                self.show_status();
            }
            (OPEN_FILE, _) => self.open_file(),
            (QUIT, _) => system::quit(),
            (HOME_PAGE, _) => system::open_page(HOME_PAGE_URL),
            (NEWS, _) => system::open_page(NEWS_URL),
            (SOURCE_PAGE, _) => system::open_page(SOURCE_PAGE_URL),
            (CHECK_AGAIN, _) => {
                self.show_findings();
                self.notice("Đã kiểm tra lại.".to_owned());
            }
            (COPY_REPORT, _) => self.copy_report(),
            (REPORT_PROBLEM, _) => system::open_page(PROBLEMS_URL),
            (UPDATE, _) => {
                self.report("Không kiểm tra được bản mới", run_self(UPDATE_ARGUMENT));
            }
            _ => {}
        }
    }

    fn notified(&self, header: &NMHDR, lparam: LPARAM) {
        match (header.idFrom as i32, header.code) {
            (list @ (SHORTCUTS | APPS), LVN_KEYDOWN) => {
                // SAFETY: with this code lparam points to an NMLVKEYDOWN
                let key = unsafe { (*(lparam as *const NMLVKEYDOWN)).wVKey };
                match list {
                    _ if key != VK_DELETE => {}
                    SHORTCUTS => self.remove_shortcut(),
                    _ => self.forget_app(),
                }
            }
            (TABS, TCN_SELCHANGE) => self.show_page(),
            (SHORTCUTS, LVN_ITEMCHANGED) if !self.filling.get() => {
                if let Some(shortcut) = self.selected_shortcut() {
                    self.set_text(TRIGGER, &shortcut.trigger);
                    self.set_text(TEXT_FIELD, &shortcut.text);
                }
                self.enable_list_buttons();
            }
            (APPS, LVN_ITEMCHANGED) if !self.filling.get() => self.enable_list_buttons(),
            _ => {}
        }
    }

    fn show_page(&self) {
        let chosen = self.send(TABS, TCM_GETCURSEL, 0, 0) as usize;
        if PAGES
            .get(chosen)
            .is_some_and(|(page, _)| *page == DIALOG_CHECKUP)
        {
            self.show_findings();
        }
        for (index, page) in self.pages.into_iter().enumerate() {
            let show = if index == chosen { SW_SHOW } else { SW_HIDE };
            // SAFETY: no pointers involved
            unsafe { ShowWindow(page, show) };
        }
    }

    fn show_findings(&self) {
        let findings = checkup::look(&self.path);
        let lines: Vec<_> = findings
            .iter()
            .map(|finding| {
                let mark = if finding.fine { '✓' } else { '!' };
                format!("{mark}  {}: {}.", finding.about, finding.result)
            })
            .collect();
        self.set_text(FINDINGS, &lines.join("\n"));
    }

    fn copy_report(&self) {
        let findings = checkup::look(&self.path);
        let report = checkup::report(&findings, &self.shown.borrow());
        let copied = checkup::copy(self.window, &report);
        if copied.is_ok() {
            self.notice("Đã chép. Dán vào chỗ báo lỗi bằng Ctrl+V.".to_owned());
        }
        self.report("Không chép được", copied);
    }

    fn update(&self, change: impl FnOnce(&mut Settings)) {
        let (settings, saved) = Settings::update(&self.path, change);
        if saved.is_ok() {
            system::settings_changed();
        }
        self.notice(String::new());
        self.report("Chưa lưu được cài đặt", saved);
        self.show(settings);
    }

    fn refresh(&self) {
        let running = system::running();
        if self.running.replace(running) != running {
            self.show_running();
        }
        let modified = modified(&self.path);
        if self.seen.replace(modified) == modified {
            return;
        }
        match Settings::load(&self.path) {
            Some(settings) => {
                self.report("", Ok(()));
                if *self.shown.borrow() != settings {
                    // Perhaps edited by hand, which the typing process would not notice
                    system::settings_changed();
                    self.show(settings);
                }
            }
            None if self.path.exists() => self.report(
                "Chưa dùng được tệp cài đặt",
                Err(io::Error::other("nội dung sai cú pháp")),
            ),
            None => {}
        }
    }

    /// For those who would rather edit it by hand; `refresh` picks up what they save
    fn open_file(&self) {
        if !self.path.exists() {
            self.update(|_| {});
        }
        self.report("Không mở được tệp cài đặt", system::edit_file(&self.path));
    }

    fn is_chosen(&self, choose: fn(&mut Settings)) -> bool {
        let mut settings = self.shown.borrow().clone();
        choose(&mut settings);
        settings == *self.shown.borrow()
    }

    fn show(&self, settings: Settings) {
        let before = self.shown.replace(settings.clone());
        if before == settings {
            return;
        }
        self.show_options();
        if before.shortcuts != settings.shortcuts {
            self.show_shortcuts();
        }
        if before.apps != settings.apps {
            self.show_apps();
        }
    }

    fn show_options(&self) {
        let mut settings = self.shown.borrow().clone();
        for (id, field) in SWITCHES {
            self.check(id, *field(&mut settings));
        }
        for (id, choose) in CHOICES {
            self.check(id, self.is_chosen(choose));
        }
        self.enable(RESTORE_ENGLISH, settings.check_spelling);
        for telex_only in [W_TYPES_U, BRACKETS] {
            self.enable(telex_only, settings.method == Method::Telex);
        }
        self.enable(EXPAND_IN_ENGLISH, settings.expand_shortcuts);
        let hotkey = Hotkey::ALL.iter().position(|&h| h == settings.hotkey);
        self.send(HOTKEY, CB_SETCURSEL, hotkey.unwrap_or_default(), 0);
    }

    fn show_shortcuts(&self) {
        let rows = self.shown.borrow().shortcuts.clone();
        self.fill_list(
            SHORTCUTS,
            rows.iter().map(|row| [&*row.trigger, &*row.text]),
        );
        self.enable(EXPORT, !rows.is_empty());
        self.name_save_button();
    }

    fn show_apps(&self) {
        let rows = self.shown.borrow().apps.clone();
        self.fill_list(
            APPS,
            rows.iter().map(|(app, &vietnamese)| {
                let choice = if vietnamese {
                    "Tiếng Việt"
                } else {
                    "Tiếng Anh"
                };
                [&**app, choice]
            }),
        );
    }

    /// Keeps the row with the same name selected, if it is still there
    fn fill_list<'a>(&self, list: i32, rows: impl Iterator<Item = [&'a str; 2]>) {
        self.filling.set(true);
        let selected = self.selected(list).map(|row| self.name_in(list, row));
        self.send(list, WM_SETREDRAW, 0, 0);
        self.send(list, LVM_DELETEALLITEMS, 0, 0);
        for (row, texts) in rows.enumerate() {
            for (column, text) in texts.into_iter().enumerate() {
                let mut text_wide = wide(text);
                // SAFETY: all-zero is a valid LVITEMW; the text outlives the messages
                unsafe {
                    let mut item: LVITEMW = zeroed();
                    item.mask = LVIF_TEXT;
                    item.iItem = row as i32;
                    item.iSubItem = column as i32;
                    item.pszText = text_wide.as_mut_ptr();
                    let msg = if column == 0 {
                        LVM_INSERTITEMW
                    } else {
                        LVM_SETITEMW
                    };
                    self.send(list, msg, 0, &raw const item as isize);
                    if column == 0 && selected.as_deref() == Some(text) {
                        item.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
                        item.state = item.stateMask;
                        self.send(list, LVM_SETITEMSTATE, row, &raw const item as isize);
                    }
                }
            }
        }
        self.send(list, WM_SETREDRAW, 1, 0);
        if let Some(row) = self.selected(list) {
            self.send(list, LVM_ENSUREVISIBLE, row, 0);
        }
        self.filling.set(false);
        self.enable_list_buttons();
    }

    fn selected(&self, list: i32) -> Option<usize> {
        let row = self.send(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
        usize::try_from(row).ok()
    }

    /// What the first column says
    fn name_in(&self, list: i32, row: usize) -> String {
        let mut name = [0u16; 512];
        // SAFETY: all-zero is a valid LVITEMW; the length passed is the buffer's
        let len = unsafe {
            let mut item: LVITEMW = zeroed();
            item.pszText = name.as_mut_ptr();
            item.cchTextMax = name.len() as i32;
            self.send(list, LVM_GETITEMTEXTW, row, &raw mut item as isize)
        };
        String::from_utf16_lossy(&name[..len as usize])
    }

    fn selected_shortcut(&self) -> Option<Shortcut> {
        let row = self.selected(SHORTCUTS)?;
        self.shown.borrow().shortcuts.get(row).cloned()
    }

    fn selected_app(&self) -> Option<String> {
        let row = self.selected(APPS)?;
        self.shown.borrow().apps.keys().nth(row).cloned()
    }

    fn remove_shortcut(&self) {
        if let Some(Shortcut { trigger, .. }) = self.selected_shortcut() {
            // Its text stays in the fields, so that one click on Thêm undoes this
            self.update(|settings| settings.shortcuts.retain(|old| old.trigger != trigger));
            self.name_save_button();
        }
    }

    fn forget_app(&self) {
        if let Some(app) = self.selected_app() {
            self.update(|settings| {
                settings.apps.remove(&app);
            });
        }
    }

    fn enable_list_buttons(&self) {
        self.enable(REMOVE, self.selected(SHORTCUTS).is_some());
        let app = self.selected(APPS).is_some();
        for button in [APP_VIETNAMESE, APP_ENGLISH, APP_FORGET] {
            self.enable(button, app);
        }
    }

    fn name_save_button(&self) {
        let trigger = self.text(TRIGGER).trim().to_lowercase();
        let known = self
            .shown
            .borrow()
            .shortcuts
            .iter()
            .any(|old| old.trigger == trigger);
        self.set_text(SAVE, if known { "Lưu" } else { "Thêm" });
    }

    fn save_shortcut(&self) {
        match Shortcut::new(&self.text(TRIGGER), &self.text(TEXT_FIELD)) {
            Ok(new) => {
                self.update(|settings| settings.add_shortcuts([new]));
                self.set_text(TRIGGER, "");
                self.set_text(TEXT_FIELD, "");
                self.focus(TRIGGER);
            }
            Err(error) => {
                let field = match error {
                    ShortcutError::NoText | ShortcutError::LongText => TEXT_FIELD,
                    _ => TRIGGER,
                };
                self.focus(field);
                let (title, text) = (wide("Chưa lưu được"), wide(&error.to_string()));
                let balloon = EDITBALLOONTIP {
                    cbStruct: size_of::<EDITBALLOONTIP>() as u32,
                    pszTitle: title.as_ptr(),
                    pszText: text.as_ptr(),
                    ttiIcon: TTI_WARNING,
                };
                self.send(field, EM_SHOWBALLOONTIP, 0, &raw const balloon as isize);
            }
        }
    }

    fn import(&self) {
        let Some(path) = system::file_to_open(self.window) else {
            return;
        };
        let text = fs::read(&path).and_then(|file| {
            String::from_utf8(file).map_err(|_| {
                io::Error::other("tệp không phải UTF-8, hãy lưu lại bằng UniKey 4 trở lên")
            })
        });
        let text = match text {
            Ok(text) => text,
            Err(error) => return self.report("Không đọc được tệp", Err(error)),
        };
        let (shortcuts, skipped) = unikey::parse(&text);
        let added = shortcuts.len();
        if added > 0 {
            self.update(|settings| settings.add_shortcuts(shortcuts));
        }
        self.notice(match (added, skipped) {
            (0, _) => "Tệp không có chữ tắt nào dùng được.".to_owned(),
            (_, 0) => format!("Đã nhập {added} chữ tắt."),
            _ => format!("Đã nhập {added} chữ tắt, bỏ qua {skipped} dòng không hợp lệ."),
        });
    }

    fn export(&self) {
        let Some(path) = system::file_to_save(self.window) else {
            return;
        };
        let shortcuts = self.shown.borrow().shortcuts.clone();
        let saved = fs::write(&path, unikey::format(&shortcuts));
        if saved.is_ok() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            self.notice(format!("Đã xuất {} chữ tắt ra {name}.", shortcuts.len()));
        }
        self.report("Không ghi được tệp", saved);
    }

    /// Clears the last problem when there is none now
    fn report(&self, what: &str, result: io::Result<()>) {
        let problem = result.map_or_else(|error| format!("{what}: {error}"), |()| String::new());
        self.problem.replace(problem);
        self.show_status();
    }

    /// Any new notice, even an empty one, ends the time to undo a reset
    fn notice(&self, text: String) {
        self.before_reset.take();
        self.notice.replace(text);
        self.show_status();
    }

    fn show_running(&self) {
        self.enable(QUIT, self.running.get());
        self.show_status();
    }

    fn show_status(&self) {
        let running = self.running.get();
        let problem = self.problem.borrow();
        let notice = self.notice.borrow();
        self.set_text(
            STATUS,
            if !problem.is_empty() {
                &problem
            } else if !running {
                "Gõ Rush đang tắt nên chưa gõ được tiếng Việt."
            } else if notice.is_empty() {
                "Mọi thay đổi có hiệu lực ngay."
            } else {
                &notice
            },
        );
        let action = if !running {
            "Mở Gõ Rush"
        } else if self.before_reset.borrow().is_some() {
            "Hoàn tác"
        } else {
            ""
        };
        if action.is_empty() && self.has_focus(STATUS_ACTION) {
            self.focus(TABS);
        }
        self.set_text(STATUS_ACTION, action);
        let show = if action.is_empty() { SW_HIDE } else { SW_SHOW };
        // SAFETY: no pointers involved
        unsafe { ShowWindow(self.item(STATUS_ACTION), show) };
    }

    fn act_on_status(&self) {
        if !self.running.get() {
            return self.report("Không mở được Gõ Rush", system::start());
        }
        let before = self.before_reset.take();
        if let Some(before) = before {
            self.update(|settings| *settings = before);
        }
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|file| file.modified()).ok()
}
