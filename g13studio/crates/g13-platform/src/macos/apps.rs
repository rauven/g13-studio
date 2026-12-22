//! Running programs, the menu bar item, and other app-level things.

use super::keymap::program_path;
use super::{access, keyboard};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy, NSImage, NSMenu, NSMenuItem,
    NSRunningApplication, NSStatusBar, NSVariableStatusItemLength, NSWorkspace,
};
use objc2_core_graphics::CGEvent;
use objc2_foundation::{ns_string, NSActivityOptions, NSObject, NSProcessInfo, NSString};
use std::collections::BTreeSet;
use std::ffi::c_void;

fn app_path(app: &NSRunningApplication) -> Option<String> {
    let url = app.bundleURL().or_else(|| app.executableURL())?;
    Some(program_path(&url.path()?.to_string()))
}

/// The app in front.
pub fn foreground_exe() -> Option<String> {
    autoreleasepool(|_| app_path(&*NSWorkspace::sharedWorkspace().frontmostApplication()?))
}

/// Running apps, and programs that aren't part of an app.
pub fn running_exes() -> Vec<String> {
    let mut pids = vec![0i32; 8192];
    let size = std::mem::size_of_val(&pids[..]) as i32;
    let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr() as *mut c_void, size) };
    let mut out = BTreeSet::new();
    let mut buf = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    for pid in pids.iter().take(n.max(0) as usize).filter(|p| **p > 0) {
        let len = unsafe { libc::proc_pidpath(*pid, buf.as_mut_ptr() as *mut c_void, buf.len() as u32) };
        if len > 0 {
            out.insert(program_path(&String::from_utf8_lossy(&buf[..len as usize])));
        }
    }
    out.into_iter().collect()
}

/// Apps that show in the Dock as (name, path), for picking one. (Window titles would
/// need the Screen Recording permission.)
pub fn windowed_apps() -> Vec<(String, String)> {
    autoreleasepool(|_| {
        let mut out: Vec<(String, String)> = NSWorkspace::sharedWorkspace().runningApplications().iter()
            .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular)
            .filter_map(|a| Some((a.localizedName()?.to_string(), app_path(&a)?)))
            .filter(|(_, path)| !is_self(path))
            .collect();
        out.sort_by_key(|(name, _)| name.to_lowercase());
        out
    })
}

/// Whether a program path is this app.
pub fn is_self(path: &str) -> bool {
    std::env::current_exe().is_ok_and(|p| program_path(&p.to_string_lossy()).eq_ignore_ascii_case(path))
}

pub fn is_running(name: &str) -> bool {
    running_exes().iter().any(|p| p.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case(name)))
}

/// Claim the one-instance lock; false if another copy holds it, after bringing that
/// copy to the front.
pub fn single_instance() -> bool {
    use std::io::{Read, Seek, Write};
    // The temp folder is per user on a Mac.
    let path = std::env::temp_dir().join("g13-studio.lock");
    let Ok(mut f) = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path) else {
        return true;
    };
    if let Err(std::fs::TryLockError::WouldBlock) = f.try_lock() {
        let mut pid = String::new();
        let _ = f.read_to_string(&mut pid);
        if let Some(app) = pid.trim().parse().ok().and_then(NSRunningApplication::runningApplicationWithProcessIdentifier) {
            app.unhide();
            app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
        }
        return false;
    }
    let _ = f.set_len(0).and_then(|_| f.rewind()).and_then(|_| write!(f, "{}", std::process::id()));
    // Never closed: the lock lasts as long as this process.
    std::mem::forget(f);
    true
}

/// Start-up work that has to happen on the main thread.
pub fn init(ask_permission: bool) {
    let Some(main) = MainThreadMarker::new() else { return };
    keyboard::watch(main);
    // Without this, macOS slows the app's timers while its window is hidden or covered,
    // which is exactly when macros run.
    let options = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical;
    let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, ns_string!("Sending G13 keys on time"));
    std::mem::forget(activity);
    if !access::output_allowed() && ask_permission {
        access::ask_for_output();
    }
}

/// Hide the app, as Cmd+H does: clicking its Dock icon brings it back.
pub fn hide_app() {
    if let Some(main) = MainThreadMarker::new() {
        NSApplication::sharedApplication(main).hide(None);
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this type has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "G13StudioMenuTarget"]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(openWindow:))]
        fn open_window(&self, _sender: Option<&AnyObject>) {
            let app = NSApplication::sharedApplication(self.mtm());
            app.unhide(None);
            for w in app.windows().iter().filter(|w| w.isMiniaturized()) {
                w.deminiaturize(None);
            }
            #[allow(deprecated)] // its replacement needs macOS 14
            app.activateIgnoringOtherApps(true);
        }
    }
);

/// Add the menu bar item, with Open and Quit.
pub fn add_menu_bar_item(title: &str) -> bool {
    let Some(main) = MainThreadMarker::new() else { return false };
    let target: Retained<MenuTarget> = unsafe { msg_send![MenuTarget::alloc(main), init] };
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = item.button(main) {
        let name = NSString::from_str(title);
        match NSImage::imageWithSystemSymbolName_accessibilityDescription(ns_string!("gamecontroller"), Some(&name)) {
            Some(image) => button.setImage(Some(&image)),
            None => button.setTitle(ns_string!("G13")),
        }
        button.setToolTip(Some(&name));
    }
    let menu = NSMenu::new(main);
    let entry = |label: &str, action| unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(main), &NSString::from_str(label), Some(action), ns_string!(""))
    };
    let open = entry(&format!("Open {title}"), sel!(openWindow:));
    unsafe { open.setTarget(Some(&target)) };
    menu.addItem(&open);
    menu.addItem(&NSMenuItem::separatorItem(main));
    // No target: goes to the application, the same as Cmd+Q.
    menu.addItem(&entry(&format!("Quit {title}"), sel!(terminate:)));
    item.setMenu(Some(&menu));
    // Both last as long as the app; menu items don't keep their target alive.
    std::mem::forget(target);
    std::mem::forget(item);
    true
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    let event = CGEvent::new(None)?;
    let p = CGEvent::location(Some(&event));
    Some((p.x.round() as i32, p.y.round() as i32))
}

/// Local wall-clock time as "HH:MM:SS".
pub fn local_time() -> String {
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        libc::localtime_r(&now, &mut t);
    }
    format!("{:02}:{:02}:{:02}", t.tm_hour, t.tm_min, t.tm_sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_running_processes() {
        assert!(running_exes().len() > 5);
        let me = std::env::current_exe().unwrap();
        assert!(is_running(&me.file_name().unwrap().to_string_lossy()));
        assert!(is_self(&me.to_string_lossy()));
        assert!(cursor_pos().is_some());
    }
}
