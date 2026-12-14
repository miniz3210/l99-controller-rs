# Stage 1: the Page 22 (OpenDeck) preview

Crates: `l99-core` (layout reader, geometry, skins) and `l99-render` (renderer and the tool `render_page22`).

## What follows the reference renderer

The reference is the maintainer's existing Python renderer. Everything that is not text is checked against values taken from it:

| Part | State |
|---|---|
| Tile rectangles | The 12-unit geometry of `layout` equals the reference's `l99_units.rect` (plus the 3 px inset used by the page), checked on 11 brick layouts |
| Icon box and label position | The rule of the reference's `lego_grid_profile`: 6 px padding, a label band of 14 to 24 px at the bottom, the largest square that fits, and the centred-label variant. Checked on 12 tile sizes |
| Tile body | Rounded rectangle with a 2 px rim (3 px corners for the flat skin), built from corner tables read from the reference's own output, so every pixel agrees for any tile size |
| Icons | 31 flat icons. The drawing calls of the reference were recorded (not retyped) into `icondata` and are executed on a 4x mask and shrunk with the same Lanczos filter. The sun rays of `bright` and `screen` and the spokes of `chrome` are computed with the reference's own floating point formula, because rounded coordinates moved one pixel column (found by a failing test) |
| Glass | A step by step port of the reference's glass overlay (inner shadow, curved gloss, streak, rim light, bounce) |
| Header | Accent bar, back label, title with its accent shadow, code and underline, at the reference's positions |
| Layout reader | Reads the legacy format (`grid_x`, `grid_width`, `brick_type`, ...) and the 12-unit format; the default icon follows `open_deck_position` like the reference |
| Skins | The five skins of the reference's `STYLES` table |
| Custom icons | `asset:<file>` bricks read a PNG from the assets folder (plain file names only, at most 12 MiB) |

Measured on the maintainer's layout (Preset 3, glass off) against the Designer's own render, before the status bar was rebuilt: tile frames 0.00 and the page body (rows 80 and below) 0.32 (mean absolute difference, out of 255). The remaining body difference is the text and the letters inside the icons (Inter instead of the reference font), and the custom image of one tile. A reference picture is in `tests/vectors` and is used by the integration tests.

## What is different or missing

- **Text** uses Inter. With the `vfont` feature the bold and regular weights come from `Inter-Variable.ttf`; without it the default weight is used and bold is emulated. Letter shapes and widths differ from the reference; the vertical position follows it.
- **The status bar** is no longer the reference's three-badge picture. It is the sprite based bar described in [STATUSBAR.md](STATUSBAR.md). The integration tests switch it off when they compare with the reference picture.
- **Glass default of this tool:** `render_page22` still draws unclipped glass unless `--clip-glass` is given (like the reference, which lets a little grey show at two tile corners). The Stage 2 pages clip by default; aligning this tool with that decision is open.
- Labels are drawn at the bottom and centred; other positions are drawn at the bottom with a warning. Custom icons must be PNG; other formats show the `IMG` placeholder.
- Gaming 3D (its 3D tiles and icons) is not ported; it is drawn in the Neon style with a warning.

## Tool

`render_page22 (--sample | --layout <layout.json>) --fonts <dir> --out <dir> [--skin <name>] [--glass on|off] [--clip-glass] [--status on|off] [--assets <dir>] [--reference <png>] [--name <stem>]`

With `--reference` it prints difference measures (whole page, body, tile frames, header, status bar) and writes a side by side picture: reference, this render, difference.
