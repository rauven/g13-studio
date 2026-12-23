//! The virtual gamepad, through the ViGEmBus driver (which the user installs).

use g13_core::gamepad::{PadInput::{self, *}, PadKind, PadState};
use std::time::Duration;
use vigem_client::{Client, DS4Report, Error, DualShock4Wired, TargetId, XButtons, XGamepad, Xbox360Wired};

const NO_DRIVER: &str = "Gamepads need the ViGEmBus driver";

enum Target {
    Xbox(Xbox360Wired<Client>),
    DualShock(DualShock4Wired<Client>),
}

#[derive(Default)]
pub struct Gamepad {
    kind: PadKind,
    state: PadState,
    target: Option<Target>,
}

pub fn driver_installed() -> bool {
    Client::connect().is_ok()
}

impl Gamepad {
    pub fn plug(&mut self, kind: PadKind) -> Result<(), String> {
        if self.kind != kind {
            self.kind = kind;
            self.target = None; // unplugs it
        }
        if self.target.is_none() {
            if !driver_installed() {
                return Err(NO_DRIVER.into());
            }
            self.target = Some(connect(kind).or_else(|_| {
                // Windows takes a moment to remove a gamepad of the other kind.
                std::thread::sleep(Duration::from_millis(500));
                connect(kind)
            })?);
            self.update()?;
        }
        Ok(())
    }

    pub fn set(&mut self, input: PadInput, down: bool) -> Result<(), String> {
        self.state.set(input, down);
        self.plug(self.kind)?;
        self.update()
    }

    fn update(&mut self) -> Result<(), String> {
        // The driver has no request from Windows to answer right now: normal between two
        // polls, just after plugging in, or while no program listens to the gamepad.
        const NOT_POLLED: Error = Error::WinError(259);
        for _ in 0..4 {
            let sent = match &mut self.target {
                Some(Target::Xbox(t)) => t.update(&xbox_report(self.state)),
                Some(Target::DualShock(t)) => t.update(&dualshock_report(self.state)),
                None => return Ok(()),
            };
            match sent {
                Ok(()) => return Ok(()),
                Err(NOT_POLLED) => std::thread::sleep(Duration::from_millis(5)),
                Err(e) => {
                    self.target = None; // plug it in again next time
                    return Err(format!("The gamepad stopped working: {e}"));
                }
            }
        }
        Ok(())
    }
}

fn connect(kind: PadKind) -> Result<Target, String> {
    let client = Client::connect().map_err(|_| NO_DRIVER.to_string())?;
    let failed = |e| format!("Couldn't plug in the gamepad: {e}");
    Ok(match kind {
        PadKind::Xbox360 => {
            let mut t = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);
            t.plugin().and_then(|_| t.wait_ready()).map_err(failed)?;
            Target::Xbox(t)
        }
        PadKind::DualShock4 => {
            let mut t = DualShock4Wired::new(client, TargetId::DUALSHOCK4_WIRED);
            t.plugin().and_then(|_| t.wait_ready()).map_err(failed)?;
            Target::DualShock(t)
        }
    })
}

fn bits(s: PadState, map: &[(PadInput, u16)]) -> u16 {
    map.iter().filter(|(i, _)| s.is_down(*i)).fold(0, |a, (_, b)| a | b)
}

fn trigger(s: PadState, input: PadInput) -> u8 {
    if s.is_down(input) { 255 } else { 0 }
}

fn xbox_report(s: PadState) -> XGamepad {
    let axis = |v: f32| (v * 32767.0).round() as i16;
    let ((lx, ly), (rx, ry)) = (s.left_stick(), s.right_stick());
    XGamepad {
        buttons: XButtons(bits(s, &[
            (DpadUp, XButtons::UP), (DpadDown, XButtons::DOWN), (DpadLeft, XButtons::LEFT), (DpadRight, XButtons::RIGHT),
            (Start, XButtons::START), (Back, XButtons::BACK), (Guide, XButtons::GUIDE),
            (LeftStickPress, XButtons::LTHUMB), (RightStickPress, XButtons::RTHUMB),
            (LeftBumper, XButtons::LB), (RightBumper, XButtons::RB),
            (A, XButtons::A), (B, XButtons::B), (X, XButtons::X), (Y, XButtons::Y),
        ])),
        left_trigger: trigger(s, LeftTrigger),
        right_trigger: trigger(s, RightTrigger),
        thumb_lx: axis(lx), thumb_ly: axis(ly), thumb_rx: axis(rx), thumb_ry: axis(ry),
    }
}

fn dualshock_report(s: PadState) -> DS4Report {
    // 0 is left or up, 128 the middle.
    let axis = |v: f32| (v * 127.5 + 127.5).round() as u8;
    let ((lx, ly), (rx, ry)) = (s.left_stick(), s.right_stick());
    // The D-pad is a direction, clockwise from up; 8 is released.
    let hat = match s.dpad() {
        (0, -1) => 0, (1, -1) => 1, (1, 0) => 2, (1, 1) => 3,
        (0, 1) => 4, (-1, 1) => 5, (-1, 0) => 6, (-1, -1) => 7,
        _ => 8,
    };
    DS4Report {
        thumb_lx: axis(lx), thumb_ly: axis(-ly), thumb_rx: axis(rx), thumb_ry: axis(-ry),
        buttons: hat | bits(s, &[
            (X, 1 << 4), (A, 1 << 5), (B, 1 << 6), (Y, 1 << 7), (LeftBumper, 1 << 8), (RightBumper, 1 << 9),
            (LeftTrigger, 1 << 10), (RightTrigger, 1 << 11), (Back, 1 << 12), (Start, 1 << 13),
            (LeftStickPress, 1 << 14), (RightStickPress, 1 << 15),
        ]),
        special: s.is_down(Guide) as u8,
        trigger_l: trigger(s, LeftTrigger),
        trigger_r: trigger(s, RightTrigger),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(inputs: &[PadInput]) -> PadState {
        let mut s = PadState::default();
        inputs.iter().for_each(|i| s.set(*i, true));
        s
    }

    #[test]
    fn reports() {
        assert_eq!(xbox_report(state(&[])), XGamepad::default());
        assert_eq!(dualshock_report(state(&[])), DS4Report::default());
        let s = state(&[LeftStickUp, RightStickRight, A, RightTrigger, DpadUp, DpadRight]);
        let x = xbox_report(s);
        assert_eq!((x.thumb_lx, x.thumb_ly, x.thumb_rx, x.right_trigger), (0, 32767, 32767, 255));
        assert_eq!(x.buttons.raw, XButtons::A | XButtons::UP | XButtons::RIGHT);
        let d = dualshock_report(s);
        assert_eq!((d.thumb_lx, d.thumb_ly, d.thumb_rx, d.trigger_r), (128, 0, 255, 255));
        assert_eq!(d.buttons, 1 | 1 << 5 | 1 << 11);
    }

    /// Needs the ViGEmBus driver: `cargo test -- --ignored gamepad_reaches_windows`.
    #[test]
    #[ignore]
    fn gamepad_reaches_windows() {
        use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
        assert!(driver_installed());
        let mut pad = Gamepad::default();
        pad.plug(PadKind::DualShock4).unwrap();
        pad.set(LeftStickUp, true).unwrap();
        pad.plug(PadKind::Xbox360).unwrap();
        std::thread::sleep(Duration::from_secs(2)); // Windows sets the device up
        pad.set(LeftStickRight, true).unwrap();
        pad.set(A, true).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { XInputGetState(0, &mut state) }, 0, "no gamepad found");
        let g = state.Gamepad;
        assert_eq!((g.sThumbLX, g.sThumbLY, g.wButtons), (23170, 23170, XButtons::A));
    }
}
