//! Types into a window of its own through the Gõ Rush that runs beside it, for
//! scripts/checks/typing.sh. Keys go the whole way: from macOS to the event tap to the text field.

use std::sync::Mutex;
use std::thread::sleep;
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_core_graphics::*;
use objc2_foundation::*;

/// Where each key is on a US keyboard, with what it types without and with Shift
#[rustfmt::skip]
const KEYS: &[(u16, &str)] = &[
    (0, "aA"), (11, "bB"), (8, "cC"), (2, "dD"), (14, "eE"), (3, "fF"), (5, "gG"), (4, "hH"),
    (34, "iI"), (38, "jJ"), (40, "kK"), (37, "lL"), (46, "mM"), (45, "nN"), (31, "oO"),
    (35, "pP"), (12, "qQ"), (15, "rR"), (1, "sS"), (17, "tT"), (32, "uU"), (9, "vV"),
    (13, "wW"), (7, "xX"), (16, "yY"), (6, "zZ"), (49, " "), (43, ",<"), (47, ".>"),
    (51, "\u{8}"),
];

/// `^` presses Ctrl alone, `~` is ⌃Space, `\u{8}` Backspace
const CASES: &[(&str, &str)] = &[
    ("tieengs vieetj ", "tiếng việt "),
    ("DDaay laf Gox Rush ", "Đây là Gõ Rush "),
    ("hoaf, nguyeenx.", "hoà, nguyễn."),
    ("expect queue ", "expect queue "),
    ("toois\u{8}\u{8}ooi ", "tôi "),
    ("dc ko ", "được không "),
    (
        "dchi ",
        "Số 1 Đại Cồ Việt, phường Bách Khoa, quận Hai Bà Trưng, Hà Nội ",
    ),
    ("kh^phas ", "khphá "),
    ("~tieengs~ tieengs ", "tieengs tiếng "),
    ("dc \u{8} ", "dc "),
];

const SENTENCE: (&str, &str) = (
    "ngayf mai chungs ta sex ddi hocj tieengs vieetj owr truwowngf ",
    "ngày mai chúng ta sẽ đi học tiếng việt ở trường ",
);

static TEXT: Mutex<String> = Mutex::new(String::new());

define_class!(
    // SAFETY: NSTextView may be subclassed, and this has no Drop
    #[unsafe(super(NSTextView))]
    #[thread_kind = MainThreadOnly]
    #[name = "GoRushCheckField"]
    struct Field;

    impl Field {
        /// Hands over what is in the field, and empties it
        #[unsafe(method(take:))]
        fn take(&self, _sender: Option<&NSObject>) {
            *TEXT.lock().unwrap() = self.string().to_string();
            self.setString(&NSString::new());
        }
    }

    unsafe impl NSObjectProtocol for Field {}
);

pub fn run() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let frame = NSRect::new(NSPoint::new(200.0, 300.0), NSSize::new(640.0, 160.0));
    // SAFETY: the signature of NSTextView's initWithFrame:
    let field: Retained<Field> = unsafe { msg_send![Field::alloc(mtm), initWithFrame: frame] };
    field.setAutomaticTextReplacementEnabled(false);
    field.setAutomaticSpellingCorrectionEnabled(false);
    field.setAutomaticTextCompletionEnabled(false);
    field.setInlinePredictionType(NSTextInputTraitType::No);
    // SAFETY: the window is kept until the app quits
    let window = unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            NSWindowStyleMask::Titled,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window
    };
    window.setTitle(&NSString::from_str("Đang thử gõ, đừng chạm bàn phím"));
    window.setContentView(Some(&field));
    window.makeFirstResponder(Some(&field));
    window.makeKeyAndOrderFront(None);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);

    let field = Retained::into_raw(field) as usize;
    std::thread::spawn(move || {
        sleep(Duration::from_millis(1200));
        // SAFETY: the field is never released
        std::process::exit(check(unsafe { &*(field as *const NSObject) }));
    });
    app.run();
}

fn check(field: &NSObject) -> i32 {
    let mut wrong = 0;
    let mut compare = |keys: &str, expected: &str, wait: u64| {
        press_all(keys, Duration::from_millis(wait));
        sleep(Duration::from_millis(250));
        // SAFETY: the field has this method
        unsafe {
            let _: () = msg_send![
                field,
                performSelectorOnMainThread: sel!(take:),
                withObject: None::<&NSObject>,
                waitUntilDone: true
            ];
        }
        let text = TEXT.lock().unwrap().clone();
        let good = text == expected;
        wrong += !good as i32;
        let mark = if good { "ok " } else { "SAI" };
        println!("{mark} {wait:>2} ms  {keys:?} -> {text:?}");
        if !good {
            println!("           cần {expected:?}");
        }
    };
    for (keys, expected) in CASES {
        compare(keys, expected, 15);
    }
    // Faster and faster, the last faster than any hand
    for wait in [30, 10, 4, 1] {
        for _ in 0..3 {
            compare(SENTENCE.0, SENTENCE.1, wait);
        }
    }
    println!("{wrong} chỗ sai");
    (wrong > 0) as i32
}

fn press_all(keys: &str, wait: Duration) {
    const CONTROL: u16 = 59;
    for c in keys.chars() {
        match c {
            '^' => {
                post(CONTROL, true, CGEventFlags::MaskControl);
                post(CONTROL, false, CGEventFlags(0));
            }
            '~' => {
                post(CONTROL, true, CGEventFlags::MaskControl);
                post(49, true, CGEventFlags::MaskControl);
                post(49, false, CGEventFlags::MaskControl);
                post(CONTROL, false, CGEventFlags(0));
            }
            _ => {
                let (code, shift) = KEYS
                    .iter()
                    .find_map(|(code, types)| {
                        Some((*code, types.chars().position(|t| t == c)? > 0))
                    })
                    .unwrap_or_else(|| panic!("no key for {c:?}"));
                let flags = if shift {
                    CGEventFlags::MaskShift
                } else {
                    CGEventFlags(0)
                };
                post(code, true, flags);
                post(code, false, flags);
            }
        }
        sleep(wait);
    }
}

fn post(code: u16, down: bool, flags: CGEventFlags) {
    let event = CGEvent::new_keyboard_event(None, code, down);
    let event = event.as_deref();
    CGEvent::set_flags(event, flags);
    if matches!(code, 59) {
        CGEvent::set_type(event, CGEventType::FlagsChanged);
    }
    CGEvent::post(CGEventTapLocation::HIDEventTap, event);
}

const SPOTLIGHT_CASES: &[(&str, &str)] = &[
    ("disscord", "discord"),
    ("discord", "discord"),
    ("tieengs vieetj", "tiếng việt"),
    ("caif ddawtj", "cài đặt"),
    ("dungf luwowngj", "dùng lượng"),
];

/// Types into Spotlight, and reads back what is in it
pub fn spotlight() {
    let in_spotlight = || {
        // A slow machine takes a while to answer
        (0..50).find_map(|_| {
            sleep(Duration::from_millis(20));
            crate::focus::field()
                .filter(|(app, ..)| app == "com.apple.campo" || app == "com.apple.Spotlight")
        })
    };
    let command = |code| {
        post(code, true, CGEventFlags::MaskCommand);
        post(code, false, CGEventFlags::MaskCommand);
        sleep(Duration::from_millis(150));
    };
    println!(
        "trước khi mở: {:?}",
        crate::focus::field().map(|field| field.0)
    );
    // The first may close one that was left open
    for _ in 0..2 {
        command(49);
        sleep(Duration::from_millis(1000));
        if in_spotlight().is_some() {
            break;
        }
    }
    println!("sau khi mở: {:?}", crate::focus::field());
    if in_spotlight().is_none() {
        println!("Spotlight không nhận phím");
        std::process::exit(1);
    }
    let mut wrong = 0;
    for wait in [250, 100, 40, 15] {
        for (keys, expected) in SPOTLIGHT_CASES {
            command(0);
            press_all("\u{8}", Duration::from_millis(200));
            let mut steps = Vec::new();
            for key in keys.chars() {
                if wait > 40 && in_spotlight().is_none() {
                    println!("Spotlight đã đóng");
                    println!("      {}", steps.join("  "));
                    std::process::exit(1);
                }
                press_all(key.encode_utf8(&mut [0; 4]), Duration::from_millis(wait));
                if wait > 40 {
                    let (_, value, selected) = in_spotlight().unwrap_or_default();
                    steps.push(format!("{key}:{value}[{selected}]"));
                }
            }
            sleep(Duration::from_millis(300));
            let (_, value, selected) = in_spotlight().unwrap_or_default();
            let typed = value.strip_suffix(selected.as_str()).unwrap_or(&value);
            let good = typed == *expected;
            wrong += !good as i32;
            println!(
                "{} {wait:>3} ms {keys:?} -> {value:?} chọn {selected:?}",
                if good { "ok " } else { "SAI" }
            );
            if !good && !steps.is_empty() {
                println!("      {}", steps.join("  "));
            }
        }
    }
    command(0);
    press_all("\u{8}", Duration::from_millis(100));
    // Any other app would take an Esc for itself
    for _ in 0..2 {
        if in_spotlight().is_some() {
            press_all_code(53);
            sleep(Duration::from_millis(600));
        }
    }
    println!("{wrong} chỗ sai");
    std::process::exit((wrong > 0) as i32);
}

fn press_all_code(code: u16) {
    post(code, true, CGEventFlags(0));
    post(code, false, CGEventFlags(0));
    sleep(Duration::from_millis(200));
}
