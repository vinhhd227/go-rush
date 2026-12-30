//! The keyboard chosen in the menu bar of macOS. Some don't only type letters but compose them, as
//! those for Japanese or the Vietnamese ones of macOS do: Gõ Rush then has to stay out of it.

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2_core_foundation::{CFRetained, CFString, CFType};

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyInputSourceType: &'static CFString;
    static kTISPropertyLocalizedName: &'static CFString;
    static kTISTypeKeyboardLayout: &'static CFString;
    static kTISNotifySelectedKeyboardInputSourceChanged: &'static CFString;
    fn TISCopyCurrentKeyboardInputSource() -> *mut CFType;
    fn TISGetInputSourceProperty(source: &CFType, key: &CFString) -> *const c_void;
    fn IsSecureEventInputEnabled() -> u8;
}

/// Whether an app keeps the keyboard to itself, as password fields do. No event tap gets keys then,
/// and some apps forget to give it back.
pub fn locked() -> bool {
    // SAFETY: no pointers involved
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// The name of the distributed notification sent when another one is chosen
pub fn changed_notification() -> String {
    // SAFETY: a constant of the system
    unsafe { kTISNotifySelectedKeyboardInputSourceChanged }.to_string()
}

/// The name of the one chosen, if it composes by itself. Only on the main thread.
pub fn composing() -> Option<String> {
    // SAFETY: the source is ours to release, and its properties, both strings, live as long as it
    unsafe {
        let source = CFRetained::from_raw(NonNull::new(TISCopyCurrentKeyboardInputSource())?);
        let property = |key| {
            let value = TISGetInputSourceProperty(&source, key).cast::<CFString>();
            value.as_ref().map(|value| value.to_string())
        };
        if property(kTISPropertyInputSourceType)? == kTISTypeKeyboardLayout.to_string() {
            return None;
        }
        Some(property(kTISPropertyLocalizedName).unwrap_or_default())
    }
}
