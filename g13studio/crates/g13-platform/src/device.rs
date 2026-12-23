//! The G13 over HID (hidapi works on Windows, macOS and Linux; Android has its own).
//!
//! Reports used (all proven on hardware):
//! - input 1: keys + stick, 8 bytes
//! - feature 5: M-key LEDs `[5, mask, 0, 0, 0]` (bit0 M1, bit1 M2, bit2 M3, bit3 MR)
//! - feature 7: backlight `[7, r, g, b, 0]`
//! - feature 6 (GET): sequential page reader of the 64 KiB memory

use crossbeam_channel::{unbounded, Receiver, Sender, TryRecvError};
use g13_core::keys::{decode_report, InputState};
use g13_core::memory;
#[cfg(target_os = "android")]
use crate::android::hid::{HidApi, HidDevice};
#[cfg(not(target_os = "android"))]
use hidapi::{HidApi, HidDevice};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const VID: u16 = 0x046D;
pub const PID: u16 = 0xC21C;

pub enum DeviceCommand {
    /// Backlight colour, which M-key LED to light (0..=2) and the profile name the
    /// LCD shows.
    SetBank { color: [u8; 3], bank: usize, title: String },
    /// Read the whole onboard memory (64 KiB image) and reply.
    ReadMemory(Sender<Result<Vec<u8>, String>>),
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum DeviceEvent {
    Connected(bool),
    Input(InputState),
    Error(String),
}

pub struct Device {
    pub commands: Sender<DeviceCommand>,
    handle: Option<JoinHandle<()>>,
}

impl Device {
    /// Start the device thread; `on_event` is called from that thread.
    pub fn start(on_event: impl Fn(DeviceEvent) + Send + 'static) -> Device {
        let (tx, rx) = unbounded();
        let handle = std::thread::Builder::new()
            .name("g13-device".into())
            .spawn(move || device_thread(rx, on_event))
            .expect("spawn device thread");
        Device { commands: tx, handle: Some(handle) }
    }

    pub fn send(&self, c: DeviceCommand) {
        let _ = self.commands.send(c);
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = self.commands.send(DeviceCommand::Shutdown);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn apply_bank(dev: &HidDevice, color: [u8; 3], bank: usize, title: &str) -> Result<(), String> {
    dev.send_feature_report(&[7, color[0], color[1], color[2], 0]).map_err(|e| e.to_string())?;
    dev.send_feature_report(&[5, 1u8 << bank.min(2), 0, 0, 0]).map_err(|e| e.to_string())?;
    // LCD: output report 3, a 32-byte header then the 960-byte frame.
    let mut report = vec![0u8; 32 + 960];
    report[0] = 3;
    report[32..].copy_from_slice(&crate::lcd::profile_screen(title, bank).pack());
    dev.write(&report).map_err(|e| e.to_string())?;
    Ok(())
}

/// Read all 256 pages through feature report 6. The reader starts wherever it
/// last stopped, so keep reading until every page number has been seen.
pub fn read_memory(dev: &HidDevice) -> Result<Vec<u8>, String> {
    let mut pages: Vec<Vec<u8>> = Vec::with_capacity(memory::PAGE_COUNT);
    let mut seen = [false; memory::PAGE_COUNT];
    let mut count = 0;
    for _ in 0..memory::PAGE_COUNT * 2 {
        let mut buf = [0u8; 2 + memory::PAGE_SIZE];
        buf[0] = 6;
        let n = dev.get_feature_report(&mut buf).map_err(|e| format!("Reading memory: {e}"))?;
        if n < 2 + memory::PAGE_SIZE {
            return Err(format!("Short memory page ({n} bytes)"));
        }
        let page = buf[1] as usize;
        if !seen[page] {
            seen[page] = true;
            count += 1;
            pages.push(buf[1..].to_vec());
        }
        if count == memory::PAGE_COUNT {
            break;
        }
    }
    memory::image_from_pages(&pages).ok_or_else(|| "Memory read incomplete".to_string())
}

/// macOS can refuse access to a plugged-in G13: say so, once, instead of only showing
/// "Not connected".
fn explain_open_error(api: &HidApi, error: &str, explained: &mut bool, on_event: &impl Fn(DeviceEvent)) {
    #[cfg(target_os = "macos")]
    if !*explained && api.device_list().any(|d| d.vendor_id() == VID && d.product_id() == PID) {
        *explained = true;
        on_event(DeviceEvent::Error(crate::macos::access::explain_open_error(error)));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (api, error, explained, on_event);
}

fn device_thread(rx: Receiver<DeviceCommand>, on_event: impl Fn(DeviceEvent)) {
    let api = match HidApi::new() {
        Ok(a) => a,
        Err(e) => {
            on_event(DeviceEvent::Error(format!("HID unavailable: {e}")));
            return;
        }
    };
    let mut api = api;
    let mut bank_state: Option<([u8; 3], usize, String)> = None;
    let mut last_try = Instant::now() - Duration::from_secs(10);
    let mut explained = false;

    'outer: loop {
        // Not connected: handle commands, retry opening every 2 s.
        let dev = loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(DeviceCommand::Shutdown) | Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break 'outer,
                Ok(DeviceCommand::SetBank { color, bank, title }) => bank_state = Some((color, bank, title)),
                Ok(DeviceCommand::ReadMemory(reply)) => {
                    let _ = reply.send(Err("The G13 is not connected".into()));
                }
                Err(_) => {}
            }
            if last_try.elapsed() >= Duration::from_secs(2) {
                last_try = Instant::now();
                let _ = api.refresh_devices();
                match api.open(VID, PID) {
                    Ok(d) => break d,
                    Err(e) => explain_open_error(&api, &e.to_string(), &mut explained, &on_event),
                }
            }
        };
        explained = false;
        on_event(DeviceEvent::Connected(true));
        if let Some((c, b, t)) = &bank_state {
            let _ = apply_bank(&dev, *c, *b, t);
        }

        let mut buf = [0u8; 64];
        loop {
            loop {
                match rx.try_recv() {
                    Ok(DeviceCommand::Shutdown) | Err(TryRecvError::Disconnected) => break 'outer,
                    Ok(DeviceCommand::SetBank { color, bank, title }) => {
                        if let Err(e) = apply_bank(&dev, color, bank, &title) {
                            on_event(DeviceEvent::Error(e));
                        }
                        bank_state = Some((color, bank, title));
                    }
                    Ok(DeviceCommand::ReadMemory(reply)) => {
                        let _ = reply.send(read_memory(&dev));
                    }
                    Err(TryRecvError::Empty) => break,
                }
            }
            match dev.read_timeout(&mut buf, 20) {
                Ok(0) => {}
                Ok(n) => {
                    if let Some(s) = decode_report(&buf[..n]) {
                        on_event(DeviceEvent::Input(s));
                    }
                }
                Err(_) => {
                    on_event(DeviceEvent::Connected(false));
                    break;
                }
            }
        }
    }
}
