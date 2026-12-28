//! Looks for a new version, shows what changed, and installs it only when the user says so. Runs in
//! a process of its own, so that neither the network nor this window can hold up typing.

mod install;
mod net;

use std::cell::{OnceCell, RefCell};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use gorush_app::update::{find, Checks, Update, Version};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;

use crate::link::{self, Role};
use crate::settings::form;
use form::{across, button, text};

/// Another address, on this computer, can be built in to test all this
const RELEASES: &str = match option_env!("GORUSH_TEST_RELEASES") {
    Some(address) => address,
    None => "https://api.github.com/repos/vinhhd227/go-rush/releases?per_page=30",
};
const DOWNLOAD_PAGE: &str = "https://github.com/vinhhd227/go-rush/releases";
/// As in scripts/package-macos.sh: the app alone, not the disk image
const FILE_SUFFIX: &str = "-macos.zip";
const CHANGES_HEIGHT: f64 = 200.0;
/// How soon news from the other threads shows
const REFRESH_SECONDS: f64 = 0.1;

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

struct Controls {
    window: Retained<NSWindow>,
    page: Retained<NSStackView>,
    headline: Retained<NSTextField>,
    changes: Retained<NSScrollView>,
    progress: Retained<NSProgressIndicator>,
    skip: Retained<NSButton>,
    later: Retained<NSButton>,
    install: Retained<NSButton>,
}

struct Ivars {
    controls: OnceCell<Controls>,
    state: RefCell<State>,
    events: Receiver<Event>,
    sender: Sender<Event>,
}

define_class!(
    // SAFETY: NSObject has no requirements for subclasses, and this has no Drop
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GoRushUpdate"]
    #[ivars = Ivars]
    struct Controller;

    // SAFETY: every action takes the sender, as AppKit passes it
    impl Controller {
        #[unsafe(method(refresh:))]
        fn refresh(&self, _timer: &NSTimer) {
            while let Ok(event) = self.ivars().events.try_recv() {
                self.handle(event);
            }
            #[cfg(feature = "check")]
            self.press_for_check();
        }

        #[unsafe(method(install:))]
        fn install(&self, _sender: &AnyObject) {
            let update = match &*self.ivars().state.borrow() {
                State::Found(update) if install::possible() => update.clone(),
                State::Found(_) | State::Failed(_) => return open_download_page(),
                _ => return,
            };
            self.enter(State::Downloading(update));
        }

        #[unsafe(method(skip:))]
        fn skip(&self, _sender: &AnyObject) {
            if let State::Found(update) = &*self.ivars().state.borrow() {
                let mut checks = Checks::load();
                checks.skip(&update.version);
                let _ = checks.save();
            }
            self.close();
        }

        #[unsafe(method(later:))]
        fn later(&self, _sender: &AnyObject) {
            self.close();
        }

        #[unsafe(method(comeForward:))]
        fn come_forward(&self, _notification: &NSNotification) {
            self.show(false);
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn quits_with_the_window(&self, _app: &NSApplication) -> bool {
            true
        }
    }
);

/// `automatic`: nobody asked, so only show up with news, at most once a day
pub fn open(automatic: bool) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Ok(_claimed) = link::claim(Role::Update) else {
        if !automatic {
            link::tell(link::SHOW_UPDATE);
        }
        return;
    };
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

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.setMainMenu(Some(&form::main_menu(mtm)));
    let controller = Controller::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    controller.build();
    controller.enter(state);
    // SAFETY: the controller has these actions, and lives until the app quits
    let _refresh = unsafe {
        link::listen(&controller, sel!(comeForward:), link::SHOW_UPDATE);
        NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            REFRESH_SECONDS,
            &controller,
            sel!(refresh:),
            None,
            true,
        )
    };
    controller.controls().window.center();
    controller.show(automatic);
    app.run();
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

fn open_download_page() {
    if let Some(url) = NSURL::URLWithString(&text(DOWNLOAD_PAGE)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

impl Controller {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let (sender, events) = channel();
        let this = Self::alloc(mtm).set_ivars(Ivars {
            controls: OnceCell::new(),
            state: RefCell::new(State::Checking),
            events,
            sender,
        });
        // SAFETY: the signature of NSObject's init
        unsafe { msg_send![super(this), init] }
    }

    fn controls(&self) -> &Controls {
        self.ivars().controls.get().expect("built at the start")
    }

    fn build(&self) {
        let mtm = self.mtm();
        let headline = NSTextField::wrappingLabelWithString(&text(""), mtm);
        headline.setPreferredMaxLayoutWidth(form::INNER_WIDTH);
        form::fix_width(&headline, form::INNER_WIDTH);

        let changes = NSTextView::scrollableTextView(mtm);
        changes.setBorderType(NSBorderType::BezelBorder);
        form::fix_width(&changes, form::INNER_WIDTH);
        form::fix_height(&changes, CHANGES_HEIGHT);
        if let Some(view) = text_view(&changes) {
            view.setEditable(false);
            view.setFont(Some(&NSFont::systemFontOfSize(NSFont::systemFontSize())));
            view.setTextContainerInset(NSSize::new(4.0, 8.0));
        }

        let progress = NSProgressIndicator::new(mtm);
        progress.setIndeterminate(false);
        form::fix_width(&progress, form::INNER_WIDTH);

        let skip = button(mtm, "Bỏ qua bản này", self, sel!(skip:));
        let later = button(mtm, "", self, sel!(later:));
        // Esc
        later.setKeyEquivalent(&text("\u{1b}"));
        let install = button(mtm, "", self, sel!(install:));
        let buttons = across(mtm, &[]);
        buttons.addView_inGravity(&skip, NSStackViewGravity::Leading);
        buttons.addView_inGravity(&later, NSStackViewGravity::Trailing);
        buttons.addView_inGravity(&install, NSStackViewGravity::Trailing);
        form::fix_width(&buttons, form::INNER_WIDTH);

        let page = form::page(mtm, &[&headline, &changes, &progress, &buttons]);
        // SAFETY: the window is kept until the app quits
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(NSPoint::ZERO, NSSize::new(form::WIDTH, 100.0)),
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::Miniaturizable,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitle(&text("Cập nhật Gõ Rush"));
        window.setContentView(Some(&form::hang(mtm, &page)));
        let _ = self.ivars().controls.set(Controls {
            window,
            page,
            headline,
            changes,
            progress,
            skip,
            later,
            install,
        });
    }

    /// `quietly`: the user may be in the middle of a word, and the next key would press a button
    fn show(&self, quietly: bool) {
        let window = &self.controls().window;
        if quietly {
            window.orderFrontRegardless();
            return;
        }
        window.deminiaturize(None);
        window.makeKeyAndOrderFront(None);
        #[allow(deprecated)] // `activate` alone leaves it behind the app in front
        NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
    }

    fn close(&self) {
        self.controls().window.close();
    }

    fn enter(&self, state: State) {
        let sender = self.ivars().sender.clone();
        match &state {
            State::Checking => {
                thread::spawn(move || sender.send(Event::Checked(check())));
            }
            State::Downloading(update) => {
                let update = update.clone();
                self.controls().progress.setDoubleValue(0.0);
                thread::spawn(move || {
                    let result = install::download(&update, |percent| {
                        let _ = sender.send(Event::Progress(percent));
                    });
                    sender.send(Event::Downloaded(result))
                });
            }
            _ => {}
        }
        self.ivars().state.replace(state);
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
            Event::Progress(percent) => self.controls().progress.setDoubleValue(percent.into()),
            Event::Downloaded(result) => match result.and_then(|new| install::install(&new)) {
                Ok(()) => self.close(),
                Err(error) => self.enter(State::Failed(format!("Cập nhật chưa xong: {error}."))),
            },
        }
    }

    /// Tells scripts/checks/update.sh what the window says, then presses the button it asks for
    #[cfg(feature = "check")]
    fn press_for_check(&self) {
        thread_local! {
            static TOLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        let Ok(press) = std::env::var("GORUSH_PRESS") else {
            return;
        };
        let waiting = matches!(
            *self.ivars().state.borrow(),
            State::Checking | State::Downloading(_)
        );
        let controls = self.controls();
        let button = match &*press {
            "install" => &controls.install,
            "skip" => &controls.skip,
            _ => &controls.later,
        };
        if waiting || TOLD.replace(true) && button.isHidden() {
            return;
        }
        println!("{}", controls.headline.stringValue());
        if let Some(view) = text_view(&controls.changes).filter(|_| !controls.changes.isHidden()) {
            println!("{}", view.string());
        }
        // Time for a picture
        std::thread::sleep(std::time::Duration::from_millis(800));
        let failed = matches!(*self.ivars().state.borrow(), State::Failed(_));
        let button = if failed { &controls.later } else { button };
        // SAFETY: the button is its own sender
        unsafe { button.performClick(None) };
    }

    fn show_state(&self) {
        let controls = self.controls();
        let current = current_version();
        let state = self.ivars().state.borrow();
        let possible = install::possible();
        let headline = match &*state {
            State::Checking => "Đang kiểm tra bản mới…".to_owned(),
            State::UpToDate => format!("Bạn đang dùng bản mới nhất, {current}."),
            State::Found(update) if possible => format!(
                "Có bản {}. Bạn đang dùng {current}.\n\
                 Cập nhật xong, macOS có thể đòi cấp lại quyền cho Gõ Rush.",
                update.version
            ),
            State::Found(update) => format!(
                "Có bản {}. Bạn đang dùng {current}.\n\
                 Gõ Rush không tự thay được ở thư mục này. Hãy tải bản mới rồi chép vào Applications.",
                update.version
            ),
            State::Downloading(update) => format!(
                "Đang tải bản {}…\nXong thì Gõ Rush tự mở lại, cài đặt của bạn được giữ nguyên.",
                update.version
            ),
            State::Failed(reason) => reason.clone(),
        };
        controls.headline.setStringValue(&text(&headline));
        let found = matches!(*state, State::Found(_));
        let failed = matches!(*state, State::Failed(_));
        let downloading = matches!(*state, State::Downloading(_));
        if let (State::Found(update), Some(view)) = (&*state, text_view(&controls.changes)) {
            view.setString(&text(&update.changes));
        }
        controls.install.setTitle(&text(if found && possible {
            "Cập nhật"
        } else {
            "Mở trang tải"
        }));
        controls.later.setTitle(&text(match *state {
            State::Found(_) => "Để sau",
            State::Downloading(_) => "Hủy",
            _ => "Đóng",
        }));
        controls.changes.setHidden(!found && !downloading);
        controls.progress.setHidden(!downloading);
        controls.skip.setHidden(!found);
        controls.install.setHidden(!found && !failed);

        let (window, size) = (&controls.window, controls.page.fittingSize());
        let before = window.frame();
        let mut frame = window.frameRectForContentRect(NSRect::new(NSPoint::ZERO, size));
        // The title bar stays where it is
        frame.origin = NSPoint::new(
            before.origin.x,
            before.origin.y + before.size.height - frame.size.height,
        );
        window.setFrame_display(frame, true);
    }
}

fn text_view(scroll: &NSScrollView) -> Option<Retained<NSTextView>> {
    scroll.documentView()?.downcast().ok()
}
