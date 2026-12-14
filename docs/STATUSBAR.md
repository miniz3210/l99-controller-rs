# Status bar: A2 (preview in the screen's own layout), A1 (decision), B (written into the firmware, required, not done)

## What the trusted screen image contains (read-only survey, 2026-12-14)

Image: UartTFT-II_Flash.bin, 127,599,044 bytes, SHA-256 4CB3FA5C77EEA973A2B62CA61873F071692694F4C9A1832507FE2C8C9BA582B4. The project's own builder
(class Iface, base class Interface) accepts exactly this hash and names it "the Chinese 1.0.1.4 stock screen image" in its refusal message; this
closes the open question about the version label of the first trust entry (the evidence is that message, not a separate document).
The survey did not write to the image (hash and modification time unchanged). The screen checksum is 0x4DEEF87B.

The status bar is not part of the background pictures. The firmware draws it from display records of each page, using icons of the icon table
(format 2 = ARGB4444: 16 bits per pixel, alpha in bits 12..15, red 8..11, green 4..7, blue 0..3, each nibble shown as value x 17, words stored
little endian; the builder's icon_image decodes it that way and place_icon writes words that way):

| record | position | icons | size | meaning |
|---|---|---|---|---|
| type 6/9, format byte 5 | 12, 10 | 30..43 | 11 x 17 | clock "HH:MM": digits 30..39, separator 40 (41..43 look the same, their purpose is not known) |
| indicator 1 | 84, 10 | 7..8 | 21 x 20 | WIN, MAC |
| indicator 2 | 109, 10 | 9..13 | 21 x 20 | USB cable, 2.4G receiver, BT1, BT2, BT3 |
| indicator 3 | 135, 10 | 5..6 | 21 x 20 | padlock closed, padlock open |
| indicator 4 | 160, 10 | 3..4 | 25 x 22 | "A", "A" with a lock badge (Caps) |
| indicator 5 | 186, 10 | 1..2 | 25 x 22 | "1", "1" with a lock badge (Num) |
| type 4/14, id 6 | right edge 253, y 12, 3 digits | 30..39 | 11 x 17 | battery percentage digits (the clock's digit sprites) |
| indicator 7 | 256, 14 | 21 | 13 x 13 | percent sign |
| indicator 8 | 277, 11 | 14..20 | 36 x 18 | battery: empty (red), low (red, 1 bar), 2 bars (amber), 3, 4, 5 bars (white), charging (green, bolt) |

The same records and icons are on 21 pages (1 to 5, 8 to 23); pages 6, 7 and 24 to 29 have no status bar. One set of 35 icons (1..21 and 30..43, 26,606 bytes
as ARGB4444) therefore serves all 21 pages. 120 free icon slots exist. The records' last field equals the number of states minus one
(1 for WIN/MAC, 4 for the connection, 6 for the battery); its role is not established.

Known evidence limits: which icon of a pair is the "on" state (Caps, Num, padlock) is assumed (the second icon, which carries the lock badge, as "on");
the mapping from a battery percentage to the seven sprites is chosen by the firmware (the thresholds in the code are assumptions for the preview);
the purpose of separators 41..43 is unknown.

## A2. Preview (this update)

`statusbar.rs` draws exactly these sprites at exactly these positions and sizes (replacing the layout that was taken from gregbrunk's TopBarKit and that does
not match this device). The shapes follow the skin (design of this project, not from the device); the states, sizes, positions, colour depth are the screen's:
- Flat (Factory): outlined boxes, "on" boxes filled with the text colour, battery bars in the text colour.
- Neon (Night Circuit, Preset 2, Preset 3): the same, "on" boxes and battery bars in the accent colour.
- Gaming 3D: chamfered boxes.
Semantic battery colours stay as the factory has them: red (empty, low), amber (2 bars), green (charging).
`TbState` selects the state (time, Caps, Num, padlock, WIN/MAC, connection USB/2.4G/BT1/BT2/BT3, battery percentage, charging). Every sprite is rounded to
ARGB4444 before it is drawn, so the preview shows what an install of these sprites shows. `catalogue()` lists the 35 sprites by the screen's icon numbers.
Tool: `render_statusbar --fonts <dir> --out <dir> [--skin all|<name>] [--raw on|off]`.

Not the same as the device yet: letters are Inter; the factory sprites' shapes are the maintainer's firmware's own and are not copied.

## A1. Decision (2026-12-14)

The Rust renderer is the reference for the top bar. The Designer's older preview (Python) is replaced when the Rust renderer takes over.

## B. Writing the sprites into the firmware (REQUIRED, not done)

What is now established (read from the project's own builder and the survey): the sprites are icons; the records stay as they are (positions, ids, icon
ranges are the firmware's); only the pixel data of icons 1..21 and 30..43 change. The builder already has the mechanism: `place_icon(i, w, h, px, fmt)`
appends the new data at the end of the used area, repoints the icon descriptor in both language banks (it refuses when the two banks differ), updates the
project size field and registers the changed ranges; `validate()` refuses any changed byte outside the registered ranges and any size change. So the allowed
change set is: 35 icon descriptors x 2 banks (12 bytes each), 26,606 bytes of appended icon data, the project size field. Nothing else.

Order of work:
1. DONE: read-only survey (L99-SBSURVEY-R1.ps1).
2. NEXT (read-only): compare the images that were flashed (4x4 candidate 77C3..., all-pages R4 10147E76...) with the original on these icons and records, to know
   whether the status bar was touched on 2026-12-11 (L99-SBCOMPARE-R1.ps1).
3. Rust encoder for ARGB4444 exists (`encode_argb4444`, `decode_argb4444`, tested against the builder's decoder arithmetic). Still to check: the new data must fit
   into the padding that the builder reports (26.6 KB on top of what the other pages need).
4. Patcher in `l99-fw` with the output gate of the spec: size 127,599,044 bytes; changed ranges only the three kinds above; CRC and SHA-256 shown; all other pages and
   the Mini Numpad byte-identical to the trusted original.
5. Preview equals install: decode the 35 icons back from the patched image and compare them with `statusbar::catalogue` (rounded).
6. Firmware tab: the status bar style is part of the one consolidated image, flashed with everything else after the typed confirmation. Restore original removes it.
7. Supervised device check (only after approval): clock, Caps, Num, connection and battery must still change live: the sprites are only the pictures.

Until step 5 passes the app must not offer to install a status bar.


## Skins and the status bar (SKINS-R1)

The status bar sprites follow the skin: the colours of the skin and its `bar` shape family (soft, neon, chamfer) decide how the 35 sprites are drawn; the meaning colours
(red, amber, green) stay fixed. New skins are added as Skin Pack files (docs/SKINS.md), checked by the readability rules, and are available to the previews and to `sbpatch --skin <name>`.
Every offline image is built from the trusted original, so one skin is in an image at a time and skins never stack.

