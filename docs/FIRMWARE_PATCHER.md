# Firmware patcher, first version (crate l99-fw) and the status bar patch (step B)

## What exists now
`l99-fw` holds the trust list and, new in this version, the code that opens the trusted original screen image and changes it in a provable way:

| Module | Content |
|---|---|
| `hash` | SHA-256 (upper case hex) and the screen's CRC32 (reflected 0xEDB88320, initial 0, no final xor; "123456789" gives 0x2DFD2D88) |
| `interface` | `InterfaceFile`: opens the TRUSTED original only (size, SHA-256, table positions and an anchor icon are checked first); reads icons, display records (indicators, clock, battery digits) and page backgrounds; `place_icon` appends new art after the project's end and repoints the descriptor in BOTH language banks; every operation records the byte ranges it may change; `validate()` proves that nothing else differs from the original |
| `statusbar` | `apply`: places the 35 status bar sprites (icons 1..21 and 30..43, ARGB4444, the original's sizes); `gate`: the output gate |
| `lt` | the compressed page background picture, read only |
| `synthetic` | a small test image with the same structure (NOT firmware) |

There is no flash code and no device access anywhere in this crate. The two tools in `l99-plugin` use it:
- `sbprobe`: READ-ONLY survey of the original image (checks, pictures of the factory sprites, the page backgrounds behind the status bar).
- `sbpatch`: builds an OFFLINE image `OFFLINE_ONLY_STATUSBAR_<skin>_NOT_FOR_FLASH.bin` and proves what changed (or `--dry-run`: everything except writing the file).

## The change set of the status bar patch
Only three kinds of bytes may change, everything else must be identical to the trusted original:
1. the 12 byte descriptors of the 35 icons, in both language banks (70 descriptors);
2. 26,606 bytes of new ARGB4444 icon data appended after the project's end (each piece aligned to four bytes);
3. the project size field at 0x174.
The records (positions, ids, icon ranges of the clock, the indicators and the battery digits) do not change; the same 35 icons serve every page that has a status bar.

## The output gate (all lines must be PASS)
file size unchanged; no byte outside the planned edits differs; no display or touch record changed; all other icon descriptors identical; the page table and the records of all 30 pages identical; the background table identical; the header identical except the project size field; the project end only grew and stays below 0x04000000; the appended area was empty padding in the original.
After that: the new art is read back from both banks, and the status bar drawn from the image's own pixels is compared with the preview for six states (expected: 0 differing pixels).

## Status of the steps of docs/STATUSBAR.md section B
1. Read-only survey: done (2026-12-14). 2. Flashed images compared with the original: done (sprites untouched, only three records of the all-pages image differ).
3. Encoder: `encode_argb4444` / `decode_argb4444` exist and are tested. 4. Patcher with output gate: THIS VERSION (offline; checked on a synthetic image by tests, on the real original by `sbprobe` and `sbpatch` runs).
5. Preview equals install: checked offline by `sbpatch` (and by the tests on the synthetic image). 6. Firmware tab: not done. 7. Supervised device check: not done and not allowed without approval.

## Not established / assumptions
- Which icon of a pair is the "on" state (Caps, Num, padlock) and the battery thresholds are the firmware's; the sprites only give each state a picture.
- Whether the factory plate (the lines behind the status bar) is part of the page backgrounds: `sbprobe` looks at the backgrounds; the patch does not change them.
- The sprites are rounded to 4 bits per channel without dithering.
- The device's final verify value for a modified image is expected to be the CRC32 of the image (as for the two images flashed on 2026-12-11); the original's was different. A supervised first flash must confirm it.
- Design source: gregbrunk/l99-control-center (MIT), `InterfaceFile.swift` and `LTImage.swift`, studied and re-implemented, not copied; see THIRD_PARTY_NOTICES.md.

<!-- DOC-SYNC: 20261214-FULL-R2 -->
## The Designer's Firmware tab (2026-12-14)

The Designer's Firmware tab calls the same code as `sbpatch` (`firmware_build` in `l99-plugin`): it verifies the user's original (size and SHA-256), optionally keeps a verified copy in `%APPDATA%\L99Live\firmware\stock`, builds the status bar sprites of the chosen skin, runs the output gate, reads the new art back from both language banks, compares the bar drawn from the image with the preview, and writes at most one new file `OFFLINE_ONLY_STATUSBAR_<skin>_<time>_NOT_FOR_FLASH.bin` to `%APPDATA%\L99Live\firmware\out` (never overwriting). "Check only" does everything except writing the file. For the five built-in skins the images are the ones listed in STATUSBAR.md (with the variable font engine). Nothing in the tab flashes or opens a device; the flash step, the Firmware tab's flash button and a supervised device check are still not built.

<!-- DOC-SYNC: 20261215-SB-BASE -->
## The status bar on a pinned base (2026-12-15)

`sbpatch --base <image> --base-sha256 <64 hex> --base-crc32 <8 hex>` puts the 35 status bar sprites on top of a candidate that was built from the original (for example the merged build with the Width layouts, the skin on every page and the probe records) instead of on the original itself.

* The image is opened with `InterfaceFile::open_on_base`: its SHA-256 and screen CRC32 must be the ones named, the size, the tables and the project end are checked as before; the checks about the original (the stock SHA-256 and the anchor icon, which a candidate may have restyled) are replaced by the pin.
* From then on that image is the reference of every check: `validate()` and the output gate prove that nothing but the 70 icon descriptors, the new sprite data after the base's project end and the project size field differs from the base; records, the page table, the background table, the header and every other icon are identical to the base.
* The image is written as `OFFLINE_ONLY_MERGED_<SKIN>_STATUSBAR_NOT_FOR_FLASH.bin`. The sprites must be drawn with the skin of the base, because the base's plates are drawn for that skin.
* The screen CRC32 to expect after a flash is the CRC32 of the new image, not the base's.
