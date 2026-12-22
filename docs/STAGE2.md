# Stage 2: Home, Play, Numpad and Real-Time Data

<!-- L99-DOC-SYNC-R7 BEGIN -->
### 2026-12-22: Doc Sync R7 checkpoint (Skin work: rounds R6 to R17 and R14B)

Run L99-WRAP-R18-RELEASE-20261222-111206-01a29d73 (an update of the first Doc Sync R7 of 2026-12-22 10:49, run L99-DOC-SYNC-R7-WRITE-20261222-104944-01a29d5f). This update records the commit 1533113 "Skin Pack v2" (pushed 2026-12-22 10:58) and the prompt fix R18. Its documentation part changed no Rust source, no installed executable, no skin file and no Git object. This checkpoint supersedes the 2026-12-21 Doc Sync R6 checkpoint where they differ (the Skin tab, Skin Pack v2, the installed plug-in executable and the open items); the rest of R6 stands. Sources: run logs under C:\temp\aula-l99-controller\local_analysis, owner screenshots, source lines that the owner pasted on 2026-12-22, and the read-only scouts L99-DOC-SCOUT-R1 and L99-DOC-SCOUT-R2-20261222-103858-2a9a9b18. Whatever was not checked says "not verified".

#### Labels on the Home tiles (S4, S5)
key_tile already shrinks a long label (REAL-TIME DATA, OPENDECK) until it fits the key width minus 8 px, not below size 7. On a key that a skin draws as a full circle (tile.shape pill on a single 68 x 68 key) the label sits where the chord of the circle is only about 42 to 45 px, and the long labels cross the edge; the layout Capsule therefore uses rounded with corner 16 since R17. A fit to the chord was estimated (about 7 to 9 px type, OPENDECK would still not fit) and not built. Labels cannot be edited: App.label is a fixed string (S6).
<!-- L99-DOC-SYNC-R7 END -->

Crates: `l99-core::pages` (Home layout, Numpad keys, fixed boxes) and `l99-render::{panel, pages}` with the tool `render_pages`.

## What follows the reference

- **Page geometry:** the Home layout reader (same checks, same order, same messages, Python rounding where halves go to the even number), the 17 Numpad keys, and the fixed boxes of the Play and Real-Time Data pages. Checked in tests against values computed by the reference's own functions, including layouts that must be refused.
- **Panels:** rounded rectangle, 2 px rim and, in the neon skins, the soft glow (a 4 px outline blurred with the reference's blur and composited under the panel). Corner tables and the glow are checked against the reference's output.
- **Key tiles** (icon, label, sub label), the Home function bar with its alarm clock icon, the Play volume bar and visualiser area, the rings of the Real-Time Data page.
- **Glass** is one global switch. It covers the key tiles, the four cells of the Home function bar, the three cells of the Play volume bar and the four Real-Time Data panels. The top bar and the headers never get glass.

## Defaults

Glass is on and clipped to the rounded shapes (the reference lets some grey show at the corners; `--clip-glass off` restores that).

## Real-Time Data is a preview with sample values

On the device the clock, date, temperatures and the CPU and GPU numbers are firmware widgets. The preview draws them from `DataSample` (time, date, weekday, temperature, humidity, CPU, GPU) in Inter, so live values can be passed in later without changing the drawing. The widget positions were measured from the Designer's render, not read from the firmware; the numbers of the CPU and GPU rings are centred in their rings (checked by a test). The device screen still shows the page of the image that was flashed.

## The top bar

Every page uses the status bar of [STATUSBAR.md](STATUSBAR.md): the screen's own sprites at the screen's own positions, with the sample state 12:45, receiver, 82 %.

## Known gaps

- The labels "REAL-TIME DATA" and "OPENDECK" on the narrow Home tiles are tight with Inter, which is wider than the reference font. It is not decided whether this needs a smaller size or a different rule.
- Gaming 3D is drawn in the Neon style with a warning.
- Letter shapes differ from the reference (Inter).

## Tool

`render_pages --fonts <dir> --out <dir> [--page all|home|play|numpad|data] [--skin <name>] [--home-layout <home_layout.json>] [--glass on|off] [--clip-glass on|off] [--text on|off] [--status on|off] [--name <stem>]`

Without `--home-layout` the built-in 4 columns by 3 rows layout is used. `--text off` and `--status off` are for comparing everything except text with the reference.
