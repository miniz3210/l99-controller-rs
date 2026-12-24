<!-- DOC-SYNC: 20261215-FULL-R3 -->
# Architecture

<!-- L99-DOC-SYNC-R9 BEGIN -->
### 2026-12-24: Doc Sync R9, what changed in the crates (rounds R9B to R9E)

- **l99-core** `skin.rs`: `data_page` (`DataPageLayout` and its parts, `parse_data_page` with messages that carry boxes, gaps and points, `device_glyph`, `device_unit`, `device_placements` and `device_bar` for the glyph sizes of the keyboard), `data_style` (`DataStyle` with `DsBoxes`, `DsRings` and `DsBars`, `parse_data_style`, `ds_bar_layout`, `ds_bar_fill`, `ds_bar_top`, `ds_ring_outer_radius`, `ds_tick_segments`, the constants `DS_ENV_TEMP`, `DS_ENV_HUM`, `DS_RING_CPU`, `DS_RING_GPU`); a parsed layout or style is stored once per distinct value (`dp_intern`, `ds_intern`) because the skin list is read again and again. Tests: `data_page_r4_tests` (9), `data_style_tests` (5), `data_bars_tests` (5).
- **l99-render** `pages.rs`: `render_data` takes `data_page` (`render_data_layout`) or `data_style` (`render_data_style`, `draw_ds_bar`) before the stock drawing; `render_data_firmware` draws the art of a `data_page` only (`data_layout_art`), which no build uses. `statusbar.rs`: `status_lift` (measured from the real sprites of every state, cached per drawing mode and bar shape) and `draw_sprites_lifted`; `pages.rs` and `page22.rs` use them in the previews.
- **l99-plugin** `fwbuild.rs`: the builder refuses a skin with `data_page` or `data_style`; the status bar sprites are not part of any firmware picture. The Designer file: the dialog, the prompt section and the fix request button (docs\PLUGIN.md).
- Order of drawing of Real-Time Data with a `data_style`: the page picture, the background, the dimming, the status bar plate (mixed with what is under it), the sprites of the status bar (lifted), the header, the boxes (with the glass of the page), the clock, weekday and date, the icons, captions, values and bars of TEMP and HUMIDITY, then the rings with their scale marks, number and caption.
<!-- L99-DOC-SYNC-R9 END -->

<!-- L99-DOC-SYNC-R8 BEGIN -->
### 2026-12-23: Doc Sync R8, what changed in the crates (rounds R19a to R6)

- **l99-core** `skin.rs`: `Background` and its shapes, `Picture` (base64 reading, header and palette check; the pixels are read by the renderer), `title`, `status_opacity`, `tile.opacity`, `suggest_opacity` and `home_label_cells`; `pages.rs`: `HomeLayout.bg_dim`.
- **l99-render** `gaugeart.rs`: `draw_background` (picture, gradient, shapes, then the dimming towards the page colour); `tilestyle.rs`: the key body takes the alpha of its opacity, panels written into the page are mixed with what is behind them, `status_snapshot` and `status_mix`; `pages.rs` and `page22.rs`: the glass is scaled by the key opacity, the header lines use `title`, the three status bar plates (Painter::plate, status_bar, status_plate) mix with the picture; `skins.rs`: a skin file may be 160 KB and a skin whose picture cannot be decoded is refused when it is loaded; the tools `render_pages` and `render_page22` take `--bg-dim`.
- **l99-plugin** `glass.rs`: reads the saved Glass value and `bg_dim`; `fwbuild.rs`: the Page 22 picture and the pressed state of its buttons show the picture, and a Page 22 without a layout keeps the stock picture; `f10_trial`: `f10_body_limit`; the Designer file: the dialogs and the routes above.
- Order of drawing of a page: the picture, the background gradient, the background shapes, the dimming, the status bar plate (mixed with what is under it), the status bar sprites, the header, the tiles and panels (with their glass).
<!-- L99-DOC-SYNC-R8 END -->

<!-- L99-DOC-SYNC-R7 BEGIN -->
### 2026-12-22: Doc Sync R7 checkpoint (Skin work: rounds R6 to R17 and R14B)

Run L99-WRAP-R18-RELEASE-20261222-111206-01a29d73 (an update of the first Doc Sync R7 of 2026-12-22 10:49, run L99-DOC-SYNC-R7-WRITE-20261222-104944-01a29d5f). This update records the commit 1533113 "Skin Pack v2" (pushed 2026-12-22 10:58) and the prompt fix R18. Its documentation part changed no Rust source, no installed executable, no skin file and no Git object. This checkpoint supersedes the 2026-12-21 Doc Sync R6 checkpoint where they differ (the Skin tab, Skin Pack v2, the installed plug-in executable and the open items); the rest of R6 stands. Sources: run logs under C:\temp\aula-l99-controller\local_analysis, owner screenshots, source lines that the owner pasted on 2026-12-22, and the read-only scouts L99-DOC-SCOUT-R1 and L99-DOC-SCOUT-R2-20261222-103858-2a9a9b18. Whatever was not checked says "not verified".

#### New and changed parts since R6 (Skin work)
- l99-core, skin.rs: the Skin Pack v2 parser and checker (schema, tile: shape, corner, border, inset, aspect, fill, shadow; bar; gauge: cpu, gpu, cpu_art, gpu_art). A drawn picture list is parsed into GaugeShape values (tenths of a pixel or degree) and kept for the life of the program, so that a skin stays Copy.
- l99-render: gaugeart.rs draws a list of shapes (ring, dots, dot, ticks, glow, line, rect, polygon) into the CPU or GPU panel of the Real-Time Data page (nothing inside radius 28, where the keyboard writes the number; clipped to the square of about -57 to 57 px around the centre since R14B (a square, not a circle: S11)). tilestyle.rs draws the v2 tile styles. pages.rs: tile_square (square aspect) and data_square (R14B: every skin with a tile style or a drawn picture gets the 124 x 124 CPU and GPU panels centred on the number); key_tile shrinks a long label until it fits the key width minus 8 px (not below size 7).
- l99-plugin (Designer, port 47099): routes /api/f10/skin-import, skin-user-list, skin-delete and skin-restore; the list of accepted skins (DESIGNER_SKINS) is read from the skins folder and cached 30 seconds; designer_skin_cache_clear (R16) empties it after install, delete and restore.
- l99-fw: not changed by the Skin work. No skin feature writes to a firmware image yet (the Background slot facts are in S7 of the project handover).
<!-- L99-DOC-SYNC-R7 END -->

<!-- L99-DOC-SYNC-R6 BEGIN -->
### 2026-12-21: Doc Sync R6 checkpoint

Run L99-DOC-SYNC-R6-20261221-120008-4722973e. Documentation only. This checkpoint supersedes the 2026-12-20 Doc Sync R5 checkpoint where they differ; earlier material below is kept as history. Evidence levels are kept apart: offline, simulation, installed, real device, firmware write. Nothing below claims a hardware result that was not observed.

#### Develop flow R1 (S3, HID and test experiments)

- Entry: http://127.0.0.1:47099/#develop in a new tab. The normal flow and #firmware are unchanged. Develop works only in the installed Designer. OpenDeck itself is not changed.
- Routes: /api/f10/dev-status, dev-select, dev-build (always refuses: develop never builds), dev-check, dev-preflight, dev-start, dev-cancel. One dispatch line in crates\l99-plugin\src\bin\f10_trial\mod.rs sends /api/f10/dev-* to the develop code at the end of that file (with 3 unit tests and the develop smoke). The page side is four anchored edits in aula_l99_opendeck.rs (DEV flag and devInit, f10Call prefix, open the Firmware tab, --develop-smoke).
- Own selection slot: a develop selection never replaces the normal saved-skin candidate (checked by the smoke).
- Only two images are accepted, by full SHA-256 and size, from %APPDATA%\L99Live\firmware\develop: S3 83FC11A8 (DEV_S3_83FC11A8.bin) and B0 31B3E8C3 (DEV_B0_31B3E8C3.bin). Anything else is refused.
- Gates unchanged: stock verified, Live stopped, fresh 18-byte profile check, Agree + L99 bound to image and EXE, read-back CRC match.
- Known cosmetic gaps (not fixed): the develop page still shows "No custom firmware yet." and a Delete custom firmware button. By the code that button has no develop route (expected 404); not tested, do not use it. After a real flash attempt the session is locked as in the normal flow; reopen the plug-in session before a rollback.
<!-- L99-DOC-SYNC-R6 END -->

<!-- L99-CURRENT-CHECKPOINT-20261219 BEGIN -->
## 2026-12-20: Doc Sync R5 checkpoint
Maintain the AULA L99 plug-in and its Designer on port 47099. Use the official OpenDeck distribution; do not build, deploy or maintain a custom opendeck.exe. Host grid sizing, first-row clipping and the bottom Property Inspector divider/collapse belong upstream. The feature request drafts are prepared, not posted.

Live Flash UX R1: Layout is the default tab; an explicit #firmware link still opens Firmware. With Live active, OK requests Stop and preflight waits for the sender to release HID; Cancel leaves Live running and does not start preflight. If this attempt stopped Live, a terminal session prompts the user to resume manually after returning to normal mode. There is no automatic resume. Agree + L99 remains the separate write confirmation. The owner accepted the UX; the successful-write reminder was exercised in simulation, not by a new hardware flash.

- Maintained source and tools: `C:\temp\l99-controller-rs`. `C:\temp\l99-work` is disposable staging. Historical artifacts and evidence stay under `C:\temp\aula-l99-controller\local_analysis`; that project tree is documentation sync only, not a Git delivery target.
- Installed inputs: `%APPDATA%\L99Live\firmware\stock`, `firmware\base\screen_base.bin`, `home_layout.json`, `layout.json`, saved skin assignments and runtime assets/fonts. The latest screenshot confirms BASE, both layouts and output are under `L99Live`. `firmware\out\<build-id>` holds the image and candidate manifest; `firmware\history` is the intended flash evidence location.
- BASE is provisioned from the verified historical copy (127,599,044 bytes, SHA-256 `77C3FAA688F17B769DD8A37F078BA7A9F03372F2BF16F6C3E7D0BC562451417B`, screen CRC32 `1B424778`). It is not the stock file. Stock-to-BASE derivation has not been demonstrated. Keep the historical artifact and the migration report. The maintained migration tool is `tools\L99-FIRMWARE-RUNTIME-MIGRATE-R1.ps1` in the Rust repo.

Flash 2 was previously verified on hardware through the Rust Designer trial: B0 Chrome, read-back CRC and 4F exit. Flash 3/S3 remains offline/simulation only. The saved-skin fix separated ordinary builds from S3 and moved confirmation into the Designer. R1B and R1C failed on redundant page allowlists; R1D removed that wrapper comparison, not the builder's existing checks. Candidate report SHA/CRC, structural checks and pre-write SHA/CRC remain. Do not describe the old allowlist as the current gate.

- Use the existing Stock firmware > Custom firmware > Flash flow. Save global skin and layouts before building. The Rust builder uses the saved Home/Page 22 layouts and global Glass. The screenshot shows Night Circuit with Glass ON, stock Verified, and Image ready. `S3 is off` means the Page 22 overlapping-touch experiment is excluded; it does not disable normal touch or Dongle Live.
- `Check only` validates the selected candidate without COM. Image ready and Hardware enabled do not mean written. No external approval file is required by the current confirmation design. Keep the exact image/EXE and pending confirmation ID binding, full 18-byte profile gate, USB cable mode and Fn+X+0+6 prerequisite, Agree + L99, and CRC match before 4F. Cancel/timeout retains red Failed. Record verified write and bootloader exit separately. No flash is authorised by this checkpoint.
<!-- L99-CURRENT-CHECKPOINT-20261219 END -->

Earlier material below is retained for history or design context. Use the checkpoint above for current status.


## Rules the code follows

1. **The core is pure.** `l99-core` has no file access, no drawing and no device access: it holds layouts, geometry and skins. Everything that reads or writes files is in the tools and the plugin.
2. **Fail closed.** Opening the screen image checks the SHA-256, the size, the table positions and an anchor icon before anything else. A change is only recorded together with the byte range it may touch, and `validate()` and the output gate refuse the image when any other byte differs from the original.
3. **One place touches a device, and it is not the screen.** There is no serial or USB code for the screen in this repository; the flash engine in `l99-fw` drives a link that exists only as a simulation (`flash_sim`). The only code that opens a device is `live_hid` in the plugin (the wired keyboard's vendor channel); it runs only after the user switched live sending on, or asked for one packet, with a confirmation each time.
4. **Preview equals install.** The status bar sprites are drawn once, rounded to the screen's format, and the same pixels are used for the preview and for the image. The image build decodes the sprites back from the patched image and compares them with the preview (expected: 0 differing pixels).
5. **Checked against a reference.** Drawing code is tested against values produced by the maintainer's existing renderer, not against pictures drawn for this repository. Each test says what it compares.
6. **Nothing is guessed silently.** Assumptions are written down where they are made (for example which icon of a pair is the "on" state, or that a flash takes 10 minutes until one has been measured), and documents separate what was measured, what is an assumption, and what is not established.
7. **Nothing happens by itself.** Live sending, a place search, an image build, a stock copy and a Glass change all start from a user action; the only automatic start is live sending when the saved settings say it was switched on.
8. **Privacy by default.** No place is built in, the settings live in the user's own folder, keys live in the credential store, and error texts are cleaned of keys.
9. **A flash is only a success when the device says so.** The engine accepts the verify answer Match and nothing else, reports every other end (cancelled, failed, mismatch) with what it means for the device, and keeps the record of the last good flash untouched by a failed one.

## Crates

```mermaid
flowchart LR
  core[l99-core]
  render[l99-render]
  fw[l99-fw]
  plugin[l99-plugin]
  render --> core
  plugin --> core
  plugin --> render
  plugin --> fw
```

`l99-fw` does not depend on the renderer: the patcher takes finished sprites (ARGB4444 words). `l99-plugin` is the bridge: it draws the sprites with `l99-render` and hands them to `l99-fw`.

External crates: `serde_json` (core, render, plugin), `fontdue` and `png` (render), `ttf-parser` (render, optional feature `vfont`), `sha2` (fw, plugin). Plugin only: `openaction`, `tokio`, `serde`, `anyhow`, `log`, `async-trait`, `base64`, `image`, `simplelog`, `named_pipe`, `time` (OpenDeck integration), and `hidapi`, `sysinfo`, `ureq`, `toml`, `chrono`, `keyring` (live data).

### l99-core

| Module | Content |
|---|---|
| `layout` | The 12-unit grid, brick rectangles, and a tolerant reader for the Designer's Page 22 layout (legacy and 12-unit formats) |
| `pages` | The Home layout reader, the 17 Numpad keys, and the fixed boxes of the Play and Real-Time Data pages |
| `skin` | Skins (mode, status bar shape family, eight colours), the five built-in skins, the Skin Pack parser and the readability rules |

### l99-render

| Module | Content |
|---|---|
| `raster`, `resample`, `canvas` | Imitation of the reference renderer's drawing primitives, resizing and blur, the page canvas and PNG reading and writing |
| `tiles`, `panel`, `icondata`, `icons`, `glass` | Tile bodies, panels with the soft glow, 31 icons, the glass overlay |
| `fonts`, `vfont`, `glyphfill` | Text: font loading and runs; with the `vfont` feature the weights come from the variable font itself |
| `statusbar` | The status bar: the screen's records and sprite sizes, the sprites for every skin shape, ARGB4444 encoding and decoding, the bar's plate |
| `page22`, `pages` | The page renderers, including the HUD style gauges of the Real-Time Data preview |
| `skins` | Finding skins: the built-in ones and the user's Skin Pack files |
| `compare` | Difference measures and side by side pictures |

Programs: `render_page22`, `render_pages`, `render_statusbar`.

### l99-fw

| Module | Content |
|---|---|
| `hash` | SHA-256 and the screen's CRC32 (reflected 0xEDB88320, initial value 0, no final xor) |
| `interface` | `InterfaceFile`: the trusted original, icon and record readers, `place_icon`, allowed ranges and `validate()` |
| `statusbar` | Placing the 35 sprites and the output gate |
| `lt` | The compressed page background picture, read only |
| `synthetic` | A small test image with the real structure (not firmware) |
| `flash` | The flash engine: a state machine over a `FlashLink` (identify, begin, write block, verify) with progress, time left, retries, cancelling, the verify answer, the record and the log line; see [FLASH_ENGINE.md](FLASH_ENGINE.md) |
| `flash_sim` | A simulated link and a simulated clock for the engine |
| `flash_wire` | The bytes of the conversation with the screen and a `FlashLink` over a `WireTransport` (no real port) |
| `flash_replay` | A scripted model of the screen and a replay of the recorded verify replies, for the tests |
| `trust_builtin.json` | The built-in trust list |

### l99-plugin

| Module | Content |
|---|---|
| `bin/aula_l99_opendeck.rs` | The OpenDeck plugin (action registration, IPC pipe), the Designer's HTTP server and its page |
| `designer_render`, `inproc`, `cli_args`, `cli_transform`, `build.rs` | Previews inside the plugin: the build script turns the sources of `render_pages` and `render_page22` into modules, the embedded Inter is written once to the runtime folder, and a test draws everything both ways and compares the pictures |
| `glass` | The global Glass setting, its sync into the Page 22 layout, and the one-click apply |
| `designer_extra`, `firmware_build` | The routes of the older Firmware and Live tabs, and the library form of the offline image build (same code as `sbpatch`) |
| `flash_ui` | The stock firmware (pieces arrive, hash, kept copy, record of the check), the images built here, the independent check of an image against the stock, the estimate of a flash, and the `/api/flash` routes. No flash route exists |
| `live`, `live_config`, `live_protocol`, `live_stats`, `live_weather`, `live_search`, `live_hid` | Live data: the settings, the packet, CPU and GPU load, weather, the place search, and the keyboard's vendor channel |
| `sbtools` | Shared helpers of the firmware tools |

Programs: `aula_l99_opendeck`, `sbprobe`, `sbpatch`, `designer_smoke`, `glass_check`, `live_search_try`. A test-only module ties the engine's flash record to the plugin's estimate.

## Data flow

Previews:

```
layout JSON ---> l99-core (parse, geometry) ---> l99-render (skin, fonts) ---> PNG
skin JSON  ----> l99-core (check, contrast rules) -^
Designer page ---> plugin (in-plugin render code) ---> PNG shown in the page
```

Screen image (offline) and the Firmware tab:

```
user's file --> (page: size and SHA-256) --> pieces --> plugin: hashes them, keeps the stock copy, records the time
stock --> l99-fw InterfaceFile (trusted open) --+
saved skin --> l99-render sprites (ARGB4444) ---+--> apply --> gate --> readback --> OFFLINE_ONLY_..._NOT_FOR_FLASH.bin
before a flash: stock + the sprites found in the image must reproduce the image byte for byte
flash (simulation): warning (Agree + L99) --> HUD progress bar --> power cycle
```

Flash engine (tested with the simulated link):

```
identify --> identity check by the caller --> begin --> blocks (progress, time left, optional retries) --> verify (Match = success)
cancel is read between blocks; after begin, a cancel or failure means "the device may hold an incomplete image"
```

Live data (only when switched on):

```
settings (config.toml) + clock + CPU/GPU load + weather (only with a chosen location)
   --> packet of 4 frames --> keyboard vendor channel (wired USB), acknowledged frame by frame
```

## Extension points

- **A new skin with the existing shapes:** a JSON file, no code ([SKINS.md](SKINS.md)).
- **A new shape family for the status bar:** a new `BarShape` in `l99-core::skin` with its drawing in `l99-render::statusbar` and tests.
- **Another firmware version:** a new `Profile` and trust entry in `l99-fw` with its own survey; the trust list is keyed by the SHA-256 of the original, and today it has one entry.
- **A real flash link:** an implementation of `FlashLink` (the wire layer) with replay tests built from logs of real flashes; the engine, the page and the plugin's routes do not change.
- **A new page:** a geometry module in `l99-core::pages` and a renderer in `l99-render::pages`, checked against the reference.
- **A new Designer tab or route:** a module in `l99-plugin` with its routes and tests, and the page text in the plugin source.

## Not covered by this repository

The wire layer of a flash and a real flash, keyboard lighting effects, the audio spectrum feed, image upload and library, the 2.4G dongle and Bluetooth, and the 3D art of the Gaming 3D skin. See the plan in [RUST_STAGE0_SPEC.md](RUST_STAGE0_SPEC.md).

<!-- DOC-SYNC: 20261215-FULL-R5 -->
## Additions of 2026-12-15 (l99-fw and l99-plugin)

* `l99-fw`: `lt` (now with `encode`), `interface` (the writers listed in FIRMWARE_PATCHER.md), `units`, `homebar`, `p1b`, `p1b_gate`.
* `l99-plugin` binaries: `p1check` and `p1b_golden` (read-only acceptance tools); `sbpatch` gets `--flash2`.
* Every change of image bytes goes through `InterfaceFile`, which records the allowed range of each edit; the gates read two images and know nothing about how the second one was made.
* Direction: no Python at run time. Today the page building (Page 22 Width, Home layout, page art) and the Gaming 3D drawing are still done by the maintainer's Python programs outside this repository; the plan to move them is in RUST_STAGE0_SPEC.md.
