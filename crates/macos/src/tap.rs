//! The event tap: macOS shows it every key and click before the apps get them. It runs on the main
//! thread.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};

use gorush_app::{KeyPress, Modifiers, Reaction, Session, Settings};
use objc2_core_foundation::{kCFRunLoopCommonModes, CFMachPort, CFRetained, CFRunLoop};
use objc2_core_graphics::*;

use crate::{focus, inject, keymap, typing};

thread_local! {
    // Borrow only around calls into `Session`
    static SESSION: RefCell<Session> = RefCell::new(Session::new(Settings::default()));
    static TAP: RefCell<Option<CFRetained<CFMachPort>>> = const { RefCell::new(None) };
    /// Another program composes what is typed, so everything goes through
    static PAUSED: Cell<bool> = const { Cell::new(false) };
    static HELD: Cell<Modifiers> = Cell::new(Modifiers::default());
    /// The key of the hotkey while it is held
    static TOGGLE_HELD: Cell<Option<u16>> = const { Cell::new(None) };
    /// Handle keys sent by other programs whatever the settings say, for typing tests
    static ACCEPT_SENT: Cell<bool> = const { Cell::new(false) };
}

pub fn with_session<R>(f: impl FnOnce(&mut Session) -> R) -> R {
    SESSION.with_borrow_mut(f)
}

/// The caret is somewhere else, or keys went by unseen
pub fn lost_track() {
    focus::field_may_have_changed();
    with_session(Session::forget_word);
}

pub fn pause(on: bool) {
    PAUSED.set(on);
    lost_track();
}

pub fn accept_sent_keys() {
    ACCEPT_SENT.set(true);
}

pub fn installed() -> bool {
    TAP.with_borrow(Option::is_some)
}

/// `false` without the permission for it
pub fn install() -> bool {
    let wanted = [
        CGEventType::KeyDown,
        CGEventType::KeyUp,
        CGEventType::FlagsChanged,
        CGEventType::LeftMouseDown,
        CGEventType::RightMouseDown,
        CGEventType::OtherMouseDown,
    ];
    let mask = wanted.iter().fold(0, |mask, kind| mask | 1 << kind.0);
    // SAFETY: the callback has the required signature, uses no user info and lives as long as the
    // program
    let tap = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            mask,
            Some(called),
            null_mut(),
        )
    };
    let Some(tap) = tap else {
        return false;
    };
    let source = CFMachPort::new_run_loop_source(None, Some(&tap), 0);
    let (Some(source), Some(run_loop)) = (source, CFRunLoop::main()) else {
        return false;
    };
    // Also while a menu is open
    // SAFETY: a constant of the system
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    CGEvent::tap_enable(&tap, true);
    TAP.set(Some(tap));
    lost_track();
    true
}

/// A tap that is no longer allowed would hold back the keys of the whole system
pub fn remove() {
    if let Some(tap) = TAP.take() {
        CGEvent::tap_enable(&tap, false);
        // Its run loop source goes with it
        tap.invalidate();
    }
}

/// macOS turns it off when it once answered too slowly
pub fn keep_on() {
    TAP.with_borrow(|tap| {
        if let Some(tap) = tap.as_deref().filter(|tap| !CGEvent::tap_is_enabled(tap)) {
            CGEvent::tap_enable(tap, true);
        }
    });
}

unsafe extern "C-unwind" fn called(
    proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    _: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: the event is valid during this call, and so is the proxy
    let swallowed = unsafe { swallow(proxy, kind, event.as_ref()) };
    if swallowed {
        null_mut()
    } else {
        event.as_ptr()
    }
}

/// `proxy` must be that of this call
unsafe fn swallow(proxy: CGEventTapProxy, kind: CGEventType, event: &CGEvent) -> bool {
    let field = |field| CGEvent::integer_value_field(Some(event), field);
    match kind {
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => {
            // Left to `typing` when that was because the permission is gone
            if crate::permission::granted() {
                keep_on();
            }
            lost_track();
            return false;
        }
        CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown => {
            focus::field_may_have_changed();
            with_session(Session::clicked);
            return false;
        }
        _ => {}
    }
    if field(CGEventField::EventSourceUserData) == inject::TAG || PAUSED.get() {
        return false;
    }
    let mods = modifiers(CGEvent::flags(Some(event)));
    let before = HELD.replace(mods);
    // Keys of the keyboard come from no process
    let sent = field(CGEventField::EventSourceUnixProcessID) != 0;
    if sent && !ACCEPT_SENT.get() && !with_session(|session| session.settings().accept_sent_keys) {
        return false;
    }
    let code = field(CGEventField::KeyboardEventKeycode) as u16;
    match kind {
        CGEventType::FlagsChanged => {
            if with_session(|session| session.modifiers_changed(before, mods)) {
                typing::toggle();
            }
            false
        }
        CGEventType::KeyUp => {
            if TOGGLE_HELD.get() == Some(code) {
                TOGGLE_HELD.set(None);
            }
            false
        }
        CGEventType::KeyDown => {
            let repeated = field(CGEventField::KeyboardEventAutorepeat) != 0;
            if repeated && TOGGLE_HELD.get() == Some(code) {
                return true;
            }
            // SAFETY: up to the caller
            unsafe { key_down(proxy, event, code, mods) }
        }
        _ => false,
    }
}

/// `proxy` must be that of the current call
unsafe fn key_down(proxy: CGEventTapProxy, event: &CGEvent, code: u16, mods: Modifiers) -> bool {
    let caps_lock = CGEvent::flags(Some(event)).contains(CGEventFlags::MaskAlphaShift);
    let shortcut = mods.ctrl || mods.alt || mods.logo;
    let typed = typed(event);
    let press = KeyPress {
        key: keymap::engine_key(code, typed, mods.shift, shortcut),
        mods,
        caps_lock: keymap::caps_lock_counts(typed, mods.shift, caps_lock),
    };
    // Return, Tab and Esc type control characters, function keys private ones
    let types_text = !shortcut
        && typed.is_some_and(|c| !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c));
    let erases = press.key == Some(gorush_app::keys::DELETE) && !shortcut;
    if !types_text && !erases {
        focus::field_may_have_changed();
    }
    match with_session(|session| session.key_down(press)) {
        Reaction::Pass => false,
        Reaction::Replace {
            backspaces,
            text,
            resend_key,
        } => {
            // SAFETY: up to the caller
            unsafe { inject::replace(proxy, focus::style(), backspaces, &text) };
            // Let through, the key comes after what was just sent
            !resend_key
        }
        Reaction::Toggle => {
            TOGGLE_HELD.set(Some(code));
            typing::toggle();
            true
        }
    }
}

/// The one character that the key types in the user's layout
fn typed(event: &CGEvent) -> Option<char> {
    let mut units = [0u16; 4];
    let mut len = 0;
    // SAFETY: the length passed is the buffer's
    unsafe {
        CGEvent::keyboard_get_unicode_string(
            Some(event),
            units.len() as _,
            &mut len,
            units.as_mut_ptr(),
        );
    }
    let mut chars = char::decode_utf16(units.into_iter().take(len as usize));
    let first = chars.next()?.ok()?;
    chars.next().is_none().then_some(first)
}

fn modifiers(flags: CGEventFlags) -> Modifiers {
    Modifiers {
        ctrl: flags.contains(CGEventFlags::MaskControl),
        alt: flags.contains(CGEventFlags::MaskAlternate),
        shift: flags.contains(CGEventFlags::MaskShift),
        logo: flags.contains(CGEventFlags::MaskCommand),
    }
}
