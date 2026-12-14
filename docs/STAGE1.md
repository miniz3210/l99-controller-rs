# Stage 1: Page 22 preview in Rust (update B)

Crates: `l99-core` (12-unit geometry, layout reader, the five skins) and `l99-render` (the renderer and a command line tool).

## How close to the current renderer

The current renderer (Python, Pillow) was used as the reference for everything that is not text:

| Part | State |
|---|---|
| Tile geometry (`l99_units.rect` plus the 3 px inset) | same numbers, checked in tests |
| Tile body: rounded rectangle, 2 px rim (neon) or 3 px corners (flat) | pixel exact: the corner pixels are read from the library's own output |
| Icons (31 keys, flat style) | drawing instructions recorded from the current `_shape` and `_cutouts` code; run on a 4x mask and shrunk with the same Lanczos filter. Mean difference to the real icon: about 0.2 of 255 |
| Glass overlay | step by step port of `render_glass` (blur, polygons, lines, premultiplied Lanczos). Mean alpha difference about 0.25 of 255. Like the current renderer it also covers the two tile corners that the rounded tile does not (use `--clip-glass` to prevent that) |
| Status bar (flat, neon, Gaming 3D lines), badges, battery, glow | same pixels; clock, badge and battery text use the new font |
| Header | accent bar, underline and text positions of `l99_header_common` |
| Layout reader | reads the legacy format (`grid_x`, `grid_width`, ...) and the 12-unit format; the default icon follows `open_deck_position` like the current code |
| Skins | all five from the `STYLES` table (Factory, Night Circuit, Preset 2, Preset 3, Gaming 3D) |

## What is different or missing

- **Text** uses Inter (the maintainer's font set), not Segoe UI. With the `vfont` feature the bold and regular weights come from `Inter-Variable.ttf` (weights 700 and 400); without it the default weight is used and bold is emulated. Letter shapes and widths differ from the current renderer; the vertical position follows the current one (baseline 0.414 em below the line middle).
- **Gaming 3D**: its 3D tiles and 3D icons (`render_tile`, `render_icon`) are not ported; the skin is drawn in the Neon style and the tool says so.
- **Icon box**: the rule `side = 84 % of the smaller edge`, label tiles moved up, was inferred from one tile size (74 x 94). The current `lego_grid_profile.icon_box` source has not been read, so other tile sizes are unverified.
- Label position: only `bottom` is drawn. Custom icons: PNG only.
- Real-Time Data, Home, Play and Numpad pages: Stage 2.

## Checks that run with `cargo test`

- raster primitives against the image library's pixel patterns, Lanczos and blur against its numbers;
- tile pixels, icon shapes and glass samples against the current renderer;
- the tile frames, the icons of plain tiles and the status bar glow against the Designer's own render of the maintainer's layout (`tests/vectors/page22_plugin_preset3_glass_off.png`).
