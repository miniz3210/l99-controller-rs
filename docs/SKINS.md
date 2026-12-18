# Adding skins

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

A skin should be able to change the style, not only the colours. Planned fields of `l99-skin-pack-v2` (version 1 files stay valid): `colors` (adds `bg2` and `pressed`), `tile` (`shape` square, rounded, chamfer or pill; `corner` 0 to 16; `border` 0 to 4; `fill` flat, gradient or glass; `shadow` none, soft, hard or glow; `gap` 2 to 8), `background` (`style` solid, vertical-gradient, grid, dots or scanlines; `pattern_opacity` 0 to 40), `type` (font, weight, case), `icons` (line, solid or duotone), `header` (bar-left, underline, plate or none) and `bar` (soft, neon or chamfer).

The Designer will offer a fixed AI prompt that contains the schema and the readability rules, and an Import that validates the JSON (fields, types, values, contrast) and saves it only when it passes, with every reason listed when it does not. An import never builds or flashes.

What no style can change: the action of a touch (its code), what the firmware draws itself (the clock, numbers, the timer countdown, the Play visualiser box), the 4 bits per colour channel of the sprites, and the number of empty icon slots.
