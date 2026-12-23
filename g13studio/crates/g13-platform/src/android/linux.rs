//! Linux input codes for what mappings send. No system calls, so its tests run everywhere.

use g13_core::gamepad::{PadInput::{self, *}, PadKind, PadState};

pub const EV_SYN: u16 = 0;
pub const EV_KEY: u16 = 1;
pub const EV_REL: u16 = 2;
pub const EV_ABS: u16 = 3;
pub const REL_WHEEL: u16 = 8;
/// Left, right, middle, back and forward.
pub const MOUSE_BUTTONS: [u16; 5] = [0x110, 0x111, 0x112, 0x113, 0x114];

/// (type, code, value)
pub type Event = (u16, u16, i32);

/// The virtual input devices; the numbers are shared with the Java side.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Device { Keyboard = 0, Mouse = 1, Xbox360 = 2, DualShock4 = 3 }

impl Device {
    pub const ALL: [Device; 4] = [Device::Keyboard, Device::Mouse, Device::Xbox360, Device::DualShock4];
}

/// Linux key code of a virtual-key code.
pub fn key_code(vk: u16) -> Option<u16> {
    // Letters in alphabetical order; Linux numbers them by position.
    const LETTERS: [u16; 26] = [30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44];
    const NUMPAD: [u16; 10] = [82, 79, 80, 81, 75, 76, 77, 71, 72, 73];
    Some(match vk {
        0x41..=0x5A => LETTERS[(vk - 0x41) as usize],
        0x30 => 11,
        0x31..=0x39 => vk - 0x31 + 2,
        0x60..=0x69 => NUMPAD[(vk - 0x60) as usize],
        0x70..=0x79 => vk - 0x70 + 59,
        0x7A => 87, 0x7B => 88,
        0x7C..=0x87 => vk - 0x7C + 183,
        0x11 => 29, 0x10 => 42, 0x12 => 56, 0x5B => 125, 0xA3 => 97, 0xA1 => 54, 0xA5 => 100, 0x5C => 126,
        0x1B => 1, 0x09 => 15, 0x14 => 58, 0x20 => 57, 0x0D => 28, 0x08 => 14, 0x2D => 110, 0x2E => 111,
        0x24 => 102, 0x23 => 107, 0x21 => 104, 0x22 => 109, 0x26 => 103, 0x28 => 108, 0x25 => 105, 0x27 => 106,
        0x2C => 99, 0x91 => 70, 0x13 => 119, 0x5D => 127, 0x90 => 69,
        0x6A => 55, 0x6B => 78, 0x6D => 74, 0x6E => 83, 0x6F => 98,
        0xBA => 39, 0xBB => 13, 0xBC => 51, 0xBD => 12, 0xBE => 52, 0xBF => 53, 0xC0 => 41,
        0xDB => 26, 0xDC => 43, 0xDD => 27, 0xDE => 40, 0xE2 => 86,
        0xB3 => 164, 0xB0 => 163, 0xB1 => 165, 0xB2 => 166, 0xAF => 115, 0xAE => 114, 0xAD => 113,
        _ => return None,
    })
}

/// The key that types a character, and whether it needs Shift. Android gives a virtual
/// keyboard the US layout.
pub fn char_key(c: char) -> Option<(u16, bool)> {
    const PLAIN: &str = " ;=,-./`[\\]'0123456789";
    const SHIFTED: &str = " :+<_>?~{|}\")!@#$%^&*(";
    const VKS: [u16; 22] = [0x20, 0xBA, 0xBB, 0xBC, 0xBD, 0xBE, 0xBF, 0xC0, 0xDB, 0xDC, 0xDD, 0xDE,
                            0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39];
    let (vk, shift) = if c.is_ascii_alphabetic() {
        (c.to_ascii_uppercase() as u16, c.is_ascii_uppercase())
    } else if let Some(i) = PLAIN.find(c) {
        (VKS[i], false)
    } else {
        (VKS[SHIFTED.find(c)?], true)
    };
    Some((key_code(vk)?, shift))
}

/// Codes of the gamepad's buttons, as Android's key layout for that gamepad expects them.
pub fn pad_buttons(kind: PadKind) -> &'static [(PadInput, u16)] {
    match kind {
        PadKind::Xbox360 => &[
            (A, 0x130), (B, 0x131), (X, 0x133), (Y, 0x134), (LeftBumper, 0x136), (RightBumper, 0x137),
            (Back, 0x13A), (Start, 0x13B), (Guide, 0x13C), (LeftStickPress, 0x13D), (RightStickPress, 0x13E),
        ],
        PadKind::DualShock4 => &[
            (X, 0x130), (A, 0x131), (B, 0x132), (Y, 0x133), (LeftBumper, 0x134), (RightBumper, 0x135),
            (LeftTrigger, 0x136), (RightTrigger, 0x137), (Back, 0x138), (Start, 0x139),
            (LeftStickPress, 0x13A), (RightStickPress, 0x13B), (Guide, 0x13C),
        ],
    }
}

/// The gamepad's axes as (code, lowest, highest, value in this state).
pub fn pad_axes(kind: PadKind, s: PadState) -> [(u16, i32, i32, i32); 8] {
    let ((lx, ly), (rx, ry), (hx, hy)) = (s.left_stick(), s.right_stick(), s.dpad());
    let trigger = |i| if s.is_down(i) { 255 } else { 0 };
    let (lt, rt) = (trigger(LeftTrigger), trigger(RightTrigger));
    // Up is negative.
    match kind {
        PadKind::Xbox360 => {
            let stick = |code, v: f32| (code, -32768, 32767, (v * 32767.0).round() as i32);
            [stick(0, lx), stick(1, -ly), stick(3, rx), stick(4, -ry),
             (2, 0, 255, lt), (5, 0, 255, rt), (0x10, -1, 1, hx), (0x11, -1, 1, hy)]
        }
        PadKind::DualShock4 => {
            let stick = |code, v: f32| (code, 0, 255, (v * 127.5 + 127.5).round() as i32);
            [stick(0, lx), stick(1, -ly), stick(2, rx), stick(5, -ry),
             (3, 0, 255, lt), (4, 0, 255, rt), (0x10, -1, 1, hx), (0x11, -1, 1, hy)]
        }
    }
}

/// The gamepad's whole state; the system ignores what hasn't changed.
pub fn pad_events(kind: PadKind, s: PadState) -> Vec<Event> {
    pad_buttons(kind).iter().map(|(i, code)| (EV_KEY, *code, s.is_down(*i) as i32))
        .chain(pad_axes(kind, s).iter().map(|(code, _, _, v)| (EV_ABS, *code, *v)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use g13_core::keycodes::KEYS;
    use g13_core::model::MediaCommand;

    #[test]
    fn every_key_has_its_own_code() {
        let mut codes: Vec<u16> = KEYS.iter().map(|k| k.1).chain(MediaCommand::ALL.iter().map(|m| m.vk()))
            .map(|vk| key_code(vk).unwrap_or_else(|| panic!("{vk:#x}"))).collect();
        let n = codes.len();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), n);
    }

    #[test]
    fn every_ascii_character_can_be_typed() {
        for c in ' '..='~' {
            assert!(char_key(c).is_some(), "{c}");
        }
        assert_eq!(char_key('a'), Some((30, false)));
        assert_eq!(char_key('Q'), Some((16, true)));
        assert_eq!(char_key('!'), Some((2, true)));
        assert_eq!(char_key('?'), Some((53, true)));
        assert_eq!(char_key(')'), Some((11, true)));
        assert_eq!(char_key('"'), Some((40, true)));
        assert_eq!(char_key('ñ'), None);
    }

    #[test]
    fn gamepad_state_becomes_events() {
        let mut s = PadState::default();
        for i in [LeftStickUp, LeftStickRight, A, LeftTrigger, DpadUp] {
            s.set(i, true);
        }
        let e = pad_events(PadKind::Xbox360, s);
        for want in [(EV_ABS, 0, 23170), (EV_ABS, 1, -23170), (EV_KEY, 0x130, 1), (EV_ABS, 2, 255), (EV_ABS, 0x11, -1), (EV_KEY, 0x131, 0)] {
            assert!(e.contains(&want), "{want:?} not in {e:?}");
        }
        let rest = pad_events(PadKind::DualShock4, PadState::default());
        assert!(rest.contains(&(EV_ABS, 0, 128)) && rest.contains(&(EV_ABS, 3, 0)));
    }
}
