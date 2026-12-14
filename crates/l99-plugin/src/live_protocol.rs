//! The wired 0x28 realtime packet that sets the keyboard's clock and carries the screen's CPU, GPU and weather readout.
//!
//! Ported from the maintainer's live sender (L99-LIVE-SENDER-R3, user-tested on 2026-12-11), which was cross-checked against gregbrunk's
//! KeyboardProtocol.swift (MIT). Sequence: `04 18` -> `04 28` (byte 8 = 1) -> a 64 byte data block (no acknowledgement) -> `04 02`.
//! Every frame is a 64 byte feature report with report id 0. Commands expect an acknowledgement (reply byte 0 = 04, byte 1 = the opcode,
//! byte 3 = 01; FF means busy). Nothing in this file talks to a device.

pub const FRAME: usize = 64;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Realtime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// Sunday = 0
    pub weekday: u32,
    pub cpu_load: i32,
    pub cpu_temp: i32,
    pub gpu_load: i32,
    pub gpu_temp: i32,
    pub air_temp: i32,
    pub day_high: i32,
    pub night_low: i32,
    /// 0 clear, 1 partly cloudy, 2 cloudy, 3 rain, 4 storm, 5 snow
    pub condition: i32,
    pub humidity: i32,
}

fn clamp_pct(v: i32) -> u8 {
    v.clamp(0, 100) as u8
}

fn temp_byte(v: i32) -> u8 {
    (v.clamp(-128, 255) as i32) as u8
}

pub fn data_block(r: &Realtime) -> [u8; FRAME] {
    let mut f = [0u8; FRAME];
    f[1] = 0x01; // view (must be at least 1)
    f[2] = 0x5A; // tag
    f[3] = (r.year - 2000).clamp(0, 255) as u8;
    f[4] = r.month as u8;
    f[5] = r.day as u8;
    f[6] = r.hour as u8;
    f[7] = r.minute as u8;
    f[8] = r.second as u8;
    f[10] = r.weekday as u8;
    f[13] = clamp_pct(r.cpu_load);
    f[14] = temp_byte(r.cpu_temp);
    f[15] = clamp_pct(r.gpu_load);
    f[16] = temp_byte(r.gpu_temp);
    f[17] = temp_byte(r.air_temp);
    f[18] = temp_byte(r.day_high);
    f[19] = temp_byte(r.night_low);
    f[20] = r.condition.clamp(0, 5) as u8;
    f[21] = clamp_pct(r.humidity);
    f[62] = 0xAA;
    f[63] = 0x55;
    f
}

pub fn frames(r: &Realtime) -> Vec<[u8; FRAME]> {
    let mut start = [0u8; FRAME];
    start[0] = 0x04;
    start[1] = 0x18;
    let mut cmd = [0u8; FRAME];
    cmd[0] = 0x04;
    cmd[1] = 0x28;
    cmd[8] = 1;
    let mut end = [0u8; FRAME];
    end[0] = 0x04;
    end[1] = 0x02;
    vec![start, cmd, data_block(r), end]
}

/// The only opcodes this program may send.
pub const ALLOWED_OPS: [u8; 4] = [0x18, 0x02, 0x28, 0x78];

/// Frames that are commands (04 op) and therefore expect an acknowledgement; the data block (index 2) does not.
pub fn expects_ack(i: usize) -> bool {
    i != 2
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02X}", x)).collect::<Vec<_>>().join(" ")
}

/// A fixed sample used by the self test and the tests.
pub fn sample() -> Realtime {
    Realtime {
        year: 2026,
        month: 12,
        day: 11,
        hour: 19,
        minute: 30,
        second: 5,
        weekday: 5,
        cpu_load: 42,
        cpu_temp: 0,
        gpu_load: 17,
        gpu_temp: 0,
        air_temp: 8,
        day_high: 10,
        night_low: -3,
        condition: 3,
        humidity: 81,
    }
}

/// The checks of the live sender's `selftest`: byte offsets of the data block and the frame sequence.
pub fn selftest() -> Result<(), String> {
    let f = frames(&sample());
    let d = &f[2];
    let checks: [(usize, u8); 18] = [
        (1, 0x01), (2, 0x5A), (3, 26), (4, 12), (5, 11), (6, 19), (7, 30), (8, 5), (10, 5), (13, 42), (15, 17),
        (17, 8), (18, 10), (19, 0xFD), (20, 3), (21, 81), (62, 0xAA), (63, 0x55),
    ];
    for (i, v) in checks.iter() {
        if d[*i] != *v {
            return Err(format!("offset {} = {:02X}, expected {:02X}", i, d[*i], v));
        }
    }
    if f.len() != 4 || f[0][1] != 0x18 || f[1][1] != 0x28 || f[1][8] != 1 || f[3][1] != 0x02 {
        return Err("frame sequence".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_live_senders_self_test_passes() {
        selftest().expect("self test");
    }

    #[test]
    fn the_sequence_has_four_frames_and_the_right_opcodes() {
        let f = frames(&sample());
        assert_eq!(f.len(), 4);
        assert_eq!((f[0][0], f[0][1]), (0x04, 0x18));
        assert_eq!((f[1][0], f[1][1], f[1][8]), (0x04, 0x28, 1));
        assert_eq!((f[3][0], f[3][1]), (0x04, 0x02));
        for (i, fr) in f.iter().enumerate() {
            assert_eq!(fr.len(), 64);
            if expects_ack(i) {
                assert!(ALLOWED_OPS.contains(&fr[1]), "frame {}", i);
            }
        }
        assert!(!expects_ack(2));
    }

    #[test]
    fn values_are_clamped_and_temperatures_wrap_like_signed_bytes() {
        let r = Realtime { year: 1990, cpu_load: 250, gpu_load: -5, humidity: 140, condition: 9, air_temp: -200, day_high: 300, night_low: -3, ..Realtime::default() };
        let d = data_block(&r);
        assert_eq!(d[3], 0);
        assert_eq!(d[13], 100);
        assert_eq!(d[15], 0);
        assert_eq!(d[21], 100);
        assert_eq!(d[20], 5);
        assert_eq!(d[17], 0x80);
        assert_eq!(d[18], 255);
        assert_eq!(d[19], 0xFD);
    }

    #[test]
    fn hex_prints_upper_case_pairs() {
        assert_eq!(hex(&[0x04, 0x28, 0xAB]), "04 28 AB");
        assert_eq!(hex(&[]), "");
    }

    #[test]
    fn the_data_block_ends_with_the_marker_and_has_a_view_byte() {
        let d = data_block(&sample());
        assert_eq!((d[62], d[63]), (0xAA, 0x55));
        assert_eq!((d[1], d[2]), (0x01, 0x5A));
        assert_eq!(d[0], 0);
    }
}
