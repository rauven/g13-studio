#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_os = "android"))]
fn main() -> eframe::Result<()> {
    g13_studio::run()
}

/// On Android the app is a library that MainActivity loads.
#[cfg(target_os = "android")]
fn main() {}
