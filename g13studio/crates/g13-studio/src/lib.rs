//! G13 Studio — remapping, macros, scripts and per-app profiles for the
//! Logitech G13.

#[cfg(target_os = "android")]
mod android;
mod app;
mod g13_art;
mod hub;
mod theme;
mod ui_color;
mod ui_mapping;
mod ui_picture;

#[cfg(not(target_os = "android"))]
use {eframe::egui, std::path::PathBuf};

/// Profiles live in Documents\G13 Studio, or on a Mac in Library/Application Support
/// (override with G13_STUDIO_DATA).
#[cfg(not(target_os = "android"))]
fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("G13_STUDIO_DATA") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    if cfg!(target_os = "macos") {
        // Apps need the user's permission to read Documents.
        return home.join("Library").join("Application Support").join("G13 Studio");
    }
    home.join("Documents").join("G13 Studio")
}

#[cfg(not(target_os = "android"))]
pub fn run() -> eframe::Result<()> {
    // One copy at a time: two would both drive the G13 and send every key twice.
    // Developer runs (a screenshot, or a separate data folder) may run beside the real app.
    let dev_run = std::env::var_os("G13_STUDIO_SCREENSHOT").is_some() || std::env::var_os("G13_STUDIO_DATA").is_some();
    if !dev_run && !g13_platform::single_instance("G13 Studio") {
        return Ok(());
    }
    let store = g13_core::store::Store::new(data_dir()).expect("create profiles folder");
    g13_platform::init(!dev_run);
    // Show punctuation keys as the keyboard layout prints them.
    g13_core::keycodes::set_layout_labels(g13_platform::layout_label);
    // Developer aid: G13_STUDIO_SIZE=1000x680 opens the window at that size.
    let dev_size = std::env::var("G13_STUDIO_SIZE").ok()
        .and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?])));
    // On a Mac the icon comes from the app bundle; setting one here would replace it.
    let icon = if cfg!(target_os = "macos") {
        egui::IconData::default()
    } else {
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("app icon")
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("G13 Studio")
            .with_inner_size(dev_size.unwrap_or([1280.0, 860.0]))
            .with_min_inner_size(dev_size.unwrap_or([1000.0, 680.0]))
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native("G13 Studio", options, Box::new(|cc| Ok(Box::new(app::StudioApp::new(cc, store)))))
}
