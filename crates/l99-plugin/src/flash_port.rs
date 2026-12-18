//! P4: finding the screen in flash mode, and the serial transport of the wire layer.
//!
//! Evidence (owner's PnP lists of 2026-12-18): flash mode works only in the USB cable mode (Setting > Connection); Fn+X+0+6 makes the
//! touch screen go black and the screen appears as `USB\VID_EEEF&PID_268A\TEST_1.0`, a USB serial device (COM4 on the owner's PC); the
//! cable keyboard 0C45:800A stays present. Rule (owner): that instance present = the screen is in flash mode. The COM number is read,
//! never assumed. The reference project (gregbrunk BootloaderPort.swift, MIT) tells the modes apart the same way: the screen is EEEF:268A
//! in both; in bootloader mode its USB product is "USB_VCOM" with serial number "TEST_1.0" (Windows uses that serial as the instance
//! name), in normal mode "Generic CDC". It also requires exactly one such device, and opens the line with DTR and RTS low, as the
//! Windows capture did (SET_CONTROL_LINE_STATE 0).
//!
//! `discover` reads the registry (the instances and their port names) and asks Windows whether each port exists now. It opens nothing.
//! `SerialPort` (Windows, Cargo feature `device` only) is the `WireTransport` for a real port. Every flash still goes through
//! `l99_fw::flash::run`, which identifies the device (hello and flash id) and lets the caller's identity check refuse it before a single
//! block is written.

use std::time::{Duration, Instant};

pub const SCREEN_USB_KEY: &str = r"SYSTEM\CurrentControlSet\Enum\USB\VID_EEEF&PID_268A";
pub const FLASH_INSTANCE: &str = "TEST_1.0";
pub const CABLE_VID: u16 = 0x0C45;
pub const CABLE_PID: u16 = 0x800A;
/// The installer's line setting (the hello byte 0x08 belongs to 115200).
pub const BAUD: u32 = 115_200;

/// One USB instance of the screen as the registry knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenPort {
    pub instance: String,
    pub port: String,
    pub present: bool,
}

/// `COM` and 1 to 3 digits, nothing else.
pub fn valid_port_name(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    n.len() >= 4 && n.len() <= 6 && n.starts_with("COM") && n[3..].chars().all(|c| c.is_ascii_digit()) && !n[3..].starts_with('0')
}

/// The path that opens a port (`\\.\COM4`).
pub fn port_path(name: &str) -> Result<String, String> {
    if !valid_port_name(name) {
        return Err(format!("not a port name: {}", name));
    }
    Ok(format!(r"\\.\{}", name.to_ascii_uppercase()))
}

/// The flash-mode port: exactly one present instance named TEST_1.0. Anything else is a reason not to go on.
pub fn flash_target(ports: &[ScreenPort]) -> Result<String, String> {
    let hits: Vec<&ScreenPort> = ports.iter().filter(|p| p.present && p.instance.eq_ignore_ascii_case(FLASH_INSTANCE)).collect();
    match hits.len() {
        1 => {
            if valid_port_name(&hits[0].port) {
                Ok(hits[0].port.to_ascii_uppercase())
            } else {
                Err(format!("the flash-mode instance has no usable port name ({:?})", hits[0].port))
            }
        }
        0 => Err("NOT_IN_FLASH_MODE: USB\\VID_EEEF&PID_268A\\TEST_1.0 is not present. Switch the keyboard to the USB cable mode (Setting > Connection), press Fn+X+0+6 and wait until the touch screen is black.".to_string()),
        n => Err(format!("{} flash-mode instances are present; expected one", n)),
    }
}

/// Is the cable keyboard (0C45:800A) present? It is the precondition for Fn+X+0+6.
pub fn cable_keyboard_present() -> Result<bool, String> {
    let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
    let found = api.device_list().any(|d| d.vendor_id() == CABLE_VID && d.product_id() == CABLE_PID);
    Ok(found)
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub type Handle = *mut c_void;
    pub const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    pub const KEY_READ: u32 = 0x2_0019;
    pub const ERROR_SUCCESS: i32 = 0;
    pub const ERROR_NO_MORE_ITEMS: i32 = 259;

    #[link(name = "advapi32")]
    extern "system" {
        pub fn RegOpenKeyExW(hkey: isize, sub: *const u16, options: u32, sam: u32, result: *mut isize) -> i32;
        pub fn RegEnumKeyExW(hkey: isize, index: u32, name: *mut u16, name_len: *mut u32, reserved: *mut u32, class: *mut u16, class_len: *mut u32, time: *mut c_void) -> i32;
        pub fn RegQueryValueExW(hkey: isize, name: *const u16, reserved: *mut u32, kind: *mut u32, data: *mut u8, data_len: *mut u32) -> i32;
        pub fn RegCloseKey(hkey: isize) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn QueryDosDeviceW(name: *const u16, target: *mut u16, max: u32) -> u32;
    }

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn from_wide(v: &[u16]) -> String {
        let end = v.iter().position(|c| *c == 0).unwrap_or(v.len());
        String::from_utf16_lossy(&v[..end])
    }

    pub struct Key(pub isize);

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }

    pub fn open(parent: isize, sub: &str) -> Option<Key> {
        let w = wide(sub);
        let mut h: isize = 0;
        let rc = unsafe { RegOpenKeyExW(parent, w.as_ptr(), 0, KEY_READ, &mut h) };
        if rc == ERROR_SUCCESS {
            Some(Key(h))
        } else {
            None
        }
    }

    pub fn subkeys(k: &Key) -> Vec<String> {
        let mut out = Vec::new();
        let mut i = 0u32;
        loop {
            let mut buf = vec![0u16; 256];
            let mut len = buf.len() as u32;
            let rc = unsafe { RegEnumKeyExW(k.0, i, buf.as_mut_ptr(), &mut len, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
            if rc == ERROR_NO_MORE_ITEMS || rc != ERROR_SUCCESS {
                break;
            }
            out.push(from_wide(&buf[..len as usize]));
            i += 1;
            if i > 64 {
                break;
            }
        }
        out
    }

    pub fn string_value(k: &Key, name: &str) -> Option<String> {
        let w = wide(name);
        let mut buf = vec![0u16; 128];
        let mut len = (buf.len() * 2) as u32;
        let mut kind = 0u32;
        let rc = unsafe { RegQueryValueExW(k.0, w.as_ptr(), std::ptr::null_mut(), &mut kind, buf.as_mut_ptr() as *mut u8, &mut len) };
        if rc != ERROR_SUCCESS || kind != 1 {
            return None;
        }
        Some(from_wide(&buf[..(len as usize / 2).min(buf.len())]))
    }

    pub fn dos_device_exists(name: &str) -> bool {
        let w = wide(name);
        let mut buf = vec![0u16; 512];
        let n = unsafe { QueryDosDeviceW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        n > 0
    }
}

/// The screen's USB instances, their port names and whether each port exists now. Reads the registry; opens no port.
#[cfg(windows)]
pub fn discover() -> Result<Vec<ScreenPort>, String> {
    let root = match win::open(win::HKEY_LOCAL_MACHINE, SCREEN_USB_KEY) {
        Some(k) => k,
        None => return Ok(Vec::new()),
    };
    let mut out = Vec::new();
    for inst in win::subkeys(&root).iter() {
        let path = format!(r"{}\{}\Device Parameters", SCREEN_USB_KEY, inst);
        let port = win::open(win::HKEY_LOCAL_MACHINE, &path).and_then(|k| win::string_value(&k, "PortName")).unwrap_or_default();
        let present = valid_port_name(&port) && win::dos_device_exists(&port.to_ascii_uppercase());
        out.push(ScreenPort { instance: inst.clone(), port, present });
    }
    Ok(out)
}

#[cfg(not(windows))]
pub fn discover() -> Result<Vec<ScreenPort>, String> {
    Err("discover is Windows only".to_string())
}

// ------------------------------------------------------------------------------------------------ the real transport (feature device)
#[cfg(all(windows, feature = "device"))]
pub use serial::SerialPort;

#[cfg(all(windows, feature = "device"))]
mod serial {
    use super::win::{wide, Handle};
    use l99_fw::flash_wire::{TransportError, WireTransport};
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    #[repr(C)]
    #[derive(Default)]
    struct Dcb {
        dcb_length: u32,
        baud_rate: u32,
        flags: u32,
        w_reserved: u16,
        xon_lim: u16,
        xoff_lim: u16,
        byte_size: u8,
        parity: u8,
        stop_bits: u8,
        xon_char: i8,
        xoff_char: i8,
        error_char: i8,
        eof_char: i8,
        evt_char: i8,
        w_reserved1: u16,
    }

    #[repr(C)]
    #[derive(Default)]
    struct CommTimeouts {
        read_interval: u32,
        read_total_multiplier: u32,
        read_total_constant: u32,
        write_total_multiplier: u32,
        write_total_constant: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ComStat {
        flags: u32,
        in_queue: u32,
        out_queue: u32,
    }

    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const PURGE_RXABORT: u32 = 0x0002;
    const PURGE_RXCLEAR: u32 = 0x0008;
    const MAXDWORD: u32 = 0xFFFF_FFFF;
    const READ_SLICE_MS: u32 = 50;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(name: *const u16, access: u32, share: u32, sec: *mut c_void, disposition: u32, flags: u32, template: Handle) -> Handle;
        fn CloseHandle(h: Handle) -> i32;
        fn ReadFile(h: Handle, buf: *mut u8, len: u32, read: *mut u32, ov: *mut c_void) -> i32;
        fn WriteFile(h: Handle, buf: *const u8, len: u32, written: *mut u32, ov: *mut c_void) -> i32;
        fn GetCommState(h: Handle, dcb: *mut Dcb) -> i32;
        fn SetCommState(h: Handle, dcb: *const Dcb) -> i32;
        fn SetCommTimeouts(h: Handle, t: *const CommTimeouts) -> i32;
        fn PurgeComm(h: Handle, flags: u32) -> i32;
        fn ClearCommError(h: Handle, errors: *mut u32, stat: *mut ComStat) -> i32;
        fn GetLastError() -> u32;
    }

    fn last(what: &str) -> TransportError {
        TransportError::Io(format!("{} failed, win32 error {}", what, unsafe { GetLastError() }))
    }

    /// A serial port opened for the wire layer: 115200 8N1, DTR and RTS low (as the Windows capture), no flow control.
    pub struct SerialPort {
        h: Handle,
        timeout_ms: u64,
        pub name: String,
    }

    impl SerialPort {
        pub fn open(name: &str) -> Result<SerialPort, String> {
            let path = super::port_path(name)?;
            let w = wide(&path);
            let h = unsafe { CreateFileW(w.as_ptr(), GENERIC_READ | GENERIC_WRITE, 0, std::ptr::null_mut(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
            if h.is_null() || h as isize == -1 {
                return Err(format!("cannot open {} (win32 error {}); is another program using it?", path, unsafe { GetLastError() }));
            }
            let mut p = SerialPort { h, timeout_ms: 1000, name: name.to_ascii_uppercase() };
            let mut dcb = Dcb::default();
            dcb.dcb_length = std::mem::size_of::<Dcb>() as u32;
            if unsafe { GetCommState(p.h, &mut dcb) } == 0 {
                return Err(format!("{:?}", last("GetCommState")));
            }
            dcb.baud_rate = super::BAUD;
            dcb.byte_size = 8;
            dcb.parity = 0;
            dcb.stop_bits = 0;
            // fBinary only: DTR_CONTROL_DISABLE and RTS_CONTROL_DISABLE (lines low), no parity check, no flow control
            dcb.flags = 0x0000_0001;
            if unsafe { SetCommState(p.h, &dcb) } == 0 {
                return Err(format!("{:?}", last("SetCommState")));
            }
            p.apply_timeouts().map_err(|e| format!("{:?}", e))?;
            unsafe {
                PurgeComm(p.h, PURGE_RXABORT | PURGE_RXCLEAR);
            }
            Ok(p)
        }

        fn apply_timeouts(&mut self) -> Result<(), TransportError> {
            // a read returns as soon as one byte is there, or after READ_SLICE_MS with nothing
            let t = CommTimeouts { read_interval: MAXDWORD, read_total_multiplier: MAXDWORD, read_total_constant: READ_SLICE_MS, write_total_multiplier: 0, write_total_constant: 2000 };
            if unsafe { SetCommTimeouts(self.h, &t) } == 0 {
                return Err(last("SetCommTimeouts"));
            }
            Ok(())
        }
    }

    impl Drop for SerialPort {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.h);
            }
        }
    }

    impl WireTransport for SerialPort {
        fn send(&mut self, bytes: &[u8]) -> Result<(), TransportError> {
            let mut done = 0usize;
            while done < bytes.len() {
                let mut n = 0u32;
                let ok = unsafe { WriteFile(self.h, bytes[done..].as_ptr(), (bytes.len() - done) as u32, &mut n, std::ptr::null_mut()) };
                if ok == 0 {
                    return Err(last("WriteFile"));
                }
                if n == 0 {
                    return Err(TransportError::Io("WriteFile wrote nothing within 2 s".to_string()));
                }
                done += n as usize;
            }
            Ok(())
        }

        fn receive_exact(&mut self, size: usize) -> Result<Vec<u8>, TransportError> {
            let mut out = vec![0u8; size];
            let mut got = 0usize;
            let deadline = Instant::now() + Duration::from_millis(self.timeout_ms);
            while got < size {
                let mut n = 0u32;
                let ok = unsafe { ReadFile(self.h, out[got..].as_mut_ptr(), (size - got) as u32, &mut n, std::ptr::null_mut()) };
                if ok == 0 {
                    return Err(last("ReadFile"));
                }
                got += n as usize;
                if got < size && Instant::now() >= deadline {
                    return Err(TransportError::Timeout);
                }
            }
            Ok(out)
        }

        fn clear_input(&mut self) -> Result<(), TransportError> {
            if unsafe { PurgeComm(self.h, PURGE_RXABORT | PURGE_RXCLEAR) } == 0 {
                return Err(last("PurgeComm"));
            }
            Ok(())
        }

        fn pending(&mut self) -> Result<usize, TransportError> {
            let mut errors = 0u32;
            let mut st = ComStat::default();
            if unsafe { ClearCommError(self.h, &mut errors, &mut st) } == 0 {
                return Err(last("ClearCommError"));
            }
            Ok(st.in_queue as usize)
        }

        fn set_timeout_ms(&mut self, ms: u64) -> Result<(), TransportError> {
            self.timeout_ms = ms.max(1);
            Ok(())
        }

        fn pause_ms(&mut self, ms: u64) {
            std::thread::sleep(Duration::from_millis(ms));
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn the_dcb_has_the_windows_size() {
            assert_eq!(std::mem::size_of::<super::Dcb>(), 28);
            assert_eq!(std::mem::size_of::<super::CommTimeouts>(), 20);
            assert_eq!(std::mem::size_of::<super::ComStat>(), 12);
        }
    }
}

/// The bootloader's "run the firmware" request, `4F 08008000` with the screen CRC32 of bytes 0..11 at byte 12, padded to 64 bytes.
/// Layout from the reference project (ISPProtocol.swift, MIT) and the Windows capture of a restore, where the installer sent it last.
/// It has no reply. The reference project found that a bare 4F on a fresh connection is ignored and that it works after a hello on the
/// same connection, so flash_run sends it only after identifying the screen. It writes nothing to the flash.
pub fn restart_request() -> [u8; 64] {
    let mut b = [0u8; 64];
    b[0] = 0x4F;
    b[1..5].copy_from_slice(&0x0800_8000u32.to_le_bytes());
    let c = l99_fw::hash::crc32_screen(&b[..12]);
    b[12..16].copy_from_slice(&c.to_le_bytes());
    b
}

/// Wait until the flash-mode instance has gone and another instance of the screen is present (normal mode). Reads the registry only.
pub fn wait_for_normal_mode(timeout: Duration) -> Result<String, String> {
    let t0 = Instant::now();
    loop {
        let ports = discover()?;
        let flash = ports.iter().any(|p| p.present && p.instance.eq_ignore_ascii_case(FLASH_INSTANCE));
        let normal: Vec<&ScreenPort> = ports.iter().filter(|p| p.present && !p.instance.eq_ignore_ascii_case(FLASH_INSTANCE)).collect();
        if !flash && normal.len() == 1 {
            return Ok(format!("{} ({})", normal[0].port, normal[0].instance));
        }
        if t0.elapsed() >= timeout {
            return Err(format!("after {} s: flash-mode instance present={}, normal instances present={}", timeout.as_secs(), flash, normal.len()));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Wait until the flash-mode port appears (or the time is up). Reads the registry every half second; opens nothing.
pub fn wait_for_flash_port(timeout: Duration) -> Result<String, String> {
    let t0 = Instant::now();
    loop {
        let ports = discover()?;
        match flash_target(&ports) {
            Ok(p) => return Ok(p),
            Err(e) => {
                if t0.elapsed() >= timeout {
                    return Err(e);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(i: &str, p: &str, present: bool) -> ScreenPort {
        ScreenPort { instance: i.to_string(), port: p.to_string(), present }
    }

    #[test]
    fn the_restart_request_has_the_captured_layout() {
        let r = restart_request();
        assert_eq!(&r[..16], &[0x4F, 0x00, 0x80, 0x00, 0x08, 0, 0, 0, 0, 0, 0, 0, 0x35, 0x3A, 0x17, 0x77]);
        assert!(r[16..].iter().all(|v| *v == 0));
    }

    #[test]
    fn port_names_are_checked() {
        assert!(valid_port_name("COM4"));
        assert!(valid_port_name("com12"));
        assert!(!valid_port_name("COM"));
        assert!(!valid_port_name("COM04"));
        assert!(!valid_port_name("LPT1"));
        assert!(!valid_port_name("COM4;DEL"));
        assert_eq!(port_path("com4").unwrap(), r"\\.\COM4");
        assert!(port_path("COMX").is_err());
    }

    #[test]
    fn only_a_present_test_instance_is_the_flash_port() {
        assert_eq!(flash_target(&[sp("TEST_1.0", "COM4", true)]).unwrap(), "COM4");
        assert!(flash_target(&[sp("TEST_1.0", "COM4", false)]).unwrap_err().starts_with("NOT_IN_FLASH_MODE"));
        assert!(flash_target(&[sp("6&ABCDEF&0&3", "COM6", true)]).unwrap_err().starts_with("NOT_IN_FLASH_MODE"));
        assert_eq!(flash_target(&[sp("6&ABCDEF&0&3", "COM6", true), sp("TEST_1.0", "COM4", true)]).unwrap(), "COM4");
        assert!(flash_target(&[sp("TEST_1.0", "", true)]).is_err());
        assert!(flash_target(&[]).is_err());
    }
}
