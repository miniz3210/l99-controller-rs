# Decisions

| # | Decision | Date |
|---|---|---|
| D1 | Rust only, single executable, no Python or external tools at run time | 2026-12-13 |
| D2 | The user builds and flashes the screen image on their own PC | 2026-12-13 |
| D3 | The user supplies the original screen `.bin`; trust list keyed by its SHA-256 | 2026-12-13 |
| D4 | Trust list built in with `include_str!`, extendable by the user | 2026-12-13 |
| D10 | Recovery file is the same trusted `.bin`; restores screen resources only, no full-recovery promise | 2026-12-13 |
| D12 | The app does not unpack any official EXE | 2026-12-13 |
| D13 | Fonts: Inter and JetBrains Mono (SIL OFL 1.1), embedded | 2026-12-13 |
| D14 | The user enters flash mode by hand (FN+X+0+6); the app detects the serial port | 2026-12-13 |
| D15 | The flash transport is ported from the maintainer's own earlier transport (not yet read) | 2026-12-13 |
| D16 | Integrate all functions first, then fix and verify as one batch | 2026-12-13 |
| D17 | Repository `miniz3210/l99-controller-rs`, MIT licence, public | 2026-12-13 |

The full list with rationale is in `RUST_STAGE0_SPEC.md`.

## Decisions log, 2026-12-13 and 2026-12-14 (DECISIONS-LOG-20261214)

- **Status bar per skin, drawn completely new.** The top bar's sprites are redrawn for every skin; the shapes follow the skin, the states, sizes, positions and colour depth are the screen's. The meaning colours (red, amber, green) stay fixed.
- **The Rust renderer is the reference for the top bar.** The older Python Designer preview is left as it is and replaced when the Rust renderer takes over.
- **Connection states are BT1, BT2, BT3.** The screen image has real text sprites for them; the preview and the patch use the screen's five states (USB, 2.4G, BT1, BT2, BT3).
- **New skins are data, not code.** Skin Pack JSON files in the user's skins folder, checked for readability and for the visibility of the status bar's meaning colours. A new shape family needs code.
- **Glass is on and clipped by default** in the Stage 2 pages. The Page 22 tool still has the older unclipped default (open).
- **Real-Time Data is a preview with sample values.** The device keeps showing the page of the flashed image; live values come later.
- **The screen image is always built from the trusted original.** One skin per image, skins never stack, and changing the skin means building a new image.
- **Writing the status bar into the firmware is required.** The offline patcher exists; the Firmware tab and the supervised device check are still to do.
- **No flash code and no device access in this repository.** Adding a flash step needs the owner's explicit approval, a verified original, a device identity check and a typed confirmation.
- **Output gate.** An image is offered only when every byte that differs from the original lies inside the planned edits and the size is unchanged.
- **Design studied from gregbrunk/l99-control-center (MIT).** The interface file design (trusted open, append and repoint both banks, allowed ranges) is shared by the maintainer's own builder; the notice is in THIRD_PARTY_NOTICES.md.
- **Tests compare with the reference renderer** (values taken from it) and use a synthetic screen image for the patcher; they do not use drawings made for this repository.

<!-- DOC-SYNC: 20261214-FULL-R2 -->
## Decisions log, 2026-12-14 (evening)

- **The plugin and Designer are written in Rust, in this repository.** The earlier plugin's OpenDeck integration, IPC and Designer API are kept; its tests travel with it. The previews no longer start Python: the render code is compiled into the plugin and the font Inter is embedded.
- **Glass is one global setting, ON by default.** Per-brick Glass is no longer edited (its checkbox is greyed out); Page 22 bricks follow the global value after every saved setting, and one button makes every page the same. A saved value is never overruled by the default.
- **Live data is opt-in.** Off by default; switching it on and sending one packet each need a confirmation; wired keyboard only; only the clock-and-readout packet is built, and only a short allow-list of command codes is accepted.
- **No place is built in.** Location, latitude and longitude are empty until the user chooses a place; without one no weather is requested. Open-Meteo (no key) is the default weather source. The user finds a place with a search that sends the typed text to the chosen source only when Search is pressed, or types the coordinates.
- **Secrets stay out of files and messages.** The weather key is in the Windows credential store; error texts are cleaned of it.
- **The Firmware tab only builds offline images.** The same code as the command line tool, one new file, never overwritten, never flashed.
- **Not done on purpose:** keyboard effects, the audio spectrum feed, upload and library, the 2.4G dongle and Bluetooth: their protocols have not been verified on this project's hardware, and code that writes to a device is not written from a third-party description alone.
- **Everything except flashing is finished in one pass, and results are copied into the repository only when all tests are green.**
- **Documents of the two repositories stay different on purpose:** this one records the Rust rewrite; the maintainer's own project history lives elsewhere and is not mirrored here.
