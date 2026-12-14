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
}

use G13Key::*;

pub const ALL_KEYS: [G13Key; 38] = [
    G1, G2, G3, G4, G5, G6, G7, G8, G9, G10, G11, G12, G13, G14, G15, G16, G17, G18, G19, G20,
    G21, G22, BD, L1, L2, L3, L4, M1, M2, M3, MR, ThumbLeft, ThumbDown, StickPress, StickUp,
    StickDown, StickLeft, StickRight,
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
        }
    }

    /// Identifier used in scripts, e.g. `"G5"`, `"THUMB_LEFT"`.
    pub fn script_name(self) -> &'static str {
        match self {
            ThumbLeft => "THUMB_LEFT", ThumbDown => "THUMB_DOWN", StickPress => "STICK_PRESS",
            StickUp => "STICK_UP", StickDown => "STICK_DOWN", StickLeft => "STICK_LEFT",
            StickRight => "STICK_RIGHT",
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
        matches!(self, StickUp | StickDown | StickLeft | StickRight)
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

/// Turns stick X/Y into four direction "keys" with a round deadzone and hysteresis.
/// Outside the deadzone circle the stick counts in eight directions (diagonals press two).
#[derive(Clone, Debug, Default)]
pub struct StickTracker {
    center: Option<(i32, i32)>,
    outside: bool,
    /// Button mode: the one direction currently on.
    single: Option<G13Key>,
}

impl StickTracker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The resting position sampled from the first report.
    pub fn center(&self) -> Option<(u8, u8)> {
        self.center.map(|(x, y)| (x as u8, y as u8))
    }

    /// Returns the set of active directions for this sample. With `one_dir`, at most
    /// one: the direction nearest the stick, which only hands over to a neighbour
    /// once that one is clearly nearer (so the corners don't flicker).
    pub fn update(&mut self, x: u8, y: u8, deadzone: u8, one_dir: bool) -> Vec<G13Key> {
        let (cx, cy) = *self.center.get_or_insert((x as i32, y as i32));
        let (dx, dy) = (x as i32 - cx, y as i32 - cy);
        let dist = ((dx * dx + dy * dy) as f32).sqrt();
        let press = deadzone as f32;
        if self.outside {
            self.outside = dist >= press * 0.75;
        } else {
            self.outside = dist > press;
        }
        if !self.outside {
            self.single = None;
            return Vec::new();
        }
        let dirs = [(StickUp, -dy), (StickDown, dy), (StickLeft, -dx), (StickRight, dx)];
        if one_dir {
            let comp = |k: G13Key| dirs.iter().find(|(d, _)| *d == k).map_or(0, |(_, v)| *v) as f32;
            let (best, best_v) = dirs.iter().map(|(k, v)| (*k, *v as f32)).fold((StickUp, f32::MIN), |a, b| if b.1 > a.1 { b } else { a });
            let keep = self.single.filter(|k| comp(*k) > 0.0 && comp(*k) >= best_v * 0.8);
            let k = keep.unwrap_or(best);
            self.single = Some(k);
            return vec![k];
        }
        self.single = None;
        // A direction counts within 67.5° of its axis: 8 equal sectors.
        let min = dist * 0.3827; // sin(22.5°)
        dirs
            .into_iter()
            .filter(|(_, v)| *v as f32 > min)
            .map(|(k, _)| k)
            .collect()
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
    fn stick_button_mode() {
        let mut t = StickTracker::default();
        assert!(t.update(132, 141, 50, true).is_empty());
        // A diagonal leaning right gives Right only.
        assert_eq!(t.update(190, 100, 50, true), vec![StickRight]);
        // Swinging past 45° up keeps Right until Up is clearly nearer.
        assert_eq!(t.update(175, 95, 50, true), vec![StickRight]);
        assert_eq!(t.update(160, 70, 50, true), vec![StickUp]);
        // Back to centre and straight down.
        assert!(t.update(132, 141, 50, true).is_empty());
        assert_eq!(t.update(130, 220, 50, true), vec![StickDown]);
    }

    #[test]
    fn stick_hysteresis() {
        let mut t = StickTracker::default();
        assert!(t.update(132, 141, 50, false).is_empty());
        assert_eq!(t.update(200, 141, 50, false), vec![StickRight]);
        assert_eq!(t.update(170, 141, 50, false), vec![StickRight]); // inside release band
        assert!(t.update(150, 141, 50, false).is_empty());
        assert_eq!(t.update(132, 60, 50, false), vec![StickUp]);
        // Round deadzone: 40,40 off centre is 56 away, so it counts (a square one wouldn't), as a diagonal.
        assert!(t.update(132, 141, 50, false).is_empty());
        assert_eq!(t.update(172, 101, 50, false), vec![StickUp, StickRight]);
        // 35,35 is 49.5 away: still inside.
        t.update(132, 141, 50, false);
        assert!(t.update(167, 176, 50, false).is_empty());
        // Slightly off-axis still counts as one direction.
        assert_eq!(t.update(200, 150, 50, false), vec![StickRight]);
    }

    #[test]
    fn script_names_round_trip() {
        for k in ALL_KEYS {
            assert_eq!(G13Key::from_script_name(k.script_name()), Some(k));
        }
    }
}
