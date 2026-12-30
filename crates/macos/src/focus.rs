//! Which app and field the keys go to, and how that app wants its text

use std::cell::{Cell, RefCell};
use std::ptr::{null, NonNull};
use std::time::Duration;

use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{CFRetained, CFString, CFType};
use objc2_foundation::NSProcessInfo;

/// Waits between the parts of a replacement, for apps that lose or reorder parts of a burst
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pace {
    pub backspace: Duration,
    pub before_text: Duration,
    pub text: Duration,
}

impl Pace {
    const fn millis(backspace: u64, before_text: u64, text: u64) -> Self {
        Self {
            backspace: Duration::from_millis(backspace),
            before_text: Duration::from_millis(before_text),
            text: Duration::from_millis(text),
        }
    }
}

/// How to get rid of what a field completes and keeps selected, before the letters are replaced
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Completion {
    /// The field completes nothing
    #[default]
    None,
    /// Type a character over it that nothing completes, and erase that with the letters
    Placeholder,
    /// Forward Delete. Without a completion it takes the letter after the caret.
    Delete,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub pace: Pace,
    pub completion: Completion,
    /// Select what is to be replaced and type over it, instead of erasing it first
    pub type_over: bool,
}

/// Programs that read keys themselves may take Backspaces and text that come in one read for a
/// paste. As measured in Windows Terminal; not measured on macOS yet.
const TERMINAL: Pace = Pace::millis(4, 16, 4);
/// Pages with their own editor handle each key in JavaScript
const WEB: Pace = Pace::millis(3, 8, 3);

const TERMINALS: &[&str] = &[
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
    "net.kovidgoyal.kitty",
    "org.alacritty",
    "com.github.wez.wezterm",
    "com.cmuxterm.app",
    "dev.warp.Warp-Stable",
    "co.zeit.hyper",
    "org.tabby",
    "com.raphaelamorim.rio",
    // Editors with a built-in terminal
    "com.microsoft.VSCode",
    "com.microsoft.VSCodeInsiders",
    "com.todesktop.230313mzl4w4u92", // Cursor
    "com.exafunction.windsurf",
    "com.google.antigravity",
    "dev.zed.Zed",
];

/// Also their beta versions, whose names go on after these
const BROWSERS: &[&str] = &[
    "com.apple.Safari",
    "com.google.Chrome",
    "com.microsoft.edgemac",
    "com.brave.Browser",
    "com.vivaldi.Vivaldi",
    "com.operasoftware.Opera",
    "com.coccoc.Coccoc",
    "company.thebrowser.Browser", // Arc
    "company.thebrowser.dia",
    "ai.perplexity.comet",
    "com.openai.atlas",
    "net.imput.helium",
    "org.chromium.Chromium",
    "org.mozilla.firefox",
    "app.zen-browser.zen",
    "io.gitlab.librewolf-community.librewolf",
    "net.waterfox.waterfox",
];

/// Completes in every cell, from those above
const EXCEL: &str = "com.microsoft.Excel";

/// Completes again after every Backspace, so its letters are typed over: "caif" gave "caài". On macOS
/// 26.7 a placeholder drops the completion first. On 15.8 that still loses a letter, and only Delete
/// works.
const SPOTLIGHT: &str = "com.apple.Spotlight";
/// Siri AI, which shows Spotlight since macOS 27. Typing over is enough there, as measured on 27.3.
const SIRI: &str = "com.apple.campo";

/// `in_page` can be slow to find out, so it is only asked when needed
fn style_of(
    bundle: &str,
    macos: isize,
    is_electron: bool,
    in_page: impl FnOnce() -> bool,
) -> Style {
    if TERMINALS.contains(&bundle) {
        Style {
            pace: TERMINAL,
            ..Style::default()
        }
    } else if BROWSERS.iter().any(|browser| bundle.starts_with(browser)) {
        Style {
            pace: WEB,
            completion: if in_page() {
                Completion::None
            } else {
                Completion::Placeholder
            },
            type_over: false,
        }
    } else if bundle == EXCEL {
        Style {
            pace: WEB,
            completion: Completion::Placeholder,
            type_over: false,
        }
    } else if bundle == SPOTLIGHT || bundle == SIRI {
        Style {
            pace: WEB,
            completion: match bundle {
                SIRI => Completion::None,
                _ if macos < 26 => Completion::Delete,
                _ => Completion::Placeholder,
            },
            type_over: true,
        }
    } else if is_electron {
        Style {
            pace: WEB,
            ..Style::default()
        }
    } else {
        Style::default()
    }
}

thread_local! {
    /// Of the field typed in, until another one may have the focus
    static STYLE: RefCell<Option<Style>> = const { RefCell::new(None) };
    /// How often to ask again when macOS doesn't say which field has the focus
    static TRIES: Cell<u8> = const { Cell::new(0) };
}

/// Spotlight may not know it yet at its first letters, and some apps never do
const MOST_TRIES: u8 = 3;

/// A click, Tab, ⌘L, another app...
pub fn field_may_have_changed() {
    STYLE.set(None);
    TRIES.set(MOST_TRIES);
}

pub fn style() -> Style {
    if let Some(style) = STYLE.with_borrow(|style| *style) {
        return style;
    }
    let element = focused_element();
    let tries = TRIES.get().saturating_sub(element.is_none() as u8);
    TRIES.set(tries);
    let known = element.is_some() || tries == 0;
    let style = find_style(element);
    STYLE.set(known.then_some(style));
    style
}

fn find_style(element: Option<CFRetained<AXUIElement>>) -> Style {
    // Spotlight takes keys without being in front
    let app = element
        .as_deref()
        .and_then(process_of)
        .and_then(NSRunningApplication::runningApplicationWithProcessIdentifier)
        .or_else(|| NSWorkspace::sharedWorkspace().frontmostApplication());
    let Some(app) = app else {
        return Style::default();
    };
    let bundle = app.bundleIdentifier().map(|id| id.to_string());
    #[cfg(feature = "check")]
    if std::env::var_os("GORUSH_TEST_INPUT").is_some() {
        let owner = element.as_deref().and_then(process_of);
        eprintln!("gõ vào {bundle:?}, tiêu điểm thuộc {owner:?}");
    }
    let is_electron = app
        .bundleURL()
        .and_then(|url| url.to_file_path())
        .is_some_and(|path| {
            path.join("Contents/Frameworks/Electron Framework.framework")
                .exists()
        });
    let macos = NSProcessInfo::processInfo().operatingSystemVersion();
    style_of(
        &bundle.unwrap_or_default(),
        macos.majorVersion,
        is_electron,
        || {
            // When in doubt, a page: in a full field the extra Backspace would delete a letter
            element.is_none_or(in_page)
        },
    )
}

/// The name of the app in front, as its file is called in Finder: unlike the name shown, it is the
/// same in every language
pub fn app_in_front() -> Option<String> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    if app.processIdentifier() == std::process::id() as i32 {
        return None;
    }
    let file = app.bundleURL().and_then(|url| url.to_file_path());
    let name = file
        .and_then(|file| Some(file.file_stem()?.to_string_lossy().into_owned()))
        .or_else(|| Some(app.localizedName()?.to_string()))?;
    // Our own settings
    (name != "GoRush" && name != "gorush-macos").then_some(name)
}

/// The app that owns the focused field, what is in that field and what is selected
#[cfg(feature = "check")]
pub fn field() -> Option<(String, String, String)> {
    let element = focused_element()?;
    let id = process_of(&element)?;
    let app = NSRunningApplication::runningApplicationWithProcessIdentifier(id)?;
    let text = |name| {
        let text = attribute(&element, name).and_then(|text| text.downcast::<CFString>().ok());
        text.map(|text| text.to_string()).unwrap_or_default()
    };
    Some((
        app.bundleIdentifier()?.to_string(),
        text("AXValue"),
        text("AXSelectedText"),
    ))
}

fn focused_element() -> Option<CFRetained<AXUIElement>> {
    // SAFETY: plain calls; the time also counts for every element found from here
    let system = unsafe {
        let system = AXUIElement::new_system_wide();
        // The user's key is waiting
        system.set_messaging_timeout(0.1);
        system
    };
    attribute(&system, "AXFocusedUIElement")?.downcast().ok()
}

fn process_of(element: &AXUIElement) -> Option<i32> {
    let mut id = 0;
    // SAFETY: `id` outlives the call
    let result = unsafe { element.pid(NonNull::from(&mut id)) };
    (result == AXError::Success).then_some(id)
}

/// Whether it is part of a web page, rather than of the browser around it
fn in_page(mut element: CFRetained<AXUIElement>) -> bool {
    // The parts of a browser itself are not nested as deep
    for _ in 0..16 {
        match role(&element).as_deref() {
            Some("AXWebArea") | None => return true,
            Some("AXWindow" | "AXApplication") => return false,
            Some(_) => {}
        }
        let parent = attribute(&element, "AXParent").and_then(|parent| parent.downcast().ok());
        match parent {
            Some(parent) => element = parent,
            None => return true,
        }
    }
    true
}

fn role(element: &AXUIElement) -> Option<String> {
    let role = attribute(element, "AXRole")?.downcast::<CFString>().ok()?;
    Some(role.to_string())
}

fn attribute(element: &AXUIElement, name: &str) -> Option<CFRetained<CFType>> {
    let mut value: *const CFType = null();
    // SAFETY: `value` outlives the call, which gives us what it points to
    unsafe {
        let name = CFString::from_str(name);
        let result = element.copy_attribute_value(&name, NonNull::from(&mut value));
        if result != AXError::Success {
            return None;
        }
        NonNull::new(value.cast_mut()).map(|value| CFRetained::from_raw(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_apps_get_one_burst() {
        let never = || panic!("asked for nothing");
        assert_eq!(
            style_of("com.apple.TextEdit", 27, false, never),
            Style::default()
        );
        assert_eq!(style_of("", 27, false, never), Style::default());
    }

    #[test]
    fn some_fields_complete() {
        for browser in [
            "com.apple.Safari",
            "com.google.Chrome.beta",
            "org.mozilla.firefox",
        ] {
            assert_eq!(
                style_of(browser, 27, false, || false).completion,
                Completion::Placeholder
            );
            assert_eq!(
                style_of(browser, 27, false, || true).completion,
                Completion::None
            );
        }
        for (bundle, macos, completion) in [
            (SPOTLIGHT, 15, Completion::Delete),
            (SPOTLIGHT, 26, Completion::Placeholder),
            (SIRI, 27, Completion::None),
        ] {
            let style = style_of(bundle, macos, false, || true);
            assert!(style.type_over);
            assert_eq!(style.completion, completion);
        }
        let slack = style_of("com.tinyspeck.slackmacgap", 27, true, || false);
        assert_eq!(slack.completion, Completion::None);
    }

    #[test]
    fn terminals_are_the_slowest() {
        assert_eq!(
            style_of("com.apple.Terminal", 27, false, || true).pace,
            TERMINAL
        );
        // An editor first, then Electron
        assert_eq!(
            style_of("com.microsoft.VSCode", 27, true, || true).pace,
            TERMINAL
        );
        assert_eq!(style_of("com.vng.zalo", 27, true, || true).pace, WEB);
    }
}
