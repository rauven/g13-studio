//! The virtual gamepad: which one is emulated, its inputs, and its state. Platforms turn
//! a [`PadState`] into their own reports.

use serde::{Deserialize, Serialize};

/// The gamepad that games see.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PadKind {
    #[default]
    Xbox360,
    DualShock4,
}

impl PadKind {
    pub const ALL: [PadKind; 2] = [PadKind::Xbox360, PadKind::DualShock4];
    pub fn label(self) -> &'static str {
        match self {
            PadKind::Xbox360 => "Xbox 360",
            PadKind::DualShock4 => "DualShock 4",
        }
    }
}

/// Something a key can press on the gamepad, by its Xbox name. A stick direction pushes
/// the stick all the way; two at once make a diagonal.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PadInput {
    LeftStickUp, LeftStickDown, LeftStickLeft, LeftStickRight, LeftStickPress,
    RightStickUp, RightStickDown, RightStickLeft, RightStickRight, RightStickPress,
    DpadUp, DpadDown, DpadLeft, DpadRight,
    A, B, X, Y,
    LeftBumper, RightBumper, LeftTrigger, RightTrigger,
    Back, Start, Guide,
}

use PadInput::*;

impl PadInput {
    /// The inputs in the groups they are shown in.
    pub const GROUPS: [(&'static str, &'static [PadInput]); 4] = [
        ("Left stick", &[LeftStickUp, LeftStickDown, LeftStickLeft, LeftStickRight, LeftStickPress]),
        ("Right stick", &[RightStickUp, RightStickDown, RightStickLeft, RightStickRight, RightStickPress]),
        ("D-pad", &[DpadUp, DpadDown, DpadLeft, DpadRight]),
        ("Buttons", &[A, B, X, Y, LeftBumper, RightBumper, LeftTrigger, RightTrigger, Back, Start, Guide]),
    ];

    /// Short name on its own, e.g. on the picture of the G13.
    pub fn label(self) -> &'static str {
        match self {
            LeftStickUp => "L stick up", LeftStickDown => "L stick down",
            LeftStickLeft => "L stick left", LeftStickRight => "L stick right", LeftStickPress => "L stick press",
            RightStickUp => "R stick up", RightStickDown => "R stick down",
            RightStickLeft => "R stick left", RightStickRight => "R stick right", RightStickPress => "R stick press",
            DpadUp => "D-pad up", DpadDown => "D-pad down", DpadLeft => "D-pad left", DpadRight => "D-pad right",
            A => "Pad A", B => "Pad B", X => "Pad X", Y => "Pad Y",
            LeftBumper => "LB", RightBumper => "RB", LeftTrigger => "LT", RightTrigger => "RT",
            Back => "Back", Start => "Start", Guide => "Guide",
        }
    }

    /// Name within its group, as printed on that gamepad.
    pub fn button_label(self, kind: PadKind) -> &'static str {
        let ds4 = kind == PadKind::DualShock4;
        match self {
            LeftStickUp | RightStickUp | DpadUp => "Up",
            LeftStickDown | RightStickDown | DpadDown => "Down",
            LeftStickLeft | RightStickLeft | DpadLeft => "Left",
            LeftStickRight | RightStickRight | DpadRight => "Right",
            LeftStickPress | RightStickPress => "Press",
            A => if ds4 { "Cross" } else { "A" },
            B => if ds4 { "Circle" } else { "B" },
            X => if ds4 { "Square" } else { "X" },
            Y => if ds4 { "Triangle" } else { "Y" },
            LeftBumper => if ds4 { "L1" } else { "LB" },
            RightBumper => if ds4 { "R1" } else { "RB" },
            LeftTrigger => if ds4 { "L2" } else { "LT" },
            RightTrigger => if ds4 { "R2" } else { "RT" },
            Back => if ds4 { "Share" } else { "Back" },
            Start => if ds4 { "Options" } else { "Start" },
            Guide => if ds4 { "PS" } else { "Guide" },
        }
    }
}

/// Which inputs are down, and where the G13's stick moves the gamepad's sticks.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct PadState {
    down: u32,
    left: (f32, f32),
    right: (f32, f32),
}

impl PadState {
    pub fn set(&mut self, input: PadInput, down: bool) {
        let bit = 1 << input as u32;
        if down { self.down |= bit } else { self.down &= !bit }
    }

    pub fn is_down(self, input: PadInput) -> bool {
        self.down & (1 << input as u32) != 0
    }

    /// -1, 0 or 1; opposite directions cancel out.
    fn axis(self, negative: PadInput, positive: PadInput) -> i32 {
        self.is_down(positive) as i32 - self.is_down(negative) as i32
    }

    /// Stick position from -1 to 1, up and right positive. Like a real stick it stays
    /// within a circle, so a diagonal is as far as the other directions, not farther.
    fn stick(self, left: PadInput, right: PadInput, down: PadInput, up: PadInput) -> (f32, f32) {
        let (x, y) = (self.axis(left, right) as f32, self.axis(down, up) as f32);
        let length = x.hypot(y).max(1.0);
        (x / length, y / length)
    }

    /// Move a whole stick, x and y from -1 to 1, right and up positive.
    pub fn set_stick(&mut self, right: bool, x: f32, y: f32) {
        *(if right { &mut self.right } else { &mut self.left }) = (x, y);
    }

    /// Keys that push the stick win over the G13's stick.
    pub fn left_stick(self) -> (f32, f32) {
        let keys = self.stick(LeftStickLeft, LeftStickRight, LeftStickDown, LeftStickUp);
        if keys == (0.0, 0.0) { self.left } else { keys }
    }

    pub fn right_stick(self) -> (f32, f32) {
        let keys = self.stick(RightStickLeft, RightStickRight, RightStickDown, RightStickUp);
        if keys == (0.0, 0.0) { self.right } else { keys }
    }

    /// D-pad as (x, y) of -1, 0 or 1, right and down positive.
    pub fn dpad(self) -> (i32, i32) {
        (self.axis(DpadLeft, DpadRight), self.axis(DpadUp, DpadDown))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick_directions_combine_and_cancel() {
        let mut s = PadState::default();
        s.set(LeftStickUp, true);
        assert_eq!(s.left_stick(), (0.0, 1.0));
        s.set(LeftStickRight, true);
        let (x, y) = s.left_stick();
        assert!((x - 0.7071).abs() < 1e-3 && (y - 0.7071).abs() < 1e-3);
        s.set(LeftStickLeft, true); // left + right cancel
        assert_eq!(s.left_stick(), (0.0, 1.0));
        s.set(LeftStickUp, false);
        s.set(LeftStickLeft, false);
        assert_eq!(s.left_stick(), (1.0, 0.0));
        assert_eq!(s.right_stick(), (0.0, 0.0));
        s.set_stick(true, 0.25, -0.5);
        s.set_stick(false, 0.25, -0.5);
        assert_eq!((s.left_stick(), s.right_stick()), ((1.0, 0.0), (0.25, -0.5)));
    }

    #[test]
    fn every_input_has_its_own_bit_and_a_group() {
        let all: Vec<PadInput> = PadInput::GROUPS.iter().flat_map(|g| g.1).copied().collect();
        assert_eq!(all.len(), Guide as usize + 1);
        let mut s = PadState::default();
        for i in &all {
            assert!(!s.is_down(*i));
            s.set(*i, true);
        }
        assert_eq!(s.down.count_ones() as usize, all.len());
    }
}
