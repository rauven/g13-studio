//! The G13 over Android's USB host API, with the parts of hidapi's interface we use.

use super::bridge;

pub struct HidApi;
pub struct HidDevice;

impl HidApi {
    pub fn new() -> Result<Self, String> {
        Ok(HidApi)
    }

    pub fn refresh_devices(&mut self) -> Result<(), String> {
        Ok(())
    }

    pub fn open(&self, vendor: u16, product: u16) -> Result<HidDevice, String> {
        if bridge::usb_open(vendor, product) { Ok(HidDevice) } else { Err("not connected".into()) }
    }
}

impl HidDevice {
    pub fn send_feature_report(&self, data: &[u8]) -> Result<(), String> {
        if bridge::usb_send(data, true) { Ok(()) } else { Err("The G13 didn't take a setting".into()) }
    }

    pub fn write(&self, data: &[u8]) -> Result<usize, String> {
        if bridge::usb_send(data, false) { Ok(data.len()) } else { Err("Couldn't draw on the G13's screen".into()) }
    }

    pub fn get_feature_report(&self, buf: &mut [u8]) -> Result<usize, String> {
        copy(bridge::usb_get_feature(buf[0], buf.len()), buf)
    }

    pub fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, String> {
        copy(bridge::usb_read(timeout_ms), buf)
    }
}

fn copy(data: Option<Vec<u8>>, buf: &mut [u8]) -> Result<usize, String> {
    let data = data.ok_or("The G13 didn't answer")?;
    let n = data.len().min(buf.len());
    buf[..n].copy_from_slice(&data[..n]);
    Ok(n)
}
