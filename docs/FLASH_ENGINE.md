<!-- DOC-SYNC: 20261215-R7 -->
# The flash engine (`l99-fw::flash`)

The part of a flash that does not depend on the bytes of the wire protocol: a state machine that drives a `FlashLink` through Connect, Transfer and Verify, block by block, and reports what happened.
It is tested with a simulated link and a simulated clock (`l99-fw::flash_sim`).

## What exists, and what does not
* **Exists:** the engine, the simulated link and clock, and 24 tests of every path (good flash, retries, cancelling, every answer of the verify step, refused devices, odd image sizes, the time left, the record).
* **Does not exist:** any code that talks to the screen. There is no serial port code, no USB code and no process code in this crate; a test checks that the engine source has none. How the four operations of `FlashLink` become bytes on the cable (packet layout, opcodes, the block size the device accepts) is the *wire layer*. It is not in this repository yet and it has to be taken from the maintainer's installer and from the logs of real flashes, not written from memory.

## The link
```rust
pub trait FlashLink {
    fn identify(&mut self) -> Result<Identity, LinkError>;
    fn begin(&mut self, total: u64) -> Result<(), LinkError>;
    fn write_block(&mut self, offset: u64, data: &[u8]) -> Result<(), LinkError>;
    fn verify(&mut self) -> Result<VerifyOutcome, LinkError>;   // Match, Mismatch or Other(code)
}
```
There is no operation that restarts or reconnects the device. After a success the report asks the user to power cycle.

## Rules the engine keeps
1. Nothing is written before the device is identified and the caller's identity check accepts it. The check is a required argument; there is no default.
2. A block that fails is sent again only when the plan allows it (`max_retries`, default 0, at most 10) and only after NoAnswer or Nack. Whether sending a block again is safe depends on the wire protocol, so the default is to stop.
3. Cancelling is looked at between blocks, never inside one. After `begin`, a cancel or any failure means the device may hold an incomplete image; the report says so (`needs_reflash`).
4. A flash is a success only when the verify step answers Match. A mismatch, an unknown code and no answer are all failures.
5. Only a success gives a record for `flash_state.json` (`record_text`); every attempt gives a log line (`log_line`). A failed flash never replaces the record of the last good one.

## Progress and the time left
`Progress` carries the phase, bytes sent, percent, the speed over the last 6 samples (5 blocks), the time left and the elapsed time. Reports are throttled (default one per 100 ms); phase changes and the last block are always reported.
The time left of the transfer is the expected total time scaled by what is left until 2 percent are through; after that it is the remaining bytes divided by the measured speed. In the Verify phase and after, no time left is given, because the duration of the verify step is not known.
The expected total time is 10 minutes until a real flash has been measured (the Designer's estimate); after a good flash the record's `bytes` and `duration_s` give the speed for the next estimate. A test checks that the engine's record produces exactly that estimate in the plugin.

## Next step
The wire layer: a real `FlashLink` for the wired screen, with replay tests built from the logs of the flashes of 2026-12-11, and then, with the owner's explicit approval, the first supervised flash. The Designer's Firmware tab still shows a simulation.
