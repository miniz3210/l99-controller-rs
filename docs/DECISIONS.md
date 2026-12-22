# Decisions

<!-- L99-DOC-SYNC-R7 BEGIN -->
### 2026-12-22: Doc Sync R7 checkpoint (Skin work: rounds R6 to R17 and R14B)

Run L99-WRAP-R18-RELEASE-20261222-111206-01a29d73 (an update of the first Doc Sync R7 of 2026-12-22 10:49, run L99-DOC-SYNC-R7-WRITE-20261222-104944-01a29d5f). This update records the commit 1533113 "Skin Pack v2" (pushed 2026-12-22 10:58) and the prompt fix R18. Its documentation part changed no Rust source, no installed executable, no skin file and no Git object. This checkpoint supersedes the 2026-12-21 Doc Sync R6 checkpoint where they differ (the Skin tab, Skin Pack v2, the installed plug-in executable and the open items); the rest of R6 stands. Sources: run logs under C:\temp\aula-l99-controller\local_analysis, owner screenshots, source lines that the owner pasted on 2026-12-22, and the read-only scouts L99-DOC-SCOUT-R1 and L99-DOC-SCOUT-R2-20261222-103858-2a9a9b18. Whatever was not checked says "not verified".

#### Decisions recorded at this checkpoint (owner unless stated)
- Easy mode keeps layout and style apart: layouts are shapes, the style is typed by the owner in his own words (2026-12-21).
- Tall keys: a layout "Tall cut-corner" gives the Gaming 3D key shape; the 3D bevel of the built-in skin is not copied (2026-12-21).
- The AI answers with one code block that holds one JSON object; it gives no preview because it cannot see the screen; the Designer gives the preview (2026-12-22).
- Capsule: option A. The layout is changed, not the renderer: single keys are rounded squares with corner 16, tile.shape pill stays selectable in Custom mode with a warning (2026-12-22).
- A label fit for circle keys is not built; the owner proposed editable Home labels instead (2026-12-22); the decision whether to build it is open.
- A skin background is wanted by the owner; not started; offline work only, no flash without explicit approval.
- Doc sync only writes Markdown. Commit and push of C:\temp\l99-controller-rs happen only on explicit request, with named files; C:\temp\aula-l99-controller is never committed.
- Commit and push: one commit "Skin Pack v2" with 21 named files (1533113) was authorised by the owner on 2026-12-22 10:53 and pushed at 10:58; every further commit or push needs a new authorisation.
- The prompt says that the visible area of a drawn picture is the square about -57 to 57 (R18); the example picture of the prompt was left as it is.
- Script rules learnt: do not trust remembered hashes; question a check that reports 0; a measurement that only informs must not block an install.
<!-- L99-DOC-SYNC-R7 END -->

<!-- L99-DOC-SYNC-R6 BEGIN -->
### 2026-12-21: Doc Sync R6 checkpoint

Run L99-DOC-SYNC-R6-20261221-120008-4722973e. Documentation only. This checkpoint supersedes the 2026-12-20 Doc Sync R5 checkpoint where they differ; earlier material below is kept as history. Evidence levels are kept apart: offline, simulation, installed, real device, firmware write. Nothing below claims a hardware result that was not observed.

#### Decisions recorded at this checkpoint

- The develop flow is a separate path (#develop, /api/f10/dev-*) so the saved-skin Firmware flow is not touched. Reason: S3 and HID experiments need images that the normal flow refuses on purpose.
- Develop accepts only two images identified by full SHA-256: S3 83FC11A8 and the Flash 2 rollback 31B3E8C3. It never builds and never uses the saved skin. Reason: an earlier Night Circuit build produced Gaming 3D, and S3 audits need the Flash 2 image as baseline.
- All flash gates stay as they are (stock verified, Live stop, full 18-byte profile, Agree + L99, read-back CRC). No external approval file.
- Only the AULA L99 plug-in and the port 47099 Designer are developed. OpenDeck itself is not modified; the R16 custom EXE stays a historical experiment.
- A separate deploy script is used for the develop EXE because L99-PLUGIN-DEPLOY-R1 requires an R2-format summary.json.
- Doc sync only writes Markdown. Commit and push of C:\temp\l99-controller-rs happen only on explicit request, with named files.
<!-- L99-DOC-SYNC-R6 END -->

<!-- L99-CURRENT-CHECKPOINT-20261219 BEGIN -->
## 2026-12-20: Doc Sync R5 checkpoint
Maintain the AULA L99 plug-in and its Designer on port 47099. Use the official OpenDeck distribution; do not build, deploy or maintain a custom opendeck.exe. Host grid sizing, first-row clipping and the bottom Property Inspector divider/collapse belong upstream. The feature request drafts are prepared, not posted.

OpenDeck R16 is a historical experiment only: Windows release build passed; UI acceptance and deployment were not performed. Artifact: `local_analysis\OPENDECK-MODERNIZE-R16-INTEGRATED-20261220-123103-01a2936f\isolated-target-01a29380\opendeck.exe`, SHA-256 `E0422854FA34F3242C1EBC1948F417B35F146344F120DB6A4A8AFA378B3F54ED`. Do not use it as the plug-in release or as a dependency.
<!-- L99-CURRENT-CHECKPOINT-20261219 END -->

Earlier material below is retained for history or design context. Use the checkpoint above for current status.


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

<!-- DOC-SYNC: 20261215-FULL-R3 -->
## Decisions log, 2026-12-15

- **"Stock" is the word for the verified copy of the original firmware.** It is a copy of the maintainer's own file, kept so that a restore is possible; it is not a backup of the device's content, which this work has not read back.
- **The Firmware tab starts from a file the user opens or drops.** The page checks size and SHA-256 first, the plugin checks them again while the pieces arrive and keeps the file only if they equal the trusted original, then records the time of the check so that the file does not have to be opened again.
- **The status bar of a custom image uses the saved global skin.** The Firmware tab has no skin list of its own; a skin chosen for preview in the Skin tab is not used until it is saved.
- **The flow is one column from top to bottom**, a finished step shows a check mark and a one line summary, and a step that cannot start says why.
- **The flash is shown as a simulation first.** The warning asks for "Agree" and the word L99, the progress bar is a HUD style bar with a transfer and a verify part, and the end asks for a power cycle. The estimate is 10 minutes until a real flash has been measured, then the speed of the last flash.
- **The engine of a flash is built and tested before the wire layer.** A state machine with a simulated link, so that every path (retries, cancel, mismatch, unknown answers) is tested without a device; the wire layer comes from the logs of real flashes, not from memory.
- **Retries are off by default.** Whether sending a block again is safe depends on the protocol, so the default is to stop at the first failure.
- **A flash is a success only when the device's verify step answers Match.** Cancelling or failing after the device was prepared is reported as a possibly incomplete image, and a failed flash never replaces the record of the last good one.
- **The Real-Time Data preview draws HUD style CPU and GPU gauges** (30 segments over 270 degrees, in the skin's colours). On the screen the firmware draws the number and the ring; the gauge is a preview.
- **Before a flash, the image is checked against the stock firmware by reproduction:** stock plus the sprites found in the image must give the image byte for byte.
- **Skin preview is not saving.** "Render pages with skin" shows the chosen skin on all five pages; "Save global skin" keeps it.

<!-- DOC-SYNC: 20261215-FULL-R5 -->
## Decisions of 2026-12-15 (evening)

- **All Rust.** The page builders and the drawing move into Rust. The Python programs stay only as the reference that Rust output is compared with.
- **How a Rust image is accepted.** The structure (records, tables, icon descriptors, byte ranges) must equal the reference output. Pictures are accepted by a pixel difference report and a visual check, because fonts and anti-aliasing may differ.
- **Page 21 and Page 22 share the numpad characters.** The keyboard turns 17 screen codes (0x30 to 0x40) into numpad keys and some other codes into media keys (0x20 previous, 0x21 next, 0x22 and 0x24 volume; 0x23 is expected to be mute but was not tested); a code outside its table gives nothing (the reference notes say so, and the silent probes agree). Page 21 already uses every numpad code, and on Bluetooth Windows sees the same device and the same codes for both pages, so a plugin cannot tell them apart. No further search for another code.
- **Unused cells and probes are hidden, not deleted.** A record keeps its type and length and gets the rectangle 0,0,0,0, so the record count does not change.
- **The Home family gets its own opaque status bar copies** instead of a change of the shared sprites (see STATUSBAR.md).
- **The second flash goes through the Rust Firmware tab**, after the Rust pipeline and the real transport exist, with the typed confirmation and the owner's explicit approval. The Firmware tab will build the whole merged image, not only the status bar.
- **Open question: a restart packet.** The reference project's notes describe a "run the firmware" command after the verify. The logs of the first flashes show none and the wire layer sends none; the report asks for a power cycle. Not decided; revisit only with evidence from a log.
