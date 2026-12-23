//! The editor for one key's mapping, shown in the panel under the picture.

use crate::theme::{self, Icon, Pal, AMBER};
use eframe::egui::{self, DragValue, RichText};
use g13_core::gamepad::{PadInput, PadKind};
use g13_core::keycodes::{canonical_name, display_key, is_modifier, vk_from_name, KEYS};
use g13_core::keys::G13Key;
use g13_core::model::*;
use std::time::{Duration, Instant};

/// Editor state that lives across frames.
#[derive(Default)]
pub struct EditorState {
    /// Recording a key/combination for the selected key.
    pub recording_keys: bool,
    /// Recording a macro: last event time and previous modifier state.
    pub recording_macro: Option<(Instant, egui::Modifiers)>,
    /// Capture the mouse pointer position when this time is reached.
    pub pick_pointer_at: Option<Instant>,
    /// Functions defined in the current profile's script.
    pub script_functions: Vec<String>,
    /// A blank key opened straight into recording: (profile, bank, key). Dropped
    /// again if recording ends without a key.
    pub auto_new: Option<(uuid::Uuid, usize, G13Key)>,
    /// Modifiers held so far while recording, so Shift (or Ctrl+Shift) on its own
    /// records when released.
    pub held_mods: egui::Modifiers,
    /// See [`g13_platform::gamepad_problem`].
    pub gamepad_problem: Option<(&'static str, Option<&'static str>)>,
}

impl EditorState {
    pub fn is_recording(&self) -> bool {
        self.recording_keys || self.recording_macro.is_some()
    }
    pub fn stop_recording(&mut self) {
        self.recording_keys = false;
        self.held_mods = egui::Modifiers::NONE;
        self.recording_macro = None;
    }
}

/// Action types in the order shown, with their short names.
const KINDS: [(&str, &str); 9] = [
    ("Not mapped", "None"),
    ("Key / combination", "Key"),
    ("Gamepad", "Gamepad"),
    ("Type text", "Text"),
    ("Macro", "Macro"),
    ("Mouse", "Mouse"),
    ("Media", "Media"),
    ("Launch program", "Program"),
    ("Script function", "Script"),
];

fn default_action(kind: &str) -> Option<Action> {
    Some(match kind {
        "Key / combination" => Action::Keys { keys: Vec::new() },
        "Gamepad" => Action::Gamepad { inputs: Vec::new() },
        "Type text" => Action::Text { text: String::new(), press_ms: 10, gap_ms: 15 },
        "Mouse" => Action::Mouse(MouseAction::default()),
        "Media" => Action::Media { command: MediaCommand::PlayPause },
        "Launch program" => Action::Launch { path: String::new(), args: String::new() },
        "Macro" => Action::Macro { steps: Vec::new() },
        "Script function" => Action::Script { function: String::new() },
        _ => return None,
    })
}

fn kind_of(m: &Option<Mapping>) -> &'static str {
    match m {
        None => "Not mapped",
        Some(m) => m.action.kind_name(),
    }
}

/// egui key → our key name.
fn egui_key_name(k: egui::Key) -> Option<&'static str> {
    canonical_name(k.name())
}

/// Scan code of a physical key position (egui names positions as on a US keyboard).
fn scancode(k: egui::Key) -> Option<u16> {
    use egui::Key::*;
    Some(match k {
        Backtick => 0x29, Minus => 0x0C, Equals => 0x0D, OpenBracket => 0x1A, CloseBracket => 0x1B,
        Backslash => 0x2B, Semicolon => 0x27, Quote => 0x28, Comma => 0x33, Period => 0x34, Slash => 0x35,
        Num1 => 0x02, Num2 => 0x03, Num3 => 0x04, Num4 => 0x05, Num5 => 0x06,
        Num6 => 0x07, Num7 => 0x08, Num8 => 0x09, Num9 => 0x0A, Num0 => 0x0B,
        Q => 0x10, W => 0x11, E => 0x12, R => 0x13, T => 0x14, Y => 0x15, U => 0x16, I => 0x17, O => 0x18, P => 0x19,
        A => 0x1E, S => 0x1F, D => 0x20, F => 0x21, G => 0x22, H => 0x23, J => 0x24, K => 0x25, L => 0x26,
        Z => 0x2C, X => 0x2D, C => 0x2E, V => 0x2F, B => 0x30, N => 0x31, M => 0x32,
        _ => return None,
    })
}

/// The key name to record for a key press: the key code the user's keyboard
/// layout gives that physical key (so ç on a Portuguese or Spanish keyboard records
/// the key that types ç), falling back to egui's name.
fn recorded_key_name(key: egui::Key, physical: Option<egui::Key>) -> Option<&'static str> {
    physical
        .and_then(scancode)
        .and_then(g13_platform::vk_for_scancode)
        .and_then(g13_core::keycodes::name_from_vk)
        .or_else(|| egui_key_name(key))
}

/// Take this frame's keyboard events (so they don't also reach other widgets),
/// leaving everything else, such as pointer and screenshot events, in place.
fn take_key_events(ctx: &egui::Context) -> Vec<egui::Event> {
    ctx.input_mut(|i| {
        let (keys, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut i.events).into_iter()
            .partition(|e| matches!(e, egui::Event::Key { .. } | egui::Event::Text(_))
                || cfg!(target_os = "macos") && matches!(e, egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)));
        i.events = rest;
        // On a Mac, egui turns Cmd+C, X and V into these instead of key presses.
        let mods = i.modifiers;
        keys.into_iter().map(|e| {
            let key = match e {
                egui::Event::Copy => egui::Key::C,
                egui::Event::Cut => egui::Key::X,
                egui::Event::Paste(_) => egui::Key::V,
                e => return e,
            };
            egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: mods }
        }).collect()
    })
}

/// Whether holding the key makes a shortcut (Win is Cmd on a Mac).
fn any_modifier(m: egui::Modifiers) -> bool {
    m.ctrl || m.shift || m.alt || m.mac_cmd
}

/// Whether the recorded steps leave `key` down.
fn is_down(steps: &[MacroStep], key: &str) -> bool {
    steps.iter().rev().find_map(|s| match &s.op {
        StepOp::KeyDown { key: k } if k == key => Some(true),
        StepOp::KeyUp { key: k } if k == key => Some(false),
        _ => None,
    }) == Some(true)
}

fn modifier_names(m: egui::Modifiers) -> Vec<&'static str> {
    let mut v = Vec::new();
    if m.ctrl { v.push("Ctrl"); }
    if m.shift { v.push("Shift"); }
    if m.alt { v.push("Alt"); }
    if m.mac_cmd { v.push("Win"); }
    v
}

/// A key chooser.
pub fn key_picker(ui: &mut egui::Ui, id: impl std::hash::Hash, key: &mut String, width: f32) {
    let shown = if key.is_empty() { "Add key".to_string() } else { display_key(key) };
    egui::ComboBox::from_id_salt(id).selected_text(shown).width(width).height(320.0).show_ui(ui, |ui| {
        for (name, _, _) in KEYS.iter().filter(|k| g13_platform::offers_key(k.1)) {
            let shown = display_key(name);
            ui.selectable_value(key, name.to_string(), shown);
        }
    });
}

fn ms(ui: &mut egui::Ui, v: &mut u32, max: u32) -> egui::Response {
    ui.add(DragValue::new(v).range(0..=max).suffix(" ms").speed(1.0))
}

fn button_picker(ui: &mut egui::Ui, id: impl std::hash::Hash, b: &mut MouseButton) {
    egui::ComboBox::from_id_salt(id).selected_text(b.label()).width(100.0).show_ui(ui, |ui| {
        for x in MouseButton::ALL {
            ui.selectable_value(b, x, x.label());
        }
    });
}

fn media_picker(ui: &mut egui::Ui, id: impl std::hash::Hash, c: &mut MediaCommand) {
    egui::ComboBox::from_id_salt(id).selected_text(c.label()).width(160.0).show_ui(ui, |ui| {
        for x in MediaCommand::ALL {
            ui.selectable_value(c, x, x.label());
        }
    });
}

fn pos_editor(ui: &mut egui::Ui, id: &str, p: &mut MousePos) {
    ui.label("X");
    ui.add(DragValue::new(&mut p.x).speed(1.0).range(-20000.0..=20000.0));
    ui.label("Y");
    ui.add(DragValue::new(&mut p.y).speed(1.0).range(-20000.0..=20000.0));
    egui::ComboBox::from_id_salt((id, "unit"))
        .selected_text(match p.unit { PosUnit::Pixels => "px", PosUnit::Percent => "%" })
        .width(52.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut p.unit, PosUnit::Pixels, "px — screen pixels");
            ui.selectable_value(&mut p.unit, PosUnit::Percent, "% — of main display");
        });
}

#[cfg(not(target_os = "android"))]
fn browse_program() -> Option<String> {
    if cfg!(target_os = "macos") {
        return rfd::FileDialog::new()
            .set_title("Choose a program")
            .set_directory("/Applications")
            .pick_file()
            .map(|p| p.to_string_lossy().into_owned());
    }
    rfd::FileDialog::new()
        .set_title("Choose a program")
        .add_filter("Programs", &["exe", "bat", "cmd", "lnk"])
        .add_filter("All files", &["*"])
        .pick_file()
        .map(|p| p.to_string_lossy().into_owned())
}

/// A button that lets the user choose a program; on Android, one of the open apps.
fn program_button(ui: &mut egui::Ui, path: &mut String) {
    #[cfg(not(target_os = "android"))]
    if ui.button("Browse…").clicked() {
        if let Some(p) = browse_program() {
            *path = p;
        }
    }
    #[cfg(target_os = "android")]
    ui.menu_button("Open apps", |ui| {
        for (name, package) in g13_platform::windowed_apps() {
            if ui.button(name).clicked() {
                *path = package;
                ui.close();
            }
        }
    });
}

/// Edit the mapping of `key` in place; `pad` is the profile's gamepad. Lays out as: action type, then action
/// details on the left and timing on the right.
pub fn mapping_editor(ui: &mut egui::Ui, key: G13Key, slot: &mut Option<Mapping>, pad: &mut PadKind, st: &mut EditorState) {
    if key.bank_index().is_some() {
        ui.label(format!("Switches to bank {}.", key.name()));
        return;
    }

    // ---- Action type ---------------------------------------------------
    let wide = ui.available_width() >= 760.0;
    {
        let mut kind = kind_of(slot);
        let options: Vec<(&str, &str)> = KINDS.to_vec();
        if theme::choice_grid(ui, &mut kind, &options, if wide { 9 } else { 3 }) {
            st.stop_recording();
            match default_action(kind) {
                Some(a) => {
                    let mut m = slot.take().unwrap_or_default();
                    m.action = a;
                    m.label.clear();
                    *slot = Some(m);
                }
                None => *slot = None,
            }
        }
    }
    let Some(m) = slot.as_mut() else { return };
    ui.add_space(10.0);

    if !wide {
        // Narrow (side panel): everything in one column.
        action_details(ui, m, pad, st);
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(4.0);
        timing(ui, m);
        return;
    }
    let timing_w = 300.0;
    ui.horizontal_top(|ui| {
        // ---- Details --------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - timing_w - 24.0).max(320.0));
            action_details(ui, m, pad, st);
        });
        ui.separator();
        // ---- Timing ---------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(timing_w);
            timing(ui, m);
        });
    });
}

fn action_details(ui: &mut egui::Ui, m: &mut Mapping, pad: &mut PadKind, st: &mut EditorState) {
    match &mut m.action {
        Action::Keys { keys } => keys_editor(ui, keys, st),
        Action::Gamepad { inputs } => gamepad_editor(ui, inputs, pad, st.gamepad_problem),
        Action::Text { text, press_ms, gap_ms } => {
            ui.add(egui::TextEdit::multiline(text).desired_rows(4).desired_width(f32::INFINITY)
                .hint_text("Text to type"));
            ui.horizontal_wrapped(|ui| {
                ui.label("Hold");
                ms(ui, press_ms, 2000);
                ui.label("Gap");
                ms(ui, gap_ms, 5000);
            });
        }
        Action::Mouse(ma) => mouse_editor(ui, ma, st),
        Action::Media { command } => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Command");
                media_picker(ui, "media", command);
            });
        }
        Action::Launch { path, args } => {
            ui.horizontal(|ui| {
                // The button first, so the field gets exactly what's left.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    program_button(ui, path);
                    let hint = if cfg!(target_os = "android") { "App package or URL" } else { "Program, document or URL" };
                    ui.add(egui::TextEdit::singleline(path).hint_text(hint).desired_width(f32::INFINITY));
                });
            });
            if !cfg!(target_os = "android") {
                ui.add(egui::TextEdit::singleline(args).hint_text("Arguments (optional)").desired_width(f32::INFINITY));
            }
        }
        Action::Macro { steps } => macro_editor(ui, steps, st),
        Action::Script { function } => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Function");
                egui::ComboBox::from_id_salt("script-fn")
                    .selected_text(if function.is_empty() { "Choose…" } else { function.as_str() })
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        if st.script_functions.is_empty() {
                            ui.label("No functions in this profile's script yet");
                        }
                        for f in st.script_functions.iter().filter(|f| *f != "on_key_down" && *f != "on_key_up") {
                            ui.selectable_value(function, f.clone(), f);
                        }
                    });
            });
            if !function.is_empty() && !st.script_functions.contains(function) {
                ui.colored_label(AMBER, format!("\"{function}\" isn't defined in the script."));
            }
        }
    }
}

fn timing(ui: &mut egui::Ui, m: &mut Mapping) {
    theme::section(ui, "TRIGGER");
    let mut mode = m.trigger.label();
    let modes = [("Once", "Once"), ("Repeat N times", "Repeat"), ("Repeat while held", "While held")];
    theme::segmented(ui, &mut mode, &modes);
    if mode != m.trigger.label() {
        m.trigger = match mode {
            "Repeat N times" => Trigger::Repeat { count: 3, press_ms: 50, gap_ms: 100, stop_on_release: false },
            "Repeat while held" => Trigger::WhileHeld { press_ms: 30, gap_ms: 100 },
            _ => Trigger::Once { stop_on_release: false },
        };
    }
    match &mut m.trigger {
        Trigger::Once { stop_on_release } => match &m.action {
            Action::Keys { .. } | Action::Gamepad { .. } | Action::Mouse(MouseAction { op: ButtonOp::Click, button: Some(_), .. }) => {}
            _ => { theme::toggle(ui, stop_on_release, "Stop on release"); }
        },
        Trigger::Repeat { count, press_ms, gap_ms, stop_on_release } => {
            ui.horizontal_wrapped(|ui| {
                ui.add(DragValue::new(count).range(1..=1000).suffix(" times"));
                ui.label("hold");
                ms(ui, press_ms, 10_000);
                ui.label("gap");
                ms(ui, gap_ms, 60_000);
            });
            theme::toggle(ui, stop_on_release, "Stop on release");
        }
        Trigger::WhileHeld { press_ms, gap_ms } => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Hold");
                ms(ui, press_ms, 10_000);
                ui.label("gap");
                ms(ui, gap_ms, 60_000);
            });
        }
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        theme::toggle(ui, &mut m.jitter.enabled, "Jitter");
        ui.add_enabled_ui(m.jitter.enabled, |ui| {
            ui.add(DragValue::new(&mut m.jitter.min_ms).range(-5000..=5000).suffix(" ms"));
            ui.label("to");
            ui.add(DragValue::new(&mut m.jitter.max_ms).range(-5000..=5000).suffix(" ms"));
        });
    });
}

fn keys_editor(ui: &mut egui::Ui, keys: &mut Vec<String>, st: &mut EditorState) {
    let pal = Pal::of(ui);
    ui.horizontal_wrapped(|ui| {
        let mut remove = None;
        for (i, k) in keys.iter().enumerate() {
            if i > 0 {
                ui.label(RichText::new("+").color(pal.muted()));
            }
            let chip = egui::Button::new(RichText::new(format!("{}   ×", display_key(k))).color(pal.accent()))
                .fill(pal.accent_bg())
                .stroke(egui::Stroke::new(1.0, pal.accent()))
                .corner_radius(14);
            if ui.add(chip).clicked() {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            keys.remove(i);
        }
    });
    ui.horizontal_wrapped(|ui| {
        let label = if st.recording_keys { "Press keys…" } else { "Record" };
        let btn = if st.recording_keys { theme::primary(ui, label) } else { egui::Button::new(label) };
        if ui.add(btn).clicked() {
            st.recording_keys = !st.recording_keys;
            st.held_mods = egui::Modifiers::NONE;
            st.recording_macro = None;
        }
        let mut add = String::new();
        key_picker(ui, "add-key", &mut add, 140.0);
        if !add.is_empty() && !keys.contains(&add) {
            keys.push(add);
        }
    });
    if st.recording_keys {
        let mods = ui.input(|i| i.modifiers);
        let events = take_key_events(ui.ctx());
        for ev in events {
            if let egui::Event::Key { key, physical_key, pressed: true, modifiers, repeat: false, .. } = ev {
                if let Some(name) = recorded_key_name(key, physical_key) {
                    let mut combo: Vec<String> = modifier_names(modifiers).into_iter().map(String::from).collect();
                    if !combo.iter().any(|c| c == name) {
                        combo.push(name.to_string());
                    }
                    *keys = combo;
                    st.recording_keys = false;
                    st.held_mods = egui::Modifiers::NONE;
                }
            }
        }
        // Only modifiers: record them once they're all released.
        if st.recording_keys {
            if any_modifier(mods) {
                st.held_mods = st.held_mods | mods;
            } else if any_modifier(st.held_mods) {
                *keys = modifier_names(st.held_mods).into_iter().map(String::from).collect();
                st.recording_keys = false;
                st.held_mods = egui::Modifiers::NONE;
            }
        }
    }
    keys.sort_by_key(|k| vk_from_name(k).map_or(1, |vk| if is_modifier(vk) { 0 } else { 1 }));
}

/// Button mode on: the stick is four keys. Off: a joystick that moves one thing.
pub fn stick_editor(ui: &mut egui::Ui, p: &mut Profile, problem: Option<(&str, Option<&str>)>) {
    theme::section(ui, "Stick");
    let mut mode = p.stick();
    let mut buttons = mode == StickMode::Buttons;
    if theme::toggle(ui, &mut buttons, "Button mode").changed() {
        mode = if buttons { StickMode::Buttons } else { StickMode::JOYSTICK };
        p.stick_mode = Some(mode);
    }
    if buttons {
        ui.horizontal_wrapped(|ui| {
            ui.label("Sections");
            theme::segmented(ui, &mut p.stick_sections, &[(4, "4"), (8, "8")]);
        });
    } else {
        ui.label("The joystick moves the");
        let modes: Vec<(StickMode, &str)> = StickMode::JOYSTICKS.iter().map(|m| (*m, m.label())).collect();
        if theme::choice_grid(ui, &mut mode, &modes, if ui.available_width() > 420.0 { 3 } else { 1 }) {
            p.stick_mode = Some(mode);
        }
        if mode == StickMode::Mouse {
            ui.horizontal_wrapped(|ui| {
                ui.label("Speed");
                ui.add(egui::Slider::new(&mut p.mouse_speed, 100..=5000));
            });
        } else {
            pad_picker(ui, &mut p.gamepad, problem);
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Deadzone");
        if buttons {
            ui.add(egui::Slider::new(&mut p.stick_deadzone, 10..=120));
        } else {
            ui.add(egui::Slider::new(&mut p.stick_analog_deadzone, 0..=60));
        }
    });
}

/// Which gamepad the profile emulates.
fn pad_picker(ui: &mut egui::Ui, pad: &mut PadKind, problem: Option<(&str, Option<&str>)>) {
    if let Some((text, link)) = problem {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(AMBER, text);
            if let Some(url) = link {
                ui.hyperlink_to("Download it", url);
            }
        });
    }
    let kinds: Vec<(PadKind, &str)> = PadKind::ALL.iter().map(|k| (*k, k.label())).collect();
    ui.horizontal_wrapped(|ui| {
        theme::segmented(ui, pad, &kinds);
        ui.label(RichText::new("for the whole profile").color(Pal::of(ui).muted()));
    });
}

/// What this key presses on the gamepad.
fn gamepad_editor(ui: &mut egui::Ui, inputs: &mut Vec<PadInput>, pad: &mut PadKind, problem: Option<(&str, Option<&str>)>) {
    pad_picker(ui, pad, problem);
    for (group, all) in PadInput::GROUPS {
        ui.add_space(4.0);
        ui.label(RichText::new(group).color(Pal::of(ui).muted()));
        ui.horizontal_wrapped(|ui| {
            for i in all {
                let on = inputs.contains(i);
                if ui.add(egui::Button::new(i.button_label(*pad)).selected(on)).clicked() {
                    if on { inputs.retain(|x| x != i) } else { inputs.push(*i) }
                }
            }
        });
    }
}

fn mouse_editor(ui: &mut egui::Ui, ma: &mut MouseAction, st: &mut EditorState) {
    ui.horizontal_wrapped(|ui| {
        let mut moving = ma.move_to.is_some();
        // Android can't move the pointer to a position.
        if (moving || !cfg!(target_os = "android")) && ui.checkbox(&mut moving, "Move to").changed() {
            ma.move_to = moving.then(|| MousePos { x: 50.0, y: 50.0, unit: PosUnit::Percent });
        }
        if let Some(p) = &mut ma.move_to {
            pos_editor(ui, "mouse-pos", p);
            match st.pick_pointer_at {
                Some(at) => {
                    let left = at.saturating_duration_since(Instant::now());
                    ui.add(theme::primary(ui, &format!("Capturing… {}", left.as_secs() + 1)));
                    if left.is_zero() {
                        if let Some((x, y)) = g13_platform::cursor_pos() {
                            *p = MousePos { x: x as f32, y: y as f32, unit: PosUnit::Pixels };
                        }
                        st.pick_pointer_at = None;
                    } else {
                        ui.ctx().request_repaint_after(Duration::from_millis(100));
                    }
                }
                None => {
                    if ui.button("Capture (3 s)").clicked() {
                        st.pick_pointer_at = Some(Instant::now() + Duration::from_secs(3));
                    }
                }
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Button");
        let mut b = ma.button;
        egui::ComboBox::from_id_salt("mouse-btn")
            .selected_text(b.map_or("None", |b| b.label()))
            .width(110.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut b, None, "None");
                for x in MouseButton::ALL {
                    ui.selectable_value(&mut b, Some(x), x.label());
                }
            });
        ma.button = b;
        if ma.button.is_some() {
            let ops: Vec<(ButtonOp, &str)> = ButtonOp::ALL.iter().map(|o| (*o, o.label())).collect();
            theme::segmented(ui, &mut ma.op, &ops);
        }
    });
    if ma.button.is_some() && ma.op == ButtonOp::Click {
        ui.horizontal(|ui| {
            ui.label("Hold for");
            ms(ui, &mut ma.press_ms, 5000);
        });
    }
}

fn step_params(ui: &mut egui::Ui, i: usize, op: &mut StepOp) {
    match op {
        StepOp::KeyDown { key } | StepOp::KeyUp { key } | StepOp::KeyTap { key } => key_picker(ui, ("step-key", i), key, 120.0),
        StepOp::Text { text } => {
            ui.add(egui::TextEdit::singleline(text).desired_width(160.0).hint_text("text"));
        }
        StepOp::MouseMove { pos } => pos_editor(ui, &format!("step-pos-{i}"), pos),
        StepOp::MouseDown { button } | StepOp::MouseUp { button } | StepOp::MouseClick { button } =>
            button_picker(ui, ("step-btn", i), button),
        StepOp::Wheel { clicks } => {
            ui.add(DragValue::new(clicks).range(-50..=50).suffix(" notches"));
        }
        StepOp::Media { command } => media_picker(ui, ("step-media", i), command),
        StepOp::Launch { path, .. } => {
            ui.add(egui::TextEdit::singleline(path).desired_width(160.0).hint_text("program"));
            program_button(ui, path);
        }
        StepOp::Wait => {}
    }
}

fn macro_editor(ui: &mut egui::Ui, steps: &mut Vec<MacroStep>, st: &mut EditorState) {
    let pal = Pal::of(ui);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Add").clicked() {
            steps.push(MacroStep { op: StepOp::KeyTap { key: "A".into() }, delay_ms: 50 });
        }
        let recording = st.recording_macro.is_some();
        let label = if recording { "Stop" } else { "Record" };
        let btn = if recording { theme::primary(ui, label) } else { egui::Button::new(label) };
        if ui.add(btn).clicked() {
            st.recording_keys = false;
            st.recording_macro = if recording { None } else { Some((Instant::now(), ui.input(|i| i.modifiers))) };
        }
        if !steps.is_empty() && ui.button("Clear all").clicked() {
            steps.clear();
        }
        ui.label(RichText::new(format!("{} step{}", steps.len(), if steps.len() == 1 { "" } else { "s" })).color(pal.muted()));
    });
    let mut action: Option<(usize, i32)> = None; // (index, -1 up / +1 down / 0 delete)
    egui::ScrollArea::vertical().id_salt("macro-steps").max_height(ui.available_height().max(120.0)).auto_shrink([false, true])
        .show(ui, |ui| {
            // Each step is a row; its delay sits under it, like a timeline.
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, step) in steps.iter_mut().enumerate() {
                egui::Frame::new()
                    .fill(pal.card())
                    .stroke(egui::Stroke::new(1.0, pal.border()))
                    .corner_radius(6)
                    .inner_margin(egui::Margin { left: 8, right: 4, top: 3, bottom: 3 })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width() - 10.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{:>2}", i + 1)).color(pal.faint()).monospace());
                            let mut kind = step.op.kind();
                            egui::ComboBox::from_id_salt(("step-kind", i)).selected_text(kind).width(108.0).show_ui(ui, |ui| {
                                for k in StepOp::KINDS {
                                    ui.selectable_value(&mut kind, k, k);
                                }
                            });
                            if kind != step.op.kind() {
                                step.op = StepOp::default_for(kind);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                if theme::small_icon_button(ui, Icon::Close, "Delete step").clicked() { action = Some((i, 0)); }
                                if theme::small_icon_button(ui, Icon::Down, "Move down").clicked() { action = Some((i, 1)); }
                                if theme::small_icon_button(ui, Icon::Up, "Move up").clicked() { action = Some((i, -1)); }
                            });
                        });
                        if step.op != StepOp::Wait {
                            ui.horizontal_wrapped(|ui| step_params(ui, i, &mut step.op));
                        }
                    });
                ui.horizontal(|ui| {
                    ui.add_space(34.0);
                    ui.label(RichText::new("Delay").size(12.5).color(pal.muted()));
                    ui.scope(|ui| {
                        ui.visuals_mut().override_text_color = Some(if step.delay_ms > 0 { pal.accent() } else { pal.faint() });
                        ui.spacing_mut().interact_size.y = 22.0;
                        ms(ui, &mut step.delay_ms, 600_000);
                    });
                });
            }
        });
    match action {
        Some((i, 0)) => { steps.remove(i); }
        Some((i, -1)) if i > 0 => steps.swap(i, i - 1),
        Some((i, 1)) if i + 1 < steps.len() => steps.swap(i, i + 1),
        _ => {}
    }
    if let Some((last, prev_mods)) = st.recording_macro.as_mut() {
        let mods = ui.input(|i| i.modifiers);
        let events = take_key_events(ui.ctx());
        let push = |steps: &mut Vec<MacroStep>, op: StepOp, last: &mut Instant| {
            let now = Instant::now();
            if let Some(prev) = steps.last_mut() {
                prev.delay_ms = now.duration_since(*last).as_millis().min(600_000) as u32;
            }
            *last = now;
            steps.push(MacroStep { op, delay_ms: 0 });
        };
        for (name, before, after) in [("Ctrl", prev_mods.ctrl, mods.ctrl), ("Shift", prev_mods.shift, mods.shift), ("Alt", prev_mods.alt, mods.alt),
                                      ("Win", prev_mods.mac_cmd, mods.mac_cmd)] {
            if before != after {
                let key = name.to_string();
                push(steps, if after { StepOp::KeyDown { key } } else { StepOp::KeyUp { key } }, last);
            }
        }
        *prev_mods = mods;
        for ev in events {
            if let egui::Event::Key { key, physical_key, pressed, repeat: false, .. } = ev {
                if let Some(name) = recorded_key_name(key, physical_key) {
                    let key = name.to_string();
                    if pressed && is_down(steps, &key) {
                        continue; // Cmd+C and such repeat while held
                    }
                    push(steps, if pressed { StepOp::KeyDown { key } } else { StepOp::KeyUp { key } }, last);
                }
            }
        }
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every editor, with every trigger, in the narrowest side panel: nothing may stick out.
    #[test]
    fn editors_fit_the_side_panel() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::apply(&ctx, ThemeMode::Light);
        let pos = MousePos { x: -12345.0, y: -12345.0, unit: PosUnit::Pixels };
        let mut actions: Vec<Action> = KINDS.iter().filter_map(|k| default_action(k.0)).collect();
        actions.push(Action::Mouse(MouseAction { move_to: Some(pos.clone()), press_ms: 5000, ..Default::default() }));
        actions.push(Action::Keys { keys: ["Right Ctrl", "Right Shift", "Right Alt", "Print Screen"].map(String::from).to_vec() });
        for kind in StepOp::KINDS {
            let op = if kind == "Mouse move" { StepOp::MouseMove { pos: pos.clone() } } else { StepOp::default_for(kind) };
            actions.push(Action::Macro { steps: vec![MacroStep { op, delay_ms: 600_000 }] });
        }
        let triggers = [
            Trigger::Once { stop_on_release: false },
            Trigger::Repeat { count: 1000, press_ms: 10_000, gap_ms: 60_000, stop_on_release: false },
            Trigger::WhileHeld { press_ms: 10_000, gap_ms: 60_000 },
        ];
        let jitter = Jitter { enabled: true, min_ms: -5000, max_ms: -5000 };
        let mut problems = Vec::new();
        for mode in StickMode::JOYSTICKS.into_iter().chain([StickMode::Buttons]) {
            let mut p = Profile { stick_mode: Some(mode), mouse_speed: 5000, ..Default::default() };
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::Area::new("a".into()).show(ctx, |ui| {
                    ui.set_width(344.0);
                    stick_editor(ui, &mut p, None);
                    if ui.min_rect().width() > 344.5 {
                        problems.push(format!("stick as {}: {} wide", mode.label(), ui.min_rect().width()));
                    }
                });
            });
        }
        for action in &actions {
            for trigger in &triggers {
                let m = Mapping { action: action.clone(), trigger: trigger.clone(), jitter: jitter.clone(), ..Default::default() };
                let mut slot = Some(m);
                let mut st = EditorState::default();
                let (mut content, mut room) = (0.0, 0.0);
                for _ in 0..3 {
                    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 2000.0));
                    let _ = ctx.run(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| {
                        let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(18, 4));
                        egui::SidePanel::right("p").exact_width(380.0).frame(frame).show(ctx, |ui| {
                            let out = egui::ScrollArea::vertical().auto_shrink([false, false])
                                .show(ui, |ui| mapping_editor(ui, G13Key::G4, &mut slot, &mut PadKind::DualShock4, &mut st));
                            (content, room) = (out.content_size.x, out.inner_rect.width());
                        });
                    });
                }
                if content > room + 0.5 {
                    problems.push(format!("{} / {}: {content} wide in {room}", action.summary(), trigger.label()));
                }
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}
