//! The wired keyboard's vendor channel: USB 0C45:800A, collection usage page 0xFF13, usage 1, 64 byte feature reports (report id 0).
//! Ported from the maintainer's live sender (L99-LIVE-SENDER-R3, user-tested 2026-12-11). This is the ONLY file of the plugin that opens a device.
//! It is used only by `live`, which runs only while the user has switched live sending on, or when the user asks for a single send.
//! The 2.4G dongle (05AC:024F) and Bluetooth are not supported.

use crate::live_protocol::{self as proto, FRAME};
use hidapi::{HidApi, HidDevice};

pub const VID: u16 = 0x0C45;
pub const PID: u16 = 0x800A;
pub const USAGE_PAGE: u16 = 0xFF13;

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
    fn only_the_allowed_opcodes_are_ever_acknowledged_commands() {
        for (i, fr) in proto::frames(&proto::sample()).iter().enumerate() {
            if proto::expects_ack(i) {
                assert!(proto::ALLOWED_OPS.contains(&fr[1]));
            }
        }
    }
}
