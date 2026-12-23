//! The main window: a top bar (profile, bank, settings), the G13 in the middle, a
//! tabbed panel beside it (keys, programs, script, lighting) and a status bar.

use crate::hub::{self, LogKind, Shared};
use crate::theme::{self, Icon, Pal, AMBER, RED};
use crate::ui_mapping::{mapping_editor, stick_editor, EditorState};
use crate::ui_picture::{picture, PictureInput};
use eframe::egui::{self, RichText};
use g13_core::keys::G13Key;
use g13_core::memory;
use g13_core::model::{Action, AppRule, AppWhen, Mapping, Preset, Profile, Settings, StickMode, ThemeMode};
use g13_core::runtime::Command;
use g13_core::script;
use g13_core::store::{ActiveReason, Store};
use g13_platform::device::DeviceCommand;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Some wording differs on a Mac and on Android.
const MAC: bool = cfg!(target_os = "macos");
const ANDROID: bool = cfg!(target_os = "android");

/// Tabs of the side panel.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProfileTab {
    Keys,
    Apps,
    Script,
    Lighting,
}

enum Dialog {
    None,
    ConfirmDelete(Uuid),
    MemoryImport { reading: Option<crossbeam_channel::Receiver<Result<Vec<u8>, String>>>, result: Option<Result<memory::MemoryContents, String>>, chosen: Vec<bool> },
    Message(String, String),
    /// Pick which profiles go into one export file.
    Export { chosen: Vec<(Uuid, bool)> },
    /// Profiles read from files, waiting for the user to choose.
    FileImport { profiles: Vec<Profile>, chosen: Vec<bool>, replace: bool, sources: Vec<String> },
}

/// Things chosen from the profile menu, applied after it closes.
enum ProfileAction {
    Select(Uuid),
    New,
    Duplicate,
    Settings,
    Delete,
    ImportFile,
    Export,
    ImportG13,
}

pub struct StudioApp {
    store: Store,
    shared: Arc<Shared>,
    profiles: Vec<Profile>,
    settings: Settings,
    saved_profiles: Vec<Profile>,
    saved_settings: Settings,
    /// Saved key setups to reuse on other keys and profiles.
    presets: Vec<Preset>,
    saved_presets: Vec<Preset>,
    selected: Option<Uuid>,
    edit_bank: usize,
    selected_key: Option<G13Key>,
    /// The key whose editor is open in the panel.
    editing: Option<G13Key>,
    editor: EditorState,
    tab: ProfileTab,
    /// Key under the pointer on the picture (last frame) and in the key list.
    hover_pic: Option<G13Key>,
    hover_list: Option<G13Key>,
    /// The picture-hovered key the list last scrolled to.
    scroll_to_hover: Option<G13Key>,
    settings_window: bool,
    pick_app_at: Option<Instant>,
    /// Open windows for the Programs page, and when they were last listed.
    open_windows: (Vec<(String, String)>, Option<Instant>),
    script_check: Result<Vec<String>, String>,
    /// Script text being edited; it only goes live on Apply (or when the script page
    /// closes), because applying reruns the script's top-level code.
    script_draft: Option<(Uuid, String)>,
    script_checked_for: String,
    dialog: Dialog,
    show_log: bool,
    output_paused_for_recording: bool,
    /// Developer aid: keys to show as pressed (G13_STUDIO_PRESS=G5,G6).
    fake_pressed: HashSet<G13Key>,
    /// Developer aid: a key to show as hovered on the picture (G13_STUDIO_HOVER=G5).
    fake_hover: Option<G13Key>,
    /// Developer aid: G13_STUDIO_SCREENSHOT=path saves a PNG of the window and exits.
    screenshot: Option<(std::path::PathBuf, Instant, bool)>,
}

impl StudioApp {
    pub fn new(cc: &eframe::CreationContext<'_>, store: Store) -> Self {
        let (mut profiles, errors) = store.load_profiles();
        let presets = store.load_presets();
        let mut settings = store.load_settings();
        // Developer aid: G13_STUDIO_THEME=light|dark overrides the saved choice.
        let theme_mode = match std::env::var("G13_STUDIO_THEME").unwrap_or_default().as_str() {
            "light" => ThemeMode::Light,
            "dark" => ThemeMode::Dark,
            _ => settings.theme,
        };
        theme::install_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, theme_mode);
        if profiles.is_empty() {
            let p = Profile::new("Default");
            let _ = store.save_profile(&p);
            settings.default_profile = Some(p.id);
            let _ = store.save_settings(&settings);
            profiles.push(p);
        }
        let shared = hub::start(profiles.clone(), settings.clone(), cc.egui_ctx.clone());
        shared.log(LogKind::Info, format!("Profiles folder: {}", store.dir().display()));
        for e in errors {
            shared.log(LogKind::Error, format!("Couldn't load {e}"));
        }
        let env = |k: &str| std::env::var(k).unwrap_or_default();
        let selected = profiles.iter().find(|p| p.name == env("G13_STUDIO_PROFILE")).map(|p| p.id)
            .or(settings.default_profile)
            .or(profiles.first().map(|p| p.id));
        let selected_key = G13Key::from_script_name(&env("G13_STUDIO_KEY"));
        let tab = match env("G13_STUDIO_TAB").as_str() {
            "apps" => ProfileTab::Apps,
            "script" => ProfileTab::Script,
            "lighting" | "device" => ProfileTab::Lighting,
            _ => ProfileTab::Keys,
        };
        let fake_pressed = env("G13_STUDIO_PRESS").split(',').filter_map(G13Key::from_script_name).collect();
        let screenshot = std::env::var("G13_STUDIO_SCREENSHOT").ok().map(|p| (p.into(), Instant::now(), false));
        StudioApp {
            store,
            shared,
            saved_profiles: profiles.clone(),
            saved_settings: settings.clone(),
            saved_presets: presets.clone(),
            presets,
            profiles,
            settings,
            selected,
            edit_bank: 0,
            selected_key,
            editing: None,
            editor: EditorState::default(),
            tab,
            hover_pic: None,
            hover_list: None,
            scroll_to_hover: None,
            settings_window: env("G13_STUDIO_DIALOG") == "settings",
            pick_app_at: None,
            open_windows: (Vec::new(), None),
            script_check: Ok(Vec::new()),
            script_draft: None,
            script_checked_for: String::from("\u{0}"),
            dialog: Dialog::None,
            show_log: env("G13_STUDIO_LOG") == "1",
            output_paused_for_recording: false,
            fake_pressed,
            fake_hover: G13Key::from_script_name(&env("G13_STUDIO_HOVER")),
            screenshot,
        }
        .with_dev_dialog()
    }

    /// Developer aid for screenshots: G13_STUDIO_DIALOG=export, or =import:<file>.
    fn with_dev_dialog(mut self) -> Self {
        if std::env::var("G13_STUDIO_EDIT").as_deref() == Ok("1") {
            if let Some(k) = self.selected_key {
                self.open_editor(k);
            }
        }
        match std::env::var("G13_STUDIO_DIALOG").unwrap_or_default() {
            d if d == "export" => self.export_file(),
            d if d.starts_with("import:") => {
                if let Ok(ps) = std::fs::read(&d[7..]).map_err(|e| e.to_string()).and_then(|b| parse_profiles(&b)) {
                    let chosen = vec![true; ps.len()];
                    self.dialog = Dialog::FileImport { profiles: ps, chosen, replace: false, sources: vec![d[7..].to_string()] };
                }
            }
            _ => {}
        }
        self
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some((path, started, requested)) = &mut self.screenshot else { return };
        if !*requested {
            if started.elapsed() > Duration::from_millis(2500) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                *requested = true;
            }
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        let shot = ctx.input(|i| i.events.iter().find_map(|e| match e {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        }));
        if let Some(img) = shot {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                let _ = buf.save(&*path);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }

    fn selected_idx(&self) -> Option<usize> {
        self.selected.and_then(|id| self.profiles.iter().position(|p| p.id == id))
    }

    /// Persist and publish any edits made this frame.
    fn commit(&mut self) {
        if self.profiles != self.saved_profiles {
            for p in &self.profiles {
                if self.saved_profiles.iter().find(|s| s.id == p.id) != Some(p) {
                    if let Err(e) = self.store.save_profile(p) {
                        self.shared.log(LogKind::Error, format!("Saving \"{}\": {e}", p.name));
                    }
                }
            }
            for s in &self.saved_profiles {
                if !self.profiles.iter().any(|p| p.id == s.id) {
                    let _ = self.store.delete_profile(s.id);
                }
            }
            *self.shared.profiles.write().unwrap() = self.profiles.clone();
            self.saved_profiles = self.profiles.clone();
            self.shared.bump();
        }
        if self.presets != self.saved_presets {
            if let Err(e) = self.store.save_presets(&self.presets) {
                self.shared.log(LogKind::Error, format!("Saving presets: {e}"));
            }
            self.saved_presets = self.presets.clone();
        }
        if self.settings != self.saved_settings {
            if let Err(e) = self.store.save_settings(&self.settings) {
                self.shared.log(LogKind::Error, format!("Saving settings: {e}"));
            }
            *self.shared.settings.write().unwrap() = self.settings.clone();
            self.saved_settings = self.settings.clone();
            self.shared.bump();
        }
    }

    fn add_profile(&mut self, p: Profile) {
        self.selected = Some(p.id);
        self.profiles.push(p);
        self.editing = None;
    }

    /// Open the editor on `k`. A blank key starts as a key mapping, already recording.
    fn open_editor(&mut self, k: G13Key) {
        self.editor.stop_recording();
        self.drop_unused_new_key();
        self.selected_key = Some(k);
        self.editing = Some(k);
        self.tab = ProfileTab::Keys;
        let Some(idx) = self.selected_idx() else { return };
        let p = &mut self.profiles[idx];
        if k.bank_index().is_none() && p.stick_use(k).is_none() && !p.banks[self.edit_bank].map.contains_key(&k) {
            let m = Mapping { action: Action::Keys { keys: Vec::new() }, ..Default::default() };
            p.banks[self.edit_bank].map.insert(k, m);
            self.editor.recording_keys = true;
            self.editor.auto_new = Some((p.id, self.edit_bank, k));
        }
    }

    /// Close the editor, dropping a blank key that was opened but never given a key.
    fn close_editor(&mut self) {
        self.editor.stop_recording();
        self.drop_unused_new_key();
        self.editing = None;
    }

    fn drop_unused_new_key(&mut self) {
        let Some((pid, bank, k)) = self.editor.auto_new.take() else { return };
        if let Some(p) = self.profiles.iter_mut().find(|p| p.id == pid) {
            if matches!(p.banks[bank].map.get(&k), Some(Mapping { action: Action::Keys { keys }, .. }) if keys.is_empty()) {
                p.banks[bank].map.remove(&k);
            }
        }
    }

    fn read_g13_memory(&mut self) {
        let (tx, rx) = crossbeam_channel::bounded(1);
        let _ = self.shared.device_tx.send(DeviceCommand::ReadMemory(tx));
        self.dialog = Dialog::MemoryImport { reading: Some(rx), result: None, chosen: Vec::new() };
    }

    // ------------------------------------------------------------- top bar
    fn top_bar(&mut self, ctx: &egui::Context) {
        let pal = Pal::of_ctx(ctx);
        let (active, connected) = {
            let l = self.shared.live.lock().unwrap();
            (l.active, l.connected)
        };
        let frame = egui::Frame::new().fill(pal.surface()).inner_margin(egui::Margin::symmetric(16, 0))
            .stroke(egui::Stroke::new(1.0, pal.border()));
        let mut act: Option<ProfileAction> = None;
        egui::TopBottomPanel::top("top").exact_height(56.0).frame(frame).show(ctx, |ui| {
            let Some(idx) = self.selected_idx() else { return };
            let full = ui.max_rect();
            let narrow = full.width() < 760.0; // a phone held upright
            ui.horizontal_centered(|ui| {
                if !narrow {
                    ui.label(theme::caps("G13 Studio", 15.0, pal.text()));
                }
            });
            // Profile and bank, centred in the bar (or after the title when narrow).
            let group_w = if narrow { 350.0 } else { 420.0 };
            let left = if narrow { full.left() } else if full.width() > 1000.0 { full.center().x - group_w / 2.0 } else { full.left() + 140.0 };
            let group = egui::Rect::from_min_size(egui::pos2(left, full.top()), egui::vec2(group_w, full.height()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(group).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                let name = self.profiles[idx].name.clone();
                egui::ComboBox::from_id_salt("profile-switch")
                    .selected_text(RichText::new(&name).font(theme::bold(14.5)))
                    .width(if narrow { 180.0 } else { 250.0 })
                    .height(480.0)
                    .show_ui(ui, |ui| {
                        ui.set_min_width(270.0);
                        for p in &self.profiles {
                            let mut notes = Vec::new();
                            if Some(p.id) == active { notes.push("active"); }
                            if self.settings.default_profile == Some(p.id) { notes.push("default"); }
                            let text = if notes.is_empty() { p.name.clone() } else { format!("{}   ({})", p.name, notes.join(", ")) };
                            if ui.selectable_label(Some(p.id) == self.selected, text).clicked() {
                                act = Some(ProfileAction::Select(p.id));
                            }
                        }
                        ui.separator();
                        for (label, a) in [
                            ("New profile", ProfileAction::New),
                            ("Duplicate this profile", ProfileAction::Duplicate),
                            ("Rename and programs", ProfileAction::Settings),
                            ("Delete this profile…", ProfileAction::Delete),
                        ] {
                            if ui.selectable_label(false, label).clicked() {
                                act = Some(a);
                            }
                        }
                        ui.separator();
                        for (label, a) in [
                            ("Import from file…", ProfileAction::ImportFile),
                            ("Export to file…", ProfileAction::Export),
                            ("Import from the G13's memory…", ProfileAction::ImportG13),
                        ] {
                            if ui.selectable_label(false, label).clicked() {
                                act = Some(a);
                            }
                        }
                    });
                let banks = [(0usize, "M1"), (1, "M2"), (2, "M3")];
                let before = self.edit_bank;
                if theme::segmented(ui, &mut self.edit_bank, &banks) {
                    let now = std::mem::replace(&mut self.edit_bank, before);
                    self.close_editor();
                    self.edit_bank = now;
                }
            });
            let right = egui::Rect::from_min_max(egui::pos2(group.right() + 10.0, full.top()), full.max);
            ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                if ui.button("Settings").clicked() {
                    self.settings_window = true;
                }
                ui.add_space(6.0);
                let mut out = self.settings.output_enabled;
                let label = if out || narrow { "Output" } else { "Output paused" };
                if theme::toggle(ui, &mut out, label).changed() {
                    self.settings.output_enabled = out;
                }
                ui.add_space(14.0);
                // Narrow windows show the connection in the status bar instead.
                if ui.available_width() < 110.0 {
                } else if connected {
                    ui.label(RichText::new("Connected").size(13.0).color(pal.good()));
                } else {
                    ui.label(RichText::new("Not connected").size(13.0).color(RED));
                }
            });
        });
        match act {
            Some(ProfileAction::Select(id)) => {
                self.close_editor();
                self.selected = Some(id);
            }
            Some(ProfileAction::New) => {
                let n = self.profiles.len() + 1;
                self.add_profile(Profile::new(&format!("Profile {n}")));
                self.tab = ProfileTab::Apps;
            }
            Some(ProfileAction::Duplicate) => {
                if let Some(i) = self.selected_idx() {
                    let d = self.profiles[i].duplicate();
                    self.add_profile(d);
                }
            }
            Some(ProfileAction::Settings) => self.tab = ProfileTab::Apps,
            Some(ProfileAction::Delete) => {
                if self.profiles.len() > 1 {
                    if let Some(id) = self.selected {
                        self.dialog = Dialog::ConfirmDelete(id);
                    }
                } else {
                    self.dialog = Dialog::Message("Can't delete".into(), "This is the only profile.".into());
                }
            }
            Some(ProfileAction::ImportFile) => self.import_file(),
            Some(ProfileAction::Export) => self.export_file(),
            Some(ProfileAction::ImportG13) => self.read_g13_memory(),
            None => {}
        }
    }

    // ----------------------------------------------------------- status bar
    fn status_bar(&mut self, ctx: &egui::Context) {
        let pal = Pal::of_ctx(ctx);
        let (connected, active, reason, lcore, live_bank, output_allowed) = {
            let l = self.shared.live.lock().unwrap();
            (l.connected, l.active, l.reason.clone(), l.lcore_running, l.bank, l.output_allowed)
        };
        let frame = egui::Frame::new().fill(pal.surface()).inner_margin(egui::Margin::symmetric(14, 0));
        egui::TopBottomPanel::bottom("status").exact_height(30.0).frame(frame).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let small = |t: String, c| RichText::new(t).size(12.5).color(c);
                if !connected {
                    ui.label(small("Not connected".into(), RED));
                    ui.add_space(14.0);
                }
                let name = active.and_then(|id| self.profiles.iter().find(|p| p.id == id)).map(|p| p.name.clone());
                let why = match &reason {
                    ActiveReason::Focused(exe) => format!("{exe} is in front"),
                    ActiveReason::Running(exe) => format!("{exe} is running"),
                    ActiveReason::Default => "default profile".into(),
                    ActiveReason::Manual => String::new(),
                };
                let text = match name {
                    Some(n) if why.is_empty() => format!("Using {n}, bank M{}", live_bank + 1),
                    Some(n) => format!("Using {n}, bank M{} ({why})", live_bank + 1),
                    None => "No profile in use".into(),
                };
                // A narrow window only has room for one of the two.
                if output_allowed || ui.available_width() > 760.0 {
                    ui.label(small(text, pal.muted()));
                }
                if !output_allowed {
                    ui.add_space(14.0);
                    let (text, button, tip) = if ANDROID {
                        ("Keys aren't sent until Shizuku is set up", "Set up…", "Open Shizuku, or let G13 Studio use it")
                    } else {
                        ("macOS is blocking keys and clicks from G13 Studio", "Allow…", "Turn on G13 Studio under Privacy & Security > Accessibility")
                    };
                    ui.label(small(text.into(), AMBER));
                    if ui.small_button(button).on_hover_text(tip).clicked() {
                        g13_platform::open_output_settings();
                    }
                }
                if lcore {
                    ui.add_space(14.0);
                    ui.label(small("Logitech Gaming Software is running and may also react to the keys".into(), AMBER));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.show_log { "Hide activity" } else { "Show activity" };
                    if ui.add(egui::Button::new(RichText::new(label).size(12.5)).frame(false)).clicked() {
                        self.show_log = !self.show_log;
                    }
                });
            });
        });
    }

    // ------------------------------------------------------------- activity
    fn activity(&mut self, ctx: &egui::Context) {
        if !self.show_log {
            return;
        }
        let pal = Pal::of_ctx(ctx);
        let frame = egui::Frame::new().fill(pal.surface()).inner_margin(egui::Margin::symmetric(14, 8));
        egui::TopBottomPanel::bottom("activity").resizable(true).default_height(140.0).min_height(60.0).frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    theme::section(ui, "ACTIVITY");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Clear").clicked() {
                            self.shared.live.lock().unwrap().log.clear();
                        }
                    });
                });
                let log: Vec<hub::LogLine> = self.shared.live.lock().unwrap().log.iter().cloned().collect();
                egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for l in log {
                        let c = match l.kind {
                            LogKind::Info => pal.muted(),
                            LogKind::Key => pal.text(),
                            LogKind::Error => RED,
                        };
                        ui.label(RichText::new(format!("{}  {}", l.time, l.text)).monospace().size(12.0).color(c));
                    }
                });
            });
    }

    // ------------------------------------------------------------- panel
    fn panel(&mut self, ctx: &egui::Context) {
        self.hover_list = None;
        let Some(idx) = self.selected_idx() else { return };
        let pal = Pal::of_ctx(ctx);
        self.refresh_script_check(idx);
        self.editor.gamepad_problem = self.shared.live.lock().unwrap().gamepad_problem;
        let frame = egui::Frame::new().fill(pal.surface()).inner_margin(egui::Margin { left: 18, right: 18, top: 4, bottom: 12 })
            .stroke(egui::Stroke::new(1.0, pal.border()));
        let mut close = false;
        // Dock on whichever side leaves the G13 bigger: right in a wide window,
        // bottom in a tall one.
        let avail = ctx.available_rect();
        // At the bottom, take whatever height the picture can't use.
        let spare = avail.height() - avail.width() * crate::ui_picture::H / crate::ui_picture::W;
        let (side_w, bottom_h) = (460.0, (avail.height() * 0.45).clamp(260.0, 420.0).max(spare.min(avail.height() * 0.7)));
        let fit = |w: f32, h: f32| (w / crate::ui_picture::W).min(h / crate::ui_picture::H);
        let on_side = fit(avail.width() - side_w, avail.height()) >= fit(avail.width(), avail.height() - bottom_h);
        let body = |ui: &mut egui::Ui| {
            let tabs = [(ProfileTab::Keys, "Keys"), (ProfileTab::Apps, "Programs"), (ProfileTab::Script, "Script"), (ProfileTab::Lighting, "Device")];
            theme::tabs(ui, &mut self.tab, &tabs);
            ui.add_space(12.0);
            match self.tab {
                ProfileTab::Keys => match self.editing {
                    Some(k) => self.key_editor(ui, idx, k, &mut close),
                    None => self.key_list(ui, idx),
                },
                ProfileTab::Apps => {
                    egui::ScrollArea::vertical().id_salt("apps-page").auto_shrink([false, false]).show(ui, |ui| {
                        self.profile_header(ui, idx);
                        ui.add_space(10.0);
                        self.apps_page(ui, idx);
                    });
                }
                ProfileTab::Script => self.script_page(ui, idx),
                ProfileTab::Lighting => {
                    egui::ScrollArea::vertical().id_salt("light-page").auto_shrink([false, false]).show(ui, |ui| {
                        self.lighting_page(ui, idx);
                    });
                }
            }
        };
        if on_side {
            egui::SidePanel::right("panel-side").resizable(true).default_width(side_w).min_width(380.0)
                .max_width(avail.width() * 0.6).frame(frame).show(ctx, |ui| theme::keep_size(ui, body));
        } else {
            egui::TopBottomPanel::bottom("panel-bottom").resizable(true).default_height(bottom_h)
                .min_height(220.0).max_height(avail.height() * 0.7).frame(frame).show(ctx, |ui| theme::keep_size(ui, body));
        }
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !self.editor.is_recording()
            && !self.settings_window && matches!(self.dialog, Dialog::None) && !ctx.wants_keyboard_input();
        // Recording ended (key pressed, or another action chosen): a blank key that
        // still has no key goes back to unmapped.
        if !self.editor.recording_keys {
            self.drop_unused_new_key();
        }
        if close || (escape && self.editing.is_some()) {
            self.close_editor();
        }
    }

    /// Name and default-profile switch, at the top of the Programs tab.
    fn profile_header(&mut self, ui: &mut egui::Ui, idx: usize) {
        theme::section(ui, "Profile");
        let p = &mut self.profiles[idx];
        ui.add(egui::TextEdit::singleline(&mut p.name).font(theme::bold(16.0)).desired_width(ui.available_width() - 10.0));
        let mut d = self.settings.default_profile == Some(p.id);
        if theme::toggle(ui, &mut d, "Default profile").changed() && d {
            self.settings.default_profile = Some(p.id);
        }
    }

    /// Every key of the bank with what it does; click one to edit it.
    fn key_list(&mut self, ui: &mut egui::Ui, idx: usize) {
        let pal = Pal::of(ui);
        let bank = self.edit_bank;
        let mut job = theme::caps(&format!("{} ", self.profiles[idx].name), 13.0, pal.text());
        job.append(&format!("M{}", bank + 1), 0.0, egui::TextFormat { font_id: theme::bold(13.0), color: pal.accent(), ..Default::default() });
        ui.label(job);
        ui.add_space(6.0);
        let mut open: Option<(G13Key, bool)> = None;
        egui::ScrollArea::vertical().id_salt("key-list").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let p = &self.profiles[idx];
            for k in g13_core::keys::ALL_KEYS.iter().copied().filter(|k| k.bank_index().is_none() && p.has_key(*k)) {
                let m = p.banks[bank].map.get(&k);
                let w = ui.available_width() - 10.0;
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 32.0 + theme::TOUCH), egui::Sense::click());
                let selected = self.selected_key == Some(k);
                if resp.hovered() {
                    self.hover_list = Some(k);
                }
                let hot = resp.hovered() || self.hover_pic == Some(k);
                if self.hover_pic == Some(k) && self.scroll_to_hover != Some(k) {
                    resp.scroll_to_me(None);
                    self.scroll_to_hover = Some(k);
                }
                let fill = if selected { pal.accent_bg() } else if hot { pal.hover() } else { pal.card() };
                let stroke = egui::Stroke::new(1.0, if selected { pal.accent() } else if hot { pal.border_strong() } else { pal.border() });
                ui.painter().rect(rect, 6.0, fill, stroke, egui::StrokeKind::Inside);
                let y = rect.center().y;
                ui.painter().text(egui::pos2(rect.left() + 12.0, y), egui::Align2::LEFT_CENTER, if p.stick_use(k).is_some() { "Joystick" } else { short_key_name(k) },
                                  theme::bold(12.5), if selected { pal.accent() } else { pal.muted() });
                match m {
                    _ if p.stick_use(k).is_some() => {
                        ui.painter().text(egui::pos2(rect.left() + 96.0, y), egui::Align2::LEFT_CENTER, p.stick_use(k).unwrap_or_default(),
                                          egui::FontId::proportional(14.0), pal.text());
                    }
                    Some(m) => {
                        let name = m.display_name();
                        let summary = m.action.summary();
                        let x = rect.left() + 96.0;
                        let g = ui.painter().layout(name.clone(), egui::FontId::proportional(14.0), pal.text(), rect.right() - x - 120.0);
                        ui.painter().galley(egui::pos2(x, y - g.size().y / 2.0), g, pal.text());
                        if summary != name {
                            ui.painter().text(egui::pos2(rect.right() - 12.0, y), egui::Align2::RIGHT_CENTER, summary,
                                              egui::FontId::proportional(12.5), pal.accent());
                        }
                    }
                    None => {
                        ui.painter().text(egui::pos2(rect.left() + 96.0, y), egui::Align2::LEFT_CENTER, "—",
                                          egui::FontId::proportional(14.0), pal.faint());
                    }
                }
                if resp.clicked() {
                    open = Some((k, false));
                }
                if resp.double_clicked() || resp.secondary_clicked() {
                    open = Some((k, true));
                }
            }
        });
        match open {
            Some((k, true)) => self.open_editor(k),
            Some((k, false)) => {
                self.selected_key = Some(k);
                self.editing = Some(k);
            }
            None => {}
        }
    }

    /// The editor for one key: what it does, when, and its name.
    fn key_editor(&mut self, ui: &mut egui::Ui, idx: usize, key: G13Key, close: &mut bool) {
        let pal = Pal::of(ui);
        let bank = self.edit_bank;
        let mut slot = self.profiles[idx].banks[bank].map.get(&key).cloned();
        let before = slot.clone();
        let joystick = self.profiles[idx].stick_use(key).is_some();
        ui.horizontal(|ui| {
            if theme::icon_button(ui, Icon::Back, "All keys").clicked() {
                *close = true;
            }
            let mut job = theme::caps("Edit ", 14.0, pal.text());
            job.append(if joystick { "Joystick" } else { key.name() }, 0.0, egui::TextFormat { font_id: theme::bold(14.0), color: pal.accent(), extra_letter_spacing: 0.6, ..Default::default() });
            job.append(&format!("   M{}", bank + 1), 0.0, egui::TextFormat { font_id: theme::bold(12.0), color: pal.muted(), ..Default::default() });
            ui.label(job);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if slot.is_some() && !joystick && ui.button("Clear").clicked() {
                    self.editor.stop_recording();
                    slot = None;
                }
            });
        });
        if key.is_stick_direction() {
            ui.add_space(4.0);
            stick_editor(ui, &mut self.profiles[idx], self.editor.gamepad_problem);
            if self.profiles[idx].stick() != StickMode::Buttons {
                self.editor.stop_recording();
                return; // the directions have no mappings of their own
            }
            ui.add_space(8.0);
            theme::section(ui, key.name());
        }
        if key.bank_index().is_none() {
            ui.add_space(4.0);
            self.preset_bar(ui, &mut slot);
            ui.add_space(4.0);
            let mut label = slot.as_ref().map(|m| m.label.clone()).unwrap_or_default();
            let field = egui::TextEdit::singleline(&mut label).hint_text("Name").desired_width(ui.available_width() - 10.0);
            if ui.add_enabled(slot.is_some(), field).changed() {
                if let Some(m) = slot.as_mut() {
                    m.label = label;
                }
            }
        }
        ui.add_space(8.0);
        egui::ScrollArea::vertical().id_salt("editor-scroll").auto_shrink([false, false]).show(ui, |ui| {
            mapping_editor(ui, key, &mut slot, &mut self.profiles[idx].gamepad, &mut self.editor);
        });
        if slot != before {
            let p = &mut self.profiles[idx];
            match &slot {
                Some(m) => { p.banks[bank].map.insert(key, m.clone()); }
                None => { p.banks[bank].map.remove(&key); }
            }
            // A linked key's edit is the preset's edit: every linked key follows.
            if let Some(m) = &slot
                && let Some(pr) = m.preset.and_then(|id| self.presets.iter_mut().find(|pr| pr.id == id))
            {
                pr.update_from(m);
                pr.apply_to(&mut self.profiles);
            }
        }
    }

    /// Presets for the key being edited: link or copy one in, save the key as one,
    /// unlink it, or delete presets.
    fn preset_bar(&mut self, ui: &mut egui::Ui, slot: &mut Option<Mapping>) {
        let pal = Pal::of(ui);
        let linked = slot.as_ref().and_then(|m| m.preset).and_then(|id| self.presets.iter().position(|p| p.id == id));
        ui.horizontal(|ui| {
            if let Some(i) = linked {
                let mut on = true;
                if theme::toggle(ui, &mut on, "Linked").changed() && !on {
                    if let Some(m) = slot.as_mut() {
                        m.preset = None;
                    }
                }
                let n = self.presets[i].linked_count(&self.profiles);
                ui.label(egui::RichText::new(format!("{} · {n} {}", self.presets[i].name, if n == 1 { "key" } else { "keys" })).color(pal.muted()));
            }
            let mut apply: Option<(usize, bool)> = None;
            let mut delete: Option<usize> = None;
            ui.menu_button("Presets", |ui| {
                if self.presets.is_empty() {
                    ui.label(egui::RichText::new("None saved").color(pal.muted()));
                }
                for (i, pr) in self.presets.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.set_min_width(240.0);
                        ui.add(egui::Label::new(&pr.name).truncate()).on_hover_text(pr.mapping.action.summary());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Delete").on_hover_text("Linked keys keep their setup").clicked() {
                                delete = Some(i);
                            }
                            if ui.small_button("Copy").on_hover_text("Use as an independent copy").clicked() {
                                apply = Some((i, false));
                                ui.close();
                            }
                            if ui.small_button("Link").on_hover_text("Use linked: editing it changes every linked key").clicked() {
                                apply = Some((i, true));
                                ui.close();
                            }
                        });
                    });
                }
            });
            if let Some(m) = slot.as_ref()
                && linked.is_none()
                && ui.button("Save as preset").clicked()
            {
                let pr = Preset::from_mapping(m);
                let mut linked = m.clone();
                linked.preset = Some(pr.id);
                linked.label = pr.name.clone();
                *slot = Some(linked);
                self.presets.push(pr);
                self.presets.sort_by_key(|p| p.name.to_lowercase());
            }
            if let Some((i, link)) = apply {
                self.editor.stop_recording();
                *slot = Some(self.presets[i].to_mapping(link));
            }
            if let Some(i) = delete {
                let pr = self.presets.remove(i);
                pr.unlink_all(&mut self.profiles);
                // The key on screen is a local copy: unlink it too.
                if let Some(m) = slot.as_mut()
                    && m.preset == Some(pr.id)
                {
                    m.preset = None;
                }
            }
        });
    }

    // -------------------------------------------------------------- central
    fn central(&mut self, ctx: &egui::Context) {
        let pal = Pal::of_ctx(ctx);
        let frame = egui::Frame::new().fill(pal.bg()).inner_margin(egui::Margin::same(18));
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let Some(idx) = self.selected_idx() else {
                ui.centered_and_justified(|ui| ui.label("Create a profile to get started."));
                return;
            };
            let (mut pressed, stick, center, live_bank, is_active) = {
                let l = self.shared.live.lock().unwrap();
                (l.pressed.clone(), l.stick, l.stick_center, l.bank, l.active == Some(self.profiles[idx].id))
            };
            pressed.extend(self.fake_pressed.iter().copied());
            let size = ui.available_size().max(egui::vec2(120.0, 120.0));
            let out = ui.allocate_ui(size, |ui| {
                let inp = PictureInput {
                    profile: &self.profiles[idx],
                    bank: self.edit_bank,
                    live_bank: is_active.then_some(live_bank),
                    pressed: &pressed,
                    stick,
                    stick_center: center,
                    selected: self.selected_key,
                    highlight: self.hover_list,
                };
                picture(ui, &inp)
            }).inner;
            self.hover_pic = out.hovered.or(self.fake_hover);
            if out.hovered.is_none() {
                self.scroll_to_hover = None;
            }
            // M1–M3 on the picture switch the bank being edited, like the top bar.
            let bank_key = out.clicked.or(out.double_clicked).and_then(|k| k.bank_index());
            if let Some(b) = bank_key {
                if b != self.edit_bank {
                    self.close_editor();
                    self.edit_bank = b;
                }
            }
            let (clicked, double_clicked) = if bank_key.is_some() { (None, None) } else { (out.clicked, out.double_clicked) };
            if let Some(k) = clicked {
                self.selected_key = Some(k);
                if self.editing != Some(k) {
                    self.editor.stop_recording();
                    self.drop_unused_new_key();
                    self.editing = Some(k);
                }
                self.tab = ProfileTab::Keys;
            }
            if let Some(k) = double_clicked {
                self.open_editor(k);
            }
            // Enter opens the selected key, like double-clicking it.
            let free = !self.settings_window && matches!(self.dialog, Dialog::None)
                && !ui.ctx().wants_keyboard_input();
            if self.editing.is_none() && free && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some(k) = self.selected_key {
                    self.open_editor(k);
                }
            }
        });
    }

    fn apps_page(&mut self, ui: &mut egui::Ui, idx: usize) {
        let pal = Pal::of(ui);
        let mut remove = None;
        {
            let p = &mut self.profiles[idx];
            if p.apps.is_empty() {
                theme::card(ui, |ui| { ui.label(RichText::new("No programs yet. Add one below.").color(pal.muted())); });
            }
            for (i, rule) in p.apps.iter_mut().enumerate() {
                theme::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            // Room for the picker and the remove button.
                            ui.set_max_width(ui.available_width() - 210.0);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add(egui::Label::new(RichText::new(rule.file_name()).strong()).truncate());
                            ui.add(egui::Label::new(RichText::new(&rule.exe).size(12.0).color(pal.muted())).truncate());
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::icon_button(ui, Icon::Close, "Remove").clicked() {
                                remove = Some(i);
                            }
                            egui::ComboBox::from_id_salt(("when", i))
                                .selected_text(match rule.when { AppWhen::Focused => "While in front", AppWhen::Running => "While running" })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut rule.when, AppWhen::Focused, "While in front");
                                    ui.selectable_value(&mut rule.when, AppWhen::Running, "While running");
                                });
                        });
                    });
                });
            }
        }
        if let Some(i) = remove {
            self.profiles[idx].apps.remove(i);
        }
        ui.add_space(6.0);
        let mut add: Option<String> = None;
        ui.horizontal_wrapped(|ui| {
            #[cfg(not(target_os = "android"))]
            if ui.button("Browse for program…").clicked() {
                add = rfd::FileDialog::new().add_filter("Programs", g13_platform::PROGRAM_EXTENSIONS)
                    .pick_file().map(|p| p.to_string_lossy().into_owned());
            }
            match self.pick_app_at {
                // The app doesn't run its window behind another one there.
                _ if ANDROID => {}
                Some(at) => {
                    let left = at.saturating_duration_since(Instant::now());
                    ui.add(theme::primary(ui, &format!("Switch to the game… {}", left.as_secs() + 1)));
                    if left.is_zero() {
                        self.pick_app_at = None;
                        match g13_platform::foreground_exe() {
                            Some(exe) if !g13_platform::is_self(&exe) => add = Some(exe),
                            _ => self.dialog = Dialog::Message("No program picked".into(),
                                "G13 Studio was still in front. Click the button, then switch to your game within 3 seconds.".into()),
                        }
                    } else {
                        ui.ctx().request_repaint_after(Duration::from_millis(100));
                    }
                }
                None => {
                    if ui.button(if MAC { "Pick app in front (3 s)" } else { "Pick window in front (3 s)" }).clicked() {
                        self.pick_app_at = Some(Instant::now() + Duration::from_secs(3));
                    }
                }
            }
        });
        // Every open window, refreshed every 2 s; click one to add its program.
        if self.open_windows.1.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            self.open_windows = (g13_platform::windowed_apps(), Some(Instant::now()));
        }
        ui.ctx().request_repaint_after(Duration::from_secs(2));
        ui.add_space(10.0);
        theme::section(ui, if MAC || ANDROID { "OPEN APPS" } else { "OPEN WINDOWS" });
        let pal = Pal::of(ui);
        let added: Vec<String> = self.profiles[idx].apps.iter().map(|r| r.exe.to_lowercase()).collect();
        for (title, exe) in &self.open_windows.0 {
            let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
            let is_added = added.contains(&exe.to_lowercase());
            let short: String = if title.chars().count() > 60 { format!("{}…", title.chars().take(59).collect::<String>()) } else { title.clone() };
            let text = RichText::new(short).color(if is_added { pal.faint() } else { pal.text() });
            let row = ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(if is_added { format!("{name} (added)") } else { name.to_string() }).size(12.0).color(pal.muted()));
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add_enabled(!is_added, egui::Button::selectable(false, text).truncate())
                    }).inner
                }).inner
            }).inner;
            if row.clicked() {
                add = Some(exe.clone());
            }
        }
        if let Some(exe) = add {
            let p = &mut self.profiles[idx];
            if !p.apps.iter().any(|r| r.exe.eq_ignore_ascii_case(&exe)) {
                p.apps.push(AppRule { exe, when: AppWhen::Focused });
            }
        }
    }

    fn script_page(&mut self, ui: &mut egui::Ui, idx: usize) {
        let id = self.profiles[idx].id;
        if self.script_draft.as_ref().is_none_or(|(d, _)| *d != id) {
            self.apply_script_draft();
            self.script_draft = Some((id, self.profiles[idx].script.clone()));
        }
        self.refresh_script_check(idx);
        let pal = Pal::of(ui);
        let dirty = self.script_draft.as_ref().is_some_and(|(_, t)| *t != self.profiles[idx].script);
        let empty = self.script_draft.as_ref().is_some_and(|(_, t)| t.trim().is_empty());
        ui.horizontal(|ui| {
            match &self.script_check {
                Ok(_) if empty => {}
                Ok(fns) => { ui.label(RichText::new(format!("Script OK, {} function(s)", fns.len())).color(pal.muted())); }
                Err(e) => { ui.colored_label(RED, e.as_str()); }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ok = self.script_check.is_ok();
                let apply = ui.add_enabled(dirty && ok, theme::primary(ui, if dirty { "Apply" } else { "Applied" }))
;
                if apply.clicked() {
                    self.apply_script_draft();
                    self.script_draft = Some((id, self.profiles[idx].script.clone()));
                }
                if dirty && ui.button("Revert").clicked() {
                    self.script_draft = Some((id, self.profiles[idx].script.clone()));
                }
                if ui.button("Insert example").clicked() {
                    if let Some((_, t)) = &mut self.script_draft { t.push_str(EXAMPLE_SCRIPT); }
                }
            });
        });
        if let Some((_, text)) = &mut self.script_draft {
            ui.add(egui::TextEdit::multiline(text)
                .code_editor()
                .desired_width(f32::INFINITY)
                .desired_rows(14)
                .hint_text("// Rhai script"));
        }
        egui::CollapsingHeader::new("Script reference").default_open(false).show(ui, |ui| {
            ui.label(RichText::new(script::api_help()).monospace().size(12.0));
            theme::hint(ui, "on_key_down(key) and on_key_up(key) run for every G13 key. Language: rhai.rs/book");
        });
    }

    fn lighting_page(&mut self, ui: &mut egui::Ui, idx: usize) {
        ui.horizontal(|ui| {
            theme::section(ui, "Backlight");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let banks = [(0usize, "M1"), (1, "M2"), (2, "M3")];
                let before = self.edit_bank;
                if theme::segmented(ui, &mut self.edit_bank, &banks) {
                    let now = std::mem::replace(&mut self.edit_bank, before);
                    self.close_editor();
                    self.edit_bank = now;
                }
            });
        });
        ui.add_space(8.0);
        let bank = self.edit_bank;
        let p = &mut self.profiles[idx];
        crate::ui_color::backlight_picker(ui, egui::Id::new(("backlight", p.id, bank)), &mut p.colors[bank]);
        ui.add_space(18.0);
        stick_editor(ui, p, self.editor.gamepad_problem);
    }

    // ------------------------------------------------------ settings window
    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_window {
            return;
        }
        let mut close = false;
        let mut read_memory = false;
        let resp = egui::Modal::new(egui::Id::new("app-settings")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.horizontal(|ui| {
                ui.heading("Settings");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::icon_button(ui, Icon::Close, "Close").clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(6.0);
            theme::section(ui, "APPEARANCE");
            let modes = [(ThemeMode::System, if MAC { "Match macOS" } else if ANDROID { "Match Android" } else { "Match Windows" }), (ThemeMode::Light, "Light"), (ThemeMode::Dark, "Dark")];
            if theme::segmented(ui, &mut self.settings.theme, &modes) {
                ui.ctx().set_theme(theme::preference(self.settings.theme));
            }
            ui.add_space(10.0);
            theme::section(ui, "PROFILES");
            theme::toggle(ui, &mut self.settings.auto_switch, "Switch profiles automatically by program");
            ui.horizontal(|ui| {
                let dir = self.store.dir().display().to_string();
                let short = if dir.chars().count() > 46 { format!("…{}", dir.chars().skip(dir.chars().count() - 45).collect::<String>()) } else { dir.clone() };
                ui.label(RichText::new(short).size(12.5).color(Pal::of(ui).muted())).on_hover_text(dir);
                if !ANDROID && ui.small_button("Open folder").clicked() {
                    let _ = std::process::Command::new(if MAC { "/usr/bin/open" } else { "explorer" }).arg(self.store.dir()).spawn();
                }
            });
            if MAC || ANDROID {
                ui.add_space(10.0);
                theme::section(ui, "PERMISSIONS");
                ui.horizontal(|ui| {
                    let label = if ANDROID { "Set up Shizuku…" } else { "Open Accessibility settings…" };
                    if ui.button(label).on_hover_text("Lets G13 Studio send keys and clicks").clicked() {
                        g13_platform::open_output_settings();
                    }
                    let (text, color) = if g13_platform::output_allowed() { ("Allowed", Pal::of(ui).muted()) } else { ("Not allowed", AMBER) };
                    ui.label(RichText::new(text).size(12.5).color(color));
                });
            }
            ui.add_space(10.0);
            theme::section(ui, "G13 MEMORY");
            ui.horizontal(|ui| {
                if ui.button("Import profiles from the G13…").clicked() {
                    read_memory = true;
                    close = true;
                }
                ui.add_enabled(false, egui::Button::new("Save to the G13"))
                    .on_disabled_hover_text("Not supported yet: the G13's memory write protocol is undocumented. \
                                             Use Export to back up or move profiles.");
            });
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(theme::primary(ui, "Done")).clicked() {
                    close = true;
                }
            });
        });
        if close || resp.should_close() {
            self.settings_window = false;
        }
        if read_memory {
            self.read_g13_memory();
        }
    }

    fn export_file(&mut self) {
        let sel = self.selected;
        let chosen = self.profiles.iter().map(|p| (p.id, Some(p.id) == sel)).collect();
        self.dialog = Dialog::Export { chosen };
    }

    /// Write the given profiles to a file the user picks. One profile is saved as a
    /// single object, several as a list; Import reads both.
    fn write_export(&mut self, ids: &[Uuid]) {
        let ps: Vec<&Profile> = self.profiles.iter().filter(|p| ids.contains(&p.id)).collect();
        let name = match ps.as_slice() {
            [p] => {
                let safe: String = p.name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
                format!("{}.g13profile.json", safe.trim())
            }
            _ if ps.len() == self.profiles.len() => "All G13 profiles.g13profile.json".to_string(),
            _ => format!("{} G13 profiles.g13profile.json", ps.len()),
        };
        let json = if ps.len() == 1 { serde_json::to_vec_pretty(ps[0]) } else { serde_json::to_vec_pretty(&ps) };
        #[cfg(target_os = "android")]
        match json {
            Ok(j) => g13_platform::save_file(&name, &j),
            Err(e) => self.dialog = Dialog::Message("Export failed".into(), e.to_string()),
        }
        #[cfg(not(target_os = "android"))]
        let Some(path) = rfd::FileDialog::new().set_file_name(name)
            .add_filter("G13 profiles", &["json"]).save_file() else { return };
        #[cfg(not(target_os = "android"))]
        match json.map_err(|e| e.to_string()).and_then(|j| std::fs::write(&path, j).map_err(|e| e.to_string())) {
            Ok(()) => self.shared.log(LogKind::Info, format!("Exported {} profile(s) to {}", ps.len(), path.display())),
            Err(e) => self.dialog = Dialog::Message("Export failed".into(), e),
        }
    }

    /// Choose files to import. On Android they arrive later, see `update`.
    fn import_file(&mut self) {
        #[cfg(target_os = "android")]
        g13_platform::pick_files();
        #[cfg(not(target_os = "android"))]
        if let Some(paths) = rfd::FileDialog::new().add_filter("G13 profiles", &["json"]).pick_files() {
            self.offer_import(paths.iter().map(|path| {
                let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                (file, std::fs::read(path).map_err(|e| e.to_string()))
            }).collect());
        }
    }

    /// Show what's in the chosen files (name and content), for the user to pick from.
    fn offer_import(&mut self, files: Vec<(String, Result<Vec<u8>, String>)>) {
        let mut profiles = Vec::new();
        let mut errors = Vec::new();
        let mut sources = Vec::new();
        for (file, content) in files {
            match content.and_then(|b| parse_profiles(&b)) {
                Ok(ps) => {
                    sources.push(format!("{file}: {} profile(s)", ps.len()));
                    profiles.extend(ps);
                }
                Err(e) => errors.push(format!("{file}: {e}")),
            }
        }
        if profiles.is_empty() {
            self.dialog = Dialog::Message("Import failed".into(),
                if errors.is_empty() { "No profiles found.".into() } else { errors.join("\n") });
            return;
        }
        sources.extend(errors.into_iter().map(|e| format!("Skipped {e}")));
        let chosen = vec![true; profiles.len()];
        self.dialog = Dialog::FileImport { profiles, chosen, replace: false, sources };
    }

    /// Add imported profiles. With `replace`, a profile whose name matches an existing
    /// one overwrites it in place (keeping its id, so it stays the default if it was).
    fn import_profiles(&mut self, ps: Vec<Profile>, replace: bool, from: &str) {
        for p in ps {
            let mut p = p.duplicate();
            p.name = p.name.trim_end_matches(" (copy)").to_string();
            let existing = self.profiles.iter().position(|q| q.name.eq_ignore_ascii_case(&p.name));
            match existing {
                Some(i) if replace => {
                    p.id = self.profiles[i].id;
                    self.shared.log(LogKind::Info, format!("Replaced \"{}\" from {from}", p.name));
                    self.selected = Some(p.id);
                    self.profiles[i] = p;
                }
                _ => {
                    self.shared.log(LogKind::Info, format!("Imported \"{}\" from {from}", p.name));
                    self.add_profile(p);
                }
            }
        }
    }

    fn apply_script_draft(&mut self) {
        if let Some((id, text)) = self.script_draft.take() {
            if let Some(p) = self.profiles.iter_mut().find(|p| p.id == id) {
                p.script = text;
            }
        }
    }

    fn refresh_script_check(&mut self, idx: usize) {
        let id = self.profiles[idx].id;
        let s = match &self.script_draft {
            Some((d, text)) if *d == id => text,
            _ => &self.profiles[idx].script,
        };
        if *s != self.script_checked_for {
            self.script_check = script::check(s);
            self.script_checked_for = s.clone();
            self.editor.script_functions = self.script_check.clone().unwrap_or_default();
        }
    }

    // -------------------------------------------------------------- dialogs
    fn dialogs(&mut self, ctx: &egui::Context) {
        let mut close = false;
        match &mut self.dialog {
            Dialog::None => {}
            Dialog::Message(title, body) => {
                let (title, body) = (title.clone(), body.clone());
                egui::Modal::new(egui::Id::new("msg")).show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.heading(title);
                    ui.label(body);
                    ui.add_space(8.0);
                    if ui.add(theme::primary(ui, "OK")).clicked() {
                        close = true;
                    }
                });
            }
            Dialog::ConfirmDelete(id) => {
                let id = *id;
                let name = self.profiles.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_default();
                egui::Modal::new(egui::Id::new("del")).show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.heading("Delete profile?");
                    ui.label(format!("\"{name}\" and all its mappings will be deleted. This can't be undone."));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let del = theme::danger("Delete");
                        if ui.add(del).clicked() {
                            self.profiles.retain(|p| p.id != id);
                            if self.settings.default_profile == Some(id) {
                                self.settings.default_profile = self.profiles.first().map(|p| p.id);
                            }
                            self.selected = self.profiles.first().map(|p| p.id);
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            }
            Dialog::MemoryImport { reading, result, chosen } => {
                if let Some(rx) = reading {
                    if let Ok(r) = rx.try_recv() {
                        let parsed = r.map(|img| memory::read_profiles(&img));
                        if let Ok(c) = &parsed {
                            *chosen = vec![true; c.profiles.len()];
                        }
                        *result = Some(parsed);
                        *reading = None;
                    } else {
                        ctx.request_repaint_after(Duration::from_millis(100));
                    }
                }
                let mut import: Vec<Profile> = Vec::new();
                egui::Modal::new(egui::Id::new("mem")).show(ctx, |ui| {
                    ui.set_width(520.0);
                    ui.heading("Import from G13 memory");
                    match result {
                        None => { ui.horizontal(|ui| { ui.spinner(); ui.label("Reading the G13's memory…"); }); }
                        Some(Err(e)) => { ui.colored_label(RED, e.as_str()); }
                        Some(Ok(c)) => {
                            for line in &c.containers {
                                theme::hint(ui, line);
                            }
                            if c.profiles.is_empty() {
                                ui.label("No profiles found in the G13's memory.");
                            }
                            for (i, p) in c.profiles.iter().enumerate() {
                                let n: usize = p.banks.iter().map(|b| b.map.len()).sum();
                                ui.checkbox(&mut chosen[i], format!("{}  ({n} mappings)", p.name));
                            }
                            if !c.warnings.is_empty() {
                                ui.collapsing(format!("{} note(s) about things that couldn't be imported", c.warnings.len()), |ui| {
                                    egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                                        for w in &c.warnings {
                                            theme::hint(ui, w);
                                        }
                                    });
                                });
                            }
                            theme::hint(ui, "Imported profiles are added as new profiles; nothing on the G13 changes.");
                        }
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let can = matches!(result, Some(Ok(c)) if chosen.iter().any(|x| *x) && !c.profiles.is_empty());
                        if ui.add_enabled(can, theme::primary(ui, "Import selected")).clicked() {
                            if let Some(Ok(c)) = result {
                                import = c.profiles.iter().zip(chosen.iter()).filter(|(_, x)| **x).map(|(p, _)| p.clone()).collect();
                            }
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
                self.import_profiles(import, false, "the G13");
            }
            Dialog::Export { chosen } => {
                let mut export: Option<Vec<Uuid>> = None;
                egui::Modal::new(egui::Id::new("export")).show(ctx, |ui| {
                    ui.set_width(420.0);
                    ui.heading("Export profiles");
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.small_button("All").clicked() { chosen.iter_mut().for_each(|c| c.1 = true); }
                        if ui.small_button("None").clicked() { chosen.iter_mut().for_each(|c| c.1 = false); }
                    });
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        for (id, on) in chosen.iter_mut() {
                            if let Some(p) = self.profiles.iter().find(|p| p.id == *id) {
                                let n: usize = p.banks.iter().map(|b| b.map.len()).sum();
                                ui.checkbox(on, format!("{}  ({n} mappings)", p.name));
                            }
                        }
                    });
                    ui.add_space(8.0);
                    let n = chosen.iter().filter(|c| c.1).count();
                    ui.horizontal(|ui| {
                        let label = match n { 0 => "Export".to_string(), 1 => "Export 1 profile…".into(), n => format!("Export {n} profiles…") };
                        if ui.add_enabled(n > 0, theme::primary(ui, &label)).clicked() {
                            export = Some(chosen.iter().filter(|c| c.1).map(|c| c.0).collect());
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
                if let Some(ids) = export {
                    self.dialog = Dialog::None;
                    close = false;
                    self.write_export(&ids);
                }
            }
            Dialog::FileImport { profiles, chosen, replace, sources } => {
                let mut import: Option<(Vec<Profile>, bool)> = None;
                let existing: Vec<String> = self.profiles.iter().map(|p| p.name.to_lowercase()).collect();
                egui::Modal::new(egui::Id::new("fimport")).show(ctx, |ui| {
                    ui.set_width(480.0);
                    ui.heading("Import profiles");
                    for s in sources.iter() {
                        theme::hint(ui, s);
                    }
                    ui.add_space(4.0);
                    if profiles.len() > 1 {
                        ui.horizontal(|ui| {
                            if ui.small_button("All").clicked() { chosen.iter_mut().for_each(|c| *c = true); }
                            if ui.small_button("None").clicked() { chosen.iter_mut().for_each(|c| *c = false); }
                        });
                    }
                    let mut clashes = 0;
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        for (p, on) in profiles.iter().zip(chosen.iter_mut()) {
                            let n: usize = p.banks.iter().map(|b| b.map.len()).sum();
                            let clash = existing.contains(&p.name.to_lowercase());
                            ui.horizontal(|ui| {
                                ui.checkbox(on, format!("{}  ({n} mappings)", p.name));
                                if clash {
                                    ui.label(RichText::new("same name exists").small().color(AMBER));
                                }
                            });
                            if clash && *on { clashes += 1; }
                        }
                    });
                    if clashes > 0 {
                        ui.add_space(4.0);
                        ui.checkbox(replace, "Replace profiles that have the same name");
                        theme::hint(ui, if *replace { "Matching profiles will be overwritten." }
                                        else { "Matching profiles will be added alongside the existing ones." });
                    }
                    ui.add_space(8.0);
                    let n = chosen.iter().filter(|c| **c).count();
                    ui.horizontal(|ui| {
                        let label = match n { 0 => "Import".to_string(), 1 => "Import 1 profile".into(), n => format!("Import {n} profiles") };
                        if ui.add_enabled(n > 0, theme::primary(ui, &label)).clicked() {
                            let ps = profiles.iter().zip(chosen.iter()).filter(|(_, c)| **c).map(|(p, _)| p.clone()).collect();
                            import = Some((ps, *replace && clashes > 0));
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
                if let Some((ps, replace)) = import {
                    self.import_profiles(ps, replace, "file");
                }
            }
        }
        if close {
            self.dialog = Dialog::None;
        }
    }
}

impl eframe::App for StudioApp {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    #[cfg(target_os = "android")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        crate::android::fit_screen(ctx, input);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "android")]
        {
            let files: Vec<_> = std::iter::from_fn(g13_platform::take_file).collect();
            if !files.is_empty() {
                self.offer_import(files);
            }
        }
        static CLOSE_HOOKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !CLOSE_HOOKED.load(std::sync::atomic::Ordering::Relaxed) && std::env::var_os("G13_STUDIO_SCREENSHOT").is_none() && g13_platform::tray_on_close("G13 Studio") {
            CLOSE_HOOKED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        // On a Mac, closing the window hides the app; Quit is in its menus. (On Windows the
        // tray hook above catches the close button first.)
        if MAC && self.screenshot.is_none() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.editor.stop_recording();
            g13_platform::hide_app();
        }
        // Pause output while recording so the G13 can't type into the recorder.
        let rec = self.editor.is_recording();
        if rec != self.output_paused_for_recording {
            self.output_paused_for_recording = rec;
            self.shared.recording.store(rec, std::sync::atomic::Ordering::Relaxed);
            let on = !rec && self.settings.output_enabled;
            let _ = self.shared.runtime_tx.send(Command::SetOutput(on));
        }
        self.top_bar(ctx);
        self.status_bar(ctx);
        self.activity(ctx);
        self.panel(ctx);
        self.central(ctx);
        self.settings_window(ctx);
        self.dialogs(ctx);
        // Leaving the script page (or its profile) applies the edited script.
        if self.script_draft.is_some()
            && (self.tab != ProfileTab::Script || self.script_draft.as_ref().map(|d| d.0) != self.selected)
        {
            self.apply_script_draft();
        }
        self.commit();
        self.handle_screenshot(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.close_editor();
        self.apply_script_draft();
        self.commit();
        self.shared.shutdown();
    }
}

const EXAMPLE_SCRIPT: &str = r#"
// Called for every G13 key. key is "G1"…"G22", "THUMB_LEFT", "STICK_UP", …
fn on_key_down(key) {
    if key == "L1" {
        log("L1 pressed in bank " + bank());
    }
}

// Map a key to "Script function" to use burst
fn burst(key) {
    for i in 0..3 {
        tap("Space");
        sleep(80 + random(-20, 20));
    }
}

// Hold-to-spam: keeps tapping while the key is held
fn spam(key) {
    while is_down(key) {
        tap("E");
        sleep(100);
    }
}
"#;

/// Read a profile file: one profile object, or a list of them.
fn parse_profiles(bytes: &[u8]) -> Result<Vec<Profile>, String> {
    let bad = || "not a G13 Studio profile file".to_string();
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes); // UTF-8 BOM (e.g. Notepad)
    let v: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| format!("{} ({e})", bad()))?;
    let items = match v {
        serde_json::Value::Array(items) => items,
        obj => vec![obj],
    };
    // Every field has a default, so insist on the core ones to reject other JSON files.
    items.into_iter()
        .map(|it| {
            if it.get("name").is_none() || it.get("banks").is_none() {
                return Err(bad());
            }
            let mut p = serde_json::from_value::<Profile>(it).map_err(|e| format!("{} ({e})", bad()))?;
            p.upgrade();
            Ok(p)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_files_hold_one_or_many() {
        let a = Profile::new("A");
        let b = Profile::new("B");
        let one = serde_json::to_vec_pretty(&a).unwrap();
        let many = serde_json::to_vec_pretty(&vec![&a, &b]).unwrap();
        assert_eq!(parse_profiles(&one).unwrap().len(), 1);
        let ps = parse_profiles(&many).unwrap();
        assert_eq!(ps.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["A", "B"]);
        assert!(parse_profiles(b"{}").is_err());
        assert!(parse_profiles(br#"{"default_profile":null,"auto_switch":true}"#).is_err());
        assert!(parse_profiles(b"not json").is_err());
        let mut bom = b"\xEF\xBB\xBF".to_vec();
        bom.extend(&one);
        assert_eq!(parse_profiles(&bom).unwrap().len(), 1);
    }
}

/// Key names short enough for the key list.
fn short_key_name(k: G13Key) -> &'static str {
    match k {
        G13Key::ThumbLeft => "Thumb L",
        G13Key::ThumbDown => "Thumb D",
        G13Key::StickPress => "Stick",
        G13Key::StickUp => "Up",
        G13Key::StickDown => "Down",
        G13Key::StickLeft => "Left",
        G13Key::StickRight => "Right",
        G13Key::StickUpLeft => "Up left",
        G13Key::StickUpRight => "Up right",
        G13Key::StickDownLeft => "Down left",
        G13Key::StickDownRight => "Down right",
        k => k.name(),
    }
}
