# Adding skins

<!-- L99-DOC-SYNC-R9 BEGIN -->
### 2026-12-24: Doc Sync R9, the Real-Time Data fields of Skin Pack v2 (rounds R4 to R9E)

Two optional fields, version 2 only, used by the Designer preview (Render pages with skin) only. A skin that has one of them cannot be built into a firmware image (the firmware builder refuses it with a message), because the keyboard draws the readouts of Real-Time Data itself at fixed places. `data_style` and `data_page` cannot be in one file.

**`data_style`: a fixed 2 x 2 arrangement, the AI designs only the look** (the current design)

Arrangement in the preview (pixels of the 320 x 480 screen): the clock box at its stock place; the TEMP box (x 22, y 208, 124 x 76) and the HUMIDITY box (x 174, y 208, 124 x 76) side by side, each with a live bar under its value; the CPU ring and the GPU ring in cells of 124 x 124 (x 22 and x 174, y 292), the centre of a ring is the centre of the stock ring. No position, size or list of items can be written: such a field is refused.

| Object | Field | Values |
|---|---|---|
| `boxes` (the clock, TEMP and HUMIDITY boxes) | `shape` | square, rounded, chamfer |
| | `corner` | 0 to 16 |
| | `border` | 1 to 4 |
| | `opacity` | 10 to 100 |
| | `glow` | none, glow |
| | `edge` (outline colour) | rim, accent, secondary, text |
| `bars` (optional; under TEMP and HUMIDITY, both alike) | `style` | solid, segments, slanted, chamfer, ticks |
| | `count` | 4 to 40 (blocks or marks; no effect for solid) |
| | `gap` | 1 to 4 |
| | `height` | 4 to 12 |
| | `cap` | none, arrow, notch |
| | `frame` | none, lines, brackets |
| | `track` (how visible the unlit part is) | 10 to 100 |
| | `lit` | accent, secondary, rim, text |
| `rings` (CPU and GPU) | `thickness` | 4 to 14 |
| | `ticks`, `tick_len` | 0 to 24 scale marks, 2 to 8 px |
| | `track`, `frame_opacity` | 10 to 100 |
| | `lit` | accent, secondary, rim, text |
| | `frame` | none, circle, box |
| | `glow` | none, glow |
| | `number` (the percentage in the middle) | text, accent, secondary |

- `boxes` and `rings` must be there; every field inside is optional and a missing one gets a plain default (rounded, corner 12, border 2, opacity 100, no glow, edge rim; ring thickness 8, no ticks, track 30, lit accent, no frame; a plain solid bar of height 8). `bars` may be left out.
- A bar is 100 px wide, 12 px from the left edge of its box, its bottom 10 px above the bottom of the box. The cap and the lean of slanted blocks are inside the 100 px. Every block is at least 3 px wide and marks are at least 3 px apart: the refusal says how many fit (for example at most 14 blocks with a gap of 4, at most 33 marks). The preview fills the TEMP bar on a scale of 0 to 50 degrees and the HUMIDITY bar from 0 to 100 percent.
- The outer radius of a ring is 54 px, less the length of the scale marks plus 3 when there are marks.
- Every refusal names the field and the value that was given.

**`data_page`: the older free layout** (still accepted; the prompt no longer asks for it)

`items` (the seven readouts time, weekday, date, temp, humidity, cpu, gpu, each once; `x`, `y`, `w`, `h`, `align`, `label`, `color`), `meters` (cpu and gpu: bar, segments or arc, with a box), `backing` (up to 8 darkened areas, each behind a readout and at most 40 percent of the page) and `decor` (up to 40 line, rect, bracket or ticks shapes). Rules: every box inside x 8 to 312 and y 86 to 472; readout boxes keep 4 px apart; every box must hold the glyphs that the keyboard draws (time 164 x 32, weekday 70 x 22, date 110 x 18, temperature 20 x 13, humidity 30 x 13, CPU and GPU 42 x 20, each with 2 px of air and room for its unit after the number (22 px for the degree sign, 16 for the percent sign of humidity, 22 for the percent sign of CPU and GPU); 4 px more in width and 12 px more in height with a label); a decor line keeps away from a readout box (the arms of a bracket are a quarter of its shorter side long, at least 4 px); colours need a contrast of 4.5 against bg. `size` is read for older answers and ignored (the glyphs have fixed sizes).
<!-- L99-DOC-SYNC-R9 END -->

<!-- L99-DOC-SYNC-R8 BEGIN -->
### 2026-12-23: Doc Sync R8, Skin Pack v2 as it is now (rounds R19a to R6)

This block adds to, and where it differs replaces, the text below (the limit of 64 KB, the list of v2 fields).

- Schema `l99-skin-pack-v2` only; a version 1 file may not carry any of these fields. Every field is optional and a skin without it is drawn exactly as before.
- **File size**: a skin file may be up to 160 KB (was 64 KB); a skin with a picture is about 50 to 95 KB.

| Field | Values | Meaning |
|---|---|---|
| `tile` | shape (square, rounded, chamfer, pill), corner 0 to 16, border 1 to 4, inset 0 to 8, aspect (fill, square), fill (flat, gradient), shadow (none, glow), icon_tone 50 to 100, **opacity 10 to 100** | key shape; opacity is how much of the key body covers what is behind it (100 = solid, the default); outline, glow, icons and text stay solid |
| `gauge` | cpu, gpu: ring, square, ticks, hud; or cpu_art, gpu_art (drawn shapes) | frames of the Real-Time Data gauges |
| `background` | gradient (kind vertical, horizontal, diagonal, radial; from, to; steps 2 to 64, default 24) and/or shapes (up to 100: rect, line, circle, dots, hatch, glow, polygon; alpha 5 to 100; at most 6 glows) | a still picture under every page, in page coordinates (0,0 is the top left of the 320 x 480 screen) |
| `picture` | `{"png": "<base64>"}`: 320 x 480 pixels, 8 bit indexed, not interlaced, 1 to 64 palette colours, at most 120,000 bytes after decoding | a picture under every page; drawn first, then the background shapes; a gradient cannot be combined with a picture; a skin whose picture cannot be decoded is refused when it is loaded |
| `title` | a colour like #ffd24a | colour of the small header lines (the line above the title, the code at the top right and its underline); without it they use `secondary`; contrast against `bg` must be 3 or more |
| `status_opacity` | 10 to 100, default 100 | how much the top status bar plate (rows 0 to 25) covers the picture behind it |

- **Background dimming** is not a skin field: it is `bg_dim` (0 to 100, default 30) in home_layout.json, one setting for every skin, set with the slider of the Skin tab. 0 shows a picture at full strength, 100 shows the plain page colour; the dimming mixes every pixel towards `bg`. The render tools take `--bg-dim`.
- **Glass** is one global setting (no per-key Glass). A key with an opacity below 100 gets a glass that is as faint as the key is see-through.
- **Readability rules are unchanged**: text on panel 7, text, muted text and accent on bg 4.5, accent on panel 3, rim and secondary on bg 3, the status bar's red, amber and green on bg and panel 3; bg and panel very dark. `title` on bg 3. With a picture, the Designer only warns about text over the picture (it cannot know every pixel); the skin rules above are always checked.
- The Designer builds such a skin from a picture (dialog Create a skin) and installs it through /api/f10/skin-import; the file is one `.json` file, so listing, deleting and restoring are unchanged.
<!-- L99-DOC-SYNC-R8 END -->

<!-- L99-DOC-SYNC-R7 BEGIN -->
### 2026-12-22: Doc Sync R7 checkpoint (Skin work: rounds R6 to R17 and R14B)

Run L99-WRAP-R18-RELEASE-20261222-111206-01a29d73 (an update of the first Doc Sync R7 of 2026-12-22 10:49, run L99-DOC-SYNC-R7-WRITE-20261222-104944-01a29d5f). This update records the commit 1533113 "Skin Pack v2" (pushed 2026-12-22 10:58) and the prompt fix R18. Its documentation part changed no Rust source, no installed executable, no skin file and no Git object. This checkpoint supersedes the 2026-12-21 Doc Sync R6 checkpoint where they differ (the Skin tab, Skin Pack v2, the installed plug-in executable and the open items); the rest of R6 stands. Sources: run logs under C:\temp\aula-l99-controller\local_analysis, owner screenshots, source lines that the owner pasted on 2026-12-22, and the read-only scouts L99-DOC-SCOUT-R1 and L99-DOC-SCOUT-R2-20261222-103858-2a9a9b18. Whatever was not checked says "not verified".

#### Skin Pack v2: what is implemented (this section supersedes "Planned: skin schema v2 and an AI prompt (not implemented)" further down)
The plug-in's checker (crates\l99-core\src\skin.rs) decides what is accepted; the Designer's prompt (R15) gives the AI the same format. A file is one JSON object, at most 64 KB, in %APPDATA%\L99Live\skins. Version 1 files (schema l99-skin-pack-v1) stay valid.

Required fields: schema (exactly l99-skin-pack-v2), name, mode ("flat" or "neon"), bg, panel, rim, accent, secondary, text, sub (each #RRGGBB). Optional: bar ("soft", "neon" or "chamfer"); tile; gauge. Other fields are refused.
- name: 1 to 16 characters, letters, digits, space and - _ . ( ), no space at the start or end; not Factory, Night Circuit, Preset 2, Preset 3, Gaming 3D or All; an existing name is never overwritten.
- tile: shape "square", "rounded", "chamfer" or "pill"; corner 0 to 16; border 1 to 4; inset 0 to 8; aspect "square" (every key a square) or "fill" (a key keeps its whole cell, tall keys); fill "flat" or "gradient"; shadow "none" or "glow". A pill takes its radius from the shorter side: on a single square key it is a full circle and long labels cross its edge (S3).
- gauge: cpu and gpu, each "ring", "square", "ticks" or "hud" (fixed pictures behind the CPU and GPU number of the Real-Time Data page), or cpu_art and gpu_art, a drawn picture (below). With tile or a drawn picture the two panels are 124 x 124 squares centred on the number (R14B).
- Readability rules (WCAG contrast ratios): text on panel at least 7; text on bg 4.5; sub on bg 4.5; accent on bg 4.5; accent on panel 3; rim on bg 3; secondary on bg 3; bg and panel must be very dark (relative luminance below 0.05) and the meaning colours of the status bar (red, amber, green) must stay visible on both (at least 3). So a light or white background is not possible.

Drawn gauge picture: a list of 1 to 150 shapes drawn in order into the square panel. Positions are pixels from the centre of the panel (x right, y down; the visible area is the square about -57 to 57 in x and y since R14B, and the prompt says so since R18); angles are degrees clockwise from 3 o'clock; inside radius 28 nothing is drawn (the keyboard writes the number there); the picture is still and the screen has 16 shades per colour. Colour: accent, secondary, rim, text, sub, panel, bg, dim, mid, bright or #RRGGBB.
| Shape | Fields (ranges) |
|---|---|
| ring | r 1 to 62, w 0.5 to 30, color, optional from and to together (an arc) |
| dots | r 1 to 62, count 1 to 120, size 0.5 to 8, color, optional start |
| dot | r 0 to 62, angle, size 0.5 to 8, color |
| ticks | r0 and r1 0 to 62, count 2 to 180, w 0.5 to 30, color, optional from and to together |
| glow | r 1 to 62, w 0.5 to 30, spread 1 to 20, color, optional strength 5 to 100 |
| line | x1, y1, x2, y2 -62 to 62, w 0.5 to 30, color |
| rect | x, y -62 to 62, w and h 1 to 124, color, optional radius 0 to 62, fill, line 0.5 to 30 |
| polygon | points 3 to 12 pairs [x, y] -62 to 62, color, optional fill and line |
Every problem of a refused file is listed with its shape number (for example "gauge.cpu_art shape 2: ...").

Example skins: assets\skins\DeckDark.json, DeckNeon.json, DeckCut.json and DeckTech.json (drawn pictures) in the Rust repository; the owner's own skins are in the skins folder (S9).
What a skin cannot change: the icons inside the keys, the action of a touch, what the firmware draws itself (clock, numbers, timer, the Play visualiser box), the 3D bevel of the built-in Gaming 3D skin. Not implemented from the old plan: background style, type, header and icon style (as far as the evidence of this checkpoint shows).
<!-- L99-DOC-SYNC-R7 END -->

A skin is a drawing mode, the shape family of the status bar sprites and eight colours. Five skins are built in (Factory, Night Circuit,
Preset 2, Preset 3, Gaming 3D). More are added with a Skin Pack: one small JSON file. No code change and no new build of the program is needed.

## Where
`%APPDATA%\L99Live\skins\*.json` (or the folder named by the environment variable `L99_SKINS_DIR`). Every `.json` file in it is read when a tool starts.
A file that fails the checks is skipped and the reasons are printed (`SKIN_PROBLEM <file>: <reason>`); a missing folder is fine.

## Format (schema `l99-skin-pack-v1`)
```json
{
  "schema": "l99-skin-pack-v1",
  "name": "Sunset",
  "mode": "neon",
  "bar": "chamfer",
  "bg": "#140a14",
  "panel": "#26142a",
  "rim": "#ff7ac8",
  "accent": "#ff7ac8",
  "secondary": "#ffb86b",
  "text": "#fff2fa",
  "sub": "#c79bb8"
}
```
| Field | Meaning |
|---|---|
| name | 1 to 16 characters: letters, digits, space and `- _ . ( )`; not the name of a built-in skin and not `all` |
| mode | `flat`, `neon` or `gaming3d` (drawing style of the pages; `gaming3d` is drawn like `neon` until its 3D art is ported) |
| bar | optional: `soft`, `neon` or `chamfer`, the shape family of the status bar sprites; without it: flat gives soft, neon gives neon, gaming3d gives chamfer |
| bg, panel | page background, tile body |
| rim, accent | tile outline; icons, header bar, status bar fills |
| secondary, text, sub | header code and back label; labels and clock; muted text |
Unknown fields are refused (a typo such as `acent` is reported instead of ignored). Colours are exactly `#RRGGBB`.

## Readability rules (design values of this project)
text on panel 7:1; text, muted text and accent on the page 4.5:1; accent on the panel, rim and secondary on the page 3:1. The status bar keeps its
meaning colours whatever the skin (red: empty or low battery, amber: two bars, green: charging), so red, amber and green must each reach 3:1 against the page
and against the panel; otherwise a red skin could hide the low battery warning. All built-in skins meet these rules (a test proves it).

## What a new skin changes
- **Previews** of every page and of the status bar (Rust tools: `render_pages`, `render_page22`, `render_statusbar --skin <name>`), at once.
- **The screen image**, only when it is built and flashed: the status bar sprites are part of the image (35 icons shared by 21 pages). `sbpatch --skin <name>`
  builds an offline image FROM THE TRUSTED ORIGINAL every time, so skins never stack and switching skin needs no "restore" first. Getting it onto the screen is
  the Firmware tab's flash (about 8.5 minutes) with the typed confirmation; nothing here talks to a device.
- The skin is one global choice: all 21 pages that have a status bar show the same sprites.

## Limits to know
- The screen shows 4 bits per colour channel (ARGB4444), so the colour on the screen is the nearest multiple of 17 per channel; the preview already shows the rounded colour.
- Sprite sizes and positions are the firmware's (the records are not changed). A skin changes colours and, through `bar`, the shape family; it cannot make a sprite bigger.
- A genuinely new SHAPE (for example round dots for the battery) needs code: a new `BarShape` with its drawing and tests. After that, skins can select it with `bar`.
- 3D page art of Gaming 3D (tiles and icons) is not ported yet.
- The Designer of today (Python) does not know user skins; the Rust tools do, and the Rust Designer will list them.

## Examples
`assets/skins/` of the repository has `Sunset.json` and `Mint.json` (valid). Copy a file into the skins folder to use it.

<!-- DOC-SYNC: 20261214-FULL-R2 -->
## In the Designer (2026-12-14)

The Designer's Skin tab lists the five built-in skins and the files of the skins folder (the list is read again at most every 30 seconds, so a new file appears without restarting OpenDeck), and shows the reasons for every file that was refused. The Firmware tab and the previews use the same list. Glass is a global setting that is independent of the skin (ON by default).

<!-- DOC-SYNC: 20261215-FULL-R5 -->
## Planned: skin schema v2 and an AI prompt (not implemented)

> Superseded 2026-12-22: this plan is implemented in part; see the Skin Pack v2 section at the top of this file (Doc Sync R7). <!-- L99-DOC-SYNC-R7 SUPERSEDED -->

A skin should be able to change the style, not only the colours. Planned fields of `l99-skin-pack-v2` (version 1 files stay valid): `colors` (adds `bg2` and `pressed`), `tile` (`shape` square, rounded, chamfer or pill; `corner` 0 to 16; `border` 0 to 4; `fill` flat, gradient or glass; `shadow` none, soft, hard or glow; `gap` 2 to 8), `background` (`style` solid, vertical-gradient, grid, dots or scanlines; `pattern_opacity` 0 to 40), `type` (font, weight, case), `icons` (line, solid or duotone), `header` (bar-left, underline, plate or none) and `bar` (soft, neon or chamfer).

The Designer will offer a fixed AI prompt that contains the schema and the readability rules, and an Import that validates the JSON (fields, types, values, contrast) and saves it only when it passes, with every reason listed when it does not. An import never builds or flashes.

What no style can change: the action of a touch (its code), what the firmware draws itself (the clock, numbers, the timer countdown, the Play visualiser box), the 4 bits per colour channel of the sprites, and the number of empty icon slots.
