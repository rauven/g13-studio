//! Which Mac key code to send for each of our (Windows-style) key codes. No system
//! calls, so it's tested on every platform; `keyboard.rs` feeds it the real layout.

use std::collections::HashMap;

/// Keys whose Mac code depends on the layout: (our code, Mac code of that key on a US
/// keyboard, PC scan code of the same position).
const LAYOUT_KEYS: &[(u16, u16, u16)] = &[
    (0x41, 0x00, 0x1E), (0x42, 0x0B, 0x30), (0x43, 0x08, 0x2E), (0x44, 0x02, 0x20), // A B C D
    (0x45, 0x0E, 0x12), (0x46, 0x03, 0x21), (0x47, 0x05, 0x22), (0x48, 0x04, 0x23), // E F G H
    (0x49, 0x22, 0x17), (0x4A, 0x26, 0x24), (0x4B, 0x28, 0x25), (0x4C, 0x25, 0x26), // I J K L
    (0x4D, 0x2E, 0x32), (0x4E, 0x2D, 0x31), (0x4F, 0x1F, 0x18), (0x50, 0x23, 0x19), // M N O P
    (0x51, 0x0C, 0x10), (0x52, 0x0F, 0x13), (0x53, 0x01, 0x1F), (0x54, 0x11, 0x14), // Q R S T
    (0x55, 0x20, 0x16), (0x56, 0x09, 0x2F), (0x57, 0x0D, 0x11), (0x58, 0x07, 0x2D), // U V W X
    (0x59, 0x10, 0x15), (0x5A, 0x06, 0x2C),                                         // Y Z
    (0xBA, 0x29, 0x27), (0xBB, 0x18, 0x0D), (0xBC, 0x2B, 0x33), (0xBD, 0x1B, 0x0C), // ; = , -
    (0xBE, 0x2F, 0x34), (0xBF, 0x2C, 0x35), (0xDB, 0x21, 0x1A), (0xDC, 0x2A, 0x2B), // . / [ \
    (0xDD, 0x1E, 0x1B), (0xDE, 0x27, 0x28),                                         // ] '
];

/// Digit row: (our code, Mac code, PC scan code).
const DIGITS: &[(u16, u16, u16)] = &[
    (0x31, 0x12, 0x02), (0x32, 0x13, 0x03), (0x33, 0x14, 0x04), (0x34, 0x15, 0x05), (0x35, 0x17, 0x06),
    (0x36, 0x16, 0x07), (0x37, 0x1A, 0x08), (0x38, 0x1C, 0x09), (0x39, 0x19, 0x0A), (0x30, 0x1D, 0x0B),
];

/// The two keys that swap codes between US-shaped and ISO keyboards.
const LEFT_OF_1: (u16, u16) = (0xC0, 0x29);
const LEFT_OF_Z: (u16, u16) = (0xE2, 0x56);
const CODE_GRAVE: u16 = 0x32;
const CODE_SECTION: u16 = 0x0A;

/// Keys that are the same on every layout.
fn fixed_code(vk: u16) -> Option<u16> {
    Some(match vk {
        0x11 => 0x3B, 0xA3 => 0x3E, // Ctrl
        0x10 => 0x38, 0xA1 => 0x3C, // Shift
        0x12 => 0x3A, 0xA5 => 0x3D, // Alt = Option
        0x5B => 0x37, 0x5C => 0x36, // Win = Cmd
        0x1B => 0x35, 0x09 => 0x30, 0x20 => 0x31, 0x0D => 0x24, 0x08 => 0x33,
        0x2D => 0x72, 0x2E => 0x75, // Insert = Help, Delete = forward delete
        0x24 => 0x73, 0x23 => 0x77, 0x21 => 0x74, 0x22 => 0x79,
        0x25 => 0x7B, 0x27 => 0x7C, 0x28 => 0x7D, 0x26 => 0x7E,
        0x5D => 0x6E,
        // A PC keyboard's Print Screen, Scroll Lock and Pause are F13-F15 on a Mac.
        0x2C => 0x69, 0x91 => 0x6B, 0x13 => 0x71,
        0x90 => 0x47, // Num Lock = Clear
        0x60 => 0x52, 0x61 => 0x53, 0x62 => 0x54, 0x63 => 0x55, 0x64 => 0x56,
        0x65 => 0x57, 0x66 => 0x58, 0x67 => 0x59, 0x68 => 0x5B, 0x69 => 0x5C,
        0x6A => 0x43, 0x6B => 0x45, 0x6D => 0x4E, 0x6E => 0x41, 0x6F => 0x4B,
        0x70 => 0x7A, 0x71 => 0x78, 0x72 => 0x63, 0x73 => 0x76, 0x74 => 0x60, 0x75 => 0x61,
        0x76 => 0x62, 0x77 => 0x64, 0x78 => 0x65, 0x79 => 0x6D, 0x7A => 0x67, 0x7B => 0x6F,
        0x7C => 0x69, 0x7D => 0x6B, 0x7E => 0x71, 0x7F => 0x6A,
        0x80 => 0x40, 0x81 => 0x4F, 0x82 => 0x50, 0x83 => 0x5A,
        // F21-F24 don't exist on a Mac, and a sent Caps Lock doesn't toggle it.
        _ => return DIGITS.iter().find(|d| d.0 == vk).map(|d| d.1),
    })
}

pub struct KeyMap {
    codes: HashMap<u16, u16>,
}

impl KeyMap {
    /// Work out the map for a layout. `char_at` gives the character a Mac key code types;
    /// `iso` is whether the keyboard has the extra key left of Z.
    ///
    /// Letters go to whichever key types them (as on Windows: "A" is the key that types
    /// A, also on AZERTY). Punctuation keeps its US position unless a letter took it,
    /// then gets a position the letters left free, so every key stays reachable.
    pub fn new(iso: bool, char_at: impl Fn(u16) -> Option<char>) -> KeyMap {
        let mut codes: HashMap<u16, u16> = HashMap::new();
        let mut free: Vec<u16> = LAYOUT_KEYS.iter().map(|k| k.1).collect();
        for (vk, _, _) in LAYOUT_KEYS.iter().filter(|k| k.0 <= 0x5A) {
            let letter = *vk as u8 as char;
            if let Some(i) = free.iter().position(|c| char_at(*c).is_some_and(|x| x.eq_ignore_ascii_case(&letter))) {
                codes.insert(*vk, free.remove(i));
            }
        }
        for (vk, code, _) in LAYOUT_KEYS {
            if !codes.contains_key(vk) {
                if let Some(i) = free.iter().position(|c| c == code) {
                    codes.insert(*vk, free.remove(i));
                }
            }
        }
        for (vk, _, _) in LAYOUT_KEYS {
            if !codes.contains_key(vk) {
                codes.insert(*vk, free.remove(0));
            }
        }
        let (one, z) = if iso { (CODE_SECTION, CODE_GRAVE) } else { (CODE_GRAVE, CODE_SECTION) };
        codes.insert(LEFT_OF_1.0, one);
        codes.insert(LEFT_OF_Z.0, z);
        KeyMap { codes }
    }

    pub fn us() -> KeyMap {
        KeyMap::new(false, |_| None)
    }

    /// The Mac key code to send for one of our key codes.
    pub fn code(&self, vk: u16) -> Option<u16> {
        self.codes.get(&vk).copied().or_else(|| fixed_code(vk))
    }

    /// Our key code for a key position given as a PC scan code.
    pub fn vk_for_scancode(&self, sc: u16) -> Option<u16> {
        // The UI names the key with Mac code 0x32 "backtick" (0x29) wherever it sits.
        let code = if sc == LEFT_OF_1.1 {
            CODE_GRAVE
        } else {
            LAYOUT_KEYS.iter().chain(DIGITS).find(|k| k.2 == sc)?.1
        };
        self.codes.iter().find(|(_, c)| **c == code).map(|(vk, _)| *vk)
            .or_else(|| DIGITS.iter().find(|d| d.1 == code).map(|d| d.0))
    }
}

/// Event flags of a modifier key: the general bit and the left/right-specific one.
pub fn modifier_flags(vk: u16) -> Option<u64> {
    Some(match vk {
        0x10 => 0x2_0000 | 0x02,
        0xA1 => 0x2_0000 | 0x04,
        0x11 => 0x4_0000 | 0x01,
        0xA3 => 0x4_0000 | 0x2000,
        0x12 => 0x8_0000 | 0x20,
        0xA5 => 0x8_0000 | 0x40,
        0x5B => 0x10_0000 | 0x08,
        0x5C => 0x10_0000 | 0x10,
        _ => return None,
    })
}

/// Every modifier bit, plus Caps Lock.
pub const MODIFIER_MASK: u64 = 0x1F_0000 | 0x207F;

/// Flags a real keyboard sets on function, navigation and keypad keys. System shortcuts
/// such as Ctrl+arrow aren't recognised without them.
pub fn key_flags(vk: u16) -> u64 {
    const KEYPAD: u64 = 0x20_0000;
    const FN: u64 = 0x80_0000;
    match vk {
        0x25..=0x28 => KEYPAD | FN,
        0x21..=0x24 | 0x2C..=0x2E | 0x70..=0x83 | 0x91 | 0x13 => FN,
        0x60..=0x6F | 0x90 => KEYPAD,
        _ => 0,
    }
}

/// The app a program file belongs to ("/Applications/X.app" for
/// "/Applications/X.app/Contents/MacOS/X"), else the path itself.
pub fn program_path(path: &str) -> String {
    let path = path.rfind(".app/Contents/MacOS/").map_or(path, |i| &path[..i + 4]);
    let path = path.strip_suffix('/').unwrap_or(path);
    // Safari really lives on a separate system volume; use the path the Finder shows.
    match path.find("/Cryptexes/App/System/Applications/") {
        Some(i) => path[i + "/Cryptexes/App/System".len()..].to_string(),
        None => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use g13_core::keycodes::KEYS;
    use std::collections::HashSet;

    /// A layout given as what differs from US: (position's US character, typed character).
    fn layout(changes: &'static [(char, char)]) -> impl Fn(u16) -> Option<char> {
        move |code| {
            let us = LAYOUT_KEYS.iter().find(|k| k.1 == code)?.0;
            let us = match us {
                0xBA => ';', 0xBB => '=', 0xBC => ',', 0xBD => '-', 0xBE => '.', 0xBF => '/',
                0xDB => '[', 0xDC => '\\', 0xDD => ']', 0xDE => '\'',
                v => (v as u8 as char).to_ascii_lowercase(),
            };
            Some(changes.iter().find(|c| c.0 == us).map_or(us, |c| c.1))
        }
    }

    const AZERTY: &[(char, char)] =
        &[('q', 'a'), ('a', 'q'), ('w', 'z'), ('z', 'w'), (';', 'm'), ('m', ','), (',', ';'), ('.', ':'), ('/', '=')];
    const PORTUGUESE: &[(char, char)] = &[(';', 'ç'), ('\'', 'º'), ('[', '+'), (']', '´')];

    #[test]
    fn every_key_but_a_few_can_be_sent() {
        let missing: Vec<&str> = KEYS.iter().filter(|k| KeyMap::us().code(k.1).is_none()).map(|k| k.0).collect();
        assert_eq!(missing, ["F21", "F22", "F23", "F24", "Caps Lock"]);
    }

    #[test]
    fn codes_are_unique_on_every_layout() {
        for (iso, changes) in [(false, &[][..]), (true, AZERTY), (true, PORTUGUESE)] {
            let map = KeyMap::new(iso, layout(changes));
            // F13-F15 are shared with Print Screen, Scroll Lock and Pause on purpose.
            let codes: Vec<u16> = KEYS.iter().filter(|k| !matches!(k.1, 0x2C | 0x91 | 0x13))
                .filter_map(|k| map.code(k.1)).collect();
            assert_eq!(codes.len(), codes.iter().collect::<HashSet<_>>().len());
        }
    }

    #[test]
    fn letters_follow_the_layout_and_punctuation_the_position() {
        let us = KeyMap::us();
        assert_eq!(us.code(0x41), Some(0x00));
        assert_eq!(us.code(0xC0), Some(0x32));
        let fr = KeyMap::new(true, layout(AZERTY));
        assert_eq!(fr.code(0x41), Some(0x0C), "A is where Q is on a US keyboard");
        assert_eq!(fr.code(0x4D), Some(0x29), "M is where ; is");
        assert_eq!(fr.code(0xBA), Some(0x2E), "; moves to the free key");
        let pt = KeyMap::new(true, layout(PORTUGUESE));
        assert_eq!(pt.code(0xBA), Some(0x29), "the ç key");
        assert_eq!(pt.code(0xC0), Some(0x0A));
        assert_eq!(pt.code(0xE2), Some(0x32));
    }

    #[test]
    fn recording_then_sending_hits_the_same_key() {
        for (iso, changes) in [(false, &[][..]), (true, AZERTY), (true, PORTUGUESE)] {
            let map = KeyMap::new(iso, layout(changes));
            for (_, code, sc) in LAYOUT_KEYS.iter().chain(DIGITS) {
                assert_eq!(map.vk_for_scancode(*sc).and_then(|vk| map.code(vk)), Some(*code));
            }
            assert_eq!(map.vk_for_scancode(0x29).and_then(|vk| map.code(vk)), Some(0x32));
        }
    }

    #[test]
    fn modifiers_have_flags() {
        for (name, vk, _) in KEYS {
            assert_eq!(g13_core::keycodes::is_modifier(*vk), modifier_flags(*vk).is_some(), "{name}");
            assert_eq!(modifier_flags(*vk).unwrap_or(0) & !MODIFIER_MASK, 0);
        }
    }

    #[test]
    fn programs_are_named_by_their_app() {
        assert_eq!(program_path("/Applications/Notes.app/Contents/MacOS/Notes"), "/Applications/Notes.app");
        assert_eq!(program_path("/Applications/Notes.app/"), "/Applications/Notes.app");
        assert_eq!(program_path("/usr/bin/java"), "/usr/bin/java");
        assert_eq!(program_path("/A.app/Contents/Frameworks/B.app/Contents/MacOS/B"), "/A.app/Contents/Frameworks/B.app");
        assert_eq!(program_path("/System/Volumes/Preboot/Cryptexes/App/System/Applications/Safari.app/Contents/MacOS/Safari"),
                   "/Applications/Safari.app");
    }
}
