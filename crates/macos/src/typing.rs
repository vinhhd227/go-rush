//! The typing process: the icon in the menu bar, and what decides whether the event tap is there

use std::cell::{Cell, OnceCell, RefCell};
use std::io;
use std::time::{Duration, SystemTime};

use gorush_app::{Method, Settings};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{
    define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2_app_kit::*;
use objc2_foundation::*;

use crate::link::{self, Role};
use crate::{focus, input_source, other_ime, permission, tap};

/// How soon typing starts once the user has allowed it
const TICK_SECONDS: f64 = 1.0;
/// Not while the computer is still busy starting
const FIRST_UPDATE_CHECK: Duration = Duration::from_secs(60);
/// The check itself sees to it that the server is only asked once a day
const NEXT_UPDATE_CHECKS: Duration = Duration::from_secs(6 * 60 * 60);
const ICON_SIZE: f64 = 18.0;

thread_local! {
    static TYPING: OnceCell<Retained<Typing>> = const { OnceCell::new() };
}

struct State {
    item: Retained<NSStatusItem>,
    /// Vietnamese, English
    icons: [Option<Retained<NSImage>>; 2],
    /// The app typed in, `None` when that is no app to remember a choice for
    app: RefCell<Option<String>>,
    /// The keyboard of macOS that composes by itself, if one is chosen
    composing: RefCell<Option<String>>,
    /// An app keeps the keyboard to itself
    locked: Cell<bool>,
    told_not_saved: Cell<bool>,
    /// By the clock, which unlike `Instant` goes on while the computer sleeps
    next_update_check: Cell<SystemTime>,
}

define_class!(
    // SAFETY: NSObject has no requirements for subclasses, and this has no Drop
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GoRushTyping"]
    #[ivars = State]
    struct Typing;

    // SAFETY: every action takes the sender, as AppKit passes it
    impl Typing {
        #[unsafe(method(toggle:))]
        fn toggle_chosen(&self, _sender: &AnyObject) {
            self.toggle();
        }

        #[unsafe(method(chooseMethod:))]
        fn choose_method(&self, sender: &NSMenuItem) {
            if let Some(&method) = Method::ALL.get(sender.tag() as usize) {
                self.change(|settings| settings.method = method);
            }
        }

        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _sender: &AnyObject) {
            self.report(
                "Không mở được cửa sổ cài đặt",
                link::run_self(Some(link::SETTINGS_ARGUMENT)),
            );
        }

        #[unsafe(method(allow:))]
        fn allow(&self, _sender: &AnyObject) {
            permission::guide(self.mtm(), false);
        }

        #[unsafe(method(checkUpdate:))]
        fn check_update(&self, _sender: &AnyObject) {
            self.report(
                "Không kiểm tra được bản mới",
                link::run_self(Some(link::UPDATE_ARGUMENT)),
            );
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _sender: &AnyObject) {
            tap::remove();
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _timer: &NSTimer) {
            self.follow_permission();
            let locked = input_source::locked();
            if self.ivars().locked.replace(locked) != locked {
                self.refresh();
            }
            if SystemTime::now() >= self.ivars().next_update_check.get() {
                let next = SystemTime::now() + NEXT_UPDATE_CHECKS;
                self.ivars().next_update_check.set(next);
                if settings().check_updates {
                    let _ = link::run_self(Some(link::CHECK_UPDATE_ARGUMENT));
                }
            }
        }

        #[unsafe(method(settingsChanged:))]
        fn settings_changed(&self, _notification: &NSNotification) {
            if let Some(settings) = Settings::load(&Settings::path()) {
                tap::with_session(|session| session.apply(settings));
                self.refresh();
            }
        }

        #[unsafe(method(appSwitched:))]
        fn app_switched(&self, _notification: &NSNotification) {
            self.follow_app();
        }

        #[unsafe(method(keyboardChanged:))]
        fn keyboard_changed(&self, _notification: &NSNotification) {
            self.follow_keyboard();
        }
    }

    unsafe impl NSObjectProtocol for Typing {}

    unsafe impl NSApplicationDelegate for Typing {}
);

fn settings() -> Settings {
    tap::with_session(|session| session.settings().clone())
}

/// Between Vietnamese and English, with the hotkey
pub fn toggle() {
    TYPING.with(|typing| {
        if let Some(typing) = typing.get() {
            typing.toggle();
        }
    });
}

/// `updated`: this version was just put in the place of another
pub fn run(updated: bool) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Ok(_claimed) = link::claim(Role::Typing) else {
        return link::tell(link::OPENED_AGAIN);
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let test_mode = std::env::var_os("GORUSH_TEST_INPUT").is_some();
    let others = other_ime::running();
    if !test_mode && !others.is_empty() && !go_on_beside(mtm, &others.join(", ")) {
        return;
    }
    if test_mode {
        tap::accept_sent_keys();
    }

    // macOS slows down apps without a window, but keys wait for this one
    let _awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep
            | NSActivityOptions::LatencyCritical,
        &NSString::from_str("Gõ tiếng Việt"),
    );
    gorush_app::load_dictionaries();
    if let Some(settings) = Settings::load(&Settings::path()) {
        tap::with_session(|session| session.apply(settings));
    }

    let typing = Typing::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*typing)));
    typing.listen();
    TYPING.with(|cell| {
        let _ = cell.set(typing.clone());
    });
    typing.follow_app();
    typing.follow_keyboard();
    if !permission::granted() {
        permission::ask();
    }
    typing.follow_permission();
    if updated && !permission::granted() {
        let block = block2::RcBlock::new(move || permission::guide(mtm, true));
        // SAFETY: the block takes nothing
        unsafe { NSRunLoop::mainRunLoop().performBlock(&block) };
    }
    app.run();
}

/// Asks whether to run while others do
fn go_on_beside(mtm: MainThreadMarker, others: &str) -> bool {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&format!(
        "Đang chạy bộ gõ khác: {others}"
    )));
    alert.setInformativeText(&NSString::from_str(
        "Hai bộ gõ cùng bật tiếng Việt sẽ gõ sai chữ. Nên thoát bộ gõ kia rồi mở lại Gõ Rush.",
    ));
    // SAFETY: a whole image
    unsafe { alert.setIcon(crate::settings::logo().as_deref()) };
    alert.addButtonWithTitle(&NSString::from_str("Thoát Gõ Rush"));
    alert.addButtonWithTitle(&NSString::from_str("Vẫn mở"));
    bring_forward(mtm);
    alert.runModal() == NSAlertSecondButtonReturn
}

fn bring_forward(mtm: MainThreadMarker) {
    #[allow(deprecated)] // `activate` alone leaves an app without windows behind
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
}

impl Typing {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
        let icon = |svg: &[u8]| {
            let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(svg))?;
            image.setSize(NSSize::new(ICON_SIZE, ICON_SIZE));
            Some(image)
        };
        let this = Self::alloc(mtm).set_ivars(State {
            item,
            icons: [
                icon(include_bytes!("../../../assets/tray-vi-small.svg")),
                icon(include_bytes!("../../../assets/tray-en-small.svg")),
            ],
            app: RefCell::default(),
            composing: RefCell::default(),
            locked: Cell::new(false),
            told_not_saved: Cell::new(false),
            next_update_check: Cell::new(SystemTime::now() + FIRST_UPDATE_CHECK),
        });
        // SAFETY: the signature of NSObject's init
        unsafe { msg_send![super(this), init] }
    }

    fn listen(&self) {
        // SAFETY: this has all these actions, each of which takes what it is sent, and lives until
        // the app quits
        unsafe {
            link::listen(self, sel!(settingsChanged:), link::SETTINGS_CHANGED);
            link::listen(self, sel!(openSettings:), link::OPENED_AGAIN);
            link::listen(self, sel!(quit:), link::QUIT);
            NSDistributedNotificationCenter::defaultCenter().addObserver_selector_name_object(
                self,
                sel!(keyboardChanged:),
                Some(&NSString::from_str(&input_source::changed_notification())),
                None,
            );
            NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .addObserver_selector_name_object(
                    self,
                    sel!(appSwitched:),
                    Some(NSWorkspaceDidActivateApplicationNotification),
                    None,
                );
            let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                TICK_SECONDS,
                self,
                sel!(tick:),
                None,
                true,
            );
            // Also while a menu is open
            NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
        }
    }

    fn follow_app(&self) {
        tap::lost_track();
        let app = focus::app_in_front();
        if let Some(app) = &app {
            let vietnamese = settings().vietnamese_in(app);
            if vietnamese != settings().vietnamese {
                self.change(|settings| settings.vietnamese = vietnamese);
            }
        }
        self.ivars().app.replace(app);
    }

    fn follow_keyboard(&self) {
        let composing = input_source::composing();
        tap::pause(composing.is_some());
        self.ivars().composing.replace(composing);
        self.refresh();
    }

    /// The user may allow it, and take that back, at any time
    fn follow_permission(&self) {
        match (permission::granted(), tap::installed()) {
            (true, false) => {
                tap::install();
            }
            (true, true) => return tap::keep_on(),
            (false, true) => tap::remove(),
            (false, false) => {}
        }
        self.refresh();
    }

    fn toggle(&self) {
        let vietnamese = !settings().vietnamese;
        let app = self.ivars().app.borrow().clone();
        self.change(|settings| settings.choose(vietnamese, app.as_deref()));
        if settings().sound {
            NSBeep();
        }
    }

    fn change(&self, change: impl FnOnce(&mut Settings)) {
        let (settings, saved) = Settings::update(&Settings::path(), change);
        tap::with_session(|session| session.apply(settings));
        self.refresh();
        if saved.is_err() && !self.ivars().told_not_saved.replace(true) {
            self.report("Không lưu được cài đặt, lần mở sau sẽ mất thay đổi", saved);
        }
    }

    /// After whatever is being done, as that may be a key the whole system waits for
    fn report(&self, what: &str, result: io::Result<()>) {
        let Err(error) = result else { return };
        let (what, error) = (what.to_owned(), error.to_string());
        let block = block2::RcBlock::new(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&NSString::from_str(&what));
            alert.setInformativeText(&NSString::from_str(&error));
            bring_forward(mtm);
            alert.runModal();
        });
        // SAFETY: the block takes nothing
        unsafe { NSRunLoop::mainRunLoop().performBlock(&block) };
    }

    /// Shows how things are in the icon and its menu
    fn refresh(&self) {
        let settings = settings();
        let typing = tap::installed();
        let composing = self.ivars().composing.borrow();
        let locked = self.ivars().locked.get();
        let works = typing && composing.is_none() && !locked;
        let mode = if !typing {
            "macOS chưa cho phép gõ".to_owned()
        } else if composing.is_some() {
            "đang nhường bàn phím của macOS".to_owned()
        } else if locked {
            "macOS đang khóa bàn phím vì ô mật khẩu".to_owned()
        } else if settings.vietnamese {
            format!("Tiếng Việt ({})", settings.method.name())
        } else {
            "Tiếng Anh".to_owned()
        };
        if let Some(button) = self.ivars().item.button(self.mtm()) {
            button.setImage(self.ivars().icons[!settings.vietnamese as usize].as_deref());
            button.setAppearsDisabled(!works);
            button.setToolTip(Some(&NSString::from_str(&format!("Gõ Rush - {mode}"))));
        }
        self.ivars()
            .item
            .setMenu(Some(&self.menu(&settings, typing, composing.as_deref())));
    }

    fn menu(&self, settings: &Settings, typing: bool, composing: Option<&str>) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        let add = |title: &str, action: Option<Sel>, on: bool| {
            // SAFETY: this has the action, which takes the sender, and lives until the app quits
            let item = unsafe {
                let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(title),
                    action,
                    &NSString::new(),
                );
                item.setTarget(Some(self));
                item
            };
            item.setEnabled(action.is_some());
            item.setState(if on {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            menu.addItem(&item);
            item
        };
        let separator = || menu.addItem(&NSMenuItem::separatorItem(mtm));

        if !typing {
            let why = if permission::partial() {
                "macOS mới cho phép với vài ứng dụng, chưa gõ được"
            } else {
                "macOS chưa cho Gõ Rush gõ chữ"
            };
            add(why, None, false);
            add("Cho phép…", Some(sel!(allow:)), false);
            separator();
        } else if let Some(name) = composing {
            add(&format!("Bàn phím “{name}” tự ghép chữ"), None, false);
            add("Chọn ABC hoặc U.S. để dùng Gõ Rush", None, false);
            separator();
        } else if self.ivars().locked.get() {
            add("macOS đang khóa bàn phím vì ô mật khẩu", None, false);
            add(
                "Không ở ô mật khẩu mà vẫn thấy dòng này: thoát app giữ khóa",
                None,
                false,
            );
            separator();
        }
        let hotkey = crate::settings::hotkey_name(settings.hotkey);
        add(
            &format!("Gõ tiếng Việt ({hotkey})"),
            Some(sel!(toggle:)),
            settings.vietnamese,
        );
        separator();
        for (tag, method) in Method::ALL.into_iter().enumerate() {
            add(
                method.name(),
                Some(sel!(chooseMethod:)),
                method == settings.method,
            )
            .setTag(tag as NSInteger);
        }
        separator();
        add("Cài đặt…", Some(sel!(openSettings:)), false);
        add("Kiểm tra bản mới…", Some(sel!(checkUpdate:)), false);
        add("Thoát Gõ Rush", Some(sel!(quit:)), false);
        menu
    }
}
