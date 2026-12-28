//! Whether the focus is in a web page or in the browser's own interface, such as the address bar.
//! The window with the focus is the same for both, so ask through the accessibility tree: pages are
//! "documents" in it.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, IDispatch, COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromWindow, IAccessible, ROLE_SYSTEM_APPLICATION, ROLE_SYSTEM_DOCUMENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetGUIThreadInfo, CHILDID_SELF, GUITHREADINFO, OBJID_CLIENT,
};

/// A browser that doesn't answer must not hold up typing
const PATIENCE: Duration = Duration::from_millis(150);

/// Asking takes a few frames, so the answer is kept while `field` stays the same.
pub fn focus_in_page(field: u32) -> bool {
    thread_local! {
        static KNOWN: Cell<Option<(u32, bool)>> = const { Cell::new(None) };
    }
    if let Some((_, in_page)) = KNOWN.get().filter(|known| known.0 == field) {
        return in_page;
    }
    let answer = ask_patiently();
    KNOWN.set(answer.map(|in_page| (field, in_page)));
    // Unknown counts as a page: there the placeholder can do harm
    answer.unwrap_or(true)
}

fn ask_patiently() -> Option<bool> {
    static ASKING: AtomicBool = AtomicBool::new(false);
    if ASKING.swap(true, SeqCst) {
        return None; // The previous question is still stuck
    }
    let (answer, answered) = channel();
    std::thread::spawn(move || {
        // SAFETY: paired with CoUninitialize, after `ask` has released its objects
        let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let in_page = ask().ok();
        if initialized {
            // SAFETY: see above
            unsafe { CoUninitialize() };
        }
        ASKING.store(false, SeqCst);
        let _ = answer.send(in_page);
    });
    answered.recv_timeout(PATIENCE).ok().flatten()
}

fn ask() -> windows::core::Result<bool> {
    let role = |element: &IAccessible| {
        // SAFETY: a plain COM call
        let role = unsafe { element.get_accRole(&VARIANT::from(CHILDID_SELF as i32)) }?;
        u32::try_from(&role)
    };
    // SAFETY: every out pointer is a local of the right type, and COM is initialized
    unsafe {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(0, &mut info)?;
        let mut object = std::ptr::null_mut();
        AccessibleObjectFromWindow(
            info.hwndFocus,
            OBJID_CLIENT.0 as u32,
            &IAccessible::IID,
            &mut object,
        )?;
        let window = IAccessible::from_raw(object);

        // The first question makes the browser build its tree, which isn't there yet
        let mut element = focused_child(&window);
        let asked = Instant::now();
        while element.is_none() && asked.elapsed() < PATIENCE {
            std::thread::sleep(Duration::from_millis(10));
            element = focused_child(&window);
        }
        let mut element = element.ok_or(windows::core::Error::empty())?;

        // Stop at the page: looking inside would turn on its own, costly accessibility tree
        for _ in 0..16 {
            if role(&element)? == ROLE_SYSTEM_DOCUMENT {
                return Ok(true);
            }
            let Some(child) = focused_child(&element) else {
                break;
            };
            element = child;
        }
        for _ in 0..64 {
            element = match element.accParent() {
                Ok(parent) => parent.cast()?,
                // No error, but no parent either: the top, with no page on the way
                Err(error) if error.code().is_ok() => return Ok(false),
                Err(error) => return Err(error),
            };
            match role(&element)? {
                ROLE_SYSTEM_DOCUMENT => return Ok(true),
                ROLE_SYSTEM_APPLICATION => return Ok(false),
                _ => {}
            }
        }
        Err(windows::core::Error::empty())
    }
}

/// `None` when the focus is on `element` itself, or nowhere in it
fn focused_child(element: &IAccessible) -> Option<IAccessible> {
    // SAFETY: a plain COM call
    let focus = unsafe { element.accFocus() }.ok()?;
    IDispatch::try_from(&focus).ok()?.cast().ok()
}
