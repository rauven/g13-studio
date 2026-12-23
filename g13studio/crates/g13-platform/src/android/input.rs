//! Output through virtual input devices, by way of Shizuku.

use super::bridge;
use super::linux::*;
use super::uinput::encode;
use g13_core::engine::{Output, Sink};
use g13_core::gamepad::{PadKind, PadState};
use g13_core::keycodes::name_from_vk;
use g13_core::model::MouseButton;
use std::sync::Mutex;

#[derive(Default)]
pub struct AndroidSink {
    pad: Mutex<(PadKind, PadState)>,
}

fn send(device: Device, events: &[Event]) -> Result<(), String> {
    bridge::write(device, &encode(events))
}

fn key(vk: u16, down: bool) -> Result<(), String> {
    let code = key_code(vk).ok_or_else(|| format!("{} can't be sent on Android", name_from_vk(vk).unwrap_or("This key")))?;
    send(Device::Keyboard, &[(EV_KEY, code, down as i32)])
}

fn character(c: char, down: bool) -> Result<(), String> {
    let (code, shift) = char_key(c).ok_or_else(|| format!("\"{c}\" can't be typed on Android"))?;
    let shift = shift.then_some((EV_KEY, 42, down as i32));
    let key = Some((EV_KEY, code, down as i32));
    // Shift goes down before the key and up after it.
    let order = if down { [shift, key] } else { [key, shift] };
    send(Device::Keyboard, &order.into_iter().flatten().collect::<Vec<_>>())
}

fn button(b: MouseButton, down: bool) -> Result<(), String> {
    let code = MOUSE_BUTTONS[MouseButton::ALL.iter().position(|x| *x == b).unwrap_or(0)];
    send(Device::Mouse, &[(EV_KEY, code, down as i32)])
}

fn pad_device(kind: PadKind) -> Device {
    match kind {
        PadKind::Xbox360 => Device::Xbox360,
        PadKind::DualShock4 => Device::DualShock4,
    }
}

impl AndroidSink {
    fn pad(&self, change: impl FnOnce(&mut (PadKind, PadState))) -> Result<(), String> {
        let mut pad = self.pad.lock().unwrap();
        let before = pad.0;
        change(&mut pad);
        let (kind, state) = *pad;
        if before != kind {
            bridge::close(pad_device(before));
        }
        send(pad_device(kind), &pad_events(kind, state))
    }
}

impl Sink for AndroidSink {
    fn emit(&self, out: &Output) -> Result<(), String> {
        match out {
            Output::KeyDown(vk) => key(*vk, true),
            Output::KeyUp(vk) => key(*vk, false),
            Output::CharDown(c) => character(*c, true),
            Output::CharUp(c) => character(*c, false),
            Output::MouseMove(_) => Err("Moving the pointer to a position doesn't work on Android".into()),
            Output::MouseMoveBy(dx, dy) => send(Device::Mouse, &[(EV_REL, 0, *dx), (EV_REL, 1, *dy)]),
            Output::MouseDown(b) => button(*b, true),
            Output::MouseUp(b) => button(*b, false),
            Output::Wheel(n) => send(Device::Mouse, &[(EV_REL, REL_WHEEL, *n)]),
            // If this fails, pressing a gamepad key tries again and reports it.
            Output::PadPlug(kind) => {
                let _ = self.pad(|p| p.0 = *kind);
                Ok(())
            }
            Output::PadDown(i) => self.pad(|p| p.1.set(*i, true)),
            Output::PadUp(i) => self.pad(|p| p.1.set(*i, false)),
            Output::PadStick { right, x, y } => self.pad(|p| p.1.set_stick(*right, *x, *y)),
            Output::Launch { path, .. } => bridge::launch(path.trim()),
            Output::Script { .. } | Output::Nop => Ok(()),
        }
    }
}
