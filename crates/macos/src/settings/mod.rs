//! The settings window: AppKit controls only. It has the same options, in the same words, as the
//! one for Windows (crates/windows/src/settings). It runs in a process of its own
//! (`GoRush --settings`) and shares the settings file with the typing process.

pub mod form;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::{fs, io};

use gorush_app::{unikey, Hotkey, Method, Settings, Shortcut, ShortcutError};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{
    define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message,
};
use objc2_app_kit::*;
use objc2_foundation::*;

use crate::link::{self, Role};
use crate::permission;
use form::{across, button, caption, group, heading, label, page, popup, row, text};

const HOME_PAGE_URL: &str = "https://github.com/vinhhd227/go-rush";
const NEWS_URL: &str = "https://github.com/vinhhd227/go-rush/releases";
const SOURCE_PAGE_URL: &str = "https://github.com/bamboo-vi/bamboo-core";

/// Of the names of the pages in the toolbar, with their pictures
const TAB_SIZE: NSSize = NSSize::new(72.0, 32.0);

/// How soon a switch made elsewhere, with the hotkey for example, shows up here
const REFRESH_SECONDS: f64 = 0.25;

/// A switch: its name, a note, and the setting
type Switch = (&'static str, &'static str, fn(&mut Settings) -> &mut bool);

// Also the tags of the switches
const VIETNAMESE: usize = 0;
const CAPITALIZE: usize = 1;
const SOUND: usize = 2;
const EXPAND: usize = 3;
const EXPAND_IN_ENGLISH: usize = 4;
const REMEMBER_APPS: usize = 5;
const CHECK_SPELLING: usize = 6;
const RESTORE_ENGLISH: usize = 7;
const FOREIGN_CONSONANTS: usize = 8;
const TAKE_BACK: usize = 9;
const ESC_RESTORES: usize = 10;
const W_TYPES_U: usize = 11;
const BRACKETS: usize = 12;
const ACCEPT_SENT_KEYS: usize = 13;
const CHECK_UPDATES: usize = 14;

const SWITCHES: [Switch; 15] = [
    ("Gõ tiếng Việt", "", |s| &mut s.vietnamese),
    ("Tự viết hoa đầu câu", "", |s| {
        &mut s.capitalize_sentences
    }),
    ("Âm báo khi chuyển Việt/Anh", "", |s| &mut s.sound),
    (
        "Bật gõ tắt",
        "Gõ chữ tắt rồi bấm dấu cách, Return hoặc dấu câu",
        |s| &mut s.expand_shortcuts,
    ),
    ("Dùng cả khi đang gõ tiếng Anh", "", |s| {
        &mut s.shortcuts_in_english
    }),
    (
        "Nhớ Việt/Anh riêng cho từng ứng dụng",
        "Quay lại ứng dụng nào thì dùng đúng lựa chọn lần trước ở đó",
        |s| &mut s.remember_apps,
    ),
    (
        "Kiểm tra chính tả",
        "Chỉ bỏ dấu cho từ có thể là tiếng Việt",
        |s| &mut s.check_spelling,
    ),
    (
        "Tự trả lại từ tiếng Anh",
        "Ra expect, không phải ẽxpect",
        |s| &mut s.restore_english,
    ),
    (
        "Cho phép phụ âm đầu z, w, j, f",
        "Gõ zas ra zá",
        |s| &mut s.foreign_consonants,
    ),
    (
        "Lấy lại chữ vừa bị đổi",
        "Bấm Delete ngay sau dấu cách",
        |s| &mut s.backspace_takes_back,
    ),
    (
        "Bấm Esc để trả lại phím đã gõ",
        "việt thành vieetj",
        |s| &mut s.esc_restores_keys,
    ),
    (
        "Gõ w ra ư",
        "Tắt thì vẫn gõ được uw ra ư, ow ra ơ",
        |s| &mut s.w_types_u_horn,
    ),
    ("Gõ [ ra ơ, ] ra ư", "", |s| &mut s.brackets_type_vowels),
    (
        "Nhận phím từ chương trình khác",
        "Điều khiển máy từ xa, bàn phím ảo",
        |s| &mut s.accept_sent_keys,
    ),
    (
        "Tự kiểm tra bản mới mỗi ngày",
        "Luôn hỏi trước khi cập nhật",
        |s| &mut s.check_updates,
    ),
];

/// As on the keys of a Mac
pub fn hotkey_name(hotkey: Hotkey) -> &'static str {
    match hotkey {
        Hotkey::CtrlSpace => "⌃ Control + Space",
        Hotkey::CtrlShift => "⌃ Control + ⇧ Shift",
        Hotkey::AltZ => "⌥ Option + Z",
    }
}

/// Everything that changes after the window is there
struct Controls {
    window: Retained<NSWindow>,
    tabs: Retained<Tabs>,
    /// Why typing doesn't work, hidden when it does
    trouble: Retained<NSBox>,
    trouble_text: Retained<NSTextField>,
    trouble_button: Retained<NSButton>,
    quit: Retained<NSButton>,
    switches: Vec<Retained<NSSwitch>>,
    method: Retained<NSPopUpButton>,
    tone: Retained<NSPopUpButton>,
    hotkey: Retained<NSPopUpButton>,
    shortcuts: Retained<NSTableView>,
    edit: Retained<NSButton>,
    remove: Retained<NSButton>,
    export: Retained<NSButton>,
    apps: Retained<NSTableView>,
    forget: Retained<NSButton>,
}

/// Why nothing is typed
#[derive(Clone, Copy, PartialEq, Eq)]
enum Trouble {
    NotRunning,
    NotAllowed,
    PartlyAllowed,
}

impl Trouble {
    fn find() -> Option<Self> {
        if !link::running(Role::Typing) {
            Some(Self::NotRunning)
        } else if permission::partial() {
            Some(Self::PartlyAllowed)
        } else if !permission::granted() {
            Some(Self::NotAllowed)
        } else {
            None
        }
    }
}

struct State {
    trouble: Cell<Option<Trouble>>,
    path: PathBuf,
    /// What the window shows
    shown: RefCell<Settings>,
    /// When the file shown was written
    seen: Cell<Option<SystemTime>>,
    controls: RefCell<Option<Controls>>,
}

define_class!(
    // SAFETY: NSObject has no requirements for subclasses, and this has no Drop
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GoRushSettings"]
    #[ivars = State]
    struct Controller;

    // SAFETY: every action takes the sender, as AppKit passes it
    impl Controller {
        #[unsafe(method(switched:))]
        fn switched(&self, sender: &NSSwitch) {
            let on = sender.state() == NSControlStateValueOn;
            if let Some((_, _, field)) = SWITCHES.get(sender.tag() as usize) {
                self.update(|settings| *field(settings) = on);
            }
        }

        #[unsafe(method(chose:))]
        fn chose(&self, _sender: &NSPopUpButton) {
            let Some((method, tone, hotkey)) = self.with(|controls| {
                (
                    controls.method.indexOfSelectedItem() as usize,
                    controls.tone.indexOfSelectedItem(),
                    controls.hotkey.indexOfSelectedItem() as usize,
                )
            }) else {
                return;
            };
            self.update(|settings| {
                settings.method = Method::ALL.get(method).copied().unwrap_or_default();
                settings.modern_tone = tone == 0;
                settings.hotkey = Hotkey::ALL.get(hotkey).copied().unwrap_or_default();
            });
        }

        #[unsafe(method(addShortcut:))]
        fn add_shortcut(&self, _sender: &AnyObject) {
            self.ask_shortcut(None);
        }

        #[unsafe(method(editShortcut:))]
        fn edit_shortcut(&self, _sender: &AnyObject) {
            if let Some(shortcut) = self.selected_shortcut() {
                self.ask_shortcut(Some(shortcut));
            }
        }

        #[unsafe(method(removeShortcut:))]
        fn remove_shortcut(&self, _sender: &AnyObject) {
            if let Some(Shortcut { trigger, .. }) = self.selected_shortcut() {
                self.update(|settings| settings.shortcuts.retain(|old| old.trigger != trigger));
            }
        }

        #[unsafe(method(importShortcuts:))]
        fn import_shortcuts(&self, _sender: &AnyObject) {
            self.import();
        }

        #[unsafe(method(exportShortcuts:))]
        fn export_shortcuts(&self, _sender: &AnyObject) {
            self.export();
        }

        #[unsafe(method(choseForApp:))]
        fn chose_for_app(&self, sender: &NSPopUpButton) {
            let app = self.app_at(sender.tag());
            let vietnamese = sender.indexOfSelectedItem() == 0;
            if let Some(app) = app {
                self.update(|settings| {
                    settings.apps.insert(app, vietnamese);
                });
            }
        }

        #[unsafe(method(forgetApp:))]
        fn forget_app(&self, _sender: &AnyObject) {
            let row = self.with(|controls| controls.apps.selectedRow());
            if let Some(app) = row.and_then(|row| self.app_at(row)) {
                self.update(|settings| {
                    settings.apps.remove(&app);
                });
            }
        }

        #[unsafe(method(reset:))]
        fn reset(&self, _sender: &AnyObject) {
            let alert = self.alert(
                "Khôi phục mặc định?",
                "Mọi tùy chọn về như lúc mới cài. Bảng gõ tắt và các ứng dụng đã nhớ được giữ lại.",
            );
            alert.addButtonWithTitle(&text("Khôi phục"));
            alert.addButtonWithTitle(&text("Hủy"));
            if alert.runModal() == NSAlertFirstButtonReturn {
                self.update(Settings::reset);
            }
        }

        #[unsafe(method(openFile:))]
        fn open_file(&self, _sender: &AnyObject) {
            if !self.ivars().path.exists() {
                self.update(|_| {});
            }
            // TextEdit: few computers know what to open a .toml file with
            let opened = std::process::Command::new("/usr/bin/open")
                .arg("-t")
                .arg(&self.ivars().path)
                .spawn();
            self.report("Không mở được tệp cài đặt", opened.map(drop));
        }

        #[unsafe(method(solveTrouble:))]
        fn solve_trouble(&self, _sender: &AnyObject) {
            match self.ivars().trouble.get() {
                Some(Trouble::NotRunning) => {
                    self.report("Không mở được Gõ Rush", link::run_self(None));
                }
                Some(Trouble::NotAllowed | Trouble::PartlyAllowed) => permission::guide(self.mtm(), false),
                None => {}
            }
        }

        #[unsafe(method(quitTyping:))]
        fn quit_typing(&self, _sender: &AnyObject) {
            link::tell(link::QUIT);
        }

        #[unsafe(method(checkUpdate:))]
        fn check_update(&self, _sender: &AnyObject) {
            self.report(
                "Không kiểm tra được bản mới",
                link::run_self(Some(link::UPDATE_ARGUMENT)),
            );
        }

        #[unsafe(method(quitSettings:))]
        fn quit_settings(&self, _notification: &NSNotification) {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }

        #[unsafe(method(comeForward:))]
        fn come_forward(&self, _notification: &NSNotification) {
            self.with(|controls| {
                controls.window.deminiaturize(None);
                controls.window.makeKeyAndOrderFront(None);
            });
            #[allow(deprecated)]
            NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
        }

        #[unsafe(method(openPage:))]
        fn open_page(&self, sender: &NSButton) {
            let url = match sender.tag() {
                0 => HOME_PAGE_URL,
                1 => NEWS_URL,
                _ => SOURCE_PAGE_URL,
            };
            if let Some(url) = NSURL::URLWithString(&text(url)) {
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
        }

        #[unsafe(method(refresh:))]
        fn refresh(&self, _timer: &NSTimer) {
            if self.ivars().trouble.get() != Trouble::find() {
                self.show_trouble();
            }
            let path = &self.ivars().path;
            let modified = modified(path);
            if self.ivars().seen.replace(modified) == modified {
                return;
            }
            // Half-typed by hand, perhaps: wait for a version that makes sense
            if let Some(settings) = Settings::load(path) {
                if *self.ivars().shown.borrow() != settings {
                    // Perhaps edited by hand, which the typing process would not notice
                    link::tell(link::SETTINGS_CHANGED);
                }
                self.show(settings);
            }
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn quits_with_the_window(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSControlTextEditingDelegate for Controller {}

    unsafe impl NSTableViewDataSource for Controller {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, table: &NSTableView) -> NSInteger {
            let settings = self.ivars().shown.borrow();
            if self.is_apps(table) {
                settings.apps.len() as NSInteger
            } else {
                settings.shortcuts.len() as NSInteger
            }
        }
    }

    unsafe impl NSTableViewDelegate for Controller {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn cell(
            &self,
            table: &NSTableView,
            column: Option<&NSTableColumn>,
            row: NSInteger,
        ) -> Option<Retained<NSView>> {
            self.view_in(table, column, row)
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn selected(&self, _notification: &NSNotification) {
            self.enable_list_buttons();
        }
    }
);

define_class!(
    // SAFETY: what is overridden calls super, and this has no Drop
    #[unsafe(super(NSTabViewController))]
    #[thread_kind = MainThreadOnly]
    #[name = "GoRushTabs"]
    struct Tabs;

    impl Tabs {
        #[unsafe(method(tabView:didSelectTabViewItem:))]
        fn selected(&self, tabs: &NSTabView, item: Option<&NSTabViewItem>) {
            // SAFETY: the signature of the method overridden
            unsafe { msg_send![super(self), tabView: tabs, didSelectTabViewItem: item] }
            // Not there yet while the first page is being added
            if let (Some(window), Some(page)) = (self.view().window(), item) {
                fit(&window, page);
            }
        }

        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn item(
            &self,
            toolbar: &NSToolbar,
            page: &NSToolbarItemIdentifier,
            inserted: bool,
        ) -> Option<Retained<NSToolbarItem>> {
            // SAFETY: the signature of the method overridden
            let item: Option<Retained<NSToolbarItem>> = unsafe {
                msg_send![super(self), toolbar: toolbar, itemForItemIdentifier: page, willBeInsertedIntoToolbar: inserted]
            };
            // Otherwise each is as wide as its name
            #[allow(deprecated)] // The constraints to use instead only work on items with a view
            if let Some(item) = &item {
                item.setMinSize(TAB_SIZE);
                item.setMaxSize(TAB_SIZE);
            }
            item
        }

        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn items(&self, toolbar: &NSToolbar) -> Retained<NSArray<NSToolbarItemIdentifier>> {
            // SAFETY: the signature of the method overridden
            let pages: Retained<NSArray<NSToolbarItemIdentifier>> =
                unsafe { msg_send![super(self), toolbarDefaultItemIdentifiers: toolbar] };
            apart(&pages)
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn allowed_items(&self, toolbar: &NSToolbar) -> Retained<NSArray<NSToolbarItemIdentifier>> {
            // SAFETY: the signature of the method overridden
            let pages: Retained<NSArray<NSToolbarItemIdentifier>> =
                unsafe { msg_send![super(self), toolbarAllowedItemIdentifiers: toolbar] };
            apart(&pages)
        }
    }

    unsafe impl NSObjectProtocol for Tabs {}
);

/// With room between the items of the toolbar
fn apart(pages: &NSArray<NSToolbarItemIdentifier>) -> Retained<NSArray<NSToolbarItemIdentifier>> {
    let mut items = Vec::new();
    for page in pages {
        if !items.is_empty() {
            // SAFETY: a constant of the system
            items.push(unsafe { NSToolbarSpaceItemIdentifier }.retain());
        }
        items.push(page);
    }
    NSArray::from_retained_slice(&items)
}

impl Tabs {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: the signature of NSObject's init
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

/// Gives the window the height of the page, with its title bar where it was
fn fit(window: &NSWindow, page: &NSTabViewItem) {
    let Some(holder) = page.viewController(window.mtm()) else {
        return;
    };
    let size = form::size_in(&holder.view());
    holder.setPreferredContentSize(size);
    let before = window.frame();
    // The toolbar is not part of what frameRectForContentRect: counts
    let bars = before.size.height - window.contentLayoutRect().size.height;
    let height = size.height + bars;
    let top = before.origin.y + before.size.height;
    let frame = NSRect::new(
        NSPoint::new(before.origin.x, top - height),
        NSSize::new(before.size.width, height),
    );
    window.setFrame_display_animate(frame, true, window.isVisible());
}

/// Shows the window, and returns when the app quits
pub fn open() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Ok(_claimed) = link::claim(Role::Settings) else {
        return link::tell(link::SHOW_SETTINGS);
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.setMainMenu(Some(&form::main_menu(mtm)));

    let controller = Controller::new(mtm, Settings::path());
    app.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    controller.build();
    // SAFETY: the controller has this action, and lives until the app quits
    unsafe {
        link::listen(&controller, sel!(comeForward:), link::SHOW_SETTINGS);
        link::listen(&controller, sel!(quitSettings:), link::CLOSE_SETTINGS);
    }
    // SAFETY: the controller has this action, and lives until the app quits
    let _refresh = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            REFRESH_SECONDS,
            &controller,
            sel!(refresh:),
            None,
            true,
        )
    };
    controller.with(|controls| {
        controls.window.center();
        controls.window.makeKeyAndOrderFront(None);
    });
    #[allow(deprecated)] // `activate` alone doesn't bring an app started from a terminal forward
    app.activateIgnoringOtherApps(true);
    app.run();
}

/// Fills its square, unlike the icon of an app: too large for the Dock
pub fn logo() -> Option<Retained<NSImage>> {
    let svg = NSData::with_bytes(include_bytes!("../../../../assets/logo.svg"));
    NSImage::initWithData(NSImage::alloc(), &svg)
}

impl Controller {
    fn new(mtm: MainThreadMarker, path: PathBuf) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(State {
            shown: RefCell::new(Settings::load(&path).unwrap_or_default()),
            seen: Cell::new(modified(&path)),
            controls: RefCell::default(),
            trouble: Cell::new(None),
            path,
        });
        // SAFETY: the signature of NSObject's init
        unsafe { msg_send![super(this), init] }
    }

    /// `None` until the window is there. Controls are only borrowed: AppKit may call back at any
    /// time, and nobody replaces them.
    fn with<T>(&self, f: impl FnOnce(&Controls) -> T) -> Option<T> {
        self.ivars().controls.borrow().as_ref().map(f)
    }

    fn is_apps(&self, table: &NSTableView) -> bool {
        self.with(|controls| std::ptr::eq(&*controls.apps, table))
            .unwrap_or(false)
    }

    fn view_in(
        &self,
        table: &NSTableView,
        column: Option<&NSTableColumn>,
        row: NSInteger,
    ) -> Option<Retained<NSView>> {
        let mtm = self.mtm();
        let first = column?.identifier().to_string() == "0";
        let settings = self.ivars().shown.borrow();
        let string = if self.is_apps(table) {
            let (app, &vietnamese) = settings.apps.iter().nth(row as usize)?;
            if !first {
                let choice = popup(mtm, &["Tiếng Việt", "Tiếng Anh"], self, sel!(choseForApp:));
                choice.setBordered(false);
                choice.setTag(row);
                choice.selectItemAtIndex(!vietnamese as NSInteger);
                return Some(form::cell(mtm, &choice));
            }
            app
        } else {
            let shortcut = settings.shortcuts.get(row as usize)?;
            if first {
                &shortcut.trigger
            } else {
                &shortcut.text
            }
        };
        let words = label(mtm, string);
        words.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        words.setToolTip(Some(&text(string)));
        words.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        Some(form::cell(mtm, &words))
    }

    fn build(&self) {
        let mtm = self.mtm();
        let switches: Vec<_> = (0..SWITCHES.len())
            .map(|tag| {
                let switch = NSSwitch::new(mtm);
                switch.setControlSize(NSControlSize::Small);
                switch.setTag(tag as NSInteger);
                // SAFETY: this has the action, and lives until the app quits
                unsafe {
                    switch.setTarget(Some(self));
                    switch.setAction(Some(sel!(switched:)));
                }
                switch
            })
            .collect();
        let switch_row = |tag: usize| {
            let (name, note, _) = SWITCHES[tag];
            row(mtm, name, note, &switches[tag])
        };
        let action = |title: &str, action| button(mtm, title, self, action);
        let choice = |names: &[&str]| popup(mtm, names, self, sel!(chose:));

        let method = choice(&["Telex (as ra á)", "VNI (a1 ra á)"]);
        let tone = choice(&["Kiểu mới (hoà)", "Kiểu cũ (hòa)"]);
        let hotkey = choice(&Hotkey::ALL.map(hotkey_name));
        let trouble_button = action("", sel!(solveTrouble:));
        let (trouble_row, trouble_text) = form::named_row(mtm, "", "", &trouble_button);
        let trouble = group(mtm, &[&trouble_row]);
        let basic = page(
            mtm,
            &[
                &trouble,
                &group(mtm, &[&switch_row(VIETNAMESE)]),
                &group(
                    mtm,
                    &[
                        &row(mtm, "Kiểu gõ", "", &method),
                        &row(mtm, "Đặt dấu", "", &tone),
                        &row(mtm, "Phím chuyển Việt/Anh", "", &hotkey),
                    ],
                ),
                &group(mtm, &[&switch_row(CAPITALIZE), &switch_row(SOUND)]),
                &group(mtm, &[&switch_row(CHECK_UPDATES)]),
            ],
        );

        let (shortcut_list, shortcuts) =
            form::table(mtm, [("Chữ tắt", 120.0), ("Nội dung", 290.0)], 200.0);
        let edit = action("Sửa…", sel!(editShortcut:));
        let remove = action("Xóa", sel!(removeShortcut:));
        let export = action("Xuất ra tệp…", sel!(exportShortcuts:));
        let shortcuts_page = page(
            mtm,
            &[
                &group(mtm, &[&switch_row(EXPAND), &switch_row(EXPAND_IN_ENGLISH)]),
                &shortcut_list,
                &across(
                    mtm,
                    &[
                        &action("Thêm…", sel!(addShortcut:)),
                        &edit,
                        &remove,
                        &action("Nhập từ tệp…", sel!(importShortcuts:)),
                        &export,
                    ],
                ),
                &caption(
                    mtm,
                    "Nhập và xuất được bảng gõ tắt của UniKey (ukmacro.txt).",
                    form::INNER_WIDTH,
                ),
            ],
        );

        let (app_list, apps) = form::table(mtm, [("Ứng dụng", 260.0), ("Đang nhớ", 150.0)], 200.0);
        let forget = action("Quên", sel!(forgetApp:));
        let apps_page = page(
            mtm,
            &[
                &group(mtm, &[&switch_row(REMEMBER_APPS)]),
                &app_list,
                &forget,
                &caption(
                    mtm,
                    "Chuyển Việt/Anh khi đang ở ứng dụng nào thì ứng dụng đó tự vào danh sách.",
                    form::INNER_WIDTH,
                ),
            ],
        );

        let quit = action("Thoát Gõ Rush", sel!(quitTyping:));
        let advanced = page(
            mtm,
            &[
                &heading(mtm, "Chính tả và tiếng Anh"),
                &group(
                    mtm,
                    &[
                        &switch_row(CHECK_SPELLING),
                        &switch_row(RESTORE_ENGLISH),
                        &switch_row(FOREIGN_CONSONANTS),
                        &switch_row(TAKE_BACK),
                        &switch_row(ESC_RESTORES),
                    ],
                ),
                &heading(mtm, "Chỉ với kiểu gõ Telex"),
                &group(mtm, &[&switch_row(W_TYPES_U), &switch_row(BRACKETS)]),
                &heading(mtm, "Hệ thống"),
                &group(mtm, &[&switch_row(ACCEPT_SENT_KEYS)]),
                &across(
                    mtm,
                    &[
                        &action("Khôi phục mặc định…", sel!(reset:)),
                        &action("Mở tệp cài đặt", sel!(openFile:)),
                        &quit,
                    ],
                ),
            ],
        );

        let about = self.about();
        let tabs = Tabs::new(mtm);
        tabs.setTabStyle(NSTabViewControllerTabStyle::Toolbar);
        for (name, symbol, view) in [
            ("Cơ bản", "keyboard", &basic),
            ("Gõ tắt", "text.badge.plus", &shortcuts_page),
            ("Ứng dụng", "macwindow.on.rectangle", &apps_page),
            ("Nâng cao", "gearshape.2", &advanced),
            ("Giới thiệu", "info.circle", &about),
        ] {
            let holder = NSViewController::new(mtm);
            holder.setView(&form::hang(mtm, view));
            // The window takes the size of the page shown
            holder.setPreferredContentSize(view.fittingSize());
            holder.setTitle(Some(&text(name)));
            let tab = NSTabViewItem::tabViewItemWithViewController(&holder);
            tab.setLabel(&text(name));
            tab.setImage(
                NSImage::imageWithSystemSymbolName_accessibilityDescription(&text(symbol), None)
                    .as_deref(),
            );
            tabs.addTabViewItem(&tab);
        }
        // For pictures of every page (scripts/checks/settings.sh)
        let first = std::env::var("GORUSH_PAGE").ok();
        if let Some(index) = first.and_then(|page| page.parse().ok()) {
            if (0..tabs.tabViewItems().len() as NSInteger).contains(&index) {
                tabs.setSelectedTabViewItemIndex(index);
            }
        }
        let window = NSWindow::windowWithContentViewController(&tabs);
        window.setStyleMask(
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable,
        );
        window.setToolbarStyle(NSWindowToolbarStyle::Preference);

        for table in [&shortcuts, &apps] {
            // SAFETY: this lives until the app quits
            unsafe {
                table.setDataSource(Some(ProtocolObject::from_ref(self)));
                table.setDelegate(Some(ProtocolObject::from_ref(self)));
            }
        }
        // SAFETY: as above, and this has the action
        unsafe {
            shortcuts.setTarget(Some(self));
            shortcuts.setDoubleAction(Some(sel!(editShortcut:)));
        }
        self.ivars().controls.replace(Some(Controls {
            window,
            tabs,
            trouble,
            trouble_text,
            trouble_button,
            quit,
            switches,
            method,
            tone,
            hotkey,
            shortcuts,
            edit,
            remove,
            export,
            apps,
            forget,
        }));
        self.show_options();
        self.show_lists();
        self.show_trouble();
    }

    fn about(&self) -> Retained<NSStackView> {
        let mtm = self.mtm();
        let name = label(mtm, "Gõ Rush");
        name.setFont(Some(&NSFont::boldSystemFontOfSize(22.0)));
        let version = caption(
            mtm,
            concat!("Phiên bản ", env!("CARGO_PKG_VERSION")),
            form::INNER_WIDTH,
        );
        let names = form::stack(
            mtm,
            NSUserInterfaceLayoutOrientation::Vertical,
            2.0,
            &[&name, &label(mtm, "Bộ gõ tiếng Việt cho macOS"), &version],
        );
        let picture = NSImageView::new(mtm);
        picture.setImage(logo().as_deref());
        picture.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        form::fix_width(&picture, 64.0);
        form::fix_height(&picture, 64.0);
        let top = across(mtm, &[&picture, &names]);
        top.setSpacing(16.0);

        let page_button = |title: &str, tag: NSInteger| {
            let button = button(mtm, title, self, sel!(openPage:));
            button.setTag(tag);
            button
        };
        let note = |string: &str| {
            let note = NSTextField::wrappingLabelWithString(&text(string), mtm);
            note.setPreferredMaxLayoutWidth(form::INNER_WIDTH);
            note
        };
        page(
            mtm,
            &[
                &top,
                &note(
                    "Chữ bạn gõ không rời khỏi máy: Gõ Rush chỉ vào mạng để tìm và tải bản mới.\n\
                     Miễn phí, mã nguồn mở theo giấy phép MIT.",
                ),
                &across(
                    mtm,
                    &[
                        &button(mtm, "Kiểm tra bản mới", self, sel!(checkUpdate:)),
                        &page_button("Trang Gõ Rush", 0),
                        &page_button("Có gì mới", 1),
                    ],
                ),
                &caption(
                    mtm,
                    "Ghép chữ bằng bamboo-core, © 2018 Luong Thanh Lam, © 2024 nguien, giấy phép \
                     MIT. Từ điển đếm từ Tatoeba (CC BY) và Wikipedia (CC BY-SA).",
                    form::INNER_WIDTH,
                ),
                &page_button("Trang bamboo-core", 2),
            ],
        )
    }

    fn update(&self, change: impl FnOnce(&mut Settings)) {
        let (settings, saved) = Settings::update(&self.ivars().path, change);
        if saved.is_ok() {
            link::tell(link::SETTINGS_CHANGED);
        }
        self.show(settings);
        self.report("Chưa lưu được cài đặt", saved);
    }

    fn show(&self, settings: Settings) {
        let before = self.ivars().shown.replace(settings.clone());
        self.show_options();
        if before.shortcuts != settings.shortcuts || before.apps != settings.apps {
            self.show_lists();
        }
    }

    fn show_trouble(&self) {
        let trouble = Trouble::find();
        self.ivars().trouble.set(trouble);
        let (what, solution) = match trouble {
            Some(Trouble::NotRunning) => ("Gõ Rush đang tắt", "Mở Gõ Rush"),
            Some(Trouble::NotAllowed) => ("macOS chưa cho Gõ Rush gõ chữ", "Cho phép…"),
            Some(Trouble::PartlyAllowed) => ("macOS mới cho phép với vài ứng dụng", "Cho phép…"),
            None => ("", ""),
        };
        self.with(|controls| {
            controls
                .quit
                .setEnabled(trouble != Some(Trouble::NotRunning));
            controls.trouble_text.setStringValue(&text(what));
            controls.trouble_button.setTitle(&text(solution));
            controls.trouble.setHidden(trouble.is_none());
            let shown = controls.tabs.selectedTabViewItemIndex();
            if let Ok(shown) = usize::try_from(shown) {
                fit(
                    &controls.window,
                    &controls.tabs.tabViewItems().objectAtIndex(shown),
                );
            }
        });
    }

    fn show_options(&self) {
        let mut settings = self.ivars().shown.borrow().clone();
        self.with(|controls| {
            for (switch, (_, _, field)) in controls.switches.iter().zip(SWITCHES) {
                let state = if *field(&mut settings) {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                };
                // Set again, it would cut its own animation short
                if switch.state() != state {
                    switch.setState(state);
                }
            }
            let telex = settings.method == Method::Telex;
            for (tag, on) in [
                (EXPAND_IN_ENGLISH, settings.expand_shortcuts),
                (RESTORE_ENGLISH, settings.check_spelling),
                (W_TYPES_U, telex),
                (BRACKETS, telex),
            ] {
                controls.switches[tag].setEnabled(on);
            }
            let position = |found: Option<usize>| found.unwrap_or_default() as NSInteger;
            controls.method.selectItemAtIndex(position(
                Method::ALL.iter().position(|&m| m == settings.method),
            ));
            controls
                .tone
                .selectItemAtIndex(!settings.modern_tone as NSInteger);
            controls.hotkey.selectItemAtIndex(position(
                Hotkey::ALL.iter().position(|&h| h == settings.hotkey),
            ));
        });
    }

    fn show_lists(&self) {
        self.with(|controls| {
            for table in [&controls.shortcuts, &controls.apps] {
                let selected = table.selectedRow();
                table.reloadData();
                if (0..table.numberOfRows()).contains(&selected) {
                    let rows = NSIndexSet::indexSetWithIndex(selected as usize);
                    table.selectRowIndexes_byExtendingSelection(&rows, false);
                }
            }
            let any = !self.ivars().shown.borrow().shortcuts.is_empty();
            controls.export.setEnabled(any);
        });
        self.enable_list_buttons();
    }

    fn enable_list_buttons(&self) {
        self.with(|controls| {
            let shortcut = controls.shortcuts.selectedRow() >= 0;
            controls.edit.setEnabled(shortcut);
            controls.remove.setEnabled(shortcut);
            controls.forget.setEnabled(controls.apps.selectedRow() >= 0);
        });
    }

    fn selected_shortcut(&self) -> Option<Shortcut> {
        let row = self.with(|controls| controls.shortcuts.selectedRow())?;
        let settings = self.ivars().shown.borrow();
        settings.shortcuts.get(usize::try_from(row).ok()?).cloned()
    }

    fn app_at(&self, row: NSInteger) -> Option<String> {
        let settings = self.ivars().shown.borrow();
        settings
            .apps
            .keys()
            .nth(usize::try_from(row).ok()?)
            .cloned()
    }

    fn alert(&self, title: &str, message: &str) -> Retained<NSAlert> {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&text(title));
        alert.setInformativeText(&text(message));
        // SAFETY: a whole image
        unsafe { alert.setIcon(logo().as_deref()) };
        alert
    }

    fn report(&self, what: &str, result: io::Result<()>) {
        if let Err(error) = result {
            let alert = self.alert(what, &error.to_string());
            alert.setAlertStyle(NSAlertStyle::Warning);
            alert.runModal();
        }
    }

    /// Asks until it is right or the user gives up. `old` is the one being changed.
    fn ask_shortcut(&self, old: Option<Shortcut>) {
        let mtm = self.mtm();
        let field = |string: &str, hint: &str| {
            let field = NSTextField::textFieldWithString(&text(string), mtm);
            field.setPlaceholderString(Some(&text(hint)));
            form::fix_width(&field, 230.0);
            field
        };
        let (trigger, content) = old
            .as_ref()
            .map_or(("", ""), |old| (&*old.trigger, &*old.text));
        let trigger = field(trigger, "ko");
        let content = field(content, "không");
        let fields = form::stack(
            mtm,
            NSUserInterfaceLayoutOrientation::Vertical,
            4.0,
            &[
                &label(mtm, "Chữ tắt"),
                &trigger,
                &label(mtm, "Nội dung"),
                &content,
            ],
        );
        fields.setCustomSpacing_afterView(10.0, &trigger);
        fields.setFrameSize(fields.fittingSize());
        // SAFETY: both are in the same window once the alert is shown
        unsafe {
            trigger.setNextKeyView(Some(&content));
            content.setNextKeyView(Some(&trigger));
        }

        let title = if old.is_some() {
            "Sửa chữ tắt"
        } else {
            "Thêm chữ tắt"
        };
        let mut focus = &trigger;
        let mut problem = String::new();
        loop {
            // A new one each time: an alert doesn't change size once it has been laid out
            let alert = self.alert(title, &problem);
            alert.addButtonWithTitle(&text("Lưu"));
            alert.addButtonWithTitle(&text("Hủy"));
            alert.setAccessoryView(Some(&fields));
            alert.layout();
            alert.window().setInitialFirstResponder(Some(focus));
            if alert.runModal() != NSAlertFirstButtonReturn {
                return;
            }
            let typed = (trigger.stringValue(), content.stringValue());
            match Shortcut::new(&typed.0.to_string(), &typed.1.to_string()) {
                Ok(new) => {
                    return self.update(|settings| {
                        if let Some(old) = &old {
                            settings.shortcuts.retain(|s| s.trigger != old.trigger);
                        }
                        settings.add_shortcuts([new]);
                    });
                }
                Err(error) => {
                    focus = match error {
                        ShortcutError::NoText | ShortcutError::LongText => &content,
                        _ => &trigger,
                    };
                    problem = format!("{error}.");
                }
            }
        }
    }

    fn import(&self) {
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setMessage(Some(&text("Chọn bảng gõ tắt")));
        if panel.runModal() != NSModalResponseOK {
            return;
        }
        let Some(path) = panel.URL().and_then(|url| url.to_file_path()) else {
            return;
        };
        let read = fs::read(&path).and_then(|file| {
            String::from_utf8(file).map_err(|_| io::Error::other("Tệp không phải UTF-8."))
        });
        let file = match read {
            Ok(file) => file,
            Err(error) => return self.report("Không đọc được tệp", Err(error)),
        };
        let (shortcuts, skipped) = unikey::parse(&file);
        let added = shortcuts.len();
        if added > 0 {
            self.update(|settings| settings.add_shortcuts(shortcuts));
        }
        let (title, message) = match (added, skipped) {
            (0, _) => (
                "Tệp không có chữ tắt nào dùng được".to_owned(),
                String::new(),
            ),
            (_, 0) => (format!("Đã nhập {added} chữ tắt"), String::new()),
            _ => (
                format!("Đã nhập {added} chữ tắt"),
                format!("Bỏ qua {skipped} dòng không hợp lệ."),
            ),
        };
        self.alert(&title, &message).runModal();
    }

    fn export(&self) {
        let panel = NSSavePanel::savePanel(self.mtm());
        panel.setMessage(Some(&text("Lưu bảng gõ tắt")));
        panel.setNameFieldStringValue(&text("ukmacro.txt"));
        if panel.runModal() != NSModalResponseOK {
            return;
        }
        let Some(path) = panel.URL().and_then(|url| url.to_file_path()) else {
            return;
        };
        let file = unikey::format(&self.ivars().shown.borrow().shortcuts);
        self.report("Không ghi được tệp", fs::write(path, file));
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|file| file.modified()).ok()
}
