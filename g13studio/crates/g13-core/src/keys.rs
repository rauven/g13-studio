//! G13 physical keys and input report decoding.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Every input on the G13 that can be mapped.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum G13Key {
    G1, G2, G3, G4, G5, G6, G7, G8, G9, G10, G11,
    G12, G13, G14, G15, G16, G17, G18, G19, G20, G21, G22,
    /// Round button left of the LCD.
    BD,
    L1, L2, L3, L4,
    M1, M2, M3, MR,
    /// Thumb button left of the stick.
    ThumbLeft,
    /// Thumb button below the stick.
    ThumbDown,
    /// Pressing the stick in.
    StickPress,
    StickUp, StickDown, StickLeft, StickRight,
    /// The diagonals, when the stick has eight sections.
    StickUpLeft, StickUpRight, StickDownLeft, StickDownRight,
}

use G13Key::*;

pub const ALL_KEYS: [G13Key; 42] = [
    G1, G2, G3, G4, G5, G6, G7, G8, G9, G10, G11, G12, G13, G14, G15, G16, G17, G18, G19, G20,
    G21, G22, BD, L1, L2, L3, L4, M1, M2, M3, MR, ThumbLeft, ThumbDown, StickPress, StickUp,
    StickDown, StickLeft, StickRight, StickUpLeft, StickUpRight, StickDownLeft, StickDownRight,
];

impl G13Key {
    pub fn name(self) -> &'static str {
        match self {
            G1 => "G1", G2 => "G2", G3 => "G3", G4 => "G4", G5 => "G5", G6 => "G6",
            G7 => "G7", G8 => "G8", G9 => "G9", G10 => "G10", G11 => "G11", G12 => "G12",
            G13 => "G13", G14 => "G14", G15 => "G15", G16 => "G16", G17 => "G17",
            G18 => "G18", G19 => "G19", G20 => "G20", G21 => "G21", G22 => "G22",
            BD => "BD", L1 => "L1", L2 => "L2", L3 => "L3", L4 => "L4",
            M1 => "M1", M2 => "M2", M3 => "M3", MR => "MR",
            ThumbLeft => "Thumb left", ThumbDown => "Thumb down", StickPress => "Stick press",
            StickUp => "Stick up", StickDown => "Stick down",
            StickLeft => "Stick left", StickRight => "Stick right",
            StickUpLeft => "Stick up left", StickUpRight => "Stick up right",
            StickDownLeft => "Stick down left", StickDownRight => "Stick down right",
        }
    }

    /// Identifier used in scripts, e.g. `"G5"`, `"THUMB_LEFT"`.
    pub fn script_name(self) -> &'static str {
        match self {
            ThumbLeft => "THUMB_LEFT", ThumbDown => "THUMB_DOWN", StickPress => "STICK_PRESS",
            StickUp => "STICK_UP", StickDown => "STICK_DOWN", StickLeft => "STICK_LEFT",
            StickRight => "STICK_RIGHT",
            StickUpLeft => "STICK_UP_LEFT", StickUpRight => "STICK_UP_RIGHT",
            StickDownLeft => "STICK_DOWN_LEFT", StickDownRight => "STICK_DOWN_RIGHT",
            k => k.name(),
        }
    }

    pub fn from_script_name(s: &str) -> Option<G13Key> {
        let s = s.trim().to_ascii_uppercase().replace(' ', "_");
        ALL_KEYS.iter().copied().find(|k| k.script_name().eq_ignore_ascii_case(&s))
    }

    /// M1–M3 select the active bank; they are not remappable.
    pub fn bank_index(self) -> Option<usize> {
        match self {
            M1 => Some(0),
            M2 => Some(1),
            M3 => Some(2),
            _ => None,
        }
    }

    pub fn is_stick_direction(self) -> bool {
        matches!(self, StickUp | StickDown | StickLeft | StickRight) || self.neighbours().is_some()
    }

    /// For a stick diagonal, the two directions beside it.
    pub fn neighbours(self) -> Option<[G13Key; 2]> {
        Some(match self {
            StickUpLeft => [StickUp, StickLeft],
            StickUpRight => [StickUp, StickRight],
            StickDownLeft => [StickDown, StickLeft],
            StickDownRight => [StickDown, StickRight],
            _ => return None,
        })
    }
}

impl fmt::Display for G13Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Button bit layout of input report 1, bytes 3..=7 (bit 0 of byte 3 first).
const BIT_KEYS: [Option<G13Key>; 40] = [
    Some(G1), Some(G2), Some(G3), Some(G4), Some(G5), Some(G6), Some(G7), Some(G8),
    Some(G9), Some(G10), Some(G11), Some(G12), Some(G13), Some(G14), Some(G15), Some(G16),
    Some(G17), Some(G18), Some(G19), Some(G20), Some(G21), Some(G22), None, None,
    Some(BD), Some(L1), Some(L2), Some(L3), Some(L4), Some(M1), Some(M2), Some(M3),
    Some(MR), Some(ThumbLeft), Some(ThumbDown), Some(StickPress), None, None, None, None,
];

/// A decoded input report.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InputState {
    pub buttons: Vec<G13Key>,
    pub stick_x: u8,
    pub stick_y: u8,
    /// Raw button bits (bytes 3..=7), for diagnostics.
    pub raw_bits: u64,
}

/// Decode an input report as returned by hidapi (`[0x01, x, y, b3, b4, b5, b6, b7]`).
pub fn decode_report(data: &[u8]) -> Option<InputState> {
    if data.len() < 8 || data[0] != 0x01 {
        return None;
    }
    let mut bits = 0u64;
    for (i, b) in data[3..8].iter().enumerate() {
        bits |= (*b as u64) << (8 * i);
    }
    let buttons = BIT_KEYS
        .iter()
        .enumerate()
        .filter_map(|(i, k)| k.filter(|_| bits >> i & 1 == 1))
        .collect();
    Some(InputState { buttons, stick_x: data[1], stick_y: data[2], raw_bits: bits })
}

/// How far the stick is pushed: x and y from -1 to 1 (right and up positive), 0 inside the
/// deadzone and rising smoothly from its edge.
pub fn deflection(x: u8, y: u8, center: (u8, u8), deadzone: u8) -> (f32, f32) {
    // Real sticks don't quite reach the end of their range.
    const FULL: f32 = 105.0;
    let (dx, dy) = (x as f32 - center.0 as f32, center.1 as f32 - y as f32);
    let (dist, dead) = (dx.hypot(dy), deadzone as f32);
    if dist <= dead {
        return (0.0, 0.0);
    }
    let push = ((dist - dead) / (FULL - dead).max(1.0)).min(1.0);
    (dx / dist * push, dy / dist * push)
}

/// The stick in button mode: one button at a time, the one nearest the stick, outside a
/// round deadzone.
#[derive(Clone, Debug, Default)]
pub struct StickTracker {
    center: Option<(i32, i32)>,
    pressed: Option<G13Key>,
}

impl StickTracker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The resting position sampled from the first report.
    pub fn center(&self) -> Option<(u8, u8)> {
        self.center.map(|(x, y)| (x as u8, y as u8))
    }

    /// The button this sample presses, of four, or with `eight` also the diagonals. It only
    /// changes once another is clearly nearer, so the edges between them don't flicker.
    pub fn update(&mut self, x: u8, y: u8, deadzone: u8, eight: bool) -> Option<G13Key> {
        // Clockwise from up, 45° apart.
        const AROUND: [G13Key; 8] = [StickUp, StickUpRight, StickRight, StickDownRight, StickDown, StickDownLeft, StickLeft, StickUpLeft];
        const MARGIN: f32 = 6.0;
        let (cx, cy) = *self.center.get_or_insert((x as i32, y as i32));
        let (dx, dy) = ((x as i32 - cx) as f32, (y as i32 - cy) as f32);
        let press = deadzone as f32;
        let edge = if self.pressed.is_some() { press * 0.75 } else { press };
        if dx.hypot(dy) <= edge {
            self.pressed = None;
            return None;
        }
        let angle = dx.atan2(-dy).to_degrees();
        let step = if eight { 45.0 } else { 90.0 };
        let old = self.pressed.and_then(|k| AROUND.iter().position(|a| *a == k)).filter(|i| eight || i % 2 == 0);
        let away = old.map(|i| ((angle - i as f32 * 45.0 + 180.0).rem_euclid(360.0) - 180.0).abs());
        if away.is_none_or(|a| a > step / 2.0 + MARGIN) {
            let nearest = (angle / step).round() * step / 45.0;
            self.pressed = Some(AROUND[(nearest as i32).rem_euclid(8) as usize]);
        }
        self.pressed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_buttons_seen_on_hardware() {
        // G3+G4+G5 held, status bit (byte5 bit7) set, as captured from a real G13.
        let s = decode_report(&[1, 0x85, 0x88, 0x1c, 0, 0x80, 0, 0x00]).unwrap();
        assert_eq!(s.buttons, vec![G3, G4, G5]);
        // Thumb-left button (byte7 bit1) with the toggling status bit (bit7).
        let s = decode_report(&[1, 0x84, 0x8d, 0, 0, 0x80, 0, 0x82]).unwrap();
        assert_eq!(s.buttons, vec![ThumbLeft]);
        let s = decode_report(&[1, 0x84, 0x8d, 0, 0, 0x80, 0, 0x04]).unwrap();
        assert_eq!(s.buttons, vec![ThumbDown]);
    }

    #[test]
    fn deflection_is_smooth_and_full_at_the_end() {
        let c = (128, 128);
        assert_eq!(deflection(130, 135, c, 12), (0.0, 0.0));
        assert_eq!(deflection(255, 128, c, 12), (1.0, 0.0));
        assert_eq!(deflection(128, 0, c, 12), (0.0, 1.0)); // up
        let half = deflection(188, 128, c, 12).0;
        assert!((0.4..0.6).contains(&half), "{half}");
        assert!(deflection(141, 128, c, 12).0 < 0.05); // no jump at the deadzone's edge
        let (x, y) = deflection(255, 255, c, 12);
        assert!((x.hypot(y) - 1.0).abs() < 1e-3 && y < 0.0);
    }

    #[test]
    fn four_sections_press_the_nearest_of_four() {
        let mut t = StickTracker::default();
        assert_eq!(t.update(132, 141, 50, false), None);
        // A diagonal leaning right gives Right only.
        assert_eq!(t.update(190, 100, 50, false), Some(StickRight));
        // Just past 45° keeps Right until Up is clearly nearer.
        assert_eq!(t.update(175, 95, 50, false), Some(StickRight));
        assert_eq!(t.update(160, 70, 50, false), Some(StickUp));
        assert_eq!(t.update(132, 141, 50, false), None);
        assert_eq!(t.update(130, 220, 50, false), Some(StickDown));
        assert_eq!(t.update(40, 141, 50, false), Some(StickLeft));
    }

    #[test]
    fn eight_sections_have_their_own_diagonals() {
        let mut t = StickTracker::default();
        t.update(128, 128, 50, true);
        for (x, y, key) in [(128, 20, StickUp), (210, 46, StickUpRight), (230, 128, StickRight), (210, 210, StickDownRight),
                            (128, 230, StickDown), (46, 210, StickDownLeft), (20, 128, StickLeft), (46, 46, StickUpLeft)] {
            assert_eq!(t.update(x, y, 50, true), Some(key));
        }
        // Back to four: a held diagonal becomes a plain direction.
        assert!(matches!(t.update(46, 46, 50, false), Some(StickUp | StickLeft)));
    }

    #[test]
    fn stick_deadzone_is_round_and_releases_later() {
        let mut t = StickTracker::default();
        assert_eq!(t.update(132, 141, 50, false), None);
        assert_eq!(t.update(200, 141, 50, false), Some(StickRight));
        assert_eq!(t.update(172, 141, 50, false), Some(StickRight)); // inside the release band
        assert_eq!(t.update(150, 141, 50, false), None);
        assert_eq!(t.update(167, 176, 50, true), None); // 49.5 away
        assert_eq!(t.update(172, 181, 50, true), Some(StickDownRight)); // 56 away
    }

    #[test]
    fn script_names_round_trip() {
        for k in ALL_KEYS {
            assert_eq!(G13Key::from_script_name(k.script_name()), Some(k));
        }
    }
}
