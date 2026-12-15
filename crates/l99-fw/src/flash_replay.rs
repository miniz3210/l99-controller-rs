//! Simulated devices for the wire layer (`flash_wire`): a scripted model of the screen, and a replay of recorded replies.
//!
//! There is no device code here: these are pure in-memory implementors of `WireTransport`. The model of the screen (`ScriptedDevice`) behaves the way the maintainer's installer
//! expects the screen to behave (its source is the only description of the device that exists), and its frames for the verify step have the shape of the frames in the logs of the flashes
//! of 2026-12-11 (`log_1750_verify_frames`, `log_1539_verify_frames`: the 16 bytes that the logs keep of every reply, padded with zeros to the 63 bytes of a reply; the wire layer only
//! reads the first 10 bytes of a verify reply). The model is NOT proof of how the real screen behaves in situations that the logs do not show (a lost reply, a repeated block):
//! that stays unproven until a supervised flash.

use crate::flash_wire::{crc_update, hello_proof, TransportError, WireTransport, CAPTURED_INFO, FLASH_ID0, FLASH_ID1, REPLY_LEN};
use std::collections::VecDeque;

fn pad(mut v: Vec<u8>) -> Vec<u8> {
    v.resize(REPLY_LEN, 0);
    v
}

/// What the scripted screen does when it is asked to verify.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifyScript {
    /// Progress replies, then `7E 31` with the CRC of what it received.
    Good,
    /// Progress replies, then `7E 32`.
    Mismatch,
    /// Progress replies, then `7E 31` with a CRC that is not the CRC of what it received.
    DoneWithWrongCrc,
    /// `7E 31` at once.
    DoneWithoutProgress,
    /// A progress reply with a position that is lower than the one before.
    Backwards,
    /// `7E <code>` with another code.
    UnknownCode(u8),
    /// No reply at all.
    Silent,
    /// A reply that is not a `7E` frame.
    NotAnAnswer,
}

fn progress_frame(position: u64) -> Vec<u8> {
    let mut v: Vec<u8> = vec![0x7E, 0x30];
    v.extend_from_slice(&(position as u32).to_le_bytes());
    v.extend_from_slice(&[0x00, 0x00, 0x08, 0x00, 0x00, 0xE0, 0xE0, 0x08, 0x00, 0x60]);
    pad(v)
}

fn done_frame(crc: u32, size: u64) -> Vec<u8> {
    let mut v: Vec<u8> = vec![0x7E, 0x31];
    v.extend_from_slice(&crc.to_le_bytes());
    v.extend_from_slice(&(size as u32).to_le_bytes());
    pad(v)
}

/// A model of the screen in its update mode.
pub struct ScriptedDevice {
    pub info: [u8; 10],
    pub flash0: [u8; 4],
    pub flash1: [u8; 4],
    /// The distance between two progress replies of the verify step (the screen: 1 MiB).
    pub progress_step: u64,
    pub verify_script: VerifyScript,
    /// How many bytes are "pending" before a command (the wire layer must refuse to send then).
    pub stray_bytes: usize,
    /// `(offset, how many replies are lost)`: the block at that offset is accepted, but its acknowledgement never arrives.
    pub drop_replies: Vec<(u64, u32)>,
    /// `(offset, how many replies are wrong)`: the block is accepted, but the acknowledgement carries the other toggle.
    pub wrong_toggle_replies: Vec<(u64, u32)>,
    /// Every request that arrived, in order.
    pub log: Vec<Vec<u8>>,
    /// The image data that the screen has accepted.
    pub received: Vec<u8>,
    pub clear_calls: u32,
    pub pause_ms_total: u64,
    pub timeout_ms: u64,
    queue: VecDeque<Vec<u8>>,
    expect_toggle: u8,
}

impl ScriptedDevice {
    pub fn new() -> ScriptedDevice {
        ScriptedDevice {
            info: CAPTURED_INFO,
            flash0: FLASH_ID0,
            flash1: FLASH_ID1,
            progress_step: 0x10_0000,
            verify_script: VerifyScript::Good,
            stray_bytes: 0,
            drop_replies: Vec::new(),
            wrong_toggle_replies: Vec::new(),
            log: Vec::new(),
            received: Vec::new(),
            clear_calls: 0,
            pause_ms_total: 0,
            timeout_ms: 0,
            queue: VecDeque::new(),
            expect_toggle: 0,
        }
    }

    fn on_hello(&mut self, request: &[u8]) {
        if request.len() != 64 {
            return;
        }
        let mut v = vec![0u8; REPLY_LEN];
        v[0] = 0x4B;
        v[1..5].copy_from_slice(&hello_proof(request).to_le_bytes());
        v[9..19].copy_from_slice(&self.info);
        self.queue.push_back(v);
    }

    fn on_flash_id(&mut self, request: &[u8]) {
        if request.len() != 64 {
            return;
        }
        let mut v = vec![0u8; REPLY_LEN];
        v[0] = 0x7D;
        let id = if request[2] == 0 { self.flash0 } else { self.flash1 };
        v[1..5].copy_from_slice(&id);
        self.queue.push_back(v);
    }

    fn on_address_mode(&mut self, request: &[u8]) {
        if request.len() != 64 || request[1] != 2 {
            return;
        }
        self.received.clear();
        self.expect_toggle = 0;
        let mut v = vec![0u8; REPLY_LEN];
        v[0] = 0x7F;
        self.queue.push_back(v);
    }

    fn on_chunk(&mut self, p: &[u8]) {
        if p.len() < 12 {
            return;
        }
        let offset = u32::from_le_bytes([p[1], p[2], p[3], p[4]]) as u64;
        let toggle = p[5];
        let len = u16::from_le_bytes([p[6], p[7]]) as usize;
        if p.len() != len + 12 {
            return;
        }
        let want = crc_update(0, &p[..8 + len]);
        let got = u32::from_le_bytes([p[8 + len], p[9 + len], p[10 + len], p[11 + len]]);
        if want != got {
            return;
        }
        let data = &p[8..8 + len];
        let fresh = offset == self.received.len() as u64 && toggle == self.expect_toggle;
        // a repeat of the block that was accepted last: the toggle is the one before the toggle that is expected now
        let again = offset + len as u64 == self.received.len() as u64 && toggle != self.expect_toggle;
        if fresh {
            self.received.extend_from_slice(data);
            self.expect_toggle ^= 1;
        } else if !again {
            return;
        }
        for d in self.drop_replies.iter_mut() {
            if d.0 == offset && d.1 > 0 {
                d.1 -= 1;
                return;
            }
        }
        let mut ack = toggle;
        for w in self.wrong_toggle_replies.iter_mut() {
            if w.0 == offset && w.1 > 0 {
                w.1 -= 1;
                ack ^= 1;
                break;
            }
        }
        self.queue.push_back(pad(vec![0x7C, ack]));
    }

    fn on_verify(&mut self) {
        let size = self.received.len() as u64;
        let crc = crc_update(0, &self.received);
        let step = self.progress_step.max(1);
        let mut positions: Vec<u64> = Vec::new();
        let mut k = step;
        while k <= size {
            positions.push(k);
            k += step;
        }
        match self.verify_script {
            VerifyScript::Good => {
                for p in positions.iter() {
                    self.queue.push_back(progress_frame(*p));
                }
                self.queue.push_back(done_frame(crc, size));
            }
            VerifyScript::Mismatch => {
                for p in positions.iter() {
                    self.queue.push_back(progress_frame(*p));
                }
                let mut v: Vec<u8> = vec![0x7E, 0x32];
                v.extend_from_slice(&(crc ^ 0xFFFF_FFFF).to_le_bytes());
                self.queue.push_back(pad(v));
            }
            VerifyScript::DoneWithWrongCrc => {
                for p in positions.iter() {
                    self.queue.push_back(progress_frame(*p));
                }
                self.queue.push_back(done_frame(crc ^ 1, size));
            }
            VerifyScript::DoneWithoutProgress => {
                self.queue.push_back(done_frame(crc, size));
            }
            VerifyScript::Backwards => {
                self.queue.push_back(progress_frame(step * 2));
                self.queue.push_back(progress_frame(step));
                self.queue.push_back(done_frame(crc, size));
            }
            VerifyScript::UnknownCode(c) => {
                self.queue.push_back(pad(vec![0x7E, c]));
            }
            VerifyScript::Silent => {}
            VerifyScript::NotAnAnswer => {
                self.queue.push_back(pad(vec![0x55, 0x55]));
            }
        }
    }
}

impl Default for ScriptedDevice {
    fn default() -> ScriptedDevice {
        ScriptedDevice::new()
    }
}

impl WireTransport for ScriptedDevice {
    fn send(&mut self, bytes: &[u8]) -> Result<(), TransportError> {
        self.log.push(bytes.to_vec());
        match bytes.first().copied() {
            Some(0x4B) => self.on_hello(bytes),
            Some(0x6D) => self.on_flash_id(bytes),
            Some(0x6F) => self.on_address_mode(bytes),
            Some(0x6C) => self.on_chunk(bytes),
            Some(0x6E) => self.on_verify(),
            _ => {}
        }
        Ok(())
    }

    fn receive_exact(&mut self, size: usize) -> Result<Vec<u8>, TransportError> {
        match self.queue.pop_front() {
            Some(f) => {
                if f.len() == size {
                    Ok(f)
                } else {
                    Err(TransportError::Io("the reply has another length than the one that was asked for".to_string()))
                }
            }
            None => Err(TransportError::Timeout),
        }
    }

    fn clear_input(&mut self) -> Result<(), TransportError> {
        self.clear_calls += 1;
        self.queue.clear();
        self.stray_bytes = 0;
        Ok(())
    }

    fn pending(&mut self) -> Result<usize, TransportError> {
        Ok(self.stray_bytes)
    }

    fn set_timeout_ms(&mut self, ms: u64) -> Result<(), TransportError> {
        self.timeout_ms = ms;
        Ok(())
    }

    fn pause_ms(&mut self, ms: u64) {
        self.pause_ms_total += ms;
    }
}

/// A transport that gives back a fixed list of replies, whatever it is sent.
pub struct FrameReplay {
    pub sent: Vec<Vec<u8>>,
    frames: VecDeque<Vec<u8>>,
}

impl FrameReplay {
    pub fn new(frames: Vec<Vec<u8>>) -> FrameReplay {
        FrameReplay { sent: Vec::new(), frames: VecDeque::from(frames) }
    }
}

impl WireTransport for FrameReplay {
    fn send(&mut self, bytes: &[u8]) -> Result<(), TransportError> {
        self.sent.push(bytes.to_vec());
        Ok(())
    }

    fn receive_exact(&mut self, size: usize) -> Result<Vec<u8>, TransportError> {
        match self.frames.pop_front() {
            Some(f) => {
                if f.len() == size {
                    Ok(f)
                } else {
                    Err(TransportError::Io("the reply has another length than the one that was asked for".to_string()))
                }
            }
            None => Err(TransportError::Timeout),
        }
    }

    fn clear_input(&mut self) -> Result<(), TransportError> {
        Ok(())
    }

    fn pending(&mut self) -> Result<usize, TransportError> {
        Ok(0)
    }

    fn set_timeout_ms(&mut self, _ms: u64) -> Result<(), TransportError> {
        Ok(())
    }

    fn pause_ms(&mut self, _ms: u64) {}
}

/// A reply as the logs keep it (the first 16 bytes as hex, or fewer), padded with zeros to the 63 bytes of a reply.
pub fn log_reply(hex: &str) -> Vec<u8> {
    let b = hex.as_bytes();
    let mut v: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i + 1 < b.len() {
        let s = std::str::from_utf8(&b[i..i + 2]).unwrap_or("00");
        v.push(u8::from_str_radix(s, 16).unwrap_or(0));
        i += 2;
    }
    v.resize(REPLY_LEN, 0);
    v
}

fn log_progress(mib: u32, tail: &str) -> Vec<u8> {
    let le = (mib * 0x10_0000).to_le_bytes();
    log_reply(&format!("7E30{:02X}{:02X}{:02X}{:02X}{}", le[0], le[1], le[2], le[3], tail))
}

/// The verify replies of the flash of 2026-12-11 17:50 (the image of 127,599,044 bytes): 121 progress replies from 1 MiB to 121 MiB, then the final reply.
pub fn log_1750_verify_frames() -> Vec<Vec<u8>> {
    let mut f: Vec<Vec<u8>> = Vec::new();
    for mib in 1u32..=121 {
        f.push(log_progress(mib, "0000080000E0E0080060"));
    }
    f.push(log_reply("7E31A5771021C4019B07000000000000"));
    f
}

/// The last 20 progress replies (102 MiB to 121 MiB) and the final reply of the flash of 2026-12-11 15:39, as far as its transcript keeps them. The device's CRC was 1B424778.
pub fn log_1539_verify_frames() -> Vec<Vec<u8>> {
    let mut f: Vec<Vec<u8>> = Vec::new();
    for mib in 102u32..=121 {
        f.push(log_progress(mib, "0000080000E00C090060"));
    }
    f.push(log_reply("7E317847421BC4019B07000000000000"));
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash_wire::{address_mode_request, data_packet, hello_request, verify_request};

    #[test]
    fn the_frames_of_the_logs_are_rebuilt_character_for_character() {
        let f = log_1750_verify_frames();
        assert_eq!(f.len(), 122);
        assert!(f.iter().all(|x| x.len() == REPLY_LEN));
        let hex = |b: &[u8]| b.iter().take(16).map(|x| format!("{:02X}", x)).collect::<String>();
        // the lines of the log that were checked against the real file
        assert_eq!(hex(&f[0]), "7E30000010000000080000E0E0080060");
        assert_eq!(hex(&f[15]), "7E30000000010000080000E0E0080060");
        assert_eq!(hex(&f[119]), "7E30000080070000080000E0E0080060");
        assert_eq!(hex(&f[120]), "7E30000090070000080000E0E0080060");
        assert_eq!(hex(&f[121]), "7E31A5771021C4019B07000000000000");
        let g = log_1539_verify_frames();
        assert_eq!(g.len(), 21);
        assert_eq!(hex(&g[0]), "7E30000060060000080000E00C090060");
        assert_eq!(hex(&g[19]), "7E30000090070000080000E00C090060");
        assert_eq!(hex(&g[20]), "7E317847421BC4019B07000000000000");
        // padding, odd lengths and bad characters
        assert_eq!(log_reply("7E").len(), REPLY_LEN);
        assert_eq!(log_reply("7E3")[0], 0x7E, "an odd last character is dropped");
        assert_eq!(log_reply("7E3")[1], 0x00);
        assert_eq!(log_reply("ZZ")[0], 0);
    }

    #[test]
    fn the_scripted_screen_answers_the_commands_of_the_installer() {
        let mut d = ScriptedDevice::new();
        let h = hello_request(0x32, 9, false).unwrap();
        d.send(&h).unwrap();
        let r = d.receive_exact(REPLY_LEN).unwrap();
        assert_eq!(r[0], 0x4B);
        assert_eq!(&r[1..5], &hello_proof(&h).to_le_bytes()[..]);
        assert_eq!(&r[9..19], &CAPTURED_INFO[..]);
        d.send(&address_mode_request()).unwrap();
        assert_eq!(d.receive_exact(REPLY_LEN).unwrap()[0], 0x7F);
        // a block with a good CRC is acknowledged, a damaged one is ignored
        let good = data_packet(0, 0, &[1, 2, 3]).unwrap();
        d.send(&good).unwrap();
        assert_eq!(&d.receive_exact(REPLY_LEN).unwrap()[..2], &[0x7C, 0]);
        assert_eq!(d.received, vec![1, 2, 3]);
        let mut bad = data_packet(3, 1, &[4, 5]).unwrap();
        let n = bad.len();
        bad[n - 1] ^= 1;
        d.send(&bad).unwrap();
        assert_eq!(d.receive_exact(REPLY_LEN), Err(TransportError::Timeout));
        assert_eq!(d.received.len(), 3);
        // the same good block again is acknowledged again and not stored twice
        d.send(&good).unwrap();
        assert_eq!(&d.receive_exact(REPLY_LEN).unwrap()[..2], &[0x7C, 0]);
        assert_eq!(d.received.len(), 3);
        // a block from the wrong place is ignored
        d.send(&data_packet(100, 1, &[9]).unwrap()).unwrap();
        assert_eq!(d.receive_exact(REPLY_LEN), Err(TransportError::Timeout));
        // the verify step: progress replies every `progress_step` bytes and a final reply that carries the CRC of what it received
        d.progress_step = 1;
        d.send(&verify_request(3, crc_update(0, &[1, 2, 3])).unwrap()).unwrap();
        let mut codes: Vec<u8> = Vec::new();
        while let Ok(f) = d.receive_exact(REPLY_LEN) {
            codes.push(f[1]);
        }
        assert_eq!(codes, vec![0x30, 0x30, 0x30, 0x31]);
        // unknown commands are ignored, and everything that arrived is in the log
        d.send(&[0x99, 1, 2]).unwrap();
        assert_eq!(d.receive_exact(REPLY_LEN), Err(TransportError::Timeout));
        assert_eq!(d.log.len(), 8);
        // clearing the input drops what was not read and counts
        d.send(&h).unwrap();
        d.clear_input().unwrap();
        assert_eq!(d.receive_exact(REPLY_LEN), Err(TransportError::Timeout));
        assert_eq!(d.clear_calls, 1);
    }

    #[test]
    fn the_frame_replay_gives_its_frames_in_order_and_then_times_out() {
        let mut r = FrameReplay::new(vec![log_reply("7E30"), log_reply("7E31")]);
        r.send(&[1, 2, 3]).unwrap();
        assert_eq!(r.receive_exact(REPLY_LEN).unwrap()[1], 0x30);
        assert_eq!(r.receive_exact(REPLY_LEN).unwrap()[1], 0x31);
        assert_eq!(r.receive_exact(REPLY_LEN), Err(TransportError::Timeout));
        assert!(matches!(FrameReplay::new(vec![vec![1, 2]]).receive_exact(REPLY_LEN), Err(TransportError::Io(_))));
        assert_eq!(r.sent.len(), 1);
    }
}
