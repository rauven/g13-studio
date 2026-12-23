//! Starting on Android, and fitting the desktop layout to its screens.

use crate::app::StudioApp;
use android_activity::ndk::configuration::UiModeNight;
use android_activity::AndroidApp;
use eframe::egui;
use std::sync::OnceLock;

static APP: OnceLock<AndroidApp> = OnceLock::new();

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let _ = APP.set(app.clone());
    let dir = app.internal_data_path().expect("app storage");
    let store = g13_core::store::Store::new(dir).expect("create profiles folder");
    let options = eframe::NativeOptions { android_app: Some(app), ..Default::default() };
    eframe::run_native("G13 Studio", options, Box::new(|cc| Ok(Box::new(StudioApp::new(cc, store))))).expect("start the app");
}

/// Keep clear of the system bars and the on-screen keyboard, shrink the layout to fit
/// phones, and follow the system's dark mode.
pub fn fit_screen(ctx: &egui::Context, input: &mut egui::RawInput) {
    let Some(app) = APP.get() else { return };
    input.system_theme = Some(match app.config().ui_mode_night() {
        UiModeNight::Yes => egui::Theme::Dark,
        _ => egui::Theme::Light,
    });
    let Some(window) = app.native_window() else { return };
    let (width, height) = (window.width() as f32, window.height() as f32);
    let native = input.viewport().native_pixels_per_point.unwrap_or(1.0);
    ctx.set_zoom_factor((width.min(height) / native / 600.0).clamp(0.6, 1.0));
    let free = app.content_rect();
    if free.right > free.left && free.bottom > free.top {
        let points = |px: f32| px.max(0.0) / ctx.pixels_per_point();
        input.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
            left: points(free.left as f32),
            right: points(width - free.right as f32),
            top: points(free.top as f32),
            bottom: points(height - free.bottom as f32),
        }));
    }
}
