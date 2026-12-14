<!-- DOC-SYNC: 20261214-FULL-R2 -->
# l99-controller-rs

Unofficial Rust tools for the AULA L99 keyboard and its 320 x 480 touch screen: an OpenDeck plugin with a web Designer, screen previews, a skin system, an offline screen-image patcher with built-in safety checks, and live data for the keyboard's clock.

> **Status: work in progress, no installer.** The plugin is built from source. There is **no flash code** in this repository and nothing here writes to the screen's flash. The only part that opens the keyboard is the Live tab (wired USB), and it is **off until you switch it on**. No firmware is distributed here.

## What works today

| Area | State |
|---|---|
| OpenDeck plugin and Designer | `aula_l99_opendeck` (crate `l99-plugin`) is the OpenDeck plugin `com.aula.l99` and serves the Designer at `http://127.0.0.1:47099/` (localhost only). Tabs: Layout, Home, Skin, Settings, Firmware, Live. The previews are drawn inside the plugin: no Python, no second program, and the font Inter is embedded ([docs/PLUGIN.md](docs/PLUGIN.md)) |
| Page previews | Page 22 (OpenDeck), Home, Play, Numpad and Real-Time Data (sample values) from a layout and a skin |
| Skins | Five built-in skins (Factory, Night Circuit, Preset 2, Preset 3, Gaming 3D) and user skins from small JSON files; the Designer lists them and shows the reason when a file is refused ([docs/SKINS.md](docs/SKINS.md)) |
| Glass | One global setting for every page, **ON by default**; one button in the Skin tab makes every page the same |
| Status bar | The top bar is drawn from the screen's own records: 35 sprites in the screen's ARGB4444 format ([docs/STATUSBAR.md](docs/STATUSBAR.md)) |
| Firmware tab (offline) | Checks your own original screen image against a trusted SHA-256 and builds an image with the status bar of a skin. It writes one new file and proves that nothing else changed ([docs/FIRMWARE_PATCHER.md](docs/FIRMWARE_PATCHER.md)). Nothing is flashed |
| Live tab | Sends the time, CPU and GPU load and the weather to the wired keyboard's clock and the screen's Real-Time Data page. Off by default; wired keyboard only; no built-in location; Open-Meteo (no key) is the default weather source; a place search finds your location |
| Tests | 300 tests pass with the default features (2026-12-14, Windows, Rust 1.100) |

Drawing code is checked against values taken from the maintainer's existing renderer (a Python / Pillow program that is not part of this repository). Text uses Inter instead of the reference font, so letter shapes differ.

## What does not exist yet

- **A flash step.** Writing an image to the screen is not implemented here. When it is added it will need the owner's explicit approval, a verified original, a device identity check and a typed confirmation.
- **Tested on hardware:** the Live tab's sending and the Firmware tab have not been run against a device by this work; the unit tests do not open a device or the network.
- Keyboard lighting effects, the audio spectrum feed, image upload and library, the 2.4G dongle and Bluetooth: not started.
- OpenDeck button images are not sent to the physical screen: the screen shows the last flashed image.
- The 3D art of the Gaming 3D skin (it is drawn in the Neon style for now).
- CPU and GPU temperatures (no validated source); only the loads are sent.
- A full screen image with a new Page 22 and Home layout: the Firmware tab builds the status bar part only.
- The render tools still read their font from a folder; only the plugin embeds Inter.
- The plugin is Windows only (named pipe, Windows credential store, Windows performance counters). `l99-core`, `l99-render` and `l99-fw` have no platform specific code and are expected to build elsewhere, which is untested.

## Quick start

Install a stable Rust toolchain, then (Windows PowerShell shown):

```powershell
cargo test --workspace
cargo build --release -p l99-render -p l99-plugin --bins
.\target\release\render_pages.exe --fonts assets\fonts --out out --skin "Preset 3"
.\target\release\render_statusbar.exe --fonts assets\fonts --out out --skin all
```

Add `--features vfont` to the build for the bold and regular weights of the variable font. Pictures are written to the folder given by `--out`.
To use the plugin, replace the plugin's executable in the OpenDeck plugin folder after closing OpenDeck and keeping a copy of the old file; the steps are in [docs/PLUGIN.md](docs/PLUGIN.md).

## Programs

| Program | Use |
|---|---|
| `aula_l99_opendeck` | The OpenDeck plugin and the Designer (see [docs/PLUGIN.md](docs/PLUGIN.md)) |
| `render_pages` | Home, Play, Numpad and Real-Time Data. `--fonts <dir> --out <dir> [--page all\|home\|play\|numpad\|data] [--skin <name>] [--home-layout <home_layout.json>] [--glass on\|off] [--clip-glass on\|off] [--text on\|off] [--status on\|off] [--name <stem>]` |
| `render_page22` | The OpenDeck page. `--sample` or `--layout <layout.json>`, `--fonts <dir> --out <dir> [--skin <name>] [--glass on\|off] [--clip-glass] [--status on\|off] [--assets <dir>] [--reference <png>] [--name <stem>]` |
| `render_statusbar` | The status bar alone: six states per skin and a sheet of all 35 sprites. `--fonts <dir> --out <dir> [--skin all\|<name>] [--raw on\|off]` |
| `sbprobe` | Read-only survey of your original screen image. `--stock <file> --out <dir> [--other <file> --other-label <text>]` |
| `sbpatch` | Offline status bar patch. `--stock <file> --fonts <dir> --skin <name> --out <dir> [--image-out <dir>] [--dry-run]` |
| `designer_smoke` | Runs the Designer's own preview and image-build code without OpenDeck. `--fonts <dir> --out <dir> --skin <name> [--tools <dir>] [--layout <file>] [--home-layout <file>] [--assets <dir>] [--stock <file>]` |
| `glass_check` | Shows, and on a copy of the files changes, the global Glass setting; it refuses the live settings folder. `--dir <folder> [--set-global on\|off] [--sync] [--apply on\|off]` |
| `live_search_try` | One place search from the command line (it sends only the text you give it). `--q <place> [--service open-meteo\|openweathermap]` |

Glass is on and clipped to the rounded shapes by default in `render_pages`.

## Skins and Glass

A skin is a drawing mode, the shape family of the status bar sprites and eight colours. New skins are plain JSON files in `%APPDATA%\L99Live\skins` (or the folder named by `L99_SKINS_DIR`); no code change is needed, and files are checked for readability and refused with the reasons when they fail. See [docs/SKINS.md](docs/SKINS.md) and the examples in [assets/skins](assets/skins).
Glass is one setting for all pages and is ON when nothing is saved. The Skin tab has the checkbox and the button "Apply Glass ON to all pages" (it asks first, keeps backups of the files it changes, and changes nothing that already has the value).

## Firmware and safety

- Firmware is never stored or distributed here. The tools take your own original `UartTFT-II_Flash.bin` and check its SHA-256 and size against a built-in trust list (one entry today, see `crates/l99-fw/src/trust_builtin.json`) before reading anything else.
- `sbprobe`, `sbpatch` and the Firmware tab only read that file. A build writes at most one new file named `OFFLINE_ONLY_STATUSBAR_<skin>..._NOT_FOR_FLASH.bin`, never overwrites anything, and refuses to continue when its output gate has a failing line. A dry run does everything except writing the file.
- The output gate proves that every byte that differs from the original lies inside the planned edits: the 70 icon descriptors, 26,606 bytes of new icon data after the project's end, and the project size field. Records (positions, ids, icon ranges) are not changed.
- Modifying firmware can make a device unusable. Use of anything here is at your own risk.

## Live data and privacy

- Live sending is **off by default**. Switching it on, and sending a single packet, each ask for a confirmation, and the plugin's API refuses both without `confirm: true`. The code builds only the clock-and-readout packet and accepts only a short allow-list of command codes.
- **No location is built in.** The location, latitude and longitude are empty until you choose a place; without one no weather is requested at all. The weather source is Open-Meteo unless you choose OpenWeatherMap.
- The place search sends the text you type to the weather source you chose, and only when you press Search. Nothing uses the computer's location or its IP address.
- The OpenWeatherMap key, if you use one, is kept in the Windows credential store and is never shown or returned; error messages are cleaned of it.
- Your settings are in `%APPDATA%\L99Live` on your own computer, not in this repository.

## Repository layout

| Path | Content |
|---|---|
| `crates/l99-core` | Pure data and geometry: page layouts, Numpad keys, skins and the Skin Pack parser. No file access, no drawing |
| `crates/l99-render` | Drawing: primitives, tiles, panels, icons, glass, status bar sprites, the page renderers and the preview tools |
| `crates/l99-fw` | Trust list, SHA-256 and the screen CRC32, the interface file reader and patcher, the status bar patch and its output gate. No flash code, no device access |
| `crates/l99-plugin` | The OpenDeck plugin and Designer, the live data sender, the library form of the offline image build, and the firmware tools `sbprobe` and `sbpatch` |
| `assets/fonts` | Inter and JetBrains Mono (SIL Open Font License 1.1) with their licence texts |
| `assets/skins` | Example Skin Pack files |
| `tests/vectors` | Reference picture used by the integration tests |

## Documentation

| Document | Content |
|---|---|
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Crates, data flow, design rules, extension points |
| [docs/DECISIONS.md](docs/DECISIONS.md) | Decisions and their reasons |
| [docs/RUST_STAGE0_SPEC.md](docs/RUST_STAGE0_SPEC.md) | The plan: trust model, Firmware tab, stages and where the work stands |
| [docs/STAGE1.md](docs/STAGE1.md) | The Page 22 preview |
| [docs/STAGE2.md](docs/STAGE2.md) | Home, Play, Numpad, Real-Time Data |
| [docs/STATUSBAR.md](docs/STATUSBAR.md) | The status bar: what the screen contains, the preview, writing it into the image |
| [docs/FIRMWARE_PATCHER.md](docs/FIRMWARE_PATCHER.md) | The patcher, the change set and the output gate |
| [docs/SKINS.md](docs/SKINS.md) | Adding skins |
| [docs/PLUGIN.md](docs/PLUGIN.md) | The OpenDeck plugin and Designer: previews, Glass, Firmware tab, Live tab |

## Testing

`cargo test --workspace` runs everything. The tests use values taken from the reference renderer, a small synthetic screen image (it has the structure of the real image but is not firmware), temporary folders, and mocked settings. No test opens a device or uses the network. Tests that need a font folder skip themselves, and say so, when none is found.

## Licence and notices

MIT, see [LICENSE](LICENSE). Third-party material, the design studied from gregbrunk/l99-control-center (MIT) and the dependency notes are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

This is an unofficial project. It is not affiliated with or endorsed by AULA or any hardware vendor; names are used only to say which device the tools are for.
