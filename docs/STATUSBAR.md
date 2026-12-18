# The status bar

How the screen's top bar is built, how it is previewed, and how it is written into the screen image.

## What the screen image contains

Measured by a read-only survey of the trusted original image (UartTFT-II_Flash.bin, 127,599,044 bytes, SHA-256 in `crates/l99-fw/src/trust_builtin.json`). The maintainer's own builder names exactly this image "the Chinese 1.0.1.4 stock screen image", which is the evidence for the version label of the trust entry.

The status bar is not part of the background pictures. The firmware draws it from display records of each page, using icons of the icon table. Icons are 16 bit ARGB4444: alpha in bits 12 to 15, red 8 to 11, green 4 to 7, blue 0 to 3, each 4-bit value shown multiplied by 17, words stored little endian.

| Record | Position | Icons | Size | Meaning |
|---|---|---|---|---|
| clock (type 6) | 12, 10 | 30 to 43 | 11 x 17 | "HH:MM": digits 30 to 39, separator 40 (41 to 43 look the same; their purpose is not known) |
| indicator 1 | 84, 10 | 7 to 8 | 21 x 20 | WIN, MAC |
| indicator 2 | 109, 10 | 9 to 13 | 21 x 20 | USB cable, 2.4G receiver, BT1, BT2, BT3 |
| indicator 3 | 135, 10 | 5 to 6 | 21 x 20 | padlock closed, padlock open |
| indicator 4 | 160, 10 | 3 to 4 | 25 x 22 | "A", "A" with a lock badge (Caps) |
| indicator 5 | 186, 10 | 1 to 2 | 25 x 22 | "1", "1" with a lock badge (Num) |
| battery digits (type 4) | right edge 253, y 12, up to 3 digits | 30 to 39 | 11 x 17 | the clock's digit sprites |
| indicator 7 | 256, 14 | 21 | 13 x 13 | percent sign |
| indicator 8 | 277, 11 | 14 to 20 | 36 x 18 | battery: empty (red), low (red, one bar), two bars (amber), three, four, five bars, charging (green, bolt) |

The same records and icons are on 21 pages: 1 to 5 and 8 to 23. Pages 6, 7 and 24 to 29 have no status bar. So one set of 35 icons (1 to 21 and 30 to 43, 26,606 bytes of pixel data) serves all 21 pages. The icon table has 569 icons per language bank.

Backgrounds behind the bar: of the 21 pages, 12 have a background entry of size 0 (no picture of their own: pages 1, 2, 3, 4, 8, 9, 10, 11, 14, 18, 21 and 22) and the other nine have a compressed picture (pages 5, 12, 13, 15, 16, 17, 19, 20 and 23). In the first group of pages with a picture (5, 13, 15, 16, 20) rows 18 to 33 are one black colour, so no line or pattern is drawn behind the bar there; pages 12, 17, 19 and 23 each have their own top band (not analysed in detail). The "Background" slot of the image (0x04180000) is all zero in the original.

### The flashed images

The images flashed on 2026-12-11 were compared with the original, byte range by byte range, on exactly the regions that make up the status bar: no icon descriptor and no icon pixel differs in either image. The 4x4 Page 22 candidate differs only in the project size field; the all-pages image also differs in three records (the clock of page 1 and the battery digits of pages 2 and 3). What the all-pages image drew behind the bar has not been compared yet (the image file was not found by the tool).

## The preview

`l99-render::statusbar` draws these sprites at these positions and sizes, for every skin, and rounds each sprite to ARGB4444 before it draws it, so the preview shows what an install of the same sprites shows.

- The shapes follow the skin (this mapping is a design choice of this project, not taken from the device): the **soft** family has outlined boxes and bars in the text colour; the **neon** family fills "on" boxes and battery bars with the accent colour; the **chamfer** family has angled boxes. The family comes from the skin's `bar` field (default: flat gives soft, neon gives neon, gaming3d gives chamfer).
- What the states mean is the firmware's. The meaning colours stay fixed whatever the skin: red (empty or low battery), amber (two bars), green (charging). Skins are refused when these colours would be hard to see against the page ([SKINS.md](SKINS.md)).
- `TbState` selects the state: time, Caps, Num, padlock, WIN or MAC, USB / 2.4G / BT1 / BT2 / BT3, battery percentage and charging. `catalogue()` lists the 35 sprites by the screen's icon numbers.
- Assumptions: that the second icon of the Caps, Num and padlock pairs is the "on" state, and the battery percentage thresholds used to pick one of the seven battery sprites in the preview (the firmware chooses on the device).
- The plate behind the bar (a line in Flat and Neon, angled lines in Chamfer) is the preview's own drawing, taken from the maintainer's Designer; it is not part of the sprites and not written into the image.

Tool: `render_statusbar --fonts <dir> --out <dir> [--skin all|<name>] [--raw on|off]` writes six states per skin, a sheet of all 35 sprites and a strip with all skins.

## Writing the status bar into the image

Implemented offline, see [FIRMWARE_PATCHER.md](FIRMWARE_PATCHER.md). The records stay as they are; only the pixels of the 35 icons change. The new art is appended after the project's end (the padding after it, 56,404,500 bytes, is all zero) and the 70 icon descriptors (35 icons in two language banks) are repointed. The project end moves from 0x00A355EC to 0x00A3BDF6, which is 26,634 bytes: 26,606 of art and 28 of alignment.

Reference results of `sbpatch --dry-run` for the five built-in skins (2026-12-14, built with the variable font engine; another font engine gives other hashes):

| Skin | SHA-256 of the patched image | Screen CRC32 |
|---|---|---|
| Factory | A9E8C04BF37A9888AA1B4F250629EF7F17B74A6476A26907F5E8D7E57A48F058 | 0x53394168 |
| Night Circuit | 601005E70BF0EE1BB86A2DD3CC966E3E0FAD88A18E66198517D973A5D28D475F | 0x9F6686DB |
| Preset 2 | 853F42B37566E909F2B0907FD251DFD211CF8D78152509F50628E00195BAEBBF | 0xBEAA42C2 |
| Preset 3 | B35A6552AAB66DBD0F1AD01B1FEF83ADE9A5C463B528D2F9DD4908BB59E50263 | 0x7EB88A8D |
| Gaming 3D | BFEE07C1D157D269F9091424F298A9EBD80410BBB3130D63912ABF2059958A83 | 0x8932FCD9 |

All five passed the output gate, the read-back of the new art from both language banks, and the preview-equals-install comparison (0 differing pixels in six states).

## Status of the work

1. Read-only survey of the original image: done.
2. Flashed images compared with the original: done.
3. Encoder and decoder for ARGB4444: done, tested.
4. Patcher with output gate: done, offline.
5. Preview equals install: done, offline (every `sbpatch` run).
6. Firmware tab: the status bar as part of the one consolidated image, with the typed confirmation: not done.
7. Supervised check on the device: not done. It needs the owner's explicit approval; the clock, Caps, Num, connection and battery must still change live because the sprites are only the pictures.

Until steps 6 and 7 are done the application must not offer to install a status bar, and the preview must not be described as what the device shows.

<!-- DOC-SYNC: 20261214-FULL-R2 -->
## Corrections and the Designer (2026-12-14)

* Of the 21 pages with a status bar, 12 have no background picture of their own (pages 1, 2, 3, 4, 8, 9, 10, 11, 14, 18, 21 and 22; the background entry has size 0) and nine have a compressed picture (pages 5, 12, 13, 15, 16, 17, 19, 20 and 23). An earlier text said 11.
* The Designer's Firmware tab builds these status bar images with the same code and the same checks (see FIRMWARE_PATCHER.md).

<!-- DOC-SYNC: 20261215-FULL-R4 -->
## Observed on a real screen (2026-12-15)

An image that was made with this repository's status bar patch on top of a candidate image (the candidate comes from the maintainer's own pipeline, which is not part of this repository) was flashed with the maintainer's own installer (also not part of this repository). The screen's own verify step answered with the CRC32 that the patch tool had computed offline. What was seen afterwards, by eye and on photographs:

* **Music (Play), Numpad and OpenDeck pages:** the status bar shows the new sprites in the outline style of the skin (clock, WIN or MAC badge, connection badge, lock badge, Caps and Num badges, battery percentage and battery).
* **Home page:** the same items sit on filled coloured boxes, a different look from the other three pages. **The cause is not established.** The build code shows that Home (and the two timer pages) are made differently from the other pages: they get a full-page picture that is placed as an indicator and moved to the front of the page's display records, while the other pages use an ordinary background. Hypotheses: the top bar records of the Home page refer to icons outside the 35 that the patch replaces, so the Home page still shows the original sprites; or the full-page picture changes what is visible. The check that settles it is a read-only listing of the display records of the Home page and of another page and a comparison of their icon ids with the 35.
* **The lock badge** follows the keyboard's Windows-key lock (confirmed by the maintainer).
* **The horizontal line** that crosses the status bar in the preview picture of the Gaming 3D skin is part of that preview only; it is not on the screen.

Not tested: the on and off meaning of the Caps and Num badges separately.

<!-- DOC-SYNC: 20261215-FULL-R5 -->
## Why the Home page's bar looks different, and the fix (2026-12-15)

The cause that was open in the block above is found.

* A read-only listing of the records shows that the status bar records are identical on the Home, timer, Play, Numpad and OpenDeck pages (the same 35 sprites at the same places). The hypotheses "the Home page's records use other icons" and "a second record" are excluded.
* The top 80 rows of the Home picture, of the picture in the Background slot and of the Home page background are identical, so the pictures are not the cause.
* The maintainer changed the Background in the screen's own Screen customisations and the Home bar changed colour with it; the timer page is filled as well. So the widgets of the Home family repaint the patch behind each sprite from the Background slot, and the shared sprites have transparent pixels, so that Background shows through. This mechanism is inferred; no firmware code was read. The reference project's notes say the same for its Home page.

**The fix** (implemented in `l99-fw::homebar`, unit tested; not yet run on a real image or a device): pages 1, 2 and 3 get their own copies of the 35 sprites in empty icon slots, opaque RGB565, composited over the page's own full-screen picture, and only the status bar records of these pages are re-pointed. The other pages keep the shared transparent sprites. The build refuses when a target slot is used, when the picture under the digits is not uniform along a row (the digits share one copy), or when a record is not as planned. Expected effect: Home looks like the other pages. Risk (inferred): the battery percent patch may be wider than its digits, so a small cell could still show the Background colour. To be confirmed after a flash.

The two probe touch records of Page 22 (codes 0x41 and 0x2F, in the status bar strip) produced no output on the device and are hidden with the rectangle 0,0,0,0.
