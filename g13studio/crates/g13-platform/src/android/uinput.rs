//! Virtual input devices through /dev/uinput. Apps may not open it, but the shell user may,
//! so this runs in the process that Shizuku starts (see OutputService.java).

use super::linux::*;
use g13_core::gamepad::{PadKind, PadState};
use std::fs::{File, OpenOptions};
use std::io::{Error, Result, Write};
use std::os::fd::AsRawFd;

const UI_DEV_CREATE: u32 = 0x5501;
const UI_SET_EVBIT: u32 = 0x4004_5564;
const UI_SET_KEYBIT: u32 = 0x4004_5565;
const UI_SET_RELBIT: u32 = 0x4004_5566;
const UI_SET_ABSBIT: u32 = 0x4004_5567;
const BUS_USB: u16 = 3;
const ABS_COUNT: usize = 64;

/// Create a device; it exists until the file is closed.
pub fn create(device: Device) -> Result<File> {
    let mut file = OpenOptions::new().write(true).open("/dev/uinput")?;
    let fd = file.as_raw_fd();
    let ioctl = |request: u32, value: u16| {
        match unsafe { libc::ioctl(fd, request as _, value as libc::c_int) } {
            r if r < 0 => Err(Error::last_os_error()),
            _ => Ok(()),
        }
    };
    let (mut max, mut min) = ([0i32; ABS_COUNT], [0i32; ABS_COUNT]);
    let (name, vendor, product) = match device {
        Device::Keyboard => {
            ioctl(UI_SET_EVBIT, EV_KEY)?;
            for code in (0..=0xFF).filter_map(key_code) {
                ioctl(UI_SET_KEYBIT, code)?;
            }
            ("G13 Studio keyboard", 0x046D, 0xC21C)
        }
        Device::Mouse => {
            ioctl(UI_SET_EVBIT, EV_KEY)?;
            for code in MOUSE_BUTTONS {
                ioctl(UI_SET_KEYBIT, code)?;
            }
            ioctl(UI_SET_EVBIT, EV_REL)?;
            for code in [0, 1, REL_WHEEL] {
                ioctl(UI_SET_RELBIT, code)?;
            }
            ("G13 Studio mouse", 0x046D, 0xC21C)
        }
        Device::Xbox360 | Device::DualShock4 => {
            let kind = if device == Device::Xbox360 { PadKind::Xbox360 } else { PadKind::DualShock4 };
            ioctl(UI_SET_EVBIT, EV_KEY)?;
            for (_, code) in pad_buttons(kind) {
                ioctl(UI_SET_KEYBIT, *code)?;
            }
            ioctl(UI_SET_EVBIT, EV_ABS)?;
            for (code, lowest, highest, _) in pad_axes(kind, PadState::default()) {
                ioctl(UI_SET_ABSBIT, code)?;
                (min[code as usize], max[code as usize]) = (lowest, highest);
            }
            match kind {
                PadKind::Xbox360 => ("Microsoft X-Box 360 pad", 0x045E, 0x028E),
                PadKind::DualShock4 => ("Wireless Controller", 0x054C, 0x09CC),
            }
        }
    };
    // struct uinput_user_dev: name, id, force feedback, then four arrays of axis settings.
    let mut setup = [0u8; 80];
    setup[..name.len()].copy_from_slice(name.as_bytes());
    let mut setup = setup.to_vec();
    for id in [BUS_USB, vendor, product, 0x0100] {
        setup.extend(id.to_ne_bytes());
    }
    setup.extend(0u32.to_ne_bytes());
    for axes in [max, min, [0; ABS_COUNT], [0; ABS_COUNT]] {
        setup.extend(axes.iter().flat_map(|v| v.to_ne_bytes()));
    }
    file.write_all(&setup)?;
    ioctl(UI_DEV_CREATE, 0)?;
    Ok(file)
}

/// The events as the device file takes them, ending the batch.
pub fn encode(events: &[Event]) -> Vec<u8> {
    let mut out = Vec::new();
    for (kind, code, value) in events.iter().chain(&[(EV_SYN, 0, 0)]) {
        // struct input_event; the system fills in the time.
        out.extend([0u8; size_of::<libc::timeval>()]);
        out.extend(kind.to_ne_bytes());
        out.extend(code.to_ne_bytes());
        out.extend(value.to_ne_bytes());
    }
    out
}
