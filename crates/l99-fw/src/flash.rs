//! The flash engine: the part of a flash that does not depend on the bytes of the wire protocol.
//!
//! WHAT THIS IS. A state machine that drives any `FlashLink` through the phases Connect, Transfer and Verify, block by block, and reports what happened:
//! progress with a speed measured over the last few blocks and a time left, retries (off by default), cancelling, the answer of the device's verify
//! step, and a record of the flash. `flash_sim` has a simulated link and a simulated clock, so every path below is tested here without a device.
//!
//! WHAT THIS IS NOT. There is no code in this crate that talks to a device: no serial port, no USB, no process. How the four operations of `FlashLink`
//! become bytes on the cable (the packet layout, the opcodes, the block size the device accepts) is the wire layer. It is NOT part of this change, because
//! it must be taken from the maintainer's installer and from the logs of the flashes of 2026-12-11, not written from memory.
//!
//! RULES THE ENGINE KEEPS
//! * Nothing is written before the device has been identified and the caller's identity check has accepted it. The check is a required argument and has no default.
//! * A block that fails is retried only when the plan allows it (`max_retries`, default 0) and only for NoAnswer and Nack: whether sending a block again is safe
//!   depends on the wire protocol, so the default is to stop.
//! * Cancelling is looked at between blocks, never inside one. A cancel (or any failure) after `begin` means the device may hold an incomplete image: the report says so (`needs_reflash`).
//! * The flash is a success only when the device's verify step answers Match. Any other answer, or no answer, is a failure. `Done` without a Match cannot happen.
//! * The engine has no operation that restarts or reconnects the device. After a success the report asks the user to power cycle; a restart command, if one is ever used, is a separate step that needs its own approval.
//! * Only a success gives a record for `flash_state.json`. Failures give a log line, so a failed flash never replaces the record of the last good one.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::hash::sha256_hex;

/// The phases of a flash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Connect,
    Transfer,
    Verify,
    Done,
    Failed,
    Cancelled,
}

impl Phase {
    pub fn name(&self) -> &'static str {
        match self {
            Phase::Idle => "Idle",
            Phase::Connect => "Connect",
            Phase::Transfer => "Transfer",
            Phase::Verify => "Verify",
            Phase::Done => "Done",
            Phase::Failed => "Failed",
            Phase::Cancelled => "Cancelled",
        }
    }
}

/// What a link operation can go wrong with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// The device did not answer in time.
    NoAnswer,
    /// The device answered that it did not accept the block.
    Nack,
    /// The device or the link refused for a reason that a retry will not change.
    Refused(String),
    /// A problem with the cable, the port or the operating system.
    Io(String),
}

impl LinkError {
    /// Only NoAnswer and Nack may be retried (when the plan allows retries).
    pub fn retryable(&self) -> bool {
        matches!(self, LinkError::NoAnswer | LinkError::Nack)
    }

    pub fn text(&self) -> String {
        match self {
            LinkError::NoAnswer => "the device did not answer".to_string(),
            LinkError::Nack => "the device did not accept the block".to_string(),
            LinkError::Refused(s) => s.clone(),
            LinkError::Io(s) => s.clone(),
        }
    }
}

/// The device's answer to the verify step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyOutcome {
    Match,
    Mismatch,
    /// Any other answer; the number is the code the wire layer saw.
    Other(u8),
}

/// What the device said about itself when it was identified. The bytes are kept as they came; `label` is for people.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub raw: Vec<u8>,
    pub label: String,
}

/// The caller's decision about an identity. There is no default: the caller must decide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IdentityVerdict {
    Accept,
    /// Go on, and tell the user.
    Warn(String),
    /// Stop; nothing has been written.
    Refuse(String),
}

/// The four operations of a flash, as the engine needs them. A real link turns them into bytes (the wire layer); a simulated link (`flash_sim`) scripts them.
pub trait FlashLink {
    fn identify(&mut self) -> Result<Identity, LinkError>;
    /// Prepare the device for an image of `total` bytes. From here on the device may hold part of an image.
    fn begin(&mut self, total: u64) -> Result<(), LinkError>;
    fn write_block(&mut self, offset: u64, data: &[u8]) -> Result<(), LinkError>;
    /// Ask the device to read back and check what it holds. The device sends a progress report every so often; each one is passed on as (position, total) in bytes of the image.
    fn verify(&mut self, on_progress: &mut dyn FnMut(u64, u64)) -> Result<VerifyOutcome, LinkError>;
}

/// Time, in milliseconds, and waiting. Simulated in the tests.
pub trait Clock {
    fn now_ms(&self) -> u64;
    fn sleep_ms(&self, ms: u64);
}

/// The real clock.
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    pub fn new() -> SystemClock {
        SystemClock { start: Instant::now() }
    }
}

impl Default for SystemClock {
    fn default() -> SystemClock {
        SystemClock::new()
    }
}

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// What to flash and how.
#[derive(Clone, Debug)]
pub struct FlashPlan<'a> {
    pub image: &'a [u8],
    pub image_name: String,
    /// The size of the blocks the image is cut into (the wire layer says what the device takes).
    pub block_size: usize,
    /// How many times a block may be sent again after NoAnswer or Nack. Default 0: stop at the first failure.
    pub max_retries: u32,
    pub retry_wait_ms: u64,
    /// The expected time of the whole flash in seconds, used for the time left until the speed has been measured.
    pub prior_total_s: u32,
    /// Progress is reported at most this often (phase changes and the last block are always reported).
    pub min_report_ms: u64,
}

pub const MAX_RETRIES_LIMIT: u32 = 10;

impl<'a> FlashPlan<'a> {
    pub fn new(image: &'a [u8], image_name: &str, block_size: usize) -> FlashPlan<'a> {
        FlashPlan { image, image_name: image_name.to_string(), block_size, max_retries: 0, retry_wait_ms: 200, prior_total_s: 600, min_report_ms: 100 }
    }

    /// The checks that need no device.
    pub fn check(&self) -> Result<(), String> {
        if self.image.is_empty() {
            return Err("the image is empty".to_string());
        }
        if self.block_size == 0 {
            return Err("the block size is 0".to_string());
        }
        if self.max_retries > MAX_RETRIES_LIMIT {
            return Err(format!("at most {} retries are allowed", MAX_RETRIES_LIMIT));
        }
        if self.prior_total_s == 0 {
            return Err("the expected time must be more than 0 seconds".to_string());
        }
        Ok(())
    }
}

/// A report of progress for the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub phase: Phase,
    pub sent: u64,
    pub total: u64,
    pub percent: f64,
    /// Bytes per second over the last few blocks (None until two samples exist).
    pub speed_bps: Option<f64>,
    /// Seconds left of the transfer (None in the phases where it is not known).
    pub eta_s: Option<f64>,
    pub elapsed_s: f64,
    pub message: String,
    /// The verify phase: how far the device's read-back has come, in percent (None in the other phases).
    pub verify_percent: Option<f64>,
}

/// Why a flash did not succeed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlashError {
    BadPlan(String),
    IdentityFailed(String),
    IdentityRefused(String),
    BeginFailed(String),
    BlockFailed { offset: u64, attempts: u32, last: String },
    VerifyMismatch,
    VerifyUnknown(u8),
    VerifyNoAnswer(String),
}

impl FlashError {
    pub fn text(&self) -> String {
        match self {
            FlashError::BadPlan(s) => format!("the flash was not started: {}", s),
            FlashError::IdentityFailed(s) => format!("the device could not be identified: {}", s),
            FlashError::IdentityRefused(s) => format!("this device was refused: {}", s),
            FlashError::BeginFailed(s) => format!("the device did not accept the start of the flash: {}", s),
            FlashError::BlockFailed { offset, attempts, last } => format!("the block at offset {} failed after {} attempt(s): {}", offset, attempts, last),
            FlashError::VerifyMismatch => "the device says that what it holds does not match the image".to_string(),
            FlashError::VerifyUnknown(c) => format!("the device answered the verify step with an unknown code ({})", c),
            FlashError::VerifyNoAnswer(s) => format!("the verify step got no usable answer: {}", s),
        }
    }
}

/// What happened.
#[derive(Clone, Debug)]
pub struct FlashReport {
    /// Done, Failed or Cancelled.
    pub phase: Phase,
    pub error: Option<FlashError>,
    pub verify: Option<VerifyOutcome>,
    pub identity: Option<Identity>,
    pub warnings: Vec<String>,
    pub image_name: String,
    pub image_sha256: String,
    pub bytes_total: u64,
    pub bytes_sent: u64,
    pub blocks_written: u64,
    pub retries: u32,
    pub transfer_s: f64,
    pub verify_s: f64,
    pub duration_s: f64,
    /// `begin` was called: the device may have been changed.
    pub began: bool,
    /// The device may hold an incomplete or unverified image.
    pub needs_reflash: bool,
}

impl FlashReport {
    fn new(plan: &FlashPlan) -> FlashReport {
        FlashReport {
            phase: Phase::Idle,
            error: None,
            verify: None,
            identity: None,
            warnings: Vec::new(),
            image_name: plan.image_name.clone(),
            image_sha256: String::new(),
            bytes_total: plan.image.len() as u64,
            bytes_sent: 0,
            blocks_written: 0,
            retries: 0,
            transfer_s: 0.0,
            verify_s: 0.0,
            duration_s: 0.0,
            began: false,
            needs_reflash: false,
        }
    }

    /// A success: Done, and the device said Match.
    pub fn succeeded(&self) -> bool {
        self.phase == Phase::Done && self.error.is_none() && self.verify == Some(VerifyOutcome::Match)
    }

    /// What to tell the user next.
    pub fn advice(&self) -> String {
        if self.succeeded() {
            "Power cycle the device: unplug the USB cable, wait 5 seconds, plug it in again.".to_string()
        } else if self.needs_reflash {
            "The device may hold an incomplete image. Do not rely on it: flash again, or flash your stock firmware.".to_string()
        } else {
            "Nothing was written to the device.".to_string()
        }
    }

    /// The record for `flash_state.json`, only for a success (None for anything else). The fields `result`, `bytes`, `duration_s` and `time` are the ones the
    /// Designer reads for the last flash and for the estimate.
    pub fn record_text(&self, time_text: &str, layout_sha256: Option<&str>) -> Option<String> {
        if !self.succeeded() {
            return None;
        }
        let mut s = String::from("{");
        s.push_str(&format!("\"time\":{},", jstr(time_text)));
        s.push_str("\"result\":\"OK\",");
        s.push_str(&format!("\"image\":{},", jstr(&self.image_name)));
        s.push_str(&format!("\"image_sha256\":{},", jstr(&self.image_sha256)));
        s.push_str(&format!("\"bytes\":{},", self.bytes_total));
        s.push_str(&format!("\"duration_s\":{:.1},", self.duration_s));
        s.push_str(&format!("\"transfer_s\":{:.1},", self.transfer_s));
        s.push_str(&format!("\"verify_s\":{:.1},", self.verify_s));
        s.push_str(&format!("\"retries\":{},", self.retries));
        if let Some(i) = &self.identity {
            s.push_str(&format!("\"device\":{},", jstr(&i.label)));
        }
        if let Some(l) = layout_sha256 {
            s.push_str(&format!("\"layout_sha256\":{},", jstr(l)));
        }
        s.push_str("\"verify\":\"MATCH\",\"needs_power_cycle\":true}");
        Some(s)
    }

    /// One line for a log of every attempt, successful or not.
    pub fn log_line(&self, time_text: &str) -> String {
        let outcome = match (&self.phase, &self.error) {
            (Phase::Done, None) if self.succeeded() => "OK".to_string(),
            (Phase::Cancelled, _) => "CANCELLED".to_string(),
            (_, Some(e)) => format!("FAILED: {}", e.text()),
            _ => "FAILED".to_string(),
        };
        format!(
            "{} | {} | image {} | sent {} of {} bytes | {:.1} s | needs_reflash {}",
            time_text, outcome, self.image_name, self.bytes_sent, self.bytes_total, self.duration_s, self.needs_reflash
        )
    }
}

/// A JSON string: quotes, backslashes and control characters are escaped.
pub fn jstr(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The number of samples the speed is measured over (the last 6 samples span 5 blocks).
pub const SPEED_WINDOW: usize = 6;

struct SpeedWindow {
    samples: Vec<(u64, u64)>,
}

impl SpeedWindow {
    fn new() -> SpeedWindow {
        SpeedWindow { samples: Vec::new() }
    }

    fn push(&mut self, ms: u64, sent: u64) {
        self.samples.push((ms, sent));
        if self.samples.len() > SPEED_WINDOW {
            self.samples.remove(0);
        }
    }

    fn bps(&self) -> Option<f64> {
        if self.samples.len() < 2 {
            return None;
        }
        let a = self.samples[0];
        let b = self.samples[self.samples.len() - 1];
        if b.0 <= a.0 || b.1 <= a.1 {
            return None;
        }
        Some((b.1 - a.1) as f64 * 1000.0 / ((b.0 - a.0) as f64))
    }
}

/// The seconds left of the transfer: the measured speed once at least 2 percent is through and a speed exists; before that the expected total time, scaled by what is left.
pub fn eta_seconds(prior_total_s: f64, sent: u64, total: u64, bps: Option<f64>) -> f64 {
    if total == 0 {
        return 0.0;
    }
    let remaining = total.saturating_sub(sent) as f64;
    let frac = sent as f64 / total as f64;
    match bps {
        Some(v) if v > 0.0 && frac >= 0.02 => remaining / v,
        _ => prior_total_s * (1.0 - frac),
    }
}

struct Emitter<'a> {
    obs: &'a mut dyn FnMut(&Progress),
    last_ms: Option<u64>,
    min_ms: u64,
    total: u64,
    prior_s: f64,
    t0: u64,
    speed: SpeedWindow,
}

impl<'a> Emitter<'a> {
    fn emit(&mut self, now: u64, phase: Phase, sent: u64, message: &str, force: bool) {
        if !force {
            if let Some(l) = self.last_ms {
                if now.saturating_sub(l) < self.min_ms {
                    return;
                }
            }
        }
        self.last_ms = Some(now);
        let percent = if self.total == 0 { 0.0 } else { sent as f64 / self.total as f64 * 100.0 };
        let bps = self.speed.bps();
        let eta = match phase {
            Phase::Transfer => Some(eta_seconds(self.prior_s, sent, self.total, bps)),
            Phase::Connect => Some(self.prior_s),
            _ => None,
        };
        let p = Progress {
            phase,
            sent,
            total: self.total,
            percent,
            speed_bps: bps,
            eta_s: eta,
            elapsed_s: now.saturating_sub(self.t0) as f64 / 1000.0,
            message: message.to_string(),
            verify_percent: match phase {
                Phase::Verify => Some(0.0),
                Phase::Done => Some(100.0),
                _ => None,
            },
        };
        (self.obs)(&p);
    }

    /// A progress report of the verify step: the position the device has read back to, and the time left by the speed of the read-back so far.
    fn emit_verify(&mut self, now: u64, t_start: u64, pos: u64, tot: u64) {
        let last = tot > 0 && pos >= tot;
        if !last {
            if let Some(l) = self.last_ms {
                if now.saturating_sub(l) < self.min_ms {
                    return;
                }
            }
        }
        self.last_ms = Some(now);
        let frac = if tot == 0 { 0.0 } else { (pos as f64 / tot as f64).min(1.0) };
        let elapsed_v = now.saturating_sub(t_start) as f64 / 1000.0;
        let eta = if frac > 0.0 && elapsed_v > 0.0 { Some(elapsed_v * (1.0 - frac) / frac) } else { None };
        let p = Progress {
            phase: Phase::Verify,
            sent: self.total,
            total: self.total,
            percent: 100.0,
            speed_bps: None,
            eta_s: eta,
            elapsed_s: now.saturating_sub(self.t0) as f64 / 1000.0,
            message: "Verifying".to_string(),
            verify_percent: Some(frac * 100.0),
        };
        (self.obs)(&p);
    }
}

fn ms_to_s(ms: u64) -> f64 {
    ms as f64 / 1000.0
}

fn conclude(mut r: FlashReport, phase: Phase, error: Option<FlashError>, clock: &dyn Clock, t0: u64) -> FlashReport {
    r.phase = phase;
    r.error = error;
    r.duration_s = ms_to_s(clock.now_ms().saturating_sub(t0));
    r.needs_reflash = r.began && !(phase == Phase::Done && r.verify == Some(VerifyOutcome::Match));
    r
}

/// Run a flash. Everything that can go wrong comes back in the report; the function does not panic and does not return early without a report.
pub fn run(
    link: &mut dyn FlashLink,
    plan: &FlashPlan,
    clock: &dyn Clock,
    identity_check: &dyn Fn(&Identity) -> IdentityVerdict,
    cancel: &AtomicBool,
    observer: &mut dyn FnMut(&Progress),
) -> FlashReport {
    let mut r = FlashReport::new(plan);
    if let Err(e) = plan.check() {
        r.phase = Phase::Failed;
        r.error = Some(FlashError::BadPlan(e));
        return r;
    }
    r.image_sha256 = sha256_hex(plan.image);
    let total = plan.image.len() as u64;
    let t0 = clock.now_ms();
    let mut em = Emitter { obs: observer, last_ms: None, min_ms: plan.min_report_ms, total, prior_s: plan.prior_total_s as f64, t0, speed: SpeedWindow::new() };

    em.emit(t0, Phase::Connect, 0, "Identifying the device", true);
    if cancel.load(Ordering::SeqCst) {
        return conclude(r, Phase::Cancelled, None, clock, t0);
    }
    let ident = match link.identify() {
        Ok(i) => i,
        Err(e) => return conclude(r, Phase::Failed, Some(FlashError::IdentityFailed(e.text())), clock, t0),
    };
    r.identity = Some(ident.clone());
    match identity_check(&ident) {
        IdentityVerdict::Accept => {}
        IdentityVerdict::Warn(w) => r.warnings.push(w),
        IdentityVerdict::Refuse(w) => return conclude(r, Phase::Failed, Some(FlashError::IdentityRefused(w)), clock, t0),
    }
    if cancel.load(Ordering::SeqCst) {
        return conclude(r, Phase::Cancelled, None, clock, t0);
    }

    r.began = true;
    if let Err(e) = link.begin(total) {
        return conclude(r, Phase::Failed, Some(FlashError::BeginFailed(e.text())), clock, t0);
    }
    let t_tr = clock.now_ms();
    em.speed.push(t_tr, 0);
    em.emit(t_tr, Phase::Transfer, 0, "Transferring", true);

    let mut sent = 0u64;
    for (i, chunk) in plan.image.chunks(plan.block_size).enumerate() {
        if cancel.load(Ordering::SeqCst) {
            r.transfer_s = ms_to_s(clock.now_ms().saturating_sub(t_tr));
            return conclude(r, Phase::Cancelled, None, clock, t0);
        }
        let offset = (i as u64) * (plan.block_size as u64);
        let mut attempts = 1u32;
        loop {
            match link.write_block(offset, chunk) {
                Ok(()) => break,
                Err(e) => {
                    if e.retryable() && attempts <= plan.max_retries {
                        r.retries += 1;
                        clock.sleep_ms(plan.retry_wait_ms);
                        attempts += 1;
                        continue;
                    }
                    r.transfer_s = ms_to_s(clock.now_ms().saturating_sub(t_tr));
                    return conclude(r, Phase::Failed, Some(FlashError::BlockFailed { offset, attempts, last: e.text() }), clock, t0);
                }
            }
        }
        sent += chunk.len() as u64;
        r.blocks_written += 1;
        r.bytes_sent = sent;
        let now = clock.now_ms();
        em.speed.push(now, sent);
        em.emit(now, Phase::Transfer, sent, "Transferring", sent == total);
    }
    r.transfer_s = ms_to_s(clock.now_ms().saturating_sub(t_tr));
    if cancel.load(Ordering::SeqCst) {
        return conclude(r, Phase::Cancelled, None, clock, t0);
    }

    let t_v = clock.now_ms();
    em.emit(t_v, Phase::Verify, total, "Verifying", true);
    let answer = link.verify(&mut |pos: u64, tot: u64| em.emit_verify(clock.now_ms(), t_v, pos, tot));
    r.verify_s = ms_to_s(clock.now_ms().saturating_sub(t_v));
    match answer {
        Ok(VerifyOutcome::Match) => {
            r.verify = Some(VerifyOutcome::Match);
            em.emit(clock.now_ms(), Phase::Done, total, "Done", true);
            conclude(r, Phase::Done, None, clock, t0)
        }
        Ok(VerifyOutcome::Mismatch) => {
            r.verify = Some(VerifyOutcome::Mismatch);
            conclude(r, Phase::Failed, Some(FlashError::VerifyMismatch), clock, t0)
        }
        Ok(VerifyOutcome::Other(c)) => {
            r.verify = Some(VerifyOutcome::Other(c));
            conclude(r, Phase::Failed, Some(FlashError::VerifyUnknown(c)), clock, t0)
        }
        Err(e) => conclude(r, Phase::Failed, Some(FlashError::VerifyNoAnswer(e.text())), clock, t0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash_sim::{SimClock, SimLink};
    use std::sync::Arc;

    fn image(n: usize) -> Vec<u8> {
        (0..n).map(|i| ((i * 31 + 7) % 251) as u8).collect()
    }

    fn accept_all(_: &Identity) -> IdentityVerdict {
        IdentityVerdict::Accept
    }

    /// 10 blocks of 1000 bytes at 1000 bytes per second (one second per block), verify 2 seconds.
    fn setup() -> (Vec<u8>, SimClock, SimLink) {
        let clock = SimClock::new();
        let mut link = SimLink::new(clock.clone());
        link.speed_bps = 1000;
        link.verify_ms = 2000;
        (image(10_000), clock, link)
    }

    fn go(link: &mut SimLink, plan: &FlashPlan, clock: &SimClock, cancel: &AtomicBool, verdict: &dyn Fn(&Identity) -> IdentityVerdict) -> (FlashReport, Vec<Progress>) {
        let mut events: Vec<Progress> = Vec::new();
        let rep = run(link, plan, clock, verdict, cancel, &mut |p: &Progress| events.push(p.clone()));
        (rep, events)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn a_good_flash_goes_through_the_phases_and_writes_the_image_in_order() {
        let (img, clock, mut link) = setup();
        let plan = FlashPlan::new(&img, "x.bin", 1000);
        let cancel = AtomicBool::new(false);
        let (rep, ev) = go(&mut link, &plan, &clock, &cancel, &accept_all);
        assert!(rep.succeeded(), "{:?}", rep.error);
        assert_eq!((rep.phase, rep.verify.clone()), (Phase::Done, Some(VerifyOutcome::Match)));
        assert_eq!((rep.bytes_total, rep.bytes_sent, rep.blocks_written, rep.retries), (10_000, 10_000, 10, 0));
        assert!(!rep.needs_reflash && rep.began);
        assert_eq!(link.written, img, "the device holds exactly the image");
        let offsets: Vec<u64> = link.writes.iter().map(|w| w.0).collect();
        assert_eq!(offsets, (0..10).map(|i| i * 1000).collect::<Vec<u64>>());
        assert!(link.writes.iter().all(|w| w.1 == 1000));
        assert_eq!(link.calls, vec!["identify", "begin 10000", "write", "write", "write", "write", "write", "write", "write", "write", "write", "write", "verify"]);
        // the phases in order, and 14 reports: connect, transfer start, 10 blocks, verify, done
        let mut seen: Vec<Phase> = ev.iter().map(|p| p.phase).collect();
        seen.dedup();
        assert_eq!(seen, vec![Phase::Connect, Phase::Transfer, Phase::Verify, Phase::Done]);
        assert_eq!(ev.len(), 14);
        let last = ev.last().unwrap();
        assert_eq!((last.phase, last.percent as u32, last.sent), (Phase::Done, 100, 10_000));
        // the times: 10 s of transfer, 2 s of verify
        assert!(close(rep.transfer_s, 10.0) && close(rep.verify_s, 2.0) && close(rep.duration_s, 12.0), "{} {} {}", rep.transfer_s, rep.verify_s, rep.duration_s);
        assert_eq!(rep.image_sha256, sha256_hex(&img));
        assert!(rep.advice().contains("Power cycle"));
    }

    #[test]
    fn progress_only_moves_forward_and_is_throttled() {
        let (img, clock, mut link) = setup();
        let plan = FlashPlan::new(&img, "x.bin", 1000);
        let (_rep, ev) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &accept_all);
        for w in ev.windows(2) {
            assert!(w[1].sent >= w[0].sent && w[1].percent >= w[0].percent && w[1].elapsed_s >= w[0].elapsed_s);
        }
        // ten milliseconds per block: only the forced reports remain (connect, transfer start, the last block, verify, done)
        let clock2 = SimClock::new();
        let mut fast = SimLink::new(clock2.clone());
        fast.speed_bps = 100_000;
        let (rep2, ev2) = go(&mut fast, &plan, &clock2, &AtomicBool::new(false), &accept_all);
        assert!(rep2.succeeded());
        assert_eq!(ev2.len(), 5, "{:?}", ev2.iter().map(|p| (p.phase, p.sent)).collect::<Vec<_>>());
        assert_eq!(ev2[2].sent, 10_000);
    }

    #[test]
    fn the_time_left_uses_the_expected_time_first_and_the_measured_speed_after() {
        let (img, clock, mut link) = setup();
        let mut plan = FlashPlan::new(&img, "x.bin", 1000);
        plan.prior_total_s = 600;
        let (_rep, ev) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &accept_all);
        let transfer: Vec<&Progress> = ev.iter().filter(|p| p.phase == Phase::Transfer).collect();
        assert_eq!(transfer[0].sent, 0);
        assert!(close(transfer[0].eta_s.unwrap(), 600.0), "at the start the expected total time is used");
        assert!(transfer[0].speed_bps.is_none());
        // after one block (10 percent) the speed is measured: 1000 bytes per second, 9000 bytes left
        assert!(close(transfer[1].eta_s.unwrap(), 9.0) && close(transfer[1].speed_bps.unwrap(), 1000.0));
        // half way
        assert!(close(transfer[5].eta_s.unwrap(), 5.0), "{:?}", transfer[5].eta_s);
        // the time left only goes down
        for w in transfer.windows(2).skip(1) {
            assert!(w[1].eta_s.unwrap() <= w[0].eta_s.unwrap() + 0.001);
        }
        assert!(close(transfer.last().unwrap().eta_s.unwrap(), 0.0));
        // verify and done have no time left
        assert!(ev.iter().filter(|p| p.phase == Phase::Verify || p.phase == Phase::Done).all(|p| p.eta_s.is_none()));
    }

    #[test]
    fn under_two_percent_the_expected_time_still_counts() {
        let clock = SimClock::new();
        let mut link = SimLink::new(clock.clone());
        link.speed_bps = 1000;
        let img = image(100_000);
        let mut plan = FlashPlan::new(&img, "x.bin", 1000);
        plan.prior_total_s = 600;
        let mut events: Vec<Progress> = Vec::new();
        let cancel = AtomicBool::new(false);
        // stop after the first block so that the run is short
        let c2 = Arc::new(AtomicBool::new(false));
        let c3 = c2.clone();
        link.on_write = Some(Box::new(move |off| {
            if off == 0 {
                c3.store(true, Ordering::SeqCst);
            }
        }));
        let rep = run(&mut link, &plan, &clock, &accept_all, &c2, &mut |p: &Progress| events.push(p.clone()));
        let _ = cancel;
        assert_eq!(rep.phase, Phase::Cancelled);
        let first = events.iter().find(|p| p.phase == Phase::Transfer && p.sent == 1000).expect("a report after the first block");
        assert!(close(first.eta_s.unwrap(), 600.0 * (1.0 - 0.01)), "{:?}", first.eta_s);
    }

    #[test]
    fn the_speed_follows_the_last_blocks_when_it_changes() {
        let clock = SimClock::new();
        let mut link = SimLink::new(clock.clone());
        link.speed_bps = 1000;
        link.speed_steps = vec![(5000, 4000)];
        let img = image(10_000);
        let plan = FlashPlan::new(&img, "x.bin", 1000);
        let (rep, ev) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &accept_all);
        assert!(rep.succeeded());
        let last = ev.iter().filter(|p| p.phase == Phase::Transfer).last().unwrap();
        assert!(close(last.speed_bps.unwrap(), 4000.0), "{:?}", last.speed_bps);
        assert!(close(rep.transfer_s, 6.25), "{}", rep.transfer_s);
    }

    #[test]
    fn a_device_that_is_refused_is_not_written_to() {
        let (img, clock, mut link) = setup();
        let plan = FlashPlan::new(&img, "x.bin", 1000);
        let (rep, _) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &|_i: &Identity| IdentityVerdict::Refuse("not the screen".to_string()));
        assert_eq!(rep.phase, Phase::Failed);
        assert_eq!(rep.error, Some(FlashError::IdentityRefused("not the screen".to_string())));
        assert_eq!(link.calls, vec!["identify"], "nothing but the identification happened");
        assert!(!rep.began && !rep.needs_reflash);
        assert_eq!(rep.advice(), "Nothing was written to the device.");
    }

    #[test]
    fn a_warning_about_the_device_is_kept_and_the_flash_goes_on() {
        let (img, clock, mut link) = setup();
        let plan = FlashPlan::new(&img, "x.bin", 1000);
        let (rep, _) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &|_i: &Identity| IdentityVerdict::Warn("its answer differs from the usual one".to_string()));
        assert!(rep.succeeded());
        assert_eq!(rep.warnings, vec!["its answer differs from the usual one".to_string()]);
    }

    #[test]
    fn the_identity_the_device_gave_reaches_the_check_and_the_report() {
        let (img, clock, mut link) = setup();
        link.identity = Ok(Identity { raw: vec![1, 2, 3], label: "screen A".to_string() });
        let plan = FlashPlan::new(&img, "x.bin", 1000);
        let seen = std::cell::RefCell::new(Vec::<u8>::new());
        let (rep, _) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &|i: &Identity| {
            seen.borrow_mut().extend_from_slice(&i.raw);
            IdentityVerdict::Accept
        });
        assert_eq!(*seen.borrow(), vec![1, 2, 3]);
        assert_eq!(rep.identity.unwrap().label, "screen A");
    }

    #[test]
    fn identification_and_start_failures_stop_before_any_block() {
        let (img, clock, mut link) = setup();
        let plan = FlashPlan::new(&img, "x.bin", 1000);
        link.identity = Err(LinkError::NoAnswer);
        let (rep, _) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &accept_all);
        assert!(matches!(rep.error, Some(FlashError::IdentityFailed(_))), "{:?}", rep.error);
        assert_eq!(link.calls, vec!["identify"]);
        assert!(!rep.needs_reflash);
        // a start that fails: the device may have been touched, so a flash is needed
        let (img2, clock2, mut link2) = setup();
        link2.begin_result = Err(LinkError::Refused("busy".to_string()));
        let plan2 = FlashPlan::new(&img2, "x.bin", 1000);
        let (rep2, _) = go(&mut link2, &plan2, &clock2, &AtomicBool::new(false), &accept_all);
        assert_eq!(rep2.error, Some(FlashError::BeginFailed("busy".to_string())));
        assert_eq!(link2.calls, vec!["identify", "begin 10000"]);
        assert!(rep2.began && rep2.needs_reflash);
    }

    #[test]
    fn a_failing_block_stops_the_flash_when_retries_are_off() {
        let (img, clock, mut link) = setup();
        link.fail_at = vec![(3000, LinkError::NoAnswer, 1)];
        let plan = FlashPlan::new(&img, "x.bin", 1000);
        assert_eq!(plan.max_retries, 0, "retries are off by default");
        let (rep, ev) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &accept_all);
        assert_eq!(rep.phase, Phase::Failed);
        match &rep.error {
            Some(FlashError::BlockFailed { offset, attempts, .. }) => assert_eq!((*offset, *attempts), (3000, 1)),
            other => panic!("{:?}", other),
        }
        assert_eq!((rep.bytes_sent, rep.blocks_written, rep.retries), (3000, 3, 0));
        assert!(rep.needs_reflash && !link.calls.contains(&"verify".to_string()), "no verify after a failed block");
        assert!(ev.iter().all(|p| p.phase != Phase::Verify && p.phase != Phase::Done));
        assert!(rep.record_text("t", None).is_none());
        assert!(rep.log_line("t").contains("FAILED"));
    }

    #[test]
    fn retries_resend_a_block_the_allowed_number_of_times() {
        let (img, clock, mut link) = setup();
        link.fail_at = vec![(1000, LinkError::NoAnswer, 2)];
        let mut plan = FlashPlan::new(&img, "x.bin", 1000);
        plan.max_retries = 2;
        plan.retry_wait_ms = 200;
        let (rep, _) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &accept_all);
        assert!(rep.succeeded());
        assert_eq!(rep.retries, 2);
        assert_eq!(link.written, img, "the resent block is in place exactly once");
        // 10 blocks of 1 s and two waits of 0.2 s
        assert!(close(rep.transfer_s, 10.4), "{}", rep.transfer_s);
        // three failures with two retries allowed: three attempts, then the flash stops
        let (img3, clock3, mut link3) = setup();
        link3.fail_at = vec![(1000, LinkError::Nack, 3)];
        let mut plan3 = FlashPlan::new(&img3, "x.bin", 1000);
        plan3.max_retries = 2;
        let (rep3, _) = go(&mut link3, &plan3, &clock3, &AtomicBool::new(false), &accept_all);
        match &rep3.error {
            Some(FlashError::BlockFailed { offset, attempts, .. }) => assert_eq!((*offset, *attempts), (1000, 3)),
            other => panic!("{:?}", other),
        }
        assert_eq!((rep3.retries, rep3.bytes_sent), (2, 1000));
    }

    #[test]
    fn a_refusal_and_an_io_error_are_never_retried() {
        for e in [LinkError::Refused("no".to_string()), LinkError::Io("cable".to_string())].iter() {
            let (img, clock, mut link) = setup();
            link.fail_at = vec![(0, e.clone(), 1)];
            let mut plan = FlashPlan::new(&img, "x.bin", 1000);
            plan.max_retries = 5;
            let (rep, _) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &accept_all);
            match &rep.error {
                Some(FlashError::BlockFailed { attempts, .. }) => assert_eq!(*attempts, 1),
                other => panic!("{:?}", other),
            }
            assert_eq!(rep.retries, 0);
        }
        assert!(LinkError::NoAnswer.retryable() && LinkError::Nack.retryable());
        assert!(!LinkError::Refused(String::new()).retryable() && !LinkError::Io(String::new()).retryable());
    }

    #[test]
    fn cancelling_between_blocks_stops_and_says_that_the_device_may_hold_part_of_the_image() {
        let (img, clock, mut link) = setup();
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        link.on_write = Some(Box::new(move |off| {
            if off == 3000 {
                c2.store(true, Ordering::SeqCst);
            }
        }));
        let plan = FlashPlan::new(&img, "x.bin", 1000);
        let (rep, ev) = go(&mut link, &plan, &clock, &cancel, &accept_all);
        assert_eq!(rep.phase, Phase::Cancelled);
        assert!(rep.error.is_none());
        assert_eq!((rep.bytes_sent, rep.blocks_written), (4000, 4), "the block that was running was finished, no new one was started");
        assert!(rep.needs_reflash && !rep.succeeded());
        assert!(!link.calls.contains(&"verify".to_string()));
        assert!(ev.iter().all(|p| p.phase != Phase::Verify && p.phase != Phase::Done));
        assert!(rep.advice().contains("incomplete"));
        assert!(rep.log_line("t").contains("CANCELLED"));
        assert!(rep.record_text("t", None).is_none());
    }

    #[test]
    fn cancelling_before_anything_was_written_leaves_the_device_alone() {
        let (img, clock, mut link) = setup();
        let plan = FlashPlan::new(&img, "x.bin", 1000);
        let (rep, _) = go(&mut link, &plan, &clock, &AtomicBool::new(true), &accept_all);
        assert_eq!(rep.phase, Phase::Cancelled);
        assert!(link.calls.is_empty(), "{:?}", link.calls);
        assert!(!rep.began && !rep.needs_reflash);
        // cancelled after the transfer, before the verify: the device holds everything, unverified
        let (img2, clock2, mut link2) = setup();
        let cancel2 = Arc::new(AtomicBool::new(false));
        let c3 = cancel2.clone();
        link2.on_write = Some(Box::new(move |off| {
            if off == 9000 {
                c3.store(true, Ordering::SeqCst);
            }
        }));
        let plan2 = FlashPlan::new(&img2, "x.bin", 1000);
        let (rep2, _) = go(&mut link2, &plan2, &clock2, &cancel2, &accept_all);
        assert_eq!((rep2.phase, rep2.bytes_sent, rep2.needs_reflash), (Phase::Cancelled, 10_000, true));
        assert!(!link2.calls.contains(&"verify".to_string()));
    }

    #[test]
    fn only_a_match_is_a_success() {
        // mismatch
        let (img, clock, mut link) = setup();
        link.verify_result = Ok(VerifyOutcome::Mismatch);
        let plan = FlashPlan::new(&img, "x.bin", 1000);
        let (rep, ev) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &accept_all);
        assert_eq!((rep.phase, rep.error.clone()), (Phase::Failed, Some(FlashError::VerifyMismatch)));
        assert_eq!(rep.verify, Some(VerifyOutcome::Mismatch));
        assert!(rep.needs_reflash && !rep.succeeded());
        assert!(ev.iter().all(|p| p.phase != Phase::Done));
        assert!(rep.record_text("t", None).is_none());
        assert!(close(rep.verify_s, 2.0));
        // an unknown code
        let (img2, clock2, mut link2) = setup();
        link2.verify_result = Ok(VerifyOutcome::Other(5));
        let plan2 = FlashPlan::new(&img2, "x.bin", 1000);
        let (rep2, _) = go(&mut link2, &plan2, &clock2, &AtomicBool::new(false), &accept_all);
        assert_eq!(rep2.error, Some(FlashError::VerifyUnknown(5)));
        assert!(rep2.needs_reflash && !rep2.succeeded());
        // no answer
        let (img3, clock3, mut link3) = setup();
        link3.verify_result = Err(LinkError::NoAnswer);
        let plan3 = FlashPlan::new(&img3, "x.bin", 1000);
        let (rep3, _) = go(&mut link3, &plan3, &clock3, &AtomicBool::new(false), &accept_all);
        assert!(matches!(rep3.error, Some(FlashError::VerifyNoAnswer(_))), "{:?}", rep3.error);
        assert!(rep3.needs_reflash && !rep3.succeeded());
        assert!(rep3.error.unwrap().text().contains("no usable answer"));
    }

    #[test]
    fn a_plan_that_makes_no_sense_is_refused_before_the_device_is_touched() {
        let img = image(100);
        let cancel = AtomicBool::new(false);
        let cases: Vec<(FlashPlan, &str)> = vec![
            (FlashPlan::new(&[], "x", 10), "empty"),
            (FlashPlan::new(&img, "x", 0), "block size"),
            ({
                let mut p = FlashPlan::new(&img, "x", 10);
                p.max_retries = MAX_RETRIES_LIMIT + 1;
                p
            }, "retries"),
            ({
                let mut p = FlashPlan::new(&img, "x", 10);
                p.prior_total_s = 0;
                p
            }, "expected time"),
        ];
        for (plan, word) in cases.iter() {
            let clock = SimClock::new();
            let mut link = SimLink::new(clock.clone());
            let (rep, ev) = go(&mut link, plan, &clock, &cancel, &accept_all);
            assert_eq!(rep.phase, Phase::Failed);
            match &rep.error {
                Some(FlashError::BadPlan(s)) => assert!(s.contains(word), "{} / {}", s, word),
                other => panic!("{:?}", other),
            }
            assert!(link.calls.is_empty() && ev.is_empty() && !rep.began && !rep.needs_reflash);
        }
        // a block size larger than the image is fine: one block
        let clock = SimClock::new();
        let mut link = SimLink::new(clock.clone());
        let plan = FlashPlan::new(&img, "x", 4096);
        let (rep, _) = go(&mut link, &plan, &clock, &cancel, &accept_all);
        assert!(rep.succeeded());
        assert_eq!(rep.blocks_written, 1);
        // an image that is not a multiple of the block size ends with a shorter block
        let img2 = image(2500);
        let clock2 = SimClock::new();
        let mut link2 = SimLink::new(clock2.clone());
        let plan2 = FlashPlan::new(&img2, "x", 1000);
        let (rep2, _) = go(&mut link2, &plan2, &clock2, &cancel, &accept_all);
        assert!(rep2.succeeded());
        assert_eq!(link2.writes, vec![(0, 1000), (1000, 1000), (2000, 500)]);
        assert_eq!(link2.written, img2);
    }

    #[test]
    fn only_a_success_gives_a_record_and_it_holds_the_fields_the_designer_reads() {
        let (img, clock, mut link) = setup();
        let plan = FlashPlan::new(&img, "OFFLINE_ONLY_x_NOT_FOR_FLASH.bin", 1000);
        let (rep, _) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &accept_all);
        let rec = rep.record_text("2026-12-15 12:00:00", Some("abc123")).expect("a record");
        for want in [
            "\"time\":\"2026-12-15 12:00:00\"",
            "\"result\":\"OK\"",
            "\"image\":\"OFFLINE_ONLY_x_NOT_FOR_FLASH.bin\"",
            "\"bytes\":10000",
            "\"duration_s\":12.0",
            "\"transfer_s\":10.0",
            "\"verify_s\":2.0",
            "\"retries\":0",
            "\"layout_sha256\":\"abc123\"",
            "\"verify\":\"MATCH\"",
            "\"needs_power_cycle\":true",
        ]
        .iter()
        {
            assert!(rec.contains(want), "{} not in {}", want, rec);
        }
        assert!(rec.starts_with('{') && rec.ends_with('}'));
        assert!(!rep.record_text("t", None).unwrap().contains("layout_sha256"));
        let log = rep.log_line("2026-12-15 12:00:00");
        assert!(log.contains("| OK |") && log.contains("sent 10000 of 10000 bytes"), "{}", log);
    }

    #[test]
    fn text_in_a_record_is_escaped() {
        assert_eq!(jstr("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        assert_eq!(jstr("tab\there"), "\"tab\\there\"");
        assert_eq!(jstr("\u{1}"), "\"\\u0001\"");
        assert_eq!(jstr(""), "\"\"");
        let (img, clock, mut link) = setup();
        let plan = FlashPlan::new(&img, "we\"ird\\name.bin", 1000);
        let (rep, _) = go(&mut link, &plan, &clock, &AtomicBool::new(false), &accept_all);
        let rec = rep.record_text("t\"x", None).unwrap();
        assert!(rec.contains("\"image\":\"we\\\"ird\\\\name.bin\"") && rec.contains("\"time\":\"t\\\"x\""), "{}", rec);
    }

    #[test]
    fn the_eta_function_alone() {
        assert!(close(eta_seconds(600.0, 0, 1000, None), 600.0));
        assert!(close(eta_seconds(600.0, 10, 1000, Some(100.0)), 594.0), "under 2 percent the expected time is used");
        assert!(close(eta_seconds(600.0, 500, 1000, Some(100.0)), 5.0));
        assert!(close(eta_seconds(600.0, 500, 1000, None), 300.0));
        assert!(close(eta_seconds(600.0, 500, 1000, Some(0.0)), 300.0));
        assert!(close(eta_seconds(600.0, 1000, 1000, Some(50.0)), 0.0));
        assert!(close(eta_seconds(600.0, 5, 0, Some(50.0)), 0.0));
        assert!(close(eta_seconds(600.0, 2000, 1000, Some(50.0)), 0.0), "more than the total does not give a negative time");
    }

    #[test]
    fn the_engine_has_no_device_code_and_no_way_to_restart_the_device() {
        let src = include_str!("flash.rs");
        let code: String = src.split("#[cfg(test)]").next().unwrap_or("").to_string();
        for forbidden in ["serialport", "COM4", "CreateFile", "hidapi", "HidApi", "std::process", "reboot", "reconnect", "restart_device", "0x4F"].iter() {
            let hit = code.lines().filter(|l| !l.trim_start().starts_with("//")).any(|l| l.contains(forbidden));
            assert!(!hit, "flash.rs mentions {} in code", forbidden);
        }
        // the trait has exactly the four operations
        let trait_part = code.split("pub trait FlashLink {").nth(1).unwrap_or("").split('}').next().unwrap_or("");
        assert_eq!(trait_part.matches("fn ").count(), 4, "{}", trait_part);
    }
}
