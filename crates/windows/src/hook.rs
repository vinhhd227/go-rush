//! The system-wide keyboard and mouse hooks. Windows calls them on the thread that installed them,
//! while that thread waits for messages, and drops hooks that answer too slowly. It doesn't say so,
//! hence [`Hooks::check`].

use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::ptr::null_mut;

use gorush_app::{KeyPress, Modifiers, Reaction, Session, Settings};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::{apps, inject, keymap, WM_APP_SWITCHED, WM_TOGGLE};

thread_local! {
    // Borrow only around calls into `Session`, never across a Windows call: many of those let
    // the hook run again on this thread.
    static SESSION: RefCell<Session> = RefCell::new(Session::new(Settings::default()));
    static WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
    static ACCEPT_INJECTED: Cell<bool> = const { Cell::new(false) };
    /// Virtual key of the toggle hotkey while it is held, 0 otherwise
    static TOGGLE_HELD: Cell<u16> = const { Cell::new(0) };
    /// Modifier keys held, one bit per entry of `MODIFIERS`
    static HELD: Cell<u8> = const { Cell::new(0) };
    static KEY_TIPS: Cell<KeyTips> = const { Cell::new(KeyTips { alt: false, since: None }) };
    static FOCUSED: Cell<HWND> = const { Cell::new(null_mut()) };
    /// The keyboard and the mouse hook
    static INPUT_HOOKS: Cell<[HHOOK; 2]> = const { Cell::new([null_mut(); 2]) };
    /// When either was last called, in the milliseconds of `GetTickCount`
    static LAST_CALLED: Cell<u32> = const { Cell::new(0) };
    /// Installed again, and not called since
    static JUST_RENEWED: Cell<bool> = const { Cell::new(false) };
}

/// Windows may count an event a little before the hook gets it
const TOLERANCE: u32 = 500;

const MODIFIERS: [u16; 8] = [
    VK_LCONTROL,
    VK_RCONTROL,
    VK_LMENU,
    VK_RMENU,
    VK_LSHIFT,
    VK_RSHIFT,
    VK_LWIN,
    VK_RWIN,
];

/// Follows the letters that Office shows after Alt. They are commands: "ES" of Alt, E, S, V must not
/// become "É".
#[derive(Clone, Copy, Default)]
struct KeyTips {
    /// Alt is held, with nothing but letters and digits pressed since
    alt: bool,
    /// When the last of the keys came, in the milliseconds of `GetTickCount`
    since: Option<u32>,
}

impl KeyTips {
    /// Whoever takes longer between two keys has gone back to typing
    const PATIENCE: u32 = 4000;

    /// Whether this key press is one of the letters. `before` and `held` as in `modifiers`.
    fn follow(
        &mut self,
        (vk, down): (u16, bool),
        (before, held): (u8, u8),
        now: u32,
        shown_here: impl FnOnce() -> bool,
    ) -> bool {
        if matches!(vk, VK_MENU | VK_LMENU | VK_RMENU) {
            let released = !down && self.alt && held == 0;
            self.alt = down && (self.alt || before == 0);
            self.since = (released && shown_here()).then_some(now);
            return false;
        }
        if !down {
            return false;
        }
        let letter = matches!(vk, VK_A..=VK_Z | VK_0..=VK_9);
        self.alt &= letter;
        let in_time = |since: u32| now.wrapping_sub(since) < Self::PATIENCE;
        let follows = letter && held == 0 && self.since.is_some_and(in_time);
        self.since = follows.then_some(now);
        follows
    }
}

/// Bits of the two Shift keys in `HELD`
const SHIFTS: u8 = 0b0011_0000;

pub fn with_session<R>(f: impl FnOnce(&mut Session) -> R) -> R {
    SESSION.with_borrow_mut(f)
}

pub struct Hooks {
    events: [HWINEVENTHOOK; 2],
}

impl Hooks {
    /// `window` receives `WM_TOGGLE` and `WM_APP_SWITCHED`. `accept_injected` also handles keys sent by other programs,
    /// for automated typing tests.
    pub fn install(window: HWND, accept_injected: bool) -> Option<Self> {
        WINDOW.set(window);
        ACCEPT_INJECTED.set(accept_injected);
        if !install_input_hooks() {
            return None;
        }
        // SAFETY: the callback has the required signature and lives as long as the program
        unsafe {
            let events = [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_FOCUS].map(|event| {
                SetWinEventHook(
                    event,
                    event,
                    null_mut(),
                    Some(focus_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            });
            Some(Self { events })
        }
    }

    /// Installs the hooks again if there has been input that they were not called for. To be
    /// called every few seconds.
    pub fn check() {
        // SAFETY: `info` has its size set as required and outlives the call
        let last_input = unsafe {
            let mut info = LASTINPUTINFO {
                cbSize: size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            if GetLastInputInfo(&mut info) == 0 {
                return;
            }
            info.dwTime
        };
        // Windows of administrators hide their input from us: trying once is enough then
        if !missed(last_input, LAST_CALLED.get()) || JUST_RENEWED.get() {
            return;
        }
        let old = INPUT_HOOKS.get();
        if install_input_hooks() {
            remove(old);
            JUST_RENEWED.set(true);
            // Keys went by unseen
            TOGGLE_HELD.set(0);
            inject::field_may_have_changed();
            with_session(Session::forget_word);
        }
    }
}

/// Whether the hooks were last called clearly before the last input. The clock starts over after
/// 49 days.
fn missed(last_input: u32, last_called: u32) -> bool {
    let behind = last_input.wrapping_sub(last_called);
    behind > TOLERANCE && behind < u32::MAX / 2
}

fn install_input_hooks() -> bool {
    // SAFETY: the callbacks have the required signatures and live as long as the program
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0);
        if keyboard.is_null() {
            return false;
        }
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0);
        INPUT_HOOKS.set([keyboard, mouse]);
        LAST_CALLED.set(GetTickCount());
    }
    true
}

fn remove(input_hooks: [HHOOK; 2]) {
    for hook in input_hooks {
        // SAFETY: Windows ignores null handles and hooks it has dropped itself
        unsafe { UnhookWindowsHookEx(hook) };
    }
}

fn called() {
    // SAFETY: no pointers involved
    LAST_CALLED.set(unsafe { GetTickCount() });
    JUST_RENEWED.set(false);
}

impl Drop for Hooks {
    fn drop(&mut self) {
        remove(INPUT_HOOKS.take());
        // SAFETY: the handles come from `install`; Windows ignores null ones
        unsafe {
            for event in self.events {
                UnhookWinEvent(event);
            }
        }
    }
}

unsafe extern "system" fn focus_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_OBJECT_FOCUS && object != OBJID_WINDOW && object != OBJID_CLIENT {
        return;
    }
    if in_background(window) {
        return;
    }
    let previous = FOCUSED.replace(window);
    inject::field_may_have_changed();
    if event == EVENT_OBJECT_FOCUS && previous == window {
        with_session(Session::focus_moved_in_window);
        return;
    }
    if event == EVENT_SYSTEM_FOREGROUND {
        // SAFETY: a stale window handle only makes the call fail
        unsafe { PostMessageW(WINDOW.get(), WM_APP_SWITCHED, 0, 0) };
    }
    if event == EVENT_SYSTEM_FOREGROUND || !previous.is_null() {
        inject::focus_moved();
    }
    with_session(Session::forget_word);
}

/// Some programs, such as screen recorders, move the focus among their own windows while the user
/// types in another one
fn in_background(window: HWND) -> bool {
    // SAFETY: a stale window handle only makes the calls fail
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null() || GetAncestor(window, GA_ROOT) == front {
            return false;
        }
        let (mut process, mut in_front) = (0, 0);
        GetWindowThreadProcessId(window, &mut process);
        GetWindowThreadProcessId(front, &mut in_front);
        process != in_front
    }
}

/// A click moves the caret, often without any focus event
unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    called();
    if code == HC_ACTION as i32
        && matches!(
            wparam as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN
        )
    {
        inject::field_may_have_changed();
        KEY_TIPS.take();
        with_session(Session::clicked);
    }
    CallNextHookEx(null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    called();
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, lparam points to a KBDLLHOOKSTRUCT valid during this call
        let key = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if swallow(key, down) || wait_in_line(key, down) {
            return 1;
        }
    }
    CallNextHookEx(null_mut(), code, wparam, lparam)
}

/// Not a key press of the user: sent by us or, unless those are wanted, by another program
fn is_injected(key: &KBDLLHOOKSTRUCT) -> bool {
    let accepted =
        || ACCEPT_INJECTED.get() || with_session(|session| session.settings().accept_sent_keys);
    key.flags & LLKHF_INJECTED != 0 && (key.dwExtraInfo == inject::TAG || !accepted())
}

/// While text is still being sent to a slow app, later keys must not overtake it
fn wait_in_line(key: &KBDLLHOOKSTRUCT, down: bool) -> bool {
    // Modifiers from remapping tools too: Ctrl would turn our Backspace into `delete word`
    let ours = key.dwExtraInfo == inject::TAG;
    let waits = !is_injected(key) || (!ours && keymap::is_state_key(key.vkCode as u16));
    if !waits || !inject::busy() {
        return false;
    }
    inject::replay(key, down);
    true
}

fn swallow(key: &KBDLLHOOKSTRUCT, down: bool) -> bool {
    if key.dwExtraInfo == inject::TAG {
        return false;
    }
    let vk = key.vkCode as u16;
    let (before, held) = modifiers(vk, down);
    if is_injected(key) {
        if down && keymap::edits_text(vk) {
            // A text expander or a remapped key: the word is no longer what we think
            inject::field_may_have_changed();
            with_session(Session::forget_word);
        }
        return false;
    }
    if with_session(|session| session.modifiers_changed(named(before), named(held))) {
        post_toggle();
    }
    let mut key_tips = KEY_TIPS.get();
    let is_key_tip = key_tips.follow((vk, down), (before, held), key.time, apps::has_key_tips);
    KEY_TIPS.set(key_tips);
    if is_key_tip {
        with_session(Session::forget_word);
        return false;
    }
    if !down {
        if vk == TOGGLE_HELD.get() {
            TOGGLE_HELD.set(0);
        }
        return false;
    }
    if keymap::is_state_key(vk) {
        return false;
    }
    if vk == TOGGLE_HELD.get() {
        return true; // Auto-repeat of the hotkey
    }

    let press = KeyPress {
        key: keymap::engine_key(vk),
        mods: named(held),
        // SAFETY: no pointers involved
        caps_lock: (unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0)
            != inject::caps_flip_pending(),
    };
    let types_text =
        !matches!(vk, VK_TAB | VK_RETURN | VK_ESCAPE) && press.key.is_some() && held & !SHIFTS == 0;
    if !types_text {
        inject::field_may_have_changed();
    }
    match with_session(|session| session.key_down(press)) {
        Reaction::Pass => false,
        Reaction::Replace {
            backspaces,
            text,
            resend_key,
        } => {
            inject::replace(
                apps::foreground_style(),
                backspaces,
                text,
                resend_key.then_some(key),
            );
            true
        }
        Reaction::Toggle => {
            TOGGLE_HELD.set(vk);
            KEY_TIPS.take();
            if press.mods.alt {
                inject::keep_menu_closed();
            }
            post_toggle();
            true
        }
    }
}

fn post_toggle() {
    // SAFETY: a stale window handle only makes the call fail
    unsafe { PostMessageW(WINDOW.get(), WM_TOGGLE, 0, 0) };
}

fn named(held: u8) -> Modifiers {
    Modifiers {
        ctrl: held & 0b0000_0011 != 0,
        alt: held & 0b0000_1100 != 0,
        shift: held & SHIFTS != 0,
        logo: held & 0b1100_0000 != 0,
    }
}

/// Modifiers held before and after this event. Those waiting in line haven't reached Windows, so count them
/// here; otherwise ask Windows, which also knows about releases the hook never saw (Win+L).
fn modifiers(vk: u16, down: bool) -> (u8, u8) {
    let mut held = HELD.get();
    if !inject::busy() {
        held = 0;
        for (bit, &modifier) in MODIFIERS.iter().enumerate() {
            held |= (is_down(modifier) as u8) << bit;
        }
    }
    let before = held;
    let sided = match vk {
        VK_CONTROL => VK_LCONTROL,
        VK_MENU => VK_LMENU,
        VK_SHIFT => VK_LSHIFT,
        _ => vk,
    };
    if let Some(bit) = MODIFIERS.iter().position(|&modifier| modifier == sided) {
        held = held & !(1 << bit) | (down as u8) << bit;
    }
    HELD.set(held);
    (before, held)
}

fn is_down(vk: u16) -> bool {
    // SAFETY: no pointers involved
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn notices_input_it_was_not_called_for() {
        assert!(!missed(10_000, 10_000));
        assert!(!missed(10_000, 10_300));
        assert!(!missed(10_300, 10_000));
        assert!(missed(12_000, 10_000));
        // Around the time when the clock starts over
        assert!(missed(1_000, u32::MAX - 1_000));
        assert!(!missed(u32::MAX - 1_000, 1_000));
    }

    #[test]
    fn letters_after_alt_are_commands() {
        const ALT: u8 = 0b0000_0100;
        let tap_alt = |tips: &mut KeyTips, now, office: bool| {
            tips.follow((VK_LMENU, true), (0, ALT), now, || office);
            tips.follow((VK_LMENU, false), (ALT, 0), now, || office);
        };
        let press = |tips: &mut KeyTips, vk, now| tips.follow((vk, true), (0, 0), now, || true);

        let mut tips = KeyTips::default();
        assert!(!press(&mut tips, VK_E, 0));
        tap_alt(&mut tips, 100, true);
        for (vk, now) in [(VK_E, 500), (VK_S, 3000), (VK_V, 6000)] {
            assert!(press(&mut tips, vk, now));
        }
        assert!(!press(&mut tips, VK_RETURN, 6100));
        assert!(!press(&mut tips, VK_E, 6200));

        // Alt+H, then letters
        tips.follow((VK_LMENU, true), (0, ALT), 7000, || true);
        assert!(!tips.follow((VK_H, true), (ALT, ALT), 7010, || true));
        tips.follow((VK_LMENU, false), (ALT, 0), 7020, || true);
        assert!(press(&mut tips, VK_W, 7100));

        // After a pause, in other apps, and after Alt+Tab
        tap_alt(&mut tips, 8000, true);
        assert!(!press(&mut tips, VK_E, 13_000));
        tap_alt(&mut tips, 14_000, false);
        assert!(!press(&mut tips, VK_E, 14_100));
        tips.follow((VK_LMENU, true), (0, ALT), 15_000, || true);
        tips.follow((VK_TAB, true), (ALT, ALT), 15_010, || true);
        tips.follow((VK_LMENU, false), (ALT, 0), 15_020, || true);
        assert!(!press(&mut tips, VK_E, 15_100));
    }

    /// Presses a key that means nothing and answers the hooks
    fn press_nothing() {
        std::thread::spawn(inject::keep_menu_closed);
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(700) {
            // SAFETY: `msg` is only read after PeekMessageW filled it in
            unsafe {
                let mut msg = std::mem::zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Needs a desktop, and hands off the keyboard and mouse:
    ///
    ///     cargo test -p gorush-windows comes_back -- --ignored
    #[test]
    #[ignore]
    fn comes_back_after_windows_dropped_it() {
        with_session(|session| {
            session.apply(Settings {
                vietnamese: false,
                ..Settings::default()
            })
        });
        let _hooks = Hooks::install(null_mut(), false).unwrap();
        press_nothing();
        Hooks::check();
        assert!(!JUST_RENEWED.get(), "nothing was wrong");

        remove(INPUT_HOOKS.get());
        press_nothing();
        press_nothing();
        Hooks::check();
        assert!(JUST_RENEWED.get(), "not noticed");

        press_nothing();
        assert!(!JUST_RENEWED.get(), "not called after installing again");
    }
}
