//! Accessibility, without which macOS neither shows us keys nor lets us type. Since macOS 27 the
//! system calls it "System & App Protection Override", and since 27.3 it can be given for chosen apps
//! only. An event tap then gets no keys at all, not even in those apps.

use std::ffi::{c_char, c_void, CStr};

use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSWorkspace};
use objc2_application_services::{
    kAXTrustedCheckOptionPrompt, AXIsProcessTrusted, AXIsProcessTrustedWithOptions,
};
use objc2_core_foundation::{kCFBooleanTrue, CFBoolean, CFDictionary, CFString};
use objc2_foundation::{NSArray, NSBundle, NSString, NSURL};

const PANE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// A string constant that older versions of macOS don't have
fn newer_constant(name: &CStr) -> Option<&'static CFString> {
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    // SAFETY: only used for constants that are a CFStringRef, which are never released
    unsafe {
        dlsym(RTLD_DEFAULT, name.as_ptr())
            .cast::<Option<&'static CFString>>()
            .as_ref()
            .copied()
            .flatten()
    }
}

/// Asks about every app, from macOS 27.3
fn for_all_apps() -> Option<(&'static CFString, &'static CFString)> {
    Some((
        newer_constant(c"kAXTrustedCheckOptionTargetBundleIdentifier")?,
        newer_constant(c"kAXTrustedCheckTargetAllApplications")?,
    ))
}

/// For every app: less is of no use to an event tap
pub fn granted() -> bool {
    let Some((option, all)) = for_all_apps() else {
        // SAFETY: a plain call
        return unsafe { AXIsProcessTrusted() };
    };
    let options = CFDictionary::<CFString, CFString>::from_slices(&[option], &[all]);
    // SAFETY: the option takes a string
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) }
}

/// Only for apps that the user chose
pub fn partial() -> bool {
    // SAFETY: a plain call, `true` as soon as one app is allowed
    !granted() && unsafe { AXIsProcessTrusted() }
}

/// Tells which of the two choices of macOS 27.3 to take, as it highlights the other one, then opens
/// the place for it. `updated`: a new version was allowed as the old one, which macOS does not take
/// for the same app.
pub fn guide(mtm: MainThreadMarker, updated: bool) {
    let partial = partial();
    ask();
    let choices = for_all_apps().is_some();
    if choices || updated {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(if updated {
            "Đã cập nhật, cần cấp lại quyền"
        } else if partial {
            "Gõ Rush mới được phép với vài ứng dụng"
        } else {
            "Cho phép Gõ Rush gõ chữ"
        }));
        let first = if updated {
            "macOS coi bản mới là một ứng dụng khác.\n\n1. Nếu Gõ Rush còn trong danh sách, chọn nó rồi \
             bấm − để xóa.\n2. Bấm + và thêm lại Gõ Rush."
        } else if partial {
            "1. Chọn Gõ Rush trong danh sách rồi bấm − để xóa.\n2. Bấm + và thêm lại Gõ Rush."
        } else {
            "1. Bấm + dưới danh sách.\n2. Thêm Gõ Rush."
        };
        let choice =
            "\n3. Khi macOS hỏi, chọn “Ghi đè biện pháp bảo vệ hệ thống” (Override System \
             Protections).\n\nVới “Chọn ứng dụng” (Choose Apps), macOS không đưa phím nào cho Gõ Rush. \
             Lựa chọn kia cho Gõ Rush quyền điều khiển cả máy; Gõ Rush chỉ dùng để nhận phím và gõ chữ.";
        let steps = [first, if choices { choice } else { "" }].concat();
        alert.setInformativeText(&NSString::from_str(&steps));
        // SAFETY: a whole image
        unsafe { alert.setIcon(crate::settings::logo().as_deref()) };
        alert.addButtonWithTitle(&NSString::from_str("Mở Cài đặt hệ thống"));
        alert.addButtonWithTitle(&NSString::from_str("Hủy"));
        #[allow(deprecated)] // `activate` alone leaves an app without windows behind
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
    }
    open_pane();
}

/// macOS puts Gõ Rush in its list and tells the user where to allow it, the first time only
pub fn ask() {
    // SAFETY: the option takes a boolean
    unsafe {
        let Some(yes) = kCFBooleanTrue else { return };
        let options = CFDictionary::<CFString, CFBoolean>::from_slices(
            &[kAXTrustedCheckOptionPrompt],
            &[yes],
        );
        AXIsProcessTrustedWithOptions(Some(options.as_opaque()));
    }
}

/// Where to allow it, and the app itself next to that: macOS 27 doesn't list it by itself, the user
/// has to add it
fn open_pane() {
    let app = NSBundle::mainBundle().bundleURL();
    if app
        .pathExtension()
        .is_some_and(|kind| kind.to_string() == "app")
    {
        NSWorkspace::sharedWorkspace()
            .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[app]));
    }
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(PANE)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}
