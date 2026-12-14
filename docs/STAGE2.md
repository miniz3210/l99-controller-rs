# Stage 2: Home, Play, Numpad and Real-Time Data in Rust

Crates: `l99-core::pages` (Home layout, Numpad keys, fixed boxes) and `l99-render::{panel, pages}` plus the tool `render_pages`.

## What follows the current builder pixel for pixel
- Page geometry: the Home layout reader (`layout_rects`, same checks and messages, Python rounding), the 17 Numpad keys, the Play and Real-Time Data boxes. Checked in tests against values computed by the current code.
- Panels: rounded rectangle, 2 px rim, and in the neon skins the soft glow (a 4 px outline blurred and composited under the panel). Corner tables and the glow are checked in tests against the image library's own output.
- Key tiles (icon, label, sub label), the Home function bar with the alarm clock icon, the Play volume bar and visualiser area, the rings of the Real-Time Data page.
- Glass: one global switch. It covers the key tiles, the four cells of the Home function bar, the three cells of the Play volume bar and the four Real-Time Data panels. The top bar and the headers never get glass.

## Defaults and differences
- Glass is ON and CLIPPED to the rounded shapes by default (the current renderer lets some grey show at the corners; `--clip-glass off` restores that).
- Text uses Inter (Segoe UI in the current renderer). Text positions follow the current code, letter shapes differ.
- The top bar shows the plate and sample clock, badges and battery. On the device the firmware draws these.
- **Real-Time Data is a preview with sample values.** The clock, date, temperatures and CPU/GPU numbers are firmware widgets on the device; here they come from `DataSample` and are drawn in Inter. The device screen still shows the page of the flashed image.
- Gaming 3D is not ported (3D tiles and icons): it is drawn in the Neon style with a warning.
- The widget positions of the sample page were measured from the Designer's render, not read from firmware.

## Tool
render_pages --fonts <dir> --out <dir> [--page all|home|play|numpad|data] [--skin NAME] [--home-layout home_layout.json] [--glass on|off] [--clip-glass on|off] [--text on|off] [--status on|off]
