//! OS-specific parts of G13 Studio behind one small API, so the app compiles
//! everywhere and gains real support per platform. Windows, macOS and Android are
//! implemented; other platforms get stubs.

#[cfg(any(windows, target_os = "macos", test))]
mod args;
pub mod device;
pub mod lcd;

#[cfg(windows)]
mod windows {
    pub mod apps;
    pub mod gamepad;
    pub mod input;
}

// The input codes have no system calls, so their tests run everywhere.
#[cfg(any(target_os = "android", test))]
mod android {
    #[cfg(target_os = "android")]
    pub mod bridge;
    #[cfg(target_os = "android")]
    pub mod hid;
    #[cfg(target_os = "android")]
    pub mod input;
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub mod linux;
    #[cfg(target_os = "android")]
    pub mod uinput;
}
#[cfg(target_os = "android")]
pub use android::bridge::{pick_files, save_file, take_file};

// The key map has no system calls, so its tests run everywhere.
#[cfg(any(target_os = "macos", test))]
mod macos {
    #[cfg(target_os = "macos")]
    pub mod access;
    #[cfg(target_os = "macos")]
    pub mod apps;
    #[cfg(target_os = "macos")]
    pub mod input;
    #[cfg(target_os = "macos")]
    pub mod keyboard;
    pub mod keymap;
}

use g13_core::engine::Sink;
use std::sync::Arc;

/// The sink that sends keyboard/mouse output to the OS.
pub fn output_sink() -> Arc<dyn Sink> {
    #[cfg(windows)]
    {
        Arc::new(windows::input::WinSink::default())
    }
    #[cfg(target_os = "macos")]
    {
        Arc::new(macos::input::MacSink::default())
    }
    #[cfg(target_os = "android")]
    {
        Arc::new(android::input::AndroidSink::default())
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "android")))]
    {
        struct Unsupported;
        impl Sink for Unsupported {
            fn emit(&self, _: &g13_core::engine::Output) -> Result<(), String> {
                Err("Output is not implemented on this platform yet".into())
            }
        }
        Arc::new(Unsupported)
    }
}

/// Full path of the foreground program.
pub fn foreground_exe() -> Option<String> {
    #[cfg(windows)]
    return windows::apps::foreground_exe();
    #[cfg(target_os = "macos")]
    return macos::apps::foreground_exe();
    #[cfg(target_os = "android")]
    return android::bridge::apps().into_iter().next().map(|(_, package)| package);
    #[cfg(not(any(windows, target_os = "macos", target_os = "android")))]
    None
}

/// Paths (or names) of running programs.
pub fn running_exes() -> Vec<String> {
    #[cfg(windows)]
    return windows::apps::running_exes();
    #[cfg(target_os = "macos")]
    return macos::apps::running_exes();
    #[cfg(target_os = "android")]
    return android::bridge::apps().into_iter().map(|(_, package)| package).collect();
    #[cfg(not(any(windows, target_os = "macos", target_os = "android")))]
    Vec::new()
}

/// Visible windows as (title, exe path); on a Mac or Android, open apps as (name, app path
/// or package).
pub fn windowed_apps() -> Vec<(String, String)> {
    #[cfg(windows)]
    return windows::apps::windowed_apps();
    #[cfg(target_os = "macos")]
    return macos::apps::windowed_apps();
    #[cfg(target_os = "android")]
    return android::bridge::apps();
    #[cfg(not(any(windows, target_os = "macos", target_os = "android")))]
    Vec::new()
}

/// Closing the window titled `title` hides it to a tray icon whose menu has Open and
/// Exit. False until the window exists. On a Mac this adds the menu bar item, and the app
/// calls [`hide_app`] when its window is closed.
pub fn tray_on_close(title: &str) -> bool {
    #[cfg(windows)]
    return windows::apps::tray_on_close(title);
    #[cfg(target_os = "macos")]
    return macos::apps::add_menu_bar_item(title);
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = title;
        true
    }
}

/// Claim the one-instance lock; false if G13 Studio is already running (its window
/// is brought to the front).
pub fn single_instance(title: &str) -> bool {
    #[cfg(windows)]
    return windows::apps::single_instance(title);
    #[cfg(target_os = "macos")]
    {
        let _ = title;
        macos::apps::single_instance()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = title;
        true
    }
}

/// What the current keyboard layout prints for a key, if anything.
pub fn layout_label(vk: u16) -> Option<String> {
    #[cfg(windows)]
    return windows::apps::layout_label(vk);
    #[cfg(target_os = "macos")]
    return macos::keyboard::layout_label(vk);
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = vk;
        None
    }
}

/// The virtual-key code the current keyboard layout gives a physical key.
pub fn vk_for_scancode(sc: u16) -> Option<u16> {
    #[cfg(windows)]
    return windows::apps::vk_for_scancode(sc);
    #[cfg(target_os = "macos")]
    return macos::keyboard::vk_for_scancode(sc);
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = sc;
        None
    }
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    #[cfg(windows)]
    return windows::apps::cursor_pos();
    #[cfg(target_os = "macos")]
    return macos::apps::cursor_pos();
    #[cfg(not(any(windows, target_os = "macos")))]
    None
}

/// Local wall-clock time as "HH:MM:SS".
pub fn local_time() -> String {
    #[cfg(windows)]
    return windows::apps::local_time();
    #[cfg(target_os = "macos")]
    return macos::apps::local_time();
    #[cfg(target_os = "android")]
    return android_time();
    #[cfg(not(any(windows, target_os = "macos", target_os = "android")))]
    {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        format!("{:02}:{:02}:{:02}", s / 3600 % 24, s / 60 % 60, s % 60)
    }
}

#[cfg(target_os = "android")]
fn android_time() -> String {
    let t = unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&libc::time(std::ptr::null_mut()), &mut t);
        t
    };
    format!("{:02}:{:02}:{:02}", t.tm_hour, t.tm_min, t.tm_sec)
}

/// Whether a process with this file name is running.
pub fn is_running(exe_name: &str) -> bool {
    #[cfg(windows)]
    return windows::apps::is_running(exe_name);
    #[cfg(target_os = "macos")]
    return macos::apps::is_running(exe_name);
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = exe_name;
        false
    }
}

/// File-name extensions that count as programs when browsing.
pub const PROGRAM_EXTENSIONS: &[&str] = if cfg!(windows) {
    &["exe"]
} else if cfg!(target_os = "macos") {
    &["app"]
} else {
    &[]
};

/// Start-up work, called on the main thread before the window opens. With
/// `ask_permission`, macOS may ask the user to let the app send keys.
pub fn init(ask_permission: bool) {
    #[cfg(target_os = "macos")]
    macos::apps::init(ask_permission);
    #[cfg(not(target_os = "macos"))]
    let _ = ask_permission;
}

/// Whether the system lets this app send keys and clicks (macOS asks the user; Android
/// needs Shizuku).
pub fn output_allowed() -> bool {
    #[cfg(target_os = "macos")]
    return macos::access::output_allowed();
    #[cfg(target_os = "android")]
    return android::bridge::output_ready();
    #[cfg(not(any(target_os = "macos", target_os = "android")))]
    true
}

/// Open the system settings page where the user allows this app to send keys.
pub fn open_output_settings() {
    #[cfg(target_os = "macos")]
    macos::access::open_output_settings();
    #[cfg(target_os = "android")]
    android::bridge::ask_output();
}

/// Why gamepad mappings can't work right now, if so, and a page that helps.
pub fn gamepad_problem() -> Option<(&'static str, Option<&'static str>)> {
    #[cfg(windows)]
    if !windows::gamepad::driver_installed() {
        return Some(("Gamepads need the free ViGEmBus driver.", Some("https://github.com/nefarius/ViGEmBus/releases/latest")));
    }
    #[cfg(target_os = "macos")]
    return Some((macos::input::NO_GAMEPAD, None));
    #[cfg(not(target_os = "macos"))]
    None
}

/// Hide the app but keep it running (macOS; Windows hides to the tray by itself).
pub fn hide_app() {
    #[cfg(target_os = "macos")]
    macos::apps::hide_app();
}

/// Whether a path from [`foreground_exe`] is this app.
pub fn is_self(path: &str) -> bool {
    #[cfg(target_os = "macos")]
    return macos::apps::is_self(path);
    #[cfg(target_os = "android")]
    return path == "io.github.rauven.g13studio";
    #[cfg(not(any(target_os = "macos", target_os = "android")))]
    std::env::current_exe().is_ok_and(|p| p.to_string_lossy().to_lowercase() == path.to_lowercase())
}

/// Whether to offer a key in lists: Macs lack a few keys, and call others by other names.
pub fn offers_key(vk: u16) -> bool {
    #[cfg(target_os = "macos")]
    return !matches!(vk, 0x2C | 0x91 | 0x13) && macos::keyboard::code(vk).is_some();
    #[cfg(not(target_os = "macos"))]
    {
        let _ = vk;
        true
    }
}
