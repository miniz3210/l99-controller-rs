# Firmware patcher, first version (crate l99-fw) and the status bar patch (step B)

<!-- L99-DOC-SYNC-R6 BEGIN -->
### 2026-12-21: Doc Sync R6 checkpoint

Run L99-DOC-SYNC-R6-20261221-120008-4722973e. Documentation only. This checkpoint supersedes the 2026-12-20 Doc Sync R5 checkpoint where they differ; earlier material below is kept as history. Evidence levels are kept apart: offline, simulation, installed, real device, firmware write. Nothing below claims a hardware result that was not observed.

#### Patcher facts used by the develop flow

- l99build.rs defines the Flash 2 image as B0 (SHA-256 31B3E8C3E0AA3510FE3380C65FDDC55739671EF7F59AC9DC33F2C5D743C35BEC). The S3 mode (--hid-experiment s3) requires --s3-baseline <the approved Flash 2 image> and runs audit_s3; it cannot be combined with --b0-baseline.
- S3_ONLY_AUDIT=PASS for the S3 pin 83FC11A8: RECORDS=30/30, CHANGED_RECORDS=4, WORDS=16, baseline 31B3E8C3, screen CRC32 285F0C24.
- The develop flow does not run the patcher. It only selects the two already built images by full SHA-256. A new S3 image from the current Night Circuit settings would need its own S3 build and audit; none was made.
<!-- L99-DOC-SYNC-R6 END -->

<!-- L99-CURRENT-CHECKPOINT-20261219 BEGIN -->
## 2026-12-20: Doc Sync R5 checkpoint
R1D builds from the saved runtime skin and layouts in `%APPDATA%\L99Live`. The verified historical BASE is provisioned separately from stock. Stock-to-BASE derivation is not proven. Normal builds exclude S3.
<!-- L99-CURRENT-CHECKPOINT-20261219 END -->

Earlier material below is retained for history or design context. Use the checkpoint above for current status.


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

<!-- DOC-SYNC: 20261215-FULL-R5 -->
## Offline build core and the Flash 2 edits (2026-12-15)

The patcher is no longer only the status bar. `l99-fw` now holds the pieces that a whole offline image needs, written in Rust and checked against images made by the maintainer's earlier Python builders (not part of this repository). Nothing here opens a device.

| Piece | Where | What it does |
|---|---|---|
| LT encoder | `lt::encode` | Writes a 320 x 480 background in the screen's LT format with the same bytes as the Python builder: the 7 restyled backgrounds of the reference image decode and encode again to identical bytes |
| Backgrounds and the Background slot | `InterfaceFile::set_background`, `set_wallpaper`, `wallpaper_container` | Appends an LT background and points the page's table entry at it; writes the Home picture into the Background (wallpaper) slot with its CRC-16/MODBUS container |
| Record edits | `touch_buttons`, `move_button`, `move_toggle`, `set_indicator`, `move_indicator_to_front`, `set_record_u16` | Change a record word only when it holds the value that was planned; every change is recorded as allowed |
| Page 22 Width layout | `units`, `p1b::apply_page22_width` | 12-unit geometry (1/4, 1/3, 1/2, 2/3, 3/4, full), rectangles rounded half to even like the reference; every button keeps its code; unused cells are hidden with the rectangle 0,0,0,0 |
| Home and Page 19 | `p1b::apply_home_tiles`, `p1b::apply_page19_art` | Moves the ten Home tiles (code and target page unchanged); Page 19 gets a background and three sprites while its stock widgets and variables stay |
| Status bar of the Home family | `homebar` | See STATUSBAR.md |
| Gates | `p1b::structural_gate`, `p1b_gate::icon_art_gate`, `byte_range_gate`, `golden_b_gate` | Read two images and know nothing of how the second was made |

Rules of the gates:

* Pages outside 1, 2, 3, 18, 19, 21 and 22 keep their display records, background entry and touch records byte for byte.
* The touch records of Play and Numpad are identical. Home and timer touch records keep type, length, code, icon fields and target page. On Page 22 the button codes and target pages are unchanged (the icon fields may change, because the Width layout assigns them again) and the Home button record is identical.
* Icon art and descriptors that an unchanged page uses are identical in both language banks. `0xFFFF` means "no icon", not an icon id.
* Every differing byte lies inside an allowed range: the size field, appended art, the records of the changed pages, descriptors and art of icons that no unchanged page uses, backgrounds of changed pages, the Background slot. For the images of this project the appended art starts at the stock project end, which is read from the stock copy that the image keeps (at 0x05B10000); a base without that copy is gated from its own project end.
* Limit: record types that are not decoded are compared byte for byte only. The image of a full pipeline needs a gate of its own before any flash.

Tools (read only): `p1check --image --sha256 --layout22 --out` (LT re-encode, Background slot container, Page 22 rectangles of a layout) and `p1b_golden --r4 --golden --report` (acceptance of a candidate against the image it was made from; both images are pinned by SHA-256 inside the tool, so it is an acceptance tool of the maintainer's pipeline, not a general tool).

`sbpatch --flash2` (base mode only): after the status bar patch and its gate, applies `homebar` and its own gate and writes `OFFLINE_ONLY_MERGED_<SKIN>_FLASH2_NOT_FOR_FLASH.bin`.

**Build rule.** Build `sbpatch` with `--features vfont` whenever the result must equal an image that was made that way. Without it the status bar text is drawn by another font engine and the sprites differ (the report line `TEXT_ENGINE` shows which engine was used).

Status: `cargo test --workspace` gives 396 passed, 0 failed (counted when this block was written). Reference acceptance passes for the LT bytes, the Background slot container, the Page 22 rectangles and the gates. `homebar` and `sbpatch --flash2` have run on synthetic images only. Nothing built from this code has been flashed.
