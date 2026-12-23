//! Profiles, mappings, actions and triggers (the saved data model).

use crate::gamepad::{PadInput, PadKind};
use crate::keys::G13Key;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: Uuid,
    pub name: String,
    /// Backlight colour per bank (M1, M2, M3).
    pub colors: [[u8; 3]; 3],
    pub apps: Vec<AppRule>,
    /// Mappings per bank (M1, M2, M3).
    pub banks: [Bank; 3],
    /// Rhai script for this profile (may be empty).
    pub script: String,
    /// Stick deflection (0–127) before a direction counts as pressed.
    pub stick_deadzone: u8,
    /// Only read, from profiles saved before `stick_sections`: false meant that a diagonal
    /// pressed two directions.
    #[serde(skip_serializing)]
    pub stick_button_mode: bool,
    /// In button mode, how many buttons the stick has: 4, or 8 with the diagonals. 0 in
    /// older profiles, until [`Profile::upgrade`].
    #[serde(default)]
    pub stick_sections: u8,
    /// What the stick is, once chosen; see [`Profile::stick`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stick_mode: Option<StickMode>,
    /// Deadzone when the stick moves the mouse or a gamepad stick.
    pub stick_analog_deadzone: u8,
    /// Mouse speed with the stick pushed all the way, in pixels per second.
    pub mouse_speed: u32,
    /// The gamepad that this profile's gamepad mappings press.
    pub gamepad: PadKind,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            id: Uuid::new_v4(),
            name: "New profile".into(),
            colors: [[255, 255, 255]; 3],
            apps: Vec::new(),
            banks: Default::default(),
            script: String::new(),
            stick_deadzone: 50,
            stick_button_mode: false,
            stick_sections: 4,
            stick_mode: None,
            stick_analog_deadzone: 12,
            mouse_speed: 1200,
            gamepad: PadKind::default(),
        }
    }
}

impl Profile {
    pub fn new(name: &str) -> Self {
        Profile { name: name.into(), ..Default::default() }
    }

    /// A copy with a fresh id and "(copy)" appended to the name.
    pub fn duplicate(&self) -> Self {
        Profile { id: Uuid::new_v4(), name: format!("{} (copy)", self.name), ..self.clone() }
    }

    pub fn mapping(&self, bank: usize, key: G13Key) -> Option<&Mapping> {
        self.banks.get(bank).and_then(|b| b.map.get(&key))
    }

    /// Bring a profile from an older version up to date. Its stick pressed two directions on a
    /// diagonal; now a diagonal is a button of its own, so give it both directions' keys.
    pub fn upgrade(&mut self) {
        if self.stick_sections != 0 {
            return;
        }
        self.stick_sections = 4;
        if self.stick_button_mode || self.stick() != StickMode::Buttons {
            return;
        }
        self.stick_sections = 8;
        for bank in &mut self.banks {
            for diagonal in crate::keys::ALL_KEYS {
                let Some(sides) = diagonal.neighbours() else { continue };
                let keys: Vec<String> = sides.iter().filter_map(|k| match bank.map.get(k).map(|m| &m.action) {
                    Some(Action::Keys { keys }) => Some(keys.clone()),
                    _ => None,
                }).flatten().collect();
                if !keys.is_empty() {
                    bank.map.entry(diagonal).or_insert(Mapping { action: Action::Keys { keys }, ..Default::default() });
                }
            }
        }
    }

    /// What the stick is. Until the user chooses, it's a joystick, unless its directions have
    /// mappings (as in profiles from before there was a choice).
    pub fn stick(&self) -> StickMode {
        self.stick_mode.unwrap_or_else(|| {
            if self.banks.iter().flat_map(|b| b.map.keys()).any(|k| k.is_stick_direction()) {
                StickMode::Buttons
            } else {
                StickMode::JOYSTICK
            }
        })
    }

    /// What a stick direction does because of the stick mode, if it isn't a key.
    pub fn stick_use(&self, key: G13Key) -> Option<&'static str> {
        (key.is_stick_direction() && self.stick() != StickMode::Buttons).then(|| self.stick().label())
    }

    /// Whether to list the key with the current stick settings: a joystick is one entry (under
    /// "Stick up"), and the diagonals need eight sections.
    pub fn has_key(&self, key: G13Key) -> bool {
        if key.is_stick_direction() && self.stick() != StickMode::Buttons {
            return key == G13Key::StickUp;
        }
        key.neighbours().is_none() || (self.stick() == StickMode::Buttons && self.stick_sections == 8)
    }

    /// The deadzone for the current stick mode.
    pub fn deadzone(&self) -> u8 {
        if self.stick() == StickMode::Buttons { self.stick_deadzone } else { self.stick_analog_deadzone }
    }

    /// Whether the user made the stick, or any key in any bank, use the gamepad.
    pub fn uses_gamepad(&self) -> bool {
        matches!(self.stick_mode, Some(StickMode::LeftStick | StickMode::RightStick)) || self.banks.iter().flat_map(|b| b.map.values()).any(|m| matches!(m.action, Action::Gamepad { .. }))
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StickMode {
    /// Button mode: each direction is a key with its own mapping.
    Buttons,
    /// Moves the mouse, faster the further it's pushed.
    Mouse,
    /// Moves a stick of the virtual gamepad along with it.
    LeftStick,
    RightStick,
}

impl StickMode {
    /// What it can be when it isn't in button mode.
    pub const JOYSTICKS: [StickMode; 3] = [StickMode::LeftStick, StickMode::RightStick, StickMode::Mouse];
    /// The one to start with. Macs can't have the gamepad.
    pub const JOYSTICK: StickMode = if cfg!(target_os = "macos") { StickMode::Mouse } else { StickMode::LeftStick };
    pub fn label(self) -> &'static str {
        match self {
            StickMode::Buttons => "Buttons",
            StickMode::Mouse => "Mouse",
            StickMode::LeftStick => "Gamepad left stick",
            StickMode::RightStick => "Gamepad right stick",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bank {
    pub map: BTreeMap<G13Key, Mapping>,
}

/// Associates a profile with a program.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppRule {
    /// Full path to the executable, or just its file name (matches anywhere).
    pub exe: String,
    pub when: AppWhen,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppWhen {
    /// While the program's window is in the foreground.
    Focused,
    /// While the program is running at all.
    Running,
}

impl AppRule {
    /// Whether this rule matches an executable path (case-insensitive; a rule
    /// that is just a file name matches that file in any folder).
    pub fn matches(&self, exe_path: &str) -> bool {
        let rule = self.exe.replace('/', "\\").to_lowercase();
        let path = exe_path.replace('/', "\\").to_lowercase();
        if rule.contains('\\') {
            rule == path
        } else {
            path.rsplit('\\').next() == Some(rule.as_str())
        }
    }

    pub fn file_name(&self) -> &str {
        self.exe.rsplit(['\\', '/']).next().unwrap_or(&self.exe)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mapping {
    /// Optional name shown on the key, e.g. "Follow target".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    pub action: Action,
    pub trigger: Trigger,
    pub jitter: Jitter,
    /// The preset this key is linked to: editing the preset changes every linked key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<Uuid>,
}

impl Default for Mapping {
    fn default() -> Self {
        Mapping { label: String::new(), action: Action::Keys { keys: Vec::new() }, trigger: Trigger::default(), jitter: Jitter::default(), preset: None }
    }
}

/// A saved key setup (name, action, trigger, timing) to reuse on other keys and
/// profiles, either as a copy or linked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: Uuid,
    pub name: String,
    pub mapping: Mapping,
}

impl Preset {
    /// A preset from a key's setup; its name is the key's name or action summary.
    pub fn from_mapping(m: &Mapping) -> Self {
        let mut mapping = m.clone();
        mapping.preset = None;
        Preset { id: Uuid::new_v4(), name: m.display_name(), mapping }
    }

    /// The setup to put on a key, linked to this preset or as an independent copy.
    pub fn to_mapping(&self, linked: bool) -> Mapping {
        let mut m = self.mapping.clone();
        m.label = self.name.clone();
        m.preset = linked.then_some(self.id);
        m
    }

    /// Take a linked key's (edited) setup as the preset's.
    pub fn update_from(&mut self, m: &Mapping) {
        if !m.label.trim().is_empty() {
            self.name = m.label.clone();
        }
        self.mapping = m.clone();
        self.mapping.preset = None;
        self.mapping.label = self.name.clone();
    }

    /// Rewrite every key linked to this preset, in all profiles and banks.
    /// Returns how many keys changed.
    pub fn apply_to(&self, profiles: &mut [Profile]) -> usize {
        let want = self.to_mapping(true);
        let mut n = 0;
        for p in profiles {
            for bank in &mut p.banks {
                for m in bank.map.values_mut() {
                    if m.preset == Some(self.id) && *m != want {
                        *m = want.clone();
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// How many keys, across all profiles and banks, are linked to this preset.
    pub fn linked_count(&self, profiles: &[Profile]) -> usize {
        profiles.iter().flat_map(|p| &p.banks).flat_map(|b| b.map.values()).filter(|m| m.preset == Some(self.id)).count()
    }

    /// Keep linked keys' setups as they are but cut the link (used when deleting).
    pub fn unlink_all(&self, profiles: &mut [Profile]) {
        for m in profiles.iter_mut().flat_map(|p| &mut p.banks).flat_map(|b| b.map.values_mut()) {
            if m.preset == Some(self.id) {
                m.preset = None;
            }
        }
    }
}

impl Mapping {
    /// What to show on the key: the label if set, else a summary of the action.
    pub fn display_name(&self) -> String {
        if self.label.trim().is_empty() { self.action.summary() } else { self.label.clone() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Action {
    /// One key or a combination, e.g. ["Ctrl", "Shift", "S"].
    Keys { keys: Vec<String> },
    /// Presses buttons or stick directions on the virtual gamepad.
    Gamepad { inputs: Vec<PadInput> },
    /// Types literal text, character by character.
    Text { text: String, press_ms: u32, gap_ms: u32 },
    Mouse(MouseAction),
    Media { command: MediaCommand },
    Launch { path: String, args: String },
    Macro { steps: Vec<MacroStep> },
    /// Calls a function defined in the profile script.
    Script { function: String },
}

impl Action {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Action::Keys { .. } => "Key / combination",
            Action::Gamepad { .. } => "Gamepad",
            Action::Text { .. } => "Type text",
            Action::Mouse(_) => "Mouse",
            Action::Media { .. } => "Media",
            Action::Launch { .. } => "Launch program",
            Action::Macro { .. } => "Macro",
            Action::Script { .. } => "Script function",
        }
    }

    /// Short human summary shown on the key picture.
    pub fn summary(&self) -> String {
        match self {
            Action::Keys { keys } if keys.is_empty() => "—".into(),
            Action::Keys { keys } => keys.iter().map(|k| crate::keycodes::display_key(k)).collect::<Vec<_>>().join("+"),
            Action::Gamepad { inputs } if inputs.is_empty() => "—".into(),
            Action::Gamepad { inputs } => inputs.iter().map(|i| i.label()).collect::<Vec<_>>().join("+"),
            Action::Text { text, .. } => {
                let t: String = text.chars().take(14).collect();
                format!("\u{201c}{}{}\u{201d}", t.replace('\n', " "), if text.chars().count() > 14 { "…" } else { "" })
            }
            Action::Mouse(m) => m.summary(),
            Action::Media { command } => command.label().into(),
            Action::Launch { path, .. } => {
                format!("Run {}", path.rsplit(['\\', '/']).next().unwrap_or(path))
            }
            Action::Macro { steps } => format!("Macro ({} steps)", steps.len()),
            Action::Script { function } => format!("{function}()"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseAction {
    pub move_to: Option<MousePos>,
    pub button: Option<MouseButton>,
    pub op: ButtonOp,
    /// How long a click holds the button down.
    pub press_ms: u32,
}

impl Default for MouseAction {
    fn default() -> Self {
        MouseAction { move_to: None, button: Some(MouseButton::Left), op: ButtonOp::Click, press_ms: 30 }
    }
}

impl MouseAction {
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(p) = &self.move_to {
            parts.push(format!("Move {}", p.label()));
        }
        if let Some(b) = self.button {
            parts.push(format!("{} {}", b.label(), self.op.label().to_lowercase()));
        }
        if parts.is_empty() { "Mouse (nothing)".into() } else { parts.join(", ") }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MousePos {
    pub x: f32,
    pub y: f32,
    pub unit: PosUnit,
}

impl MousePos {
    pub fn label(&self) -> String {
        match self.unit {
            PosUnit::Pixels => format!("{}, {} px", self.x as i32, self.y as i32),
            PosUnit::Percent => format!("{}%, {}%", self.x, self.y),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PosUnit {
    /// Screen pixels; (0, 0) is the top-left of the main display.
    Pixels,
    /// Percent of the main display's width and height.
    Percent,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MouseButton { Left, Right, Middle, Back, Forward }

impl MouseButton {
    pub const ALL: [MouseButton; 5] =
        [MouseButton::Left, MouseButton::Right, MouseButton::Middle, MouseButton::Back, MouseButton::Forward];
    pub fn label(self) -> &'static str {
        match self {
            MouseButton::Left => "Left",
            MouseButton::Right => "Right",
            MouseButton::Middle => "Middle",
            MouseButton::Back => "Back",
            MouseButton::Forward => "Forward",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.label().eq_ignore_ascii_case(s.trim()))
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ButtonOp { Click, Down, Up }

impl ButtonOp {
    pub const ALL: [ButtonOp; 3] = [ButtonOp::Click, ButtonOp::Down, ButtonOp::Up];
    pub fn label(self) -> &'static str {
        match self {
            ButtonOp::Click => "Click",
            ButtonOp::Down => "Press down",
            ButtonOp::Up => "Release",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaCommand { PlayPause, Next, Previous, Stop, VolumeUp, VolumeDown, Mute }

impl MediaCommand {
    pub const ALL: [MediaCommand; 7] = [
        MediaCommand::PlayPause, MediaCommand::Next, MediaCommand::Previous, MediaCommand::Stop,
        MediaCommand::VolumeUp, MediaCommand::VolumeDown, MediaCommand::Mute,
    ];
    pub fn label(self) -> &'static str {
        match self {
            MediaCommand::PlayPause => "Play / pause",
            MediaCommand::Next => "Next track",
            MediaCommand::Previous => "Previous track",
            MediaCommand::Stop => "Stop",
            MediaCommand::VolumeUp => "Volume up",
            MediaCommand::VolumeDown => "Volume down",
            MediaCommand::Mute => "Mute",
        }
    }
    /// Virtual-key code of the media key.
    pub fn vk(self) -> u16 {
        match self {
            MediaCommand::PlayPause => 0xB3,
            MediaCommand::Next => 0xB0,
            MediaCommand::Previous => 0xB1,
            MediaCommand::Stop => 0xB2,
            MediaCommand::VolumeUp => 0xAF,
            MediaCommand::VolumeDown => 0xAE,
            MediaCommand::Mute => 0xAD,
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        let n: String = s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        Some(match n.as_str() {
            "play" | "pause" | "playpause" => MediaCommand::PlayPause,
            "next" | "nexttrack" => MediaCommand::Next,
            "prev" | "previous" | "previoustrack" => MediaCommand::Previous,
            "stop" => MediaCommand::Stop,
            "volup" | "volumeup" => MediaCommand::VolumeUp,
            "voldown" | "volumedown" => MediaCommand::VolumeDown,
            "mute" => MediaCommand::Mute,
            _ => return None,
        })
    }
}

/// One step of a macro; `delay_ms` is the wait after the step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MacroStep {
    pub op: StepOp,
    pub delay_ms: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op")]
pub enum StepOp {
    KeyDown { key: String },
    KeyUp { key: String },
    KeyTap { key: String },
    Text { text: String },
    MouseMove { pos: MousePos },
    MouseDown { button: MouseButton },
    MouseUp { button: MouseButton },
    MouseClick { button: MouseButton },
    Wheel { clicks: i32 },
    Media { command: MediaCommand },
    Launch { path: String, args: String },
    /// Just waits `delay_ms`.
    Wait,
}

impl StepOp {
    pub const KINDS: [&'static str; 12] = [
        "Key tap", "Key down", "Key up", "Type text", "Mouse move", "Mouse click",
        "Mouse down", "Mouse up", "Scroll wheel", "Media", "Launch program", "Wait",
    ];
    pub fn kind(&self) -> &'static str {
        match self {
            StepOp::KeyTap { .. } => "Key tap",
            StepOp::KeyDown { .. } => "Key down",
            StepOp::KeyUp { .. } => "Key up",
            StepOp::Text { .. } => "Type text",
            StepOp::MouseMove { .. } => "Mouse move",
            StepOp::MouseClick { .. } => "Mouse click",
            StepOp::MouseDown { .. } => "Mouse down",
            StepOp::MouseUp { .. } => "Mouse up",
            StepOp::Wheel { .. } => "Scroll wheel",
            StepOp::Media { .. } => "Media",
            StepOp::Launch { .. } => "Launch program",
            StepOp::Wait => "Wait",
        }
    }
    pub fn default_for(kind: &str) -> StepOp {
        let key = || "A".to_string();
        match kind {
            "Key down" => StepOp::KeyDown { key: key() },
            "Key up" => StepOp::KeyUp { key: key() },
            "Type text" => StepOp::Text { text: String::new() },
            "Mouse move" => StepOp::MouseMove { pos: MousePos { x: 50.0, y: 50.0, unit: PosUnit::Percent } },
            "Mouse click" => StepOp::MouseClick { button: MouseButton::Left },
            "Mouse down" => StepOp::MouseDown { button: MouseButton::Left },
            "Mouse up" => StepOp::MouseUp { button: MouseButton::Left },
            "Scroll wheel" => StepOp::Wheel { clicks: 1 },
            "Media" => StepOp::Media { command: MediaCommand::PlayPause },
            "Launch program" => StepOp::Launch { path: String::new(), args: String::new() },
            "Wait" => StepOp::Wait,
            _ => StepOp::KeyTap { key: key() },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode")]
pub enum Trigger {
    /// Runs once per press. Keys and mouse buttons are held for as long as the
    /// G13 key is held. With `stop_on_release`, longer actions (text, macros)
    /// stop as soon as the key is released.
    Once { stop_on_release: bool },
    /// Runs the action `count` times, holding each for `press_ms` with
    /// `gap_ms` between, however briefly the key was pressed.
    Repeat { count: u32, press_ms: u32, gap_ms: u32, stop_on_release: bool },
    /// Repeats for as long as the key is held.
    WhileHeld { press_ms: u32, gap_ms: u32 },
}

impl Default for Trigger {
    fn default() -> Self {
        Trigger::Once { stop_on_release: false }
    }
}

impl Trigger {
    pub fn label(&self) -> &'static str {
        match self {
            Trigger::Once { .. } => "Once",
            Trigger::Repeat { .. } => "Repeat N times",
            Trigger::WhileHeld { .. } => "Repeat while held",
        }
    }
}

/// Random variation added to every delay, in milliseconds (may be negative;
/// the resulting delay never goes below zero).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Jitter {
    pub enabled: bool,
    pub min_ms: i32,
    pub max_ms: i32,
}

impl Default for Jitter {
    fn default() -> Self {
        Jitter { enabled: false, min_ms: -20, max_ms: 20 }
    }
}

/// App-wide settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Profile used when no app rule matches.
    pub default_profile: Option<Uuid>,
    /// Switch profiles automatically from app rules.
    pub auto_switch: bool,
    /// Master switch for sending mapped output.
    pub output_enabled: bool,
    /// Light, dark, or follow the system.
    pub theme: ThemeMode,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { default_profile: None, auto_switch: true, output_enabled: true, theme: ThemeMode::System }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_rule_matching() {
        let full = AppRule { exe: r"B:\Games\WoW\Wow.exe".into(), when: AppWhen::Focused };
        assert!(full.matches(r"b:\games\wow\WOW.EXE"));
        assert!(!full.matches(r"C:\Other\Wow.exe"));
        let name = AppRule { exe: "wow.exe".into(), when: AppWhen::Running };
        assert!(name.matches(r"C:\Other\Wow.exe"));
        assert!(!name.matches(r"C:\Other\NotWow.exe"));
    }

    #[test]
    fn profile_json_round_trip() {
        let mut p = Profile::new("Test");
        p.banks[0].map.insert(G13Key::G5, Mapping {
            label: "Greeting".into(),
            action: Action::Text { text: "hi/ñ".into(), press_ms: 10, gap_ms: 20 },
            trigger: Trigger::Repeat { count: 3, press_ms: 100, gap_ms: 200, stop_on_release: true },
            jitter: Jitter { enabled: true, min_ms: -50, max_ms: 50 },
            preset: None,
        });
        assert!(!p.uses_gamepad());
        p.gamepad = PadKind::DualShock4;
        p.banks[2].map.insert(G13Key::G4, Mapping { action: Action::Gamepad { inputs: vec![PadInput::LeftStickUp] }, ..Default::default() });
        assert!(p.uses_gamepad());
        p.apps.push(AppRule { exe: "game.exe".into(), when: AppWhen::Focused });
        let json = serde_json::to_string(&p).unwrap();
        let back: Profile = serde_json::from_str(&json).unwrap();
        assert_eq!(p, back);
        let d = p.duplicate();
        assert_ne!(d.id, p.id);
        assert_eq!(d.banks, p.banks);
    }

    #[test]
    fn stick_is_a_joystick_unless_its_directions_have_mappings() {
        // A profile saved before the choice existed.
        let old = |banks: &str| serde_json::from_str::<Profile>(&format!(r#"{{"name":"Old","banks":{banks}}}"#)).unwrap();
        assert_eq!(old(r#"[{"map":{}},{"map":{}},{"map":{}}]"#).stick(), StickMode::JOYSTICK);
        let mut wasd = old(r#"[{"map":{"StickUp":{"action":{"type":"Keys","keys":["W"]}}}},{"map":{}},{"map":{}}]"#);
        assert_eq!(wasd.stick(), StickMode::Buttons);
        // Its diagonals keep pressing both keys, now as one button.
        wasd.banks[0].map.insert(G13Key::StickRight, Mapping { action: Action::Keys { keys: vec!["D".into()] }, ..Default::default() });
        wasd.upgrade();
        assert_eq!(wasd.stick_sections, 8);
        assert_eq!(wasd.banks[0].map[&G13Key::StickUpRight].action, Action::Keys { keys: vec!["W".into(), "D".into()] });
        assert!(!wasd.banks[1].map.contains_key(&G13Key::StickUpRight));
        let mut single = old(r#"[{"map":{"StickUp":{"action":{"type":"Keys","keys":["W"]}}}},{"map":{}},{"map":{}}]"#);
        single.stick_button_mode = true;
        single.upgrade();
        assert_eq!((single.stick_sections, single.banks[0].map.len()), (4, 1));
        assert_eq!(wasd.stick_use(G13Key::StickUp), None);
        wasd.stick_mode = Some(StickMode::Mouse);
        assert_eq!(wasd.stick_use(G13Key::StickUp), Some("Mouse"));
        assert_eq!(wasd.stick_use(G13Key::G1), None);
        assert!(!Profile::new("New").uses_gamepad());
    }

    #[test]
    fn linked_presets_follow_edits() {
        let ptt = Mapping { label: "Push to talk".into(), action: Action::Keys { keys: vec!["F13".into()] }, ..Default::default() };
        let mut preset = Preset::from_mapping(&ptt);
        assert_eq!(preset.name, "Push to talk");
        let mut a = Profile::new("A");
        let mut b = Profile::new("B");
        a.banks[0].map.insert(G13Key::G5, preset.to_mapping(true));
        b.banks[2].map.insert(G13Key::G20, preset.to_mapping(true));
        b.banks[0].map.insert(G13Key::G1, preset.to_mapping(false));
        let mut profiles = vec![a, b];
        assert_eq!(preset.linked_count(&profiles), 2);

        // Change the hotkey on one linked key: the preset and the other linked key follow,
        // the copy does not.
        let mut edited = profiles[0].banks[0].map[&G13Key::G5].clone();
        edited.action = Action::Keys { keys: vec!["F14".into()] };
        preset.update_from(&edited);
        assert_eq!(preset.apply_to(&mut profiles), 2);
        let keys = |m: &Mapping| match &m.action { Action::Keys { keys } => keys.clone(), _ => vec![] };
        assert_eq!(keys(&profiles[1].banks[2].map[&G13Key::G20]), vec!["F14"]);
        assert_eq!(keys(&profiles[1].banks[0].map[&G13Key::G1]), vec!["F13"]);
        assert_eq!(profiles[1].banks[2].map[&G13Key::G20].label, "Push to talk");

        preset.unlink_all(&mut profiles);
        assert_eq!(preset.linked_count(&profiles), 0);
        assert_eq!(keys(&profiles[0].banks[0].map[&G13Key::G5]), vec!["F14"]);
    }
}
