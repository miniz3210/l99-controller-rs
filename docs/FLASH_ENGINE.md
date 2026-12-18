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
The wire layer exists and is tested against replays of the logs of the flashes of 2026-12-11 (see above); what is left is a `WireTransport` for the real port, and then, with the owner's explicit approval, the first supervised flash. The Designer's Firmware tab still shows a simulation.
<!-- DOC-SYNC: 20261215-R8 -->
## The wire layer (`l99-fw::flash_wire`), 2026-12-15

The conversation with the screen, as bytes, and a `FlashLink` that speaks it. It is written from the source of the maintainer's installer that made the flashes of 2026-12-11 and from the console logs of those flashes, and from nothing else.

* **What exists:** the frames (hello with its proof, flash id, address mode, data block with offset, toggle, length and CRC32, verify request), the reading of the verify replies (`7E 30` progress, `7E 31` done, `7E 32` mismatch), `WireLink` (the link for the engine), `identity_verdict` (only the captured profile of the screen is accepted), `plan_for` (blocks of 2048 bytes, the installer's three transmissions of a block), and the trait `WireTransport` (send, receive, clear the input, pending bytes, timeout, pause).
* **What does not exist:** a `WireTransport` for a real port. The only implementors are the simulations in `flash_replay` (`ScriptedDevice`, a model of the screen that behaves the way the installer expects it to, and `FrameReplay`, a list of replies). Opening the screen's serial port and checking its Windows device identity is a separate step that needs the owner's explicit approval. There is no packet for restarting the device.
* **What the logs prove:** the 121 progress replies (1 MiB apart, 1 MiB to 121 MiB) and the final `7E 31` reply of the flash of 17:50, and the last 20 progress replies and the final reply of the flash of 15:39, are replayed through the real parser and the real verify logic of `WireLink` for an image of 127,599,044 bytes, and the result is a match. The CRC that the device reports in the final reply (`7E 31`, bytes 2 to 6, little endian) is the CRC32 of the image: 1B424778 for the flash of 15:39.
* **What the logs do not show:** a block that was not acknowledged. No `CHUNK_NOT_ACCEPTED` line is in the log, so the repeat of a block (same packet, same toggle, input cleared first) is what the installer's source does, and what the simulated screen is modelled to accept, but it has not been seen on the real screen.
* **The verify step reports progress.** `FlashLink::verify` passes every progress reply on as (position, total); the engine turns it into `Progress::verify_percent` and a time left for the verify phase. The device's positions come once per megabyte and stop at 121 MiB of the 121.7 MiB image (99.4 percent), so the last report (100 percent) is made when `7E 31` has been checked.
* **A `7E 31` is believed only if** at least one progress reply came before it, no position went backwards, the CRC32 in it equals the CRC32 of the image that was sent (a different CRC is a mismatch), and the last position is less than 1 MiB short of the end of the image.

Next: a `WireTransport` for the real port (with the device identity check and the same warning and confirmation as the installer's), and then, with the owner's explicit approval, the first supervised flash.

<!-- DOC-SYNC: 20261215-FULL-R5 -->
## Status, 2026-12-15 (evening)

* The first flash was made with the maintainer's old installer. The second is planned through this engine, after the Rust pipeline (P3) and the real transport (P4).
* There is still no `WireTransport` for a real port, and the Firmware tab still simulates the flash.
* The screen's Windows identity in flash mode (`USB\VID_EEEF&PID_268A` in the project's notes) must be captured with the cable connected; it has not been.
* Open question: a restart packet after the verify (see DECISIONS.md).
