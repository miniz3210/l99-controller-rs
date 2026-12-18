//! The wire layer of a flash: the bytes that go to the screen, and a `FlashLink` that speaks them.
//!
//! SOURCES. Everything here is taken from two places and from nothing else: the source of the maintainer's installer that made the flashes of
//! 2026-12-11 (modules `protocol`, `bootprobe`, `interface_offline`, `flash_parity_offline`, `installer_offline`, `live_integration`, `readonly_identity`), and the console logs of
//! those flashes (the 121 progress replies and the final reply of the verify step). Where the source and the logs say the same, the code does what they say; where only the
//! source says something (for example how a lost reply is repeated), the code does it the way the source does and the documentation says that it was not seen in a log.
//!
//! WHAT THIS IS NOT. There is no serial port, no USB and no process code in this file: the bytes go through the trait `WireTransport`, and the only implementors that exist are the
//! simulations of `flash_replay`. Opening the screen's port (and checking its Windows device identity) is a separate step that needs the owner's explicit approval. There is NO packet for
//! restarting the device: after a successful verify the engine asks the user to power cycle.
//!
//! THE CONVERSATION (all frames are 64 bytes to the device and 63 bytes back, except the data blocks):
//! * hello `4B 30` (nonce - 1) and `4B 32` (nonce): bytes 4 to 8 the nonce, bytes 8 to 12 a CRC32 over the first 8 bytes and the key 0x1971168B; the reply `4B ..` carries the proof
//!   (CRC32 over the request's first 8 bytes, the key and the letters POTL) and, in bytes 9 to 19, the device information. The screen answers with the information that this code calls
//!   the captured profile.
//! * flash id `6D 01 00` and `6D 01 01`: the replies `7D AA EF FF 00 ..` and `7D 21 AA EF 00 ..` are the captured profile of the screen's flash chip.
//! * address mode `6F 02`: the reply starts with `7F`.
//! * data blocks `6C`: offset (4 bytes), a toggle (0 or 1, switched after every accepted block), the length (2 bytes), the data (up to 2048 bytes) and a CRC32 over everything before it;
//!   the reply `7C <toggle>`. A block that was not acknowledged is sent again with the same toggle.
//! * verify `6E`: size, the CRC32 of the whole image and a CRC32 over those fields. The device then sends one reply for every megabyte it has read back (`7E 30 <position>`), and at the end
//!   `7E 31 <crc> <size>` (match) or `7E 32 <crc>` (mismatch). The logs show 121 progress replies, 1 MiB apart, and then `7E 31`, for the image of 127,599,044 bytes.

use crate::flash::{FlashLink, FlashPlan, Identity, IdentityVerdict, LinkError, VerifyOutcome};

pub const REQUEST_LEN: usize = 64;
pub const REPLY_LEN: usize = 63;
/// The largest block of image data in one `6C` packet.
pub const BLOCK_SIZE: usize = 2048;
/// The size of the screen's flash; no image may be larger.
pub const MAX_IMAGE: usize = 0x0800_0000;
pub const HELLO_KEY: u32 = 0x1971_168B;
/// The installer waits this long before a hello, a flash id or the address mode request.
pub const PAUSE_BEFORE_COMMAND_MS: u64 = 60;
/// The installer waits this long for each reply of the verify step.
pub const VERIFY_TIMEOUT_MS: u64 = 5000;
pub const MAX_VERIFY_FRAMES: usize = 65_536;
/// A `7E 31` is only believed when the last progress position is at most this far from the end of the image (the progress replies come once per megabyte).
pub const VERIFY_LAG: u64 = 0x10_0000;
/// The device information that the screen's hello reply carries.
pub const CAPTURED_INFO: [u8; 10] = [0x01, 0x17, 0x01, 0x24, 0x81, 0x00, 0xBA, 0xEE, 0x50, 0x4F];
pub const FLASH_ID0: [u8; 4] = [0xAA, 0xEF, 0xFF, 0x00];
pub const FLASH_ID1: [u8; 4] = [0x21, 0xAA, 0xEF, 0x00];
/// The information and the two flash ids together: what `identify` gives as `Identity::raw` for the screen.
pub const CAPTURED_IDENTITY_RAW: [u8; 18] = [
    0x01, 0x17, 0x01, 0x24, 0x81, 0x00, 0xBA, 0xEE, 0x50, 0x4F, 0xAA, 0xEF, 0xFF, 0x00, 0x21, 0xAA, 0xEF, 0x00,
];

// ---------------------------------------------------------------------------------------------------- CRC
const fn make_crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut n = 0usize;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[n] = c;
        n += 1;
    }
    t
}

static CRC_TABLE: [u32; 256] = make_crc_table();

/// The screen's CRC32 (reflected 0xEDB88320, start value 0, no final xor), continued over more data: `crc_update(crc_update(0, a), b)` equals the CRC of `a` followed by `b`.
pub fn crc_update(start: u32, data: &[u8]) -> u32 {
    let mut c = start;
    for &b in data {
        c = CRC_TABLE[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02X}", x)).collect::<Vec<String>>().join("")
}

// ---------------------------------------------------------------------------------------------------- the frames
/// A hello (target 0x30 or 0x32). `fast` is the setting for a faster line; the installer sends 0x08 at 115200.
pub fn hello_request(target: u8, nonce: u32, fast: bool) -> Result<[u8; REQUEST_LEN], String> {
    if target != 0x30 && target != 0x32 {
        return Err("HELLO_TARGET_FORBIDDEN".to_string());
    }
    let mut p = [0u8; REQUEST_LEN];
    p[..4].copy_from_slice(&[0x4B, target, 0x4C, 0x54]);
    p[4..8].copy_from_slice(&nonce.to_le_bytes());
    let mut auth = p[..8].to_vec();
    auth.extend_from_slice(&HELLO_KEY.to_le_bytes());
    p[8..12].copy_from_slice(&crc_update(0, &auth).to_le_bytes());
    p[12..17].copy_from_slice(&[0xE8, 0x17, 0x00, 0x00, if fast { 0x7F } else { 0x08 }]);
    Ok(p)
}

/// The proof the device must give for a hello: CRC32 over the request's first 8 bytes, the key and the letters POTL.
pub fn hello_proof(request: &[u8]) -> u32 {
    let mut v = request[..8].to_vec();
    v.extend_from_slice(&HELLO_KEY.to_le_bytes());
    v.extend_from_slice(b"POTL");
    crc_update(0, &v)
}

/// Check a hello reply against its request; gives the 10 bytes of device information.
pub fn check_hello_reply(request: &[u8], reply: &[u8]) -> Result<[u8; 10], String> {
    if request.len() != REQUEST_LEN || request[0] != 0x4B || (request[1] != 0x30 && request[1] != 0x32) || reply.len() != REPLY_LEN || reply[0] != 0x4B {
        return Err("HANDSHAKE_FRAME_INVALID".to_string());
    }
    if reply[1..5] != hello_proof(request).to_le_bytes() {
        return Err("HANDSHAKE_AUTH_INVALID".to_string());
    }
    let mut info = [0u8; 10];
    info.copy_from_slice(&reply[9..19]);
    Ok(info)
}

/// `6D 01 <selector>`; the selector is 0 or 1.
pub fn flash_id_request(selector: u8) -> Result<[u8; REQUEST_LEN], String> {
    if selector > 1 {
        return Err("FLASH_SELECTOR_INVALID".to_string());
    }
    let mut p = [0u8; REQUEST_LEN];
    p[..3].copy_from_slice(&[0x6D, 0x01, selector]);
    Ok(p)
}

/// The 4 bytes after the `7D` of a flash id reply.
pub fn check_flash_id_reply(reply: &[u8]) -> Result<[u8; 4], String> {
    if reply.len() != REPLY_LEN || reply[0] != 0x7D {
        return Err("FLASH_ID_FRAME_INVALID".to_string());
    }
    Ok([reply[1], reply[2], reply[3], reply[4]])
}

pub fn address_mode_request() -> [u8; REQUEST_LEN] {
    let mut p = [0u8; REQUEST_LEN];
    p[0] = 0x6F;
    p[1] = 0x02;
    p
}

pub fn check_address_mode_reply(reply: &[u8]) -> Result<(), String> {
    if reply.len() != REPLY_LEN || reply[0] != 0x7F {
        return Err("ADDRESS_MODE_REPLY_INVALID".to_string());
    }
    Ok(())
}

/// A `6C` packet: offset, toggle, length, data and a CRC32 over all of that. At most 2048 bytes of data, never past the end of the screen's flash.
pub fn data_packet(offset: usize, toggle: u8, data: &[u8]) -> Result<Vec<u8>, String> {
    if data.is_empty() || data.len() > BLOCK_SIZE || toggle > 1 || offset.checked_add(data.len()).map_or(true, |end| end > MAX_IMAGE) {
        return Err("DATA_BOUNDS".to_string());
    }
    let mut p: Vec<u8> = Vec::with_capacity(data.len() + 12);
    p.push(0x6C);
    p.extend_from_slice(&(offset as u32).to_le_bytes());
    p.push(toggle);
    p.extend_from_slice(&(data.len() as u16).to_le_bytes());
    p.extend_from_slice(data);
    let c = crc_update(0, &p);
    p.extend_from_slice(&c.to_le_bytes());
    Ok(p)
}

/// The block is acknowledged by `7C <toggle>`.
pub fn data_ack_ok(reply: &[u8], toggle: u8) -> bool {
    toggle <= 1 && reply.len() >= 2 && reply[0] == 0x7C && reply[1] == toggle
}

/// `6E`: the size of the image, the CRC32 of the whole image, and a CRC32 over those two fields.
pub fn verify_request(size: usize, image_crc: u32) -> Result<[u8; REQUEST_LEN], String> {
    if size == 0 || size > MAX_IMAGE {
        return Err("VERIFY_SIZE_INVALID".to_string());
    }
    let mut p = [0u8; REQUEST_LEN];
    p[0] = 0x6E;
    p[5..9].copy_from_slice(&(size as u32).to_le_bytes());
    p[9..13].copy_from_slice(&image_crc.to_le_bytes());
    let c = crc_update(0, &p[..13]);
    p[13..17].copy_from_slice(&c.to_le_bytes());
    Ok(p)
}

/// What a reply of the verify step says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifyReply {
    /// `7E 30`: the device has read back up to this position (bytes of the image; the logs show multiples of 1 MiB).
    Progress { position: u32 },
    /// `7E 31`: finished. `crc` is the CRC32 the device computed; `size` is what bytes 6 to 10 hold (the logs show the image size; it is not checked).
    Done { crc: u32, size: u32 },
    /// `7E 32`: finished with a CRC mismatch; `device_crc` is the CRC32 the device computed.
    Mismatch { device_crc: u32 },
    /// Any other `7E xx`.
    Other(u8),
}

pub fn parse_verify_reply(reply: &[u8]) -> Result<VerifyReply, String> {
    if reply.len() != REPLY_LEN || reply[0] != 0x7E {
        return Err("VERIFY_FRAME_INVALID".to_string());
    }
    let word = |i: usize| u32::from_le_bytes([reply[i], reply[i + 1], reply[i + 2], reply[i + 3]]);
    Ok(match reply[1] {
        0x30 => VerifyReply::Progress { position: word(2) },
        0x31 => VerifyReply::Done { crc: word(2), size: word(6) },
        0x32 => VerifyReply::Mismatch { device_crc: word(2) },
        c => VerifyReply::Other(c),
    })
}

// ---------------------------------------------------------------------------------------------------- the transport
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    /// No reply in time.
    Timeout,
    Io(String),
}

/// Bytes to the device and bytes back. The implementors that exist are simulations; the real one (a serial port) is not part of this repository yet.
pub trait WireTransport {
    fn send(&mut self, bytes: &[u8]) -> Result<(), TransportError>;
    /// Exactly `size` bytes, or `Timeout`.
    fn receive_exact(&mut self, size: usize) -> Result<Vec<u8>, TransportError>;
    /// Throw away what has arrived and was not read.
    fn clear_input(&mut self) -> Result<(), TransportError>;
    /// How many bytes have arrived and were not read.
    fn pending(&mut self) -> Result<usize, TransportError>;
    fn set_timeout_ms(&mut self, ms: u64) -> Result<(), TransportError>;
    fn pause_ms(&mut self, ms: u64);
}

fn map_t(e: TransportError) -> LinkError {
    match e {
        TransportError::Timeout => LinkError::NoAnswer,
        TransportError::Io(s) => LinkError::Io(s),
    }
}

// ---------------------------------------------------------------------------------------------------- the link
/// A `FlashLink` over a `WireTransport`. One link is one session: `identify`, `begin`, the blocks in order from offset 0, then `verify`.
pub struct WireLink<T: WireTransport> {
    t: T,
    nonce: u32,
    total: u64,
    next_offset: u64,
    toggle: u8,
    crc: u32,
    began: bool,
    resend: bool,
    /// how far behind the end the last verify progress report may be (VERIFY_LAG for the captured profile)
    verify_lag: u64,
    /// the last verify progress position reported by the device
    last_progress: u64,
}

impl<T: WireTransport> WireLink<T> {
    /// `session_nonce` is the number the hello carries (the installer takes a random one for every session).
    pub fn new(transport: T, session_nonce: u32) -> WireLink<T> {
        WireLink { t: transport, nonce: session_nonce, total: 0, next_offset: 0, toggle: 0, crc: 0, began: false, resend: false, verify_lag: VERIFY_LAG, last_progress: 0 }
    }

    /// For a device of another profile: how far behind the end the last progress report may be. The final CRC must still match.
    pub fn set_verify_lag(&mut self, lag: u64) {
        self.verify_lag = lag;
    }

    /// After a verify: how many bytes before the end the device's last progress report was.
    pub fn observed_lag(&self) -> u64 {
        self.total.saturating_sub(self.last_progress)
    }

    pub fn transport(&self) -> &T {
        &self.t
    }

    pub fn into_transport(self) -> T {
        self.t
    }

    /// One request and one reply, the way the installer does it for the commands: no stray bytes pending, a pause, send, read 63 bytes.
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, LinkError> {
        let pending = self.t.pending().map_err(map_t)?;
        if pending != 0 {
            return Err(LinkError::Refused(format!("STRAY_BYTES_BEFORE_COMMAND_{:02X}", request.first().copied().unwrap_or(0))));
        }
        self.t.pause_ms(PAUSE_BEFORE_COMMAND_MS);
        self.t.send(request).map_err(map_t)?;
        self.t.receive_exact(REPLY_LEN).map_err(map_t)
    }
}

impl<T: WireTransport> FlashLink for WireLink<T> {
    fn identify(&mut self) -> Result<Identity, LinkError> {
        let h30 = hello_request(0x30, self.nonce.wrapping_sub(1), false).map_err(LinkError::Refused)?;
        let r30 = self.exchange(&h30)?;
        let info30 = check_hello_reply(&h30, &r30).map_err(LinkError::Refused)?;
        let h32 = hello_request(0x32, self.nonce, false).map_err(LinkError::Refused)?;
        let r32 = self.exchange(&h32)?;
        let info32 = check_hello_reply(&h32, &r32).map_err(LinkError::Refused)?;
        if info30 != info32 {
            return Err(LinkError::Refused("the two hello answers carry different device information".to_string()));
        }
        let f0 = flash_id_request(0).map_err(LinkError::Refused)?;
        let r0 = self.exchange(&f0)?;
        let id0 = check_flash_id_reply(&r0).map_err(LinkError::Refused)?;
        let f1 = flash_id_request(1).map_err(LinkError::Refused)?;
        let r1 = self.exchange(&f1)?;
        let id1 = check_flash_id_reply(&r1).map_err(LinkError::Refused)?;
        let mut raw: Vec<u8> = info32.to_vec();
        raw.extend_from_slice(&id0);
        raw.extend_from_slice(&id1);
        let label = if raw[..] == CAPTURED_IDENTITY_RAW[..] {
            "the screen with the captured profile".to_string()
        } else {
            format!("a device with an unknown profile ({})", hex(&raw))
        };
        Ok(Identity { raw, label })
    }

    fn begin(&mut self, total: u64) -> Result<(), LinkError> {
        if total == 0 || total > MAX_IMAGE as u64 {
            return Err(LinkError::Refused("IMAGE_SIZE_OUT_OF_BOUNDS".to_string()));
        }
        let reply = self.exchange(&address_mode_request())?;
        check_address_mode_reply(&reply).map_err(LinkError::Refused)?;
        self.total = total;
        self.next_offset = 0;
        self.toggle = 0;
        self.crc = 0;
        self.began = true;
        self.resend = false;
        Ok(())
    }

    fn write_block(&mut self, offset: u64, data: &[u8]) -> Result<(), LinkError> {
        if !self.began {
            return Err(LinkError::Refused("the address mode was not entered".to_string()));
        }
        if offset != self.next_offset {
            return Err(LinkError::Refused(format!("OFFSET_OUT_OF_ORDER expected {} got {}", self.next_offset, offset)));
        }
        if offset + data.len() as u64 > self.total {
            return Err(LinkError::Refused("the block is past the end of the image".to_string()));
        }
        let packet = data_packet(offset as usize, self.toggle, data).map_err(LinkError::Refused)?;
        if self.resend {
            // the installer clears the input before every repeat of a block
            self.t.clear_input().map_err(map_t)?;
        }
        if let Err(e) = self.t.send(&packet) {
            self.resend = true;
            return Err(map_t(e));
        }
        match self.t.receive_exact(REPLY_LEN) {
            Ok(reply) => {
                if data_ack_ok(&reply, self.toggle) {
                    self.crc = crc_update(self.crc, data);
                    self.next_offset += data.len() as u64;
                    self.toggle ^= 1;
                    self.resend = false;
                    Ok(())
                } else {
                    self.resend = true;
                    Err(LinkError::Nack)
                }
            }
            Err(e) => {
                self.resend = true;
                Err(map_t(e))
            }
        }
    }

    fn verify(&mut self, on_progress: &mut dyn FnMut(u64, u64)) -> Result<VerifyOutcome, LinkError> {
        if !self.began || self.next_offset != self.total {
            return Err(LinkError::Refused("CHUNKS_NOT_COMPLETE".to_string()));
        }
        let request = verify_request(self.total as usize, self.crc).map_err(LinkError::Refused)?;
        self.t.set_timeout_ms(VERIFY_TIMEOUT_MS).map_err(map_t)?;
        self.t.send(&request).map_err(map_t)?;
        let mut last: u64 = 0;
        let mut checks: u32 = 0;
        for _ in 0..MAX_VERIFY_FRAMES {
            let reply = self.t.receive_exact(REPLY_LEN).map_err(map_t)?;
            match parse_verify_reply(&reply).map_err(LinkError::Refused)? {
                VerifyReply::Mismatch { .. } => return Ok(VerifyOutcome::Mismatch),
                VerifyReply::Other(c) => return Ok(VerifyOutcome::Other(c)),
                VerifyReply::Progress { position } => {
                    let p = position as u64;
                    if p < last {
                        return Err(LinkError::Refused("VERIFY_BACKWARDS".to_string()));
                    }
                    last = p;
                    self.last_progress = p;
                    checks += 1;
                    on_progress(last.min(self.total), self.total);
                }
                VerifyReply::Done { crc, .. } => {
                    if checks == 0 {
                        return Err(LinkError::Refused("VERIFY_NO_CHECKED_PROGRESS".to_string()));
                    }
                    if crc != self.crc {
                        return Ok(VerifyOutcome::Mismatch);
                    }
                    if last.saturating_add(self.verify_lag) < self.total {
                        return Err(LinkError::Refused(format!("VERIFY_PROGRESS_INCOMPLETE last position 0x{:X}", last)));
                    }
                    on_progress(self.total, self.total);
                    return Ok(VerifyOutcome::Match);
                }
            }
        }
        Err(LinkError::Refused("VERIFY_POLL_LIMIT_EXCEEDED".to_string()))
    }
}

/// The caller's decision about the device that `identify` found: only the captured profile of the screen is accepted.
pub fn identity_verdict(i: &Identity) -> IdentityVerdict {
    if i.raw[..] == CAPTURED_IDENTITY_RAW[..] {
        IdentityVerdict::Accept
    } else {
        IdentityVerdict::Refuse(format!("the device answered with {}, which is not the captured profile of the screen", hex(&i.raw)))
    }
}

/// The plan of a real flash: blocks of 2048 bytes, and the installer's three transmissions of a block (one try and two repeats, without a wait).
pub fn plan_for<'a>(image: &'a [u8], name: &str) -> FlashPlan<'a> {
    let mut p = FlashPlan::new(image, name, BLOCK_SIZE);
    p.max_retries = 2;
    p.retry_wait_ms = 0;
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash::{run, FlashReport, Phase, Progress};
    use crate::flash_replay::{log_1539_verify_frames, log_1750_verify_frames, log_reply, FrameReplay, ScriptedDevice, VerifyScript};
    use crate::flash_sim::{SimClock, SimLink};
    use crate::hash::crc32_screen;
    use std::sync::atomic::AtomicBool;

    fn image(n: usize) -> Vec<u8> {
        (0..n).map(|i| ((i * 29 + 5) % 251) as u8).collect()
    }

    fn small_device() -> ScriptedDevice {
        let mut d = ScriptedDevice::new();
        d.progress_step = 1024;
        d
    }

    fn flash(dev: ScriptedDevice, img: &[u8], retries: u32, verdict: &dyn Fn(&Identity) -> IdentityVerdict) -> (FlashReport, Vec<Progress>, ScriptedDevice) {
        let mut link = WireLink::new(dev, 0x0102_0304);
        let mut plan = plan_for(img, "t.bin");
        plan.max_retries = retries;
        plan.min_report_ms = 0;
        let clock = SimClock::new();
        let cancel = AtomicBool::new(false);
        let mut ev: Vec<Progress> = Vec::new();
        let rep = run(&mut link, &plan, &clock, verdict, &cancel, &mut |p: &Progress| ev.push(p.clone()));
        (rep, ev, link.into_transport())
    }

    fn chunk_info(p: &[u8]) -> (u64, u8, usize) {
        (u32::from_le_bytes([p[1], p[2], p[3], p[4]]) as u64, p[5], u16::from_le_bytes([p[6], p[7]]) as usize)
    }

    fn first_bytes(dev: &ScriptedDevice) -> Vec<u8> {
        dev.log.iter().map(|p| p[0]).collect()
    }

    /// A link that is ready to verify an image of `total` bytes whose CRC32 is `crc`, and the replies it will get.
    fn replay_verify(total: u64, crc: u32, frames: Vec<Vec<u8>>) -> (Result<VerifyOutcome, LinkError>, Vec<(u64, u64)>) {
        let mut link = WireLink { t: FrameReplay::new(frames), nonce: 0, total, next_offset: total, toggle: 0, crc, began: true, resend: false, verify_lag: VERIFY_LAG, last_progress: 0 };
        let mut seen: Vec<(u64, u64)> = Vec::new();
        let r = link.verify(&mut |p: u64, t: u64| seen.push((p, t)));
        (r, seen)
    }

    fn refused_with(r: Result<VerifyOutcome, LinkError>, word: &str) {
        match r {
            Err(LinkError::Refused(m)) => assert!(m.contains(word), "{} / {}", m, word),
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn the_crc_table_matches_the_bit_by_bit_crc_and_streams() {
        assert_eq!(crc_update(0, b"123456789"), 0x2DFD_2D88, "the reference value of the installer's tests");
        assert_eq!(crc_update(0, b""), 0);
        assert_eq!(crc_update(crc_update(0, b"12345"), b"6789"), crc_update(0, b"123456789"));
        let big = image(10_000);
        assert_eq!(crc_update(0, &big), crc32_screen(&big), "the same CRC as the one the image tools use");
    }

    #[test]
    fn the_hello_has_the_layout_of_the_installer() {
        // vectors computed with an independent implementation of the installer's code
        assert_eq!(hex(&hello_request(0x30, 0x1234_5678, false).unwrap()[..17]), "4B304C5478563412C8766408E817000008");
        assert_eq!(hex(&hello_request(0x32, 0x1234_5678, false).unwrap()[..17]), "4B324C547856341209CF0850E817000008");
        assert_eq!(hex(&hello_request(0x32, 0x1234_5678, true).unwrap()[..17]), "4B324C547856341209CF0850E81700007F");
        assert!(hello_request(0x30, 1, false).unwrap()[17..].iter().all(|b| *b == 0));
        assert_eq!(hello_request(0x31, 1, false).unwrap_err(), "HELLO_TARGET_FORBIDDEN");
        assert_eq!(hello_request(0x4F, 1, false).unwrap_err(), "HELLO_TARGET_FORBIDDEN");
        assert_eq!(hello_proof(&hello_request(0x30, 0x1234_5678, false).unwrap()), 0xFDB9_A42E);
    }

    #[test]
    fn a_hello_reply_needs_the_right_proof_and_gives_the_information() {
        let req = hello_request(0x32, 7, false).unwrap();
        let mut rep = vec![0u8; REPLY_LEN];
        rep[0] = 0x4B;
        rep[1..5].copy_from_slice(&hello_proof(&req).to_le_bytes());
        rep[9..19].copy_from_slice(&CAPTURED_INFO);
        assert_eq!(check_hello_reply(&req, &rep).unwrap(), CAPTURED_INFO);
        let mut bad = rep.clone();
        bad[1] ^= 1;
        assert_eq!(check_hello_reply(&req, &bad).unwrap_err(), "HANDSHAKE_AUTH_INVALID");
        let mut wrong_start = rep.clone();
        wrong_start[0] = 0x4A;
        assert_eq!(check_hello_reply(&req, &wrong_start).unwrap_err(), "HANDSHAKE_FRAME_INVALID");
        assert_eq!(check_hello_reply(&req, &rep[..62]).unwrap_err(), "HANDSHAKE_FRAME_INVALID");
        assert_eq!(check_hello_reply(&req[..63], &rep).unwrap_err(), "HANDSHAKE_FRAME_INVALID");
    }

    #[test]
    fn flash_id_and_address_mode_frames() {
        assert_eq!(&flash_id_request(0).unwrap()[..4], &[0x6D, 1, 0, 0]);
        assert_eq!(&flash_id_request(1).unwrap()[..3], &[0x6D, 1, 1]);
        assert_eq!(flash_id_request(2).unwrap_err(), "FLASH_SELECTOR_INVALID");
        let mut r = vec![0u8; REPLY_LEN];
        r[0] = 0x7D;
        r[1..5].copy_from_slice(&FLASH_ID0);
        assert_eq!(check_flash_id_reply(&r).unwrap(), FLASH_ID0);
        r[0] = 0x7C;
        assert!(check_flash_id_reply(&r).is_err());
        let a = address_mode_request();
        assert_eq!((a.len(), a[0], a[1]), (64, 0x6F, 0x02));
        assert!(a[2..].iter().all(|b| *b == 0));
        let mut ok = vec![0u8; REPLY_LEN];
        ok[0] = 0x7F;
        assert!(check_address_mode_reply(&ok).is_ok());
        assert!(check_address_mode_reply(&ok[..10]).is_err());
        ok[0] = 0x7E;
        assert!(check_address_mode_reply(&ok).is_err());
    }

    #[test]
    fn a_data_packet_has_the_layout_of_the_installer() {
        assert_eq!(hex(&data_packet(0, 0, &[1, 2, 3]).unwrap()), "6C00000000000300010203202793B7");
        let ten: Vec<u8> = (0u8..10).collect();
        assert_eq!(hex(&data_packet(0x1234, 1, &ten).unwrap()), "6C34120000010A00000102030405060708093BA80841");
        let full = data_packet(0, 0, &vec![0xAB; BLOCK_SIZE]).unwrap();
        assert_eq!(full.len(), 2060, "the installer's largest request");
        // the CRC is over everything before it
        let n = full.len();
        assert_eq!(u32::from_le_bytes([full[n - 4], full[n - 3], full[n - 2], full[n - 1]]), crc_update(0, &full[..n - 4]));
        assert!(data_packet(0, 0, &[]).is_err());
        assert!(data_packet(0, 0, &vec![0; BLOCK_SIZE + 1]).is_err());
        assert!(data_packet(0, 2, &[1]).is_err());
        assert!(data_packet(MAX_IMAGE, 0, &[1]).is_err());
        assert!(data_packet(MAX_IMAGE - 1, 1, &[1]).is_ok());
        assert!(data_packet(usize::MAX, 0, &[1]).is_err());
    }

    #[test]
    fn an_acknowledgement_is_seven_c_and_the_toggle() {
        assert!(data_ack_ok(&[0x7C, 1], 1));
        assert!(data_ack_ok(&[0x7C, 0, 0, 0], 0));
        assert!(!data_ack_ok(&[0x7C, 0], 1));
        assert!(!data_ack_ok(&[0x7C], 0));
        assert!(!data_ack_ok(&[0x7D, 0], 0));
        assert!(!data_ack_ok(&[0x7C, 2], 2));
    }

    #[test]
    fn the_verify_request_has_the_layout_of_the_installer() {
        assert_eq!(hex(&verify_request(2048, 0x1234_5678).unwrap()[..17]), "6E00000000000800007856341247C0D349");
        assert_eq!(hex(&verify_request(127_599_044, 0x2110_77A5).unwrap()[..17]), "6E00000000C4019B07A5771021EA3BAF44");
        assert!(verify_request(2048, 1).unwrap()[17..].iter().all(|b| *b == 0));
        assert!(verify_request(0, 1).is_err());
        assert!(verify_request(MAX_IMAGE + 1, 1).is_err());
    }

    #[test]
    fn the_replies_of_the_real_logs_are_read_as_the_logs_say() {
        // the first and the last progress reply and the final reply of the flash of 2026-12-11 17:50, character for character
        assert_eq!(parse_verify_reply(&log_reply("7E30000010000000080000E0E0080060")).unwrap(), VerifyReply::Progress { position: 0x0010_0000 });
        assert_eq!(parse_verify_reply(&log_reply("7E30000090070000080000E0E0080060")).unwrap(), VerifyReply::Progress { position: 0x0790_0000 });
        assert_eq!(parse_verify_reply(&log_reply("7E31A5771021C4019B07000000000000")).unwrap(), VerifyReply::Done { crc: 0x2110_77A5, size: 127_599_044 });
        // the flash of 15:39: the CRC that the installer expected was 1B424778
        assert_eq!(parse_verify_reply(&log_reply("7E317847421BC4019B07000000000000")).unwrap(), VerifyReply::Done { crc: 0x1B42_4778, size: 127_599_044 });
        assert_eq!(parse_verify_reply(&log_reply("7E30000060060000080000E00C090060")).unwrap(), VerifyReply::Progress { position: 0x0660_0000 });
        // a mismatch and an unknown code
        assert_eq!(parse_verify_reply(&log_reply("7E32785634120000000000000000")).unwrap(), VerifyReply::Mismatch { device_crc: 0x1234_5678 });
        assert_eq!(parse_verify_reply(&log_reply("7E33")).unwrap(), VerifyReply::Other(0x33));
        assert!(parse_verify_reply(&[0x7E]).is_err());
        assert!(parse_verify_reply(&log_reply("7D30")).is_err());
    }

    #[test]
    fn a_good_flash_through_the_wire_layer_sends_exactly_the_conversation_of_the_installer() {
        let img = image(5000);
        let (rep, ev, dev) = flash(small_device(), &img, 2, &identity_verdict);
        assert!(rep.succeeded(), "{:?}", rep.error);
        assert_eq!((rep.blocks_written, rep.retries, rep.bytes_sent), (3, 0, 5000));
        assert!(!rep.needs_reflash);
        assert_eq!(dev.received, img, "the device holds exactly the image");
        // two hellos, two flash ids, the address mode, three blocks, the verify request
        assert_eq!(first_bytes(&dev), vec![0x4B, 0x4B, 0x6D, 0x6D, 0x6F, 0x6C, 0x6C, 0x6C, 0x6E]);
        assert_eq!(dev.log[0][1], 0x30);
        assert_eq!(dev.log[1][1], 0x32);
        assert_eq!(&dev.log[0][4..8], &0x0102_0303u32.to_le_bytes(), "the first hello carries the nonce minus one");
        assert_eq!(&dev.log[1][4..8], &0x0102_0304u32.to_le_bytes());
        let blocks: Vec<(u64, u8, usize)> = dev.log[5..8].iter().map(|p| chunk_info(p)).collect();
        assert_eq!(blocks, vec![(0, 0, 2048), (2048, 1, 2048), (4096, 0, 904)], "offsets, the toggle that switches after every block, and the last short block");
        let v = &dev.log[8];
        assert_eq!(&v[5..9], &5000u32.to_le_bytes());
        assert_eq!(&v[9..13], &crc_update(0, &img).to_le_bytes());
        // 60 ms before each of the five commands
        assert_eq!(dev.pause_ms_total, 5 * PAUSE_BEFORE_COMMAND_MS);
        assert!(dev.timeout_ms == VERIFY_TIMEOUT_MS, "the verify step waits 5 seconds for each reply");
        assert_eq!(dev.clear_calls, 0);
        // the report names the device that was found
        assert_eq!(rep.identity.unwrap().label, "the screen with the captured profile");
        assert!(ev.iter().any(|p| p.phase == Phase::Done));
    }

    #[test]
    fn the_engine_reports_the_verify_progress_the_device_sends() {
        let img = image(5000);
        let (rep, ev, _dev) = flash(small_device(), &img, 2, &identity_verdict);
        assert!(rep.succeeded());
        let percents: Vec<f64> = ev.iter().filter(|p| p.phase == Phase::Verify).filter_map(|p| p.verify_percent).collect();
        // the start of the verify step, four progress replies (1024 to 4096 of 5000) and the final report
        assert_eq!(percents.len(), 6, "{:?}", percents);
        assert!((percents[0] - 0.0).abs() < 1e-9);
        for (got, want) in percents[1..5].iter().zip([20.48f64, 40.96, 61.44, 81.92].iter()) {
            assert!((got - want).abs() < 0.001, "{} / {}", got, want);
        }
        assert!((percents[5] - 100.0).abs() < 1e-9);
        for w in percents.windows(2) {
            assert!(w[1] >= w[0]);
        }
        assert!(ev.iter().filter(|p| p.phase != Phase::Verify && p.phase != Phase::Done).all(|p| p.verify_percent.is_none()));
        assert_eq!(ev.iter().filter(|p| p.phase == Phase::Done).filter_map(|p| p.verify_percent).collect::<Vec<f64>>(), vec![100.0]);
    }

    #[test]
    fn the_time_left_of_the_verify_step_follows_the_progress() {
        let clock = SimClock::new();
        let mut link = SimLink::new(clock.clone());
        link.speed_bps = 1000;
        link.verify_ms = 2000;
        link.verify_steps = 4;
        let img = image(10_000);
        let plan = FlashPlan::new(&img, "x", 1000);
        let cancel = AtomicBool::new(false);
        let mut ev: Vec<Progress> = Vec::new();
        let rep = run(&mut link, &plan, &clock, &|_i: &Identity| IdentityVerdict::Accept, &cancel, &mut |p: &Progress| ev.push(p.clone()));
        assert!(rep.succeeded(), "{:?}", rep.error);
        let v: Vec<&Progress> = ev.iter().filter(|p| p.phase == Phase::Verify).collect();
        let percents: Vec<f64> = v.iter().filter_map(|p| p.verify_percent).collect();
        assert_eq!(percents.len(), 5, "{:?}", percents);
        for (got, want) in percents.iter().zip([0.0f64, 25.0, 50.0, 75.0, 100.0].iter()) {
            assert!((got - want).abs() < 1e-6, "{} / {}", got, want);
        }
        assert!(v[0].eta_s.is_none(), "nothing is known before the first progress reply");
        for (p, want) in v[1..].iter().zip([1.5f64, 1.0, 0.5, 0.0].iter()) {
            let got = p.eta_s.expect("a time left once progress is known");
            assert!((got - want).abs() < 1e-6, "{} / {}", got, want);
        }
    }

    #[test]
    fn a_lost_reply_is_repeated_with_the_same_packet_after_the_input_was_cleared() {
        let img = image(5000);
        let mut dev = small_device();
        dev.drop_replies.push((2048, 1));
        let (rep, _ev, dev) = flash(dev, &img, 2, &identity_verdict);
        assert!(rep.succeeded(), "{:?}", rep.error);
        assert_eq!(rep.retries, 1);
        assert_eq!(dev.received, img, "the repeated block is in the image once");
        let second: Vec<&Vec<u8>> = dev.log.iter().filter(|p| p[0] == 0x6C && chunk_info(p).0 == 2048).collect();
        assert_eq!(second.len(), 2, "the block was sent twice");
        assert_eq!(second[0], second[1], "byte for byte the same packet, with the same toggle");
        assert_eq!(dev.clear_calls, 1, "the input is cleared before the repeat, and only then");
    }

    #[test]
    fn a_wrong_acknowledgement_is_repeated_and_a_device_that_never_answers_stops_the_flash() {
        let img = image(5000);
        let mut dev = small_device();
        dev.wrong_toggle_replies.push((0, 2));
        let (rep, _ev, dev) = flash(dev, &img, 2, &identity_verdict);
        assert!(rep.succeeded(), "{:?}", rep.error);
        assert_eq!(rep.retries, 2);
        assert_eq!(dev.clear_calls, 2);
        // three failures in a row with two repeats allowed: the flash stops, nothing is verified
        let mut dead = small_device();
        dead.drop_replies.push((2048, 99));
        let (rep2, _ev2, dev2) = flash(dead, &img, 2, &identity_verdict);
        assert_eq!(rep2.phase, Phase::Failed);
        match &rep2.error {
            Some(crate::flash::FlashError::BlockFailed { offset, attempts, .. }) => assert_eq!((*offset, *attempts), (2048, 3)),
            other => panic!("{:?}", other),
        }
        assert!(rep2.needs_reflash);
        assert!(!first_bytes(&dev2).contains(&0x6E), "no verify request after a failed block");
        // without repeats the first failure stops it
        let mut dead1 = small_device();
        dead1.drop_replies.push((0, 1));
        let (rep3, _ev3, _dev3) = flash(dead1, &img, 0, &identity_verdict);
        match &rep3.error {
            Some(crate::flash::FlashError::BlockFailed { offset, attempts, .. }) => assert_eq!((*offset, *attempts), (0, 1)),
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn stray_bytes_stop_the_flash_before_the_address_mode() {
        let img = image(3000);
        let mut dev = small_device();
        dev.stray_bytes = 3;
        let (rep, _ev, dev) = flash(dev, &img, 2, &identity_verdict);
        assert_eq!(rep.phase, Phase::Failed);
        match &rep.error {
            Some(crate::flash::FlashError::IdentityFailed(m)) => assert!(m.contains("STRAY_BYTES_BEFORE_COMMAND_4B"), "{}", m),
            other => panic!("{:?}", other),
        }
        assert!(dev.log.is_empty(), "nothing was sent while bytes were pending");
        assert!(dev.received.is_empty() && !rep.began);
    }

    #[test]
    fn a_device_with_another_profile_is_refused_before_anything_is_written() {
        let img = image(3000);
        let mut dev = small_device();
        dev.info[1] = 0x16;
        let (rep, _ev, dev) = flash(dev, &img, 2, &identity_verdict);
        assert_eq!(rep.phase, Phase::Failed);
        match &rep.error {
            Some(crate::flash::FlashError::IdentityRefused(m)) => assert!(m.contains("not the captured profile"), "{}", m),
            other => panic!("{:?}", other),
        }
        assert_eq!(first_bytes(&dev), vec![0x4B, 0x4B, 0x6D, 0x6D], "only the identification was sent: no address mode, no block");
        assert!(dev.received.is_empty() && !rep.began && !rep.needs_reflash);
        // another flash id
        let mut dev2 = small_device();
        dev2.flash1[0] = 0x22;
        let (rep2, _e2, dev2) = flash(dev2, &img, 2, &identity_verdict);
        assert!(matches!(rep2.error, Some(crate::flash::FlashError::IdentityRefused(_))), "{:?}", rep2.error);
        assert!(!first_bytes(&dev2).contains(&0x6F));
    }

    #[test]
    fn the_two_hello_answers_must_agree() {
        // a device whose first answer differs from its second one is refused by the link itself
        struct Odd {
            inner: ScriptedDevice,
            hellos: u32,
        }
        impl WireTransport for Odd {
            fn send(&mut self, bytes: &[u8]) -> Result<(), TransportError> {
                if bytes[0] == 0x4B {
                    self.hellos += 1;
                    if self.hellos == 2 {
                        self.inner.info[3] ^= 1;
                    }
                }
                self.inner.send(bytes)
            }
            fn receive_exact(&mut self, size: usize) -> Result<Vec<u8>, TransportError> {
                self.inner.receive_exact(size)
            }
            fn clear_input(&mut self) -> Result<(), TransportError> {
                self.inner.clear_input()
            }
            fn pending(&mut self) -> Result<usize, TransportError> {
                self.inner.pending()
            }
            fn set_timeout_ms(&mut self, ms: u64) -> Result<(), TransportError> {
                self.inner.set_timeout_ms(ms)
            }
            fn pause_ms(&mut self, ms: u64) {
                self.inner.pause_ms(ms)
            }
        }
        let mut link = WireLink::new(Odd { inner: small_device(), hellos: 0 }, 5);
        match link.identify() {
            Err(LinkError::Refused(m)) => assert!(m.contains("different device information"), "{}", m),
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn a_verify_answer_other_than_a_match_is_a_failure() {
        let img = image(5000);
        let cases: Vec<(VerifyScript, &str)> = vec![
            (VerifyScript::Mismatch, "does not match"),
            (VerifyScript::DoneWithWrongCrc, "does not match"),
            (VerifyScript::UnknownCode(0x33), "unknown code (51)"),
            (VerifyScript::DoneWithoutProgress, "VERIFY_NO_CHECKED_PROGRESS"),
            (VerifyScript::Backwards, "VERIFY_BACKWARDS"),
            (VerifyScript::Silent, "no usable answer"),
            (VerifyScript::NotAnAnswer, "VERIFY_FRAME_INVALID"),
        ];
        for (script, word) in cases.iter() {
            let mut dev = small_device();
            dev.verify_script = *script;
            let (rep, _ev, _d) = flash(dev, &img, 2, &identity_verdict);
            assert_eq!(rep.phase, Phase::Failed, "{:?}", script);
            assert!(!rep.succeeded() && rep.needs_reflash, "{:?}", script);
            assert!(rep.record_text("t", None).is_none(), "a failed flash gives no record: {:?}", script);
            let text = rep.error.expect("an error").text();
            assert!(text.contains(word), "{:?}: {} / {}", script, text, word);
        }
    }

    #[test]
    fn the_verify_replies_of_the_two_real_flashes_are_accepted() {
        let (r, seen) = replay_verify(127_599_044, 0x2110_77A5, log_1750_verify_frames());
        assert_eq!(r, Ok(VerifyOutcome::Match));
        assert_eq!(seen.len(), 122, "121 progress replies and the final report");
        assert_eq!(seen[0], (0x0010_0000, 127_599_044));
        assert_eq!(seen[120], (0x0790_0000, 127_599_044));
        assert_eq!(seen[121], (127_599_044, 127_599_044));
        let (r2, seen2) = replay_verify(127_599_044, 0x1B42_4778, log_1539_verify_frames());
        assert_eq!(r2, Ok(VerifyOutcome::Match));
        assert_eq!(seen2.len(), 21);
        assert_eq!(seen2[0].0, 0x0660_0000);
    }

    #[test]
    fn a_verify_that_the_logs_do_not_show_is_not_believed() {
        // the final reply with another CRC: the device and the image disagree
        let mut f = log_1750_verify_frames();
        let n = f.len();
        f[n - 1][2] ^= 1;
        assert_eq!(replay_verify(127_599_044, 0x2110_77A5, f).0, Ok(VerifyOutcome::Mismatch));
        // the final reply while the progress stopped at 100 MiB of 121.7
        let mut early = log_1750_verify_frames();
        let done = early.pop().unwrap();
        early.truncate(100);
        early.push(done);
        refused_with(replay_verify(127_599_044, 0x2110_77A5, early).0, "VERIFY_PROGRESS_INCOMPLETE");
        // a final reply without any progress
        let only_done = vec![log_1750_verify_frames().pop().unwrap()];
        refused_with(replay_verify(127_599_044, 0x2110_77A5, only_done).0, "VERIFY_NO_CHECKED_PROGRESS");
        // the position goes back
        let f = log_1750_verify_frames();
        refused_with(replay_verify(127_599_044, 0x2110_77A5, vec![f[1].clone(), f[0].clone()]).0, "VERIFY_BACKWARDS");
        // the device says mismatch
        let f = log_1750_verify_frames();
        let mismatch = log_reply("7E32785634120000000000000000");
        assert_eq!(replay_verify(127_599_044, 0x2110_77A5, vec![f[0].clone(), mismatch]).0, Ok(VerifyOutcome::Mismatch));
        // nothing arrives
        assert_eq!(replay_verify(127_599_044, 0x2110_77A5, Vec::new()).0, Err(LinkError::NoAnswer));
        // the verify step is only possible after every block was acknowledged
        let mut link = WireLink::new(FrameReplay::new(Vec::new()), 1);
        match link.verify(&mut |_p: u64, _t: u64| {}) {
            Err(LinkError::Refused(m)) => assert!(m.contains("CHUNKS_NOT_COMPLETE")),
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn blocks_must_come_in_order_and_inside_the_image() {
        let mut link = WireLink::new(ScriptedDevice::new(), 1);
        let d = [1u8; 10];
        match link.write_block(0, &d) {
            Err(LinkError::Refused(m)) => assert!(m.contains("address mode"), "{}", m),
            other => panic!("{:?}", other),
        }
        assert!(link.begin(0).is_err());
        assert!(link.begin(MAX_IMAGE as u64 + 1).is_err());
        link.begin(20).unwrap();
        match link.write_block(10, &d) {
            Err(LinkError::Refused(m)) => assert!(m.contains("OFFSET_OUT_OF_ORDER"), "{}", m),
            other => panic!("{:?}", other),
        }
        match link.write_block(0, &[1u8; 21]) {
            Err(LinkError::Refused(m)) => assert!(m.contains("past the end"), "{}", m),
            other => panic!("{:?}", other),
        }
        link.write_block(0, &d).unwrap();
        link.write_block(10, &d).unwrap();
        assert_eq!(link.transport().received.len(), 20);
    }

    #[test]
    fn only_the_captured_profile_is_accepted_and_the_plan_follows_the_installer() {
        let good = Identity { raw: CAPTURED_IDENTITY_RAW.to_vec(), label: "x".to_string() };
        assert_eq!(identity_verdict(&good), IdentityVerdict::Accept);
        let mut other = good.clone();
        other.raw[17] ^= 1;
        match identity_verdict(&other) {
            IdentityVerdict::Refuse(m) => assert!(m.contains("not the captured profile")),
            v => panic!("{:?}", v),
        }
        assert_eq!(identity_verdict(&Identity { raw: Vec::new(), label: String::new() }), IdentityVerdict::Refuse(identity_verdict_text(&[])));
        assert_eq!(&CAPTURED_IDENTITY_RAW[..10], &CAPTURED_INFO[..]);
        assert_eq!(&CAPTURED_IDENTITY_RAW[10..14], &FLASH_ID0[..]);
        assert_eq!(&CAPTURED_IDENTITY_RAW[14..], &FLASH_ID1[..]);
        let img = image(10);
        let p = plan_for(&img, "n.bin");
        assert_eq!((p.block_size, p.max_retries, p.retry_wait_ms), (2048, 2, 0));
        assert!(p.check().is_ok());
    }

    fn identity_verdict_text(raw: &[u8]) -> String {
        format!("the device answered with {}, which is not the captured profile of the screen", hex(raw))
    }

    #[test]
    fn the_verify_lag_can_be_set_and_the_observed_lag_is_reported() {
        let mut l = WireLink::new(FrameReplay::new(Vec::new()), 1);
        assert_eq!(l.verify_lag, VERIFY_LAG);
        l.set_verify_lag(u64::MAX);
        assert_eq!(l.verify_lag, u64::MAX);
        l.total = 1000;
        l.last_progress = 900;
        assert_eq!(l.observed_lag(), 100);
    }

    #[test]
    fn this_file_has_no_device_code_and_no_packet_for_restarting_the_device() {
        let src = include_str!("flash_wire.rs");
        let code: String = src.split("#[cfg(test)]").next().unwrap_or("").to_string();
        let lines: Vec<&str> = code.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
        for forbidden in ["serialport", "COM4", "CreateFile", "hidapi", "HidApi", "std::process", "std::fs", "std::net", "restart", "reboot", "reconnect"].iter() {
            assert!(!lines.iter().any(|l| l.contains(forbidden)), "flash_wire.rs mentions {} in code", forbidden);
        }
        // the byte 0x4F (the restart command of the installer) only stands in the device information
        let hits: Vec<&&str> = lines.iter().filter(|l| l.contains("0x4F")).collect();
        assert!(hits.iter().all(|l| l.contains("CAPTURED_INFO") || l.trim_start().starts_with("0x01, 0x17")), "{:?}", hits);
        // the transport has the six operations and nothing that opens a port
        let trait_part = code.split("pub trait WireTransport {").nth(1).unwrap_or("").split('}').next().unwrap_or("");
        assert_eq!(trait_part.matches("fn ").count(), 6, "{}", trait_part);
    }
}
