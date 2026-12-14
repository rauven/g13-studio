//! Output through Win32 `SendInput`.

use g13_core::engine::{Output, Sink};
use g13_core::model::{MouseButton, MousePos, PosUnit};
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

pub struct WinSink;

/// Virtual keys whose scancode needs the extended (E0) flag.
fn is_extended(vk: u16) -> bool {
    matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0x6F | 0x90 | 0xA3 | 0xA5)
}

/// Media and browser keys: send by virtual key only.
fn is_vk_only(vk: u16) -> bool {
    matches!(vk, 0xA6..=0xB7)
}

fn send(inputs: &[INPUT]) -> Result<(), String> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err(format!(
            "SendInput sent {sent} of {} events (another program may be blocking input, \
             or the target window runs as administrator)",
            inputs.len()
        ));
    }
    Ok(())
}

fn key_input(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn mouse_input(dx: i32, dy: i32, data: i32, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx, dy, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

/// The keyboard layout of the window that receives the keys (the one in front), so
/// keys come out right even when apps use different layouts.
fn target_layout() -> HKL {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let hwnd = GetForegroundWindow();
        let thread = if hwnd.is_null() { 0 } else { GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) };
        GetKeyboardLayout(thread)
    }
}

fn key_event(vk: u16, up: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
    if is_vk_only(vk) {
        return key_input(vk, 0, flags);
    }
    let scan = unsafe { MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, target_layout()) } as u16;
    if scan == 0 {
        return key_input(vk, 0, flags);
    }
    flags |= KEYEVENTF_SCANCODE;
    if is_extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    key_input(vk, scan, flags)
}

fn char_events(c: char, up: bool) -> Vec<INPUT> {
    let mut buf = [0u16; 2];
    let flags = KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 };
    c.encode_utf16(&mut buf).iter().map(|u| key_input(0, *u, flags)).collect()
}

/// Screen point for a position, in virtual-desktop pixels.
pub fn resolve_pos(p: &MousePos) -> (i32, i32) {
    match p.unit {
        PosUnit::Pixels => (p.x.round() as i32, p.y.round() as i32),
        PosUnit::Percent => {
            let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
            ((p.x / 100.0 * (w - 1) as f32).round() as i32, (p.y / 100.0 * (h - 1) as f32).round() as i32)
        }
    }
}

fn move_event(p: &MousePos) -> INPUT {
    let (x, y) = resolve_pos(p);
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2),
        )
    };
    let nx = ((x - vx) as i64 * 65535 / (vw - 1) as i64) as i32;
    let ny = ((y - vy) as i64 * 65535 / (vh - 1) as i64) as i32;
    mouse_input(nx, ny, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)
}

fn button_event(b: MouseButton, up: bool) -> INPUT {
    let (down_f, up_f, data) = match b {
        MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        MouseButton::Back => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        MouseButton::Forward => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
    };
    mouse_input(0, 0, data, if up { up_f } else { down_f })
}

/// Split a command line into arguments, honouring double quotes.
fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut has = false;
    for c in s.chars() {
        match c {
            '"' => { quoted = !quoted; has = true; }
            c if c.is_whitespace() && !quoted => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => { cur.push(c); has = true; }
        }
    }
    if has {
        out.push(cur);
    }
    out
}

pub fn launch(path: &str, args: &str) -> Result<(), String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let path = path.trim().trim_matches('"');
    if path.is_empty() {
        return Err("No program set".into());
    }
    let is_exe = path.to_ascii_lowercase().ends_with(".exe");
    let mut cmd = if is_exe {
        let mut c = std::process::Command::new(path);
        c.args(split_args(args));
        if let Some(dir) = std::path::Path::new(path).parent() {
            c.current_dir(dir);
        }
        c
    } else {
        // Documents, shortcuts, URLs: let the shell open them.
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]).arg(path).args(split_args(args)).creation_flags(CREATE_NO_WINDOW);
        c
    };
    cmd.spawn().map(|_| ()).map_err(|e| format!("Could not start {path}: {e}"))
}

impl Sink for WinSink {
    fn emit(&self, out: &Output) -> Result<(), String> {
        match out {
            Output::KeyDown(vk) => send(&[key_event(*vk, false)]),
            Output::KeyUp(vk) => send(&[key_event(*vk, true)]),
            Output::CharDown(c) => send(&char_events(*c, false)),
            Output::CharUp(c) => send(&char_events(*c, true)),
            Output::MouseMove(p) => send(&[move_event(p)]),
            Output::MouseDown(b) => send(&[button_event(*b, false)]),
            Output::MouseUp(b) => send(&[button_event(*b, true)]),
            Output::Wheel(n) => send(&[mouse_input(0, 0, n * 120, MOUSEEVENTF_WHEEL)]),
            Output::Launch { path, args } => launch(path, args),
            Output::Script { .. } | Output::Nop => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_split() {
        assert_eq!(split_args(r#"-a "b c" d"#), vec!["-a", "b c", "d"]);
        assert!(split_args("  ").is_empty());
    }

    #[test]
    fn input_struct_size_matches_win64() {
        #[cfg(target_pointer_width = "64")]
        assert_eq!(size_of::<INPUT>(), 40);
    }

    /// F13 does nothing in normal apps, so it's a safe live check of SendInput.
    #[test]
    fn send_inert_key() {
        WinSink.emit(&Output::KeyDown(0x7C)).unwrap();
        WinSink.emit(&Output::KeyUp(0x7C)).unwrap();
    }
}
