# Stage 1: Page 22 preview in Rust

What is implemented (crate `l99-render`, layout and skin types in `l99-core`):
- 12-unit brick geometry with the validated rectangles (three 1/3-row bricks: `[3,83,104,210]`, `[110,83,210,210]`, `[216,83,317,210]`; 4 x 4: `[3,83,77,177]` and so on).
- Tolerant reader for the Designer `layout.json` (12-unit and legacy formats) with diagnostics.
- Tile (rounded panel, 2 px rim), the single global Glass overlay (clipped to the tile), the unified header, text with Inter, vector glyphs, custom PNG icons.
- `render_page22` command line tool: `--sample` or `--layout`, optional `--reference` for numbers and a side by side picture.

What is approximate or missing (do not treat as final):
- Skin: only Night Circuit, with colours estimated from one reference render, not read from the Python STYLES table.
- Icons: the 15 default glyphs are original simple vector designs that approximate the current icons; the real icon source has not been read.
- Labels are drawn at the bottom only; custom icons must be PNG; JPEG and WebP custom icons show the IMG placeholder.
- Glass: calibrated against one tile; the Python renderer lets a few grey pixels leak outside the rounded corners, the Rust version clips the glass to the tile.
- Fonts are read from a folder at run time (`--fonts`); embedding them follows once the licence files are in the repository.
- The Real-Time Data, Home, Play and Numpad pages are Stage 2.

Acceptance (owner): look at the side by side pictures and decide. Numbers (frame metric, independent of fonts and icons):
glass off about 1.3, glass on about 10.8 against the references in `tests/vectors`.
