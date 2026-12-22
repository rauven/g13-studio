//! Output keyboard keys. Codes are Windows virtual-key codes, used as the
//! canonical code space; other platforms translate from these.

/// (display name, virtual-key code, extra aliases accepted when parsing)
pub const KEYS: &[(&str, u16, &[&str])] = &[
    ("Ctrl", 0x11, &["CONTROL", "LCTRL", "LCONTROL", "CTRL_L"]),
    ("Shift", 0x10, &["LSHIFT", "SHIFT_L"]),
    ("Alt", 0x12, &["LALT", "MENU", "LMENU", "ALT_L", "OPTION", "OPT"]),
    ("Win", 0x5B, &["LWIN", "WINDOWS", "SUPER", "META", "CMD", "COMMAND"]),
    ("Right Ctrl", 0xA3, &["RCTRL", "RCONTROL", "CTRL_R"]),
    ("Right Shift", 0xA1, &["RSHIFT", "SHIFT_R"]),
    ("Right Alt", 0xA5, &["RALT", "ALTGR", "RMENU", "ALT_R", "ROPTION"]),
    ("Right Win", 0x5C, &["RWIN", "RCMD"]),
    ("A", 0x41, &[]), ("B", 0x42, &[]), ("C", 0x43, &[]), ("D", 0x44, &[]),
    ("E", 0x45, &[]), ("F", 0x46, &[]), ("G", 0x47, &[]), ("H", 0x48, &[]),
    ("I", 0x49, &[]), ("J", 0x4A, &[]), ("K", 0x4B, &[]), ("L", 0x4C, &[]),
    ("M", 0x4D, &[]), ("N", 0x4E, &[]), ("O", 0x4F, &[]), ("P", 0x50, &[]),
    ("Q", 0x51, &[]), ("R", 0x52, &[]), ("S", 0x53, &[]), ("T", 0x54, &[]),
    ("U", 0x55, &[]), ("V", 0x56, &[]), ("W", 0x57, &[]), ("X", 0x58, &[]),
    ("Y", 0x59, &[]), ("Z", 0x5A, &[]),
    ("0", 0x30, &["ZERO"]), ("1", 0x31, &["ONE"]), ("2", 0x32, &["TWO"]),
    ("3", 0x33, &["THREE"]), ("4", 0x34, &["FOUR"]), ("5", 0x35, &["FIVE"]),
    ("6", 0x36, &["SIX"]), ("7", 0x37, &["SEVEN"]), ("8", 0x38, &["EIGHT"]),
    ("9", 0x39, &["NINE"]),
    ("F1", 0x70, &[]), ("F2", 0x71, &[]), ("F3", 0x72, &[]), ("F4", 0x73, &[]),
    ("F5", 0x74, &[]), ("F6", 0x75, &[]), ("F7", 0x76, &[]), ("F8", 0x77, &[]),
    ("F9", 0x78, &[]), ("F10", 0x79, &[]), ("F11", 0x7A, &[]), ("F12", 0x7B, &[]),
    ("F13", 0x7C, &[]), ("F14", 0x7D, &[]), ("F15", 0x7E, &[]), ("F16", 0x7F, &[]),
    ("F17", 0x80, &[]), ("F18", 0x81, &[]), ("F19", 0x82, &[]), ("F20", 0x83, &[]),
    ("F21", 0x84, &[]), ("F22", 0x85, &[]), ("F23", 0x86, &[]), ("F24", 0x87, &[]),
    ("Esc", 0x1B, &["ESCAPE"]),
    ("Tab", 0x09, &[]),
    ("Caps Lock", 0x14, &["CAPSLOCK", "CAPS", "CAPITAL"]),
    ("Space", 0x20, &["SPACEBAR"]),
    ("Enter", 0x0D, &["RETURN"]),
    ("Backspace", 0x08, &["BACK"]),
    ("Insert", 0x2D, &["INS"]),
    ("Delete", 0x2E, &["DEL"]),
    ("Home", 0x24, &[]),
    ("End", 0x23, &[]),
    ("Page Up", 0x21, &["PAGEUP", "PGUP", "PRIOR"]),
    ("Page Down", 0x22, &["PAGEDOWN", "PGDN", "NEXT"]),
    ("Up", 0x26, &["UPARROW", "ARROWUP", "UP_ARROW"]),
    ("Down", 0x28, &["DOWNARROW", "ARROWDOWN", "DOWN_ARROW"]),
    ("Left", 0x25, &["LEFTARROW", "ARROWLEFT", "LEFT_ARROW"]),
    ("Right", 0x27, &["RIGHTARROW", "ARROWRIGHT", "RIGHT_ARROW"]),
    ("Print Screen", 0x2C, &["PRINTSCREEN", "PRTSC", "SNAPSHOT"]),
    ("Scroll Lock", 0x91, &["SCROLLLOCK", "SCROLL"]),
    ("Pause", 0x13, &["BREAK"]),
    ("Menu", 0x5D, &["APPS", "APPLICATION", "CONTEXT"]),
    ("Num Lock", 0x90, &["NUMLOCK"]),
    ("Num 0", 0x60, &["NUMPAD0", "NUM0", "KP_0"]),
    ("Num 1", 0x61, &["NUMPAD1", "NUM1", "KP_1"]),
    ("Num 2", 0x62, &["NUMPAD2", "NUM2", "KP_2"]),
    ("Num 3", 0x63, &["NUMPAD3", "NUM3", "KP_3"]),
    ("Num 4", 0x64, &["NUMPAD4", "NUM4", "KP_4"]),
    ("Num 5", 0x65, &["NUMPAD5", "NUM5", "KP_5"]),
    ("Num 6", 0x66, &["NUMPAD6", "NUM6", "KP_6"]),
    ("Num 7", 0x67, &["NUMPAD7", "NUM7", "KP_7"]),
    ("Num 8", 0x68, &["NUMPAD8", "NUM8", "KP_8"]),
    ("Num 9", 0x69, &["NUMPAD9", "NUM9", "KP_9"]),
    ("Num *", 0x6A, &["MULTIPLY", "NUMPADMULTIPLY", "NUMPAD_MULTIPLY"]),
    ("Num +", 0x6B, &["ADD", "NUMPADPLUS", "NUMPAD_ADD"]),
    ("Num -", 0x6D, &["SUBTRACT", "NUMPADMINUS", "NUMPAD_SUBTRACT"]),
    ("Num .", 0x6E, &["DECIMAL", "NUMPADPERIOD", "NUMPAD_DECIMAL"]),
    ("Num /", 0x6F, &["DIVIDE", "NUMPADSLASH", "NUMPAD_DIVIDE"]),
    // Punctuation keys are named by their position on a US layout; on other
    // layouts they type whatever the OS layout puts on that physical key.
    ("; (OEM 1)", 0xBA, &["SEMICOLON", "OEM_1"]),
    ("= (OEM +)", 0xBB, &["EQUALS", "EQUAL", "PLUS", "OEM_PLUS"]),
    (", (OEM ,)", 0xBC, &["COMMA", "OEM_COMMA"]),
    ("- (OEM -)", 0xBD, &["MINUS", "DASH", "HYPHEN", "OEM_MINUS"]),
    (". (OEM .)", 0xBE, &["PERIOD", "DOT", "OEM_PERIOD"]),
    ("/ (OEM 2)", 0xBF, &["SLASH", "FORWARDSLASH", "OEM_2"]),
    ("` (OEM 3)", 0xC0, &["GRAVE", "TILDE", "BACKTICK", "OEM_3"]),
    ("[ (OEM 4)", 0xDB, &["LEFTBRACKET", "LBRACKET", "OPENBRACKET", "OEM_4"]),
    ("\\ (OEM 5)", 0xDC, &["BACKSLASH", "OEM_5"]),
    ("] (OEM 6)", 0xDD, &["RIGHTBRACKET", "RBRACKET", "CLOSEBRACKET", "OEM_6"]),
    ("' (OEM 7)", 0xDE, &["QUOTE", "APOSTROPHE", "OEM_7"]),
    ("< > (OEM 102)", 0xE2, &["OEM_102", "INTLBACKSLASH"]),
];

fn norm(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase()
}

/// Look up a key by display name or alias (case and spaces ignored).
pub fn vk_from_name(name: &str) -> Option<u16> {
    let n = norm(name);
    KEYS.iter()
        .find(|(disp, _, aliases)| norm(disp) == n || aliases.iter().any(|a| norm(a) == n))
        .map(|(_, vk, _)| *vk)
}

/// Display name for a virtual-key code.
pub fn name_from_vk(vk: u16) -> Option<&'static str> {
    KEYS.iter().find(|(_, v, _)| *v == vk).map(|(n, _, _)| *n)
}

/// Canonical display name for any accepted spelling.
pub fn canonical_name(name: &str) -> Option<&'static str> {
    vk_from_name(name).and_then(name_from_vk)
}

/// Punctuation keys whose printed character depends on the keyboard layout.
pub fn is_layout_key(vk: u16) -> bool {
    matches!(vk, 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2)
}

static LAYOUT_LABEL: std::sync::OnceLock<fn(u16) -> Option<String>> = std::sync::OnceLock::new();

/// Set how to ask the system what the current keyboard layout prints for a key.
pub fn set_layout_labels(f: fn(u16) -> Option<String>) {
    let _ = LAYOUT_LABEL.set(f);
}

/// What a Mac keyboard calls a key, where that differs from a PC keyboard.
fn mac_name(vk: u16) -> Option<&'static str> {
    Some(match vk {
        0x5B => "Cmd",
        0x5C => "Right Cmd",
        0x12 => "Option",
        0xA5 => "Right Option",
        0x0D => "Return",
        0x08 => "Delete",
        0x2E => "Forward Delete",
        0x2D => "Help",
        0x90 => "Clear",
        _ => return None,
    })
}

/// A key name as the user should read it: punctuation keys show the character
/// their keyboard layout prints (Ç on a Spanish keyboard, not "; (OEM 1)").
/// On a Mac, keys go by their Mac names. Stored names stay the same everywhere, so
/// profiles can move between computers.
pub fn display_key(name: &str) -> String {
    if cfg!(target_os = "macos") {
        if let Some(n) = vk_from_name(name).and_then(mac_name) {
            return n.to_string();
        }
    }
    vk_from_name(name)
        .filter(|vk| is_layout_key(*vk))
        .and_then(|vk| LAYOUT_LABEL.get().and_then(|f| f(vk)))
        .unwrap_or_else(|| name.to_string())
}

pub fn is_modifier(vk: u16) -> bool {
    matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_aliases() {
        assert_eq!(vk_from_name("ctrl"), Some(0x11));
        assert_eq!(vk_from_name("NUMLOCK"), Some(0x90));
        assert_eq!(vk_from_name("slash"), Some(0xBF));
        assert_eq!(vk_from_name("page up"), Some(0x21));
        assert_eq!(canonical_name("return"), Some("Enter"));
        assert_eq!(vk_from_name("nope"), None);
        assert_eq!(canonical_name("Cmd"), Some("Win"));
        assert_eq!(canonical_name("option"), Some("Alt"));
        // Every Mac-named key exists in the table.
        assert_eq!(KEYS.iter().filter(|k| mac_name(k.1).is_some()).count(), 9);
        // No duplicate codes in the table.
        let mut v: Vec<u16> = KEYS.iter().map(|k| k.1).collect();
        v.sort();
        let n = v.len();
        v.dedup();
        assert_eq!(n, v.len());
    }
}
