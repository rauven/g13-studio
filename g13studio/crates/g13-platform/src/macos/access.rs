//! The permissions macOS asks for: Accessibility to send keys and clicks, and possibly
//! Input Monitoring to read the G13.

use objc2_foundation::{ns_string, NSDictionary, NSNumber, NSString};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDRequestAccess(request: u32) -> bool;
}

/// Last answer from [`output_allowed`], cheap enough to check for every key.
static ALLOWED: AtomicBool = AtomicBool::new(true);

pub fn output_allowed() -> bool {
    let ok = unsafe { AXIsProcessTrusted() } != 0;
    ALLOWED.store(ok, Ordering::Relaxed);
    ok
}

pub fn output_allowed_cached() -> bool {
    ALLOWED.load(Ordering::Relaxed)
}

/// Have macOS ask the user (it only does so once) and list the app in System Settings.
pub fn ask_for_output() {
    let key = ns_string!("AXTrustedCheckOptionPrompt");
    let yes = NSNumber::new_bool(true);
    let options = NSDictionary::<NSString, NSNumber>::from_slices(&[key], &[&*yes]);
    unsafe { AXIsProcessTrustedWithOptions(&*options as *const _ as *const c_void) };
}

pub fn open_output_settings() {
    ask_for_output();
    let _ = std::process::Command::new("/usr/bin/open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .status();
}

/// What to tell the user when the G13 is plugged in but can't be opened. Asks for
/// permission if that's the reason.
pub fn explain_open_error(error: &str) -> String {
    const LISTEN: u32 = 1;
    // kIOReturnNotPermitted
    if error.to_uppercase().contains("E00002E2") {
        unsafe { IOHIDRequestAccess(LISTEN) };
        return "macOS blocked reading the G13. Allow G13 Studio under Privacy & Security > \
                Input Monitoring, then quit and reopen it".into();
    }
    format!("The G13 is plugged in but couldn't be opened: {error}")
}
