//! Output through Quartz events. macOS drops them unless the user has allowed the app
//! under Privacy & Security > Accessibility.

use super::keymap::{key_flags, modifier_flags, MODIFIER_MASK};
use super::{access, keyboard};
use crate::args::split_args;
use g13_core::engine::{Output, Sink};
use g13_core::model::{MouseButton, MousePos, PosUnit};
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{
    CGDisplayBounds, CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
    CGEventType, CGMainDisplayID, CGMouseButton, CGScrollEventUnit,
};
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Creating a virtual gamepad takes an entitlement that Apple grants to few developers.
pub const NO_GAMEPAD: &str = "macOS doesn't let G13 Studio act as a gamepad. These keys work on Windows and Android.";

#[derive(Default)]
pub struct MacSink {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Modifier keys we're holding. Every event must say which modifiers are down.
    modifiers: Vec<u16>,
    /// Mouse buttons we're holding: moving with one down is a drag.
    buttons: Vec<MouseButton>,
    /// Where we last sent the pointer; the system takes a moment to catch up.
    moved: Option<(CGPoint, Instant)>,
    /// Last press, to count double and triple clicks.
    click: Option<(MouseButton, CGPoint, Instant, i64)>,
}

impl State {
    /// Modifiers held by us or on the real keyboard.
    fn flags(&self) -> u64 {
        let real = CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState).0 & MODIFIER_MASK;
        self.modifiers.iter().filter_map(|vk| modifier_flags(*vk)).fold(real, |a, f| a | f)
    }

    fn pointer(&self) -> CGPoint {
        match self.moved {
            Some((p, at)) if at.elapsed() < Duration::from_millis(50) => p,
            _ => CGEvent::location(CGEvent::new(None).as_deref()),
        }
    }
}

thread_local! {
    /// Our own event source, so our keys don't count as physically held, and the real
    /// mouse and keyboard aren't ignored for a moment after each event we send.
    static SOURCE: Option<CFRetained<CGEventSource>> = {
        let source = CGEventSource::new(CGEventSourceStateID::Private);
        CGEventSource::set_local_events_suppression_interval(source.as_deref(), 0.0);
        source
    };
}

fn post(event: Option<&CGEvent>) -> Result<(), String> {
    let event = event.ok_or("macOS couldn't create the event")?;
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event));
    Ok(())
}

fn key(st: &mut State, vk: u16, down: bool) -> Result<(), String> {
    if let Some(media) = media_key(vk) {
        return post_media(media?, down);
    }
    let Some(code) = keyboard::code(vk) else {
        let name = g13_core::keycodes::name_from_vk(vk).unwrap_or("This key");
        return Err(format!("{name} can't be sent on a Mac"));
    };
    let modifier = modifier_flags(vk).is_some();
    if modifier {
        st.modifiers.retain(|m| *m != vk);
        if down {
            st.modifiers.push(vk);
        }
    }
    let event = SOURCE.with(|s| CGEvent::new_keyboard_event(s.as_deref(), code, down));
    if modifier {
        CGEvent::set_type(event.as_deref(), CGEventType::FlagsChanged);
    }
    CGEvent::set_flags(event.as_deref(), CGEventFlags(st.flags() | key_flags(vk)));
    post(event.as_deref())
}

/// Type a character whatever the layout, without held modifiers making it a shortcut.
fn character(c: char, down: bool) -> Result<(), String> {
    let mut buf = [0u16; 2];
    let units = c.encode_utf16(&mut buf);
    let event = SOURCE.with(|s| CGEvent::new_keyboard_event(s.as_deref(), 0, down));
    CGEvent::set_flags(event.as_deref(), CGEventFlags(0));
    unsafe { CGEvent::keyboard_set_unicode_string(event.as_deref(), units.len() as _, units.as_ptr()) };
    post(event.as_deref())
}

/// The system's number for a media key; an error for one that Macs don't have.
fn media_key(vk: u16) -> Option<Result<isize, String>> {
    Some(match vk {
        0xAF => Ok(0),  // volume up
        0xAE => Ok(1),  // volume down
        0xAD => Ok(7),  // mute
        0xB3 => Ok(16), // play / pause
        0xB0 => Ok(17), // next
        0xB1 => Ok(18), // previous
        0xB2 => Err("Macs have no Stop media key; use Play / pause".into()),
        _ => return None,
    })
}

/// Media keys aren't ordinary keys on a Mac but "system defined" events.
fn post_media(key: isize, down: bool) -> Result<(), String> {
    const AUX_CONTROL_BUTTONS: i16 = 8;
    let state = if down { 0xA } else { 0xB };
    autoreleasepool(|_| {
        let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::SystemDefined, CGPoint::new(0.0, 0.0), NSEventModifierFlags(state << 8), 0.0, 0, None,
            AUX_CONTROL_BUTTONS, (key << 16) | ((state as isize) << 8), -1);
        post(event.and_then(|e| e.CGEvent()).as_deref())
    })
}

/// Screen point for a position; (0, 0) is the top-left of the main display.
fn resolve_pos(p: &MousePos) -> CGPoint {
    match p.unit {
        PosUnit::Pixels => CGPoint::new(p.x as f64, p.y as f64),
        PosUnit::Percent => {
            let size = CGDisplayBounds(CGMainDisplayID()).size;
            CGPoint::new((p.x as f64 / 100.0 * (size.width - 1.0)).round(), (p.y as f64 / 100.0 * (size.height - 1.0)).round())
        }
    }
}

fn button_number(b: MouseButton) -> CGMouseButton {
    CGMouseButton(match b {
        MouseButton::Left => 0,
        MouseButton::Right => 1,
        MouseButton::Middle => 2,
        MouseButton::Back => 3,
        MouseButton::Forward => 4,
    })
}

fn mouse(st: &State, kind: CGEventType, at: CGPoint, button: CGMouseButton) -> Option<CFRetained<CGEvent>> {
    let event = SOURCE.with(|s| CGEvent::new_mouse_event(s.as_deref(), kind, at, button));
    CGEvent::set_flags(event.as_deref(), CGEventFlags(st.flags()));
    event
}

fn move_pointer(st: &mut State, p: &MousePos) -> Result<(), String> {
    let (from, to) = (st.pointer(), resolve_pos(p));
    let (kind, button) = match st.buttons.last() {
        None => (CGEventType::MouseMoved, CGMouseButton(0)),
        Some(MouseButton::Left) => (CGEventType::LeftMouseDragged, CGMouseButton(0)),
        Some(MouseButton::Right) => (CGEventType::RightMouseDragged, CGMouseButton(1)),
        Some(b) => (CGEventType::OtherMouseDragged, button_number(*b)),
    };
    let event = mouse(st, kind, to, button);
    // Games that hide the pointer read the distance moved, not the position.
    CGEvent::set_integer_value_field(event.as_deref(), CGEventField::MouseEventDeltaX, (to.x - from.x) as i64);
    CGEvent::set_integer_value_field(event.as_deref(), CGEventField::MouseEventDeltaY, (to.y - from.y) as i64);
    st.moved = Some((to, Instant::now()));
    post(event.as_deref())
}

fn button(st: &mut State, b: MouseButton, down: bool) -> Result<(), String> {
    let at = st.pointer();
    st.buttons.retain(|x| *x != b);
    if down {
        st.buttons.push(b);
        // Apps only see a double click if the second press says it is one.
        let limit = Duration::from_secs_f64(NSEvent::doubleClickInterval().clamp(0.05, 5.0));
        let count = match st.click {
            Some((last, p, when, n)) if last == b && when.elapsed() < limit
                && (p.x - at.x).abs() < 5.0 && (p.y - at.y).abs() < 5.0 => n + 1,
            _ => 1,
        };
        st.click = Some((b, at, Instant::now(), count));
    }
    let kind = match (b, down) {
        (MouseButton::Left, true) => CGEventType::LeftMouseDown,
        (MouseButton::Left, false) => CGEventType::LeftMouseUp,
        (MouseButton::Right, true) => CGEventType::RightMouseDown,
        (MouseButton::Right, false) => CGEventType::RightMouseUp,
        (_, true) => CGEventType::OtherMouseDown,
        (_, false) => CGEventType::OtherMouseUp,
    };
    let event = mouse(st, kind, at, button_number(b));
    let count = st.click.filter(|c| c.0 == b).map_or(1, |c| c.3);
    CGEvent::set_integer_value_field(event.as_deref(), CGEventField::MouseEventClickState, count);
    post(event.as_deref())
}

fn wheel(st: &State, notches: i32) -> Result<(), String> {
    const LINES_PER_NOTCH: i32 = 3;
    let event = SOURCE.with(|s| {
        CGEvent::new_scroll_wheel_event2(s.as_deref(), CGScrollEventUnit::Line, 1, notches * LINES_PER_NOTCH, 0, 0)
    });
    CGEvent::set_flags(event.as_deref(), CGEventFlags(st.flags()));
    post(event.as_deref())
}

/// The command that starts a program or opens a document or URL.
fn launch_command(path: &str, args: &str, home: &str) -> Result<Command, String> {
    let path = path.trim().trim_matches('"');
    if path.is_empty() {
        return Err("No program set".into());
    }
    let is_url = path.contains("://") || path.starts_with("mailto:");
    let path = match path.strip_prefix("~/") {
        Some(rest) => format!("{home}/{rest}"),
        None => path.to_string(),
    };
    let file = Path::new(&path);
    let args = split_args(args);
    if !is_url && file.is_absolute() {
        let meta = file.metadata().map_err(|e| format!("Could not start {path}: {e}"))?;
        use std::os::unix::fs::PermissionsExt;
        // A plain program or script, not an app.
        if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
            let mut c = Command::new(&path);
            c.args(args);
            if let Some(dir) = file.parent() {
                c.current_dir(dir);
            }
            return Ok(c);
        }
    }
    let mut c = Command::new("/usr/bin/open");
    // Just a name, such as "Notes", means the app with that name.
    if !is_url && !file.is_absolute() || path.ends_with(".app") {
        c.arg("-a");
    }
    c.arg(&path);
    if !args.is_empty() {
        c.arg("--args").args(args);
    }
    Ok(c)
}

fn launch(path: &str, args: &str) -> Result<(), String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut child = launch_command(path, args, &home)?.spawn().map_err(|e| format!("Could not start {path}: {e}"))?;
    // Wait for it in the background, so it doesn't linger as a zombie when it ends.
    let _ = std::thread::Builder::new().name("g13-launched".into()).spawn(move || child.wait());
    Ok(())
}

impl Sink for MacSink {
    fn emit(&self, out: &Output) -> Result<(), String> {
        match out {
            Output::Launch { path, args } => return launch(path, args),
            Output::PadDown(_) => return Err(NO_GAMEPAD.into()),
            Output::PadPlug(_) | Output::PadUp(_) | Output::PadStick { .. } | Output::Script { .. } | Output::Nop => return Ok(()),
            _ => {}
        }
        let mut st = self.state.lock().unwrap();
        let sent = match out {
            Output::KeyDown(vk) => key(&mut st, *vk, true),
            Output::KeyUp(vk) => key(&mut st, *vk, false),
            Output::CharDown(c) => character(*c, true),
            Output::CharUp(c) => character(*c, false),
            Output::MouseMove(p) => move_pointer(&mut st, p),
            Output::MouseMoveBy(dx, dy) => {
                // From where the pointer really is: it stops at the edges of the screen.
                st.moved = None;
                let at = st.pointer();
                move_pointer(&mut st, &MousePos { x: at.x as f32 + *dx as f32, y: at.y as f32 + *dy as f32, unit: PosUnit::Pixels })
            }
            Output::MouseDown(b) => button(&mut st, *b, true),
            Output::MouseUp(b) => button(&mut st, *b, false),
            Output::Wheel(n) => wheel(&st, *n),
            _ => Ok(()), // handled above
        };
        // macOS drops events silently, so say why nothing happened.
        if sent.is_ok() && !access::output_allowed_cached() {
            return Err("macOS blocked this: allow G13 Studio under Privacy & Security > Accessibility".into());
        }
        sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(path: &str, args: &str) -> Vec<String> {
        let c = launch_command(path, args, "/Users/me").unwrap();
        std::iter::once(c.get_program()).chain(c.get_args()).map(|s| s.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn launching() {
        assert_eq!(line("Notes", ""), ["/usr/bin/open", "-a", "Notes"]);
        assert_eq!(line("https://rhai.rs", ""), ["/usr/bin/open", "https://rhai.rs"]);
        assert_eq!(line("/bin/ls", r#"-l "a b""#), ["/bin/ls", "-l", "a b"]);
        assert_eq!(line("/System/Applications/Calculator.app", "-x"),
                   ["/usr/bin/open", "-a", "/System/Applications/Calculator.app", "--args", "-x"]);
        assert!(launch_command("/no/such/thing", "", "").is_err());
        assert!(launch_command("  ", "", "").is_err());
    }

    /// F20 does nothing in normal apps. Without permission macOS drops it.
    #[test]
    fn send_inert_key() {
        let sink = MacSink::default();
        let _ = sink.emit(&Output::KeyDown(0x83));
        let _ = sink.emit(&Output::KeyUp(0x83));
    }
}
