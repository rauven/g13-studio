//! OS-specific parts of G13 Studio behind one small API, so the app compiles
//! everywhere and gains real support per platform. Only Windows is
//! implemented today; other platforms get stubs.

pub mod device;
pub mod lcd;

#[cfg(windows)]
mod windows {
    pub mod apps;
    pub mod input;
}

use g13_core::engine::Sink;
use std::sync::Arc;

/// The sink that sends keyboard/mouse output to the OS.
pub fn output_sink() -> Arc<dyn Sink> {
    #[cfg(windows)]
    {
        Arc::new(windows::input::WinSink)
    }
    #[cfg(not(windows))]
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
    #[cfg(not(windows))]
    None
}

/// Paths (or names) of running programs.
pub fn running_exes() -> Vec<String> {
    #[cfg(windows)]
    return windows::apps::running_exes();
    #[cfg(not(windows))]
    Vec::new()
}

/// Visible windows as (title, exe path).
pub fn windowed_apps() -> Vec<(String, String)> {
    #[cfg(windows)]
    return windows::apps::windowed_apps();
    #[cfg(not(windows))]
    Vec::new()
}

/// Closing the window titled `title` hides it to a tray icon whose menu has Open and
/// Exit. False until the window exists.
pub fn tray_on_close(title: &str) -> bool {
    #[cfg(windows)]
    return windows::apps::tray_on_close(title);
    #[cfg(not(windows))]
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
    #[cfg(not(windows))]
    {
        let _ = title;
        true
    }
}

/// What the current keyboard layout prints for a key, if anything.
pub fn layout_label(vk: u16) -> Option<String> {
    #[cfg(windows)]
    return windows::apps::layout_label(vk);
    #[cfg(not(windows))]
    {
        let _ = vk;
        None
    }
}

/// The virtual-key code the current keyboard layout gives a physical key.
pub fn vk_for_scancode(sc: u16) -> Option<u16> {
    #[cfg(windows)]
    return windows::apps::vk_for_scancode(sc);
    #[cfg(not(windows))]
    {
        let _ = sc;
        None
    }
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    #[cfg(windows)]
    return windows::apps::cursor_pos();
    #[cfg(not(windows))]
    None
}

/// Local wall-clock time as "HH:MM:SS".
pub fn local_time() -> String {
    #[cfg(windows)]
    return windows::apps::local_time();
    #[cfg(not(windows))]
    {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        format!("{:02}:{:02}:{:02}", s / 3600 % 24, s / 60 % 60, s % 60)
    }
}

/// Whether a process with this file name is running.
pub fn is_running(exe_name: &str) -> bool {
    #[cfg(windows)]
    return windows::apps::is_running(exe_name);
    #[cfg(not(windows))]
    {
        let _ = exe_name;
        false
    }
}

/// File-name extensions that count as programs when browsing.
pub const PROGRAM_EXTENSIONS: &[&str] = if cfg!(windows) { &["exe"] } else { &[] };
