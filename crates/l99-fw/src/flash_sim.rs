//! A simulated link and a simulated clock for the flash engine (`flash`). They contain no device code: they keep what the engine asked, answer as they were told to,
//! and move a virtual clock, so that every path of the engine runs in a test in no time. The Designer's simulated flash can use them too.

use crate::flash::{Clock, FlashLink, Identity, LinkError, VerifyOutcome};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// A clock that only moves when something moves it.
#[derive(Clone)]
pub struct SimClock {
    ms: Arc<AtomicU64>,
}

impl SimClock {
    pub fn new() -> SimClock {
        SimClock { ms: Arc::new(AtomicU64::new(0)) }
    }

    pub fn advance(&self, ms: u64) {
        self.ms.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Default for SimClock {
    fn default() -> SimClock {
        SimClock::new()
    }
}

impl Clock for SimClock {
    fn now_ms(&self) -> u64 {
        self.ms.load(Ordering::SeqCst)
    }

    fn sleep_ms(&self, ms: u64) {
        self.advance(ms);
    }
}

/// A link that does what it is told.
pub struct SimLink {
    clock: SimClock,
    pub identity: Result<Identity, LinkError>,
    pub begin_result: Result<(), LinkError>,
    pub verify_result: Result<VerifyOutcome, LinkError>,
    /// Bytes per second; each block takes `len * 1000 / speed_bps` milliseconds.
    pub speed_bps: u64,
    /// From this offset on, this speed: `(offset, bytes per second)`, in order of offset.
    pub speed_steps: Vec<(u64, u64)>,
    pub verify_ms: u64,
    /// How many progress reports the simulated verify step gives (0: none).
    pub verify_steps: u32,
    /// `(offset, error, times)`: the write at this offset fails this many times (the time of a failed write is not counted).
    pub fail_at: Vec<(u64, LinkError, u32)>,
    /// Called after every block that was accepted, with its offset.
    pub on_write: Option<Box<dyn FnMut(u64)>>,
    /// What was asked, in order: "identify", "begin <total>", "write", "verify".
    pub calls: Vec<String>,
    /// The blocks that were accepted: `(offset, length)`.
    pub writes: Vec<(u64, usize)>,
    /// What the simulated device holds.
    pub written: Vec<u8>,
}

impl SimLink {
    pub fn new(clock: SimClock) -> SimLink {
        SimLink {
            clock,
            identity: Ok(Identity { raw: vec![0xA0, 0x01], label: "simulated screen".to_string() }),
            begin_result: Ok(()),
            verify_result: Ok(VerifyOutcome::Match),
            speed_bps: 10_000,
            speed_steps: Vec::new(),
            verify_ms: 0,
            verify_steps: 0,
            fail_at: Vec::new(),
            on_write: None,
            calls: Vec::new(),
            writes: Vec::new(),
            written: Vec::new(),
        }
    }

    fn speed_at(&self, offset: u64) -> u64 {
        let mut s = self.speed_bps;
        for (from, v) in self.speed_steps.iter() {
            if offset >= *from {
                s = *v;
            }
        }
        s.max(1)
    }
}

impl FlashLink for SimLink {
    fn identify(&mut self) -> Result<Identity, LinkError> {
        self.calls.push("identify".to_string());
        self.identity.clone()
    }

    fn begin(&mut self, total: u64) -> Result<(), LinkError> {
        self.calls.push(format!("begin {}", total));
        self.written = vec![0u8; total as usize];
        self.begin_result.clone()
    }

    fn write_block(&mut self, offset: u64, data: &[u8]) -> Result<(), LinkError> {
        self.calls.push("write".to_string());
        for f in self.fail_at.iter_mut() {
            if f.0 == offset && f.2 > 0 {
                f.2 -= 1;
                return Err(f.1.clone());
            }
        }
        let end = offset as usize + data.len();
        if end > self.written.len() {
            return Err(LinkError::Refused("the block is past the end of the image".to_string()));
        }
        self.written[offset as usize..end].copy_from_slice(data);
        self.writes.push((offset, data.len()));
        let ms = (data.len() as u64 * 1000) / self.speed_at(offset);
        self.clock.advance(ms);
        if let Some(h) = self.on_write.as_mut() {
            h(offset);
        }
        Ok(())
    }

    fn verify(&mut self, on_progress: &mut dyn FnMut(u64, u64)) -> Result<VerifyOutcome, LinkError> {
        self.calls.push("verify".to_string());
        let total = self.written.len() as u64;
        if self.verify_steps > 0 {
            let steps = self.verify_steps as u64;
            let step_ms = self.verify_ms / steps;
            for i in 1..=steps {
                self.clock.advance(step_ms);
                on_progress(total * i / steps, total);
            }
            self.clock.advance(self.verify_ms - step_ms * steps);
        } else {
            self.clock.advance(self.verify_ms);
        }
        self.verify_result.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_only_moves_when_told_to() {
        let c = SimClock::new();
        assert_eq!(c.now_ms(), 0);
        c.advance(5);
        c.sleep_ms(7);
        assert_eq!(c.now_ms(), 12);
        let c2 = c.clone();
        c2.advance(1);
        assert_eq!(c.now_ms(), 13, "clones share the time");
    }

    #[test]
    fn the_link_keeps_what_it_was_given_and_takes_time_for_it() {
        let c = SimClock::new();
        let mut l = SimLink::new(c.clone());
        l.speed_bps = 500;
        l.begin(4).unwrap();
        l.write_block(0, &[1, 2]).unwrap();
        l.write_block(2, &[3, 4]).unwrap();
        assert_eq!(l.written, vec![1, 2, 3, 4]);
        assert_eq!(c.now_ms(), 8, "two blocks of 2 bytes at 500 bytes per second: 4 ms each");
        assert!(l.write_block(3, &[9, 9]).is_err(), "past the end");
        assert_eq!(l.writes, vec![(0, 2), (2, 2)]);
    }
}
