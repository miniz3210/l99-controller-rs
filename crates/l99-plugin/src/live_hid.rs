//! The wired keyboard's vendor channel: USB 0C45:800A, collection usage page 0xFF13, usage 1, 64 byte feature reports (report id 0).
//! Ported from the maintainer's live sender (L99-LIVE-SENDER-R3, user-tested 2026-12-11). This is the ONLY file of the plugin that opens a device.
//! It is used only by `live`, which runs only while the user has switched live sending on, or when the user asks for a single send.
//! The 2.4G dongle (05AC:024F, vendor collection 0xFF60:0x61, 32 byte output reports) is supported for the clock and stats packet
//! (port of gregbrunk's Dongle class, MIT). `open_auto` picks the cable when its vendor collection is present (it exists only in the
//! cable mode) and the dongle otherwise. The dongle receiver is present in every keyboard mode, so a dongle send counts only when the
//! keyboard answers. Bluetooth has no known live channel.

use crate::live_protocol::{self as proto, FRAME};
use hidapi::{HidApi, HidDevice};

pub const VID: u16 = 0x0C45;
pub const PID: u16 = 0x800A;
pub const USAGE_PAGE: u16 = 0xFF13;

pub const DONGLE_VID: u16 = 0x05AC;
pub const DONGLE_PID: u16 = 0x024F;
pub const DONGLE_USAGE_PAGE: u16 = 0xFF60;
pub const DONGLE_USAGE: u16 = 0x0061;
/// How long a dongle send waits for the keyboard's echo.
pub const DONGLE_REPLY_MS: i32 = 300;

/// The opened live channel.
pub enum Channel {
    Wired(HidDevice),
    Dongle(HidDevice),
}

impl Channel {
    pub fn name(&self) -> &'static str {
        match self {
            Channel::Wired(_) => "cable",
            Channel::Dongle(_) => "dongle",
        }
    }
}

/// Lines that describe the matching HID interfaces that are visible (no device is opened).
pub fn list() -> Result<Vec<String>, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    Ok(api
        .device_list()
        .filter(|d| d.vendor_id() == VID && d.product_id() == PID)
        .map(|d| format!("interface {} usage page 0x{:04X} usage 0x{:04X}", d.interface_number(), d.usage_page(), d.usage()))
        .collect())
}

/// Open the vendor collection of the wired keyboard.
pub fn open() -> Result<HidDevice, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let d = api
        .device_list()
        .find(|d| d.vendor_id() == VID && d.product_id() == PID && d.usage_page() == USAGE_PAGE && d.usage() == 1)
        .ok_or_else(|| "NO_DEVICE: keyboard 0C45:800A vendor collection 0xFF13:1 not found (the wired cable is required)".to_string())?;
    d.open_device(&api).map_err(|e| format!("OPEN_FAILED: {} (close the vendor program DeviceDriver.exe)", e))
}

/// Open the vendor collection of the dongle and send the read-only session-init query (its reply is not required).
pub fn open_dongle() -> Result<HidDevice, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let found: Vec<&hidapi::DeviceInfo> = api
        .device_list()
        .filter(|d| d.vendor_id() == DONGLE_VID && d.product_id() == DONGLE_PID && d.usage_page() == DONGLE_USAGE_PAGE && d.usage() == DONGLE_USAGE)
        .collect();
    if found.len() != 1 {
        return Err(format!(
            "NO_DEVICE: dongle 05AC:024F vendor collection 0xFF60:0x61 found {} times (expected 1; is the 2.4 GHz receiver plugged in?)",
            found.len()
        ));
    }
    let dev = found[0].open_device(&api).map_err(|e| format!("OPEN_FAILED: dongle: {} (close the vendor program DeviceDriver.exe)", e))?;
    let init = proto::dongle_session_init();
    dongle_write(&dev, &init)?;
    let _ = dongle_wait_reply(&dev, &init, DONGLE_REPLY_MS);
    Ok(dev)
}

/// The cable when its vendor collection is present, otherwise the dongle.
pub fn open_auto() -> Result<Channel, String> {
    match open() {
        Ok(d) => Ok(Channel::Wired(d)),
        Err(e1) => match open_dongle() {
            Ok(d) => Ok(Channel::Dongle(d)),
            Err(e2) => Err(format!("{} | {}", e1, e2)),
        },
    }
}

fn dongle_write(dev: &HidDevice, frame: &[u8; proto::DONGLE_FRAME]) -> Result<(), String> {
    if !proto::DONGLE_ALLOWED.contains(&frame[0]) {
        return Err(format!("OPCODE_NOT_ALLOWED dongle {:02X}", frame[0]));
    }
    let mut buf = [0u8; proto::DONGLE_FRAME + 1];
    buf[1..].copy_from_slice(frame);
    let n = dev.write(&buf).map_err(|e| format!("DONGLE_WRITE_FAILED: {}", e))?;
    if n < proto::DONGLE_FRAME {
        return Err(format!("DONGLE_WRITE_SHORT: {} bytes", n));
    }
    Ok(())
}

/// Read input reports until one echoes the request or the time is up. Ok(true) = echoed.
fn dongle_wait_reply(dev: &HidDevice, request: &[u8; proto::DONGLE_FRAME], ms: i32) -> Result<bool, String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(ms.max(1) as u64);
    let mut buf = [0u8; 64];
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now()).as_millis() as i32;
        if left <= 0 {
            return Ok(false);
        }
        let n = dev.read_timeout(&mut buf, left).map_err(|e| format!("DONGLE_READ_FAILED: {}", e))?;
        if n == 0 {
            return Ok(false);
        }
        let r: &[u8] = if n == proto::DONGLE_FRAME + 1 { &buf[1..n] } else { &buf[..n] };
        if proto::dongle_is_reply(r, request) {
            return Ok(true);
        }
    }
}

/// Send the clock and stats packet over the dongle and wait for the echo.
pub fn dongle_send(dev: &HidDevice, r: &proto::Realtime) -> Result<(), String> {
    let f = proto::dongle_frame(r);
    dongle_write(dev, &f)?;
    if dongle_wait_reply(dev, &f, DONGLE_REPLY_MS)? {
        Ok(())
    } else {
        Err("NO_REPLY: the keyboard did not answer through the dongle (asleep, off, or set to another connection mode)".to_string())
    }
}

/// Send one realtime packet over whichever channel is open.
pub fn send_realtime(ch: &Channel, r: &proto::Realtime) -> Result<(), String> {
    match ch {
        Channel::Wired(d) => send(d, &proto::frames(r)),
        Channel::Dongle(d) => dongle_send(d, r),
    }
}

fn set(dev: &HidDevice, b: &[u8; FRAME]) -> Result<(), String> {
    std::thread::sleep(std::time::Duration::from_millis(35));
    let mut buf = [0u8; FRAME + 1];
    buf[1..].copy_from_slice(b);
    dev.send_feature_report(&buf).map_err(|e| format!("SET_REPORT_FAILED: {}", e))
}

fn get(dev: &HidDevice) -> Result<Vec<u8>, String> {
    std::thread::sleep(std::time::Duration::from_millis(35));
    let mut buf = [0u8; FRAME + 1];
    let n = dev.get_feature_report(&mut buf).map_err(|e| format!("GET_REPORT_FAILED: {}", e))?;
    Ok(buf[1..n.max(1)].to_vec())
}

/// Send the frames. A command is read back for its acknowledgement (busy = byte 3 FF: read again up to 10 times); the data block is not.
/// Only the opcodes of `ALLOWED_OPS` are ever sent.
pub fn send(dev: &HidDevice, frames: &[[u8; FRAME]]) -> Result<(), String> {
    for (i, fr) in frames.iter().enumerate() {
        let ack = proto::expects_ack(i);
        if ack && (fr[0] != 0x04 || !proto::ALLOWED_OPS.contains(&fr[1])) {
            return Err(format!("OPCODE_NOT_ALLOWED frame {}", i));
        }
        set(dev, fr)?;
        if !ack {
            continue;
        }
        let mut r = get(dev)?;
        let mut tries = 0;
        while r.len() >= 4 && r[0] == fr[0] && r[1] == fr[1] && r[3] == 0xFF && tries < 10 {
            r = get(dev)?;
            tries += 1;
        }
        if !(r.len() >= 4 && r[0] == fr[0] && r[1] == fr[1] && r[3] == 0x01) {
            return Err(format!("NO_ACK frame {} (04 {:02X}): got {}", i, fr[1], proto::hex(&r[..r.len().min(8)])));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_ids_are_those_of_the_wired_keyboard() {
        assert_eq!((VID, PID, USAGE_PAGE), (0x0C45, 0x800A, 0xFF13));
    }

    #[test]
    fn the_dongle_ids_are_those_of_the_receiver_and_its_vendor_collection() {
        assert_eq!((DONGLE_VID, DONGLE_PID, DONGLE_USAGE_PAGE, DONGLE_USAGE), (0x05AC, 0x024F, 0xFF60, 0x0061));
        assert!(DONGLE_REPLY_MS >= 100 && DONGLE_REPLY_MS <= 1000);
    }

    #[test]
    fn only_the_allowed_opcodes_are_ever_acknowledged_commands() {
        for (i, fr) in proto::frames(&proto::sample()).iter().enumerate() {
            if proto::expects_ack(i) {
                assert!(proto::ALLOWED_OPS.contains(&fr[1]));
            }
        }
    }
}
