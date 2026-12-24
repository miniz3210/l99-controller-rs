# Project handover

<!-- L99-DOC-SYNC-R9 BEGIN -->
### 2026-12-24: Doc Sync R9 checkpoint (Skin work: Status Bar B and the Real-Time Data page, rounds R9B to R9E)

Written by L99-DOCSYNC-R9 at 2026-12-24 10:20, in the same step as the commit and push of the code of these rounds. This text cannot name its own commit: it is the commit that follows `0414b9b` on main (`git log -1 --format=%H -- docs/PROJECT_HANDOVER.md` shows it). Where this block and an older block below (Doc Sync R8 and earlier) disagree, this block is the newer one. The figures that come from the machine (the tables, the hashes, the git state) were read by the script from the run logs, the installed exe and git; the text around them is the assistant's.

#### Installed plug-in executable
- Installed: `21D4578ABE94858E7F01A18682A5780F49FFB80AD9CB938EFBE259546ACD7F21` (`%APPDATA%\opendeck\plugins\com.aula.l99.sdPlugin\x86_64-pc-windows-msvc\bin\com.aula.l99.exe`). Newest run that installed it: `L99-P19-DESIGNER-R9E-RELEASE-20261224-095250-01a2a777`.
- No device I/O, no firmware image and no flash in any of these rounds. Flash 3 stays paused.

#### Rounds installed since Doc Sync R8 (generated from the run logs in local_analysis; runs after 20261223-184340)
| When | Round | Result | Installed exe (first 8) | What it did | Run folder |
|---|---|---|---|---|---|
| 2026-12-23 21:25 | P19-DESIGNER-R9B | PASS_P19_DESIGNER_R9B | 30D8A290 | data_page (free AI layout) with its validator, Status Bar B in every preview, the Page 19 prompt section, the firmware builder refuses data_page | L99-P19-DESIGNER-R9B-RELEASE-20261223-212512-01a2a4cb |
| 2026-12-23 21:47 | P19-DESIGNER-R9C | PASS_P19_DESIGNER_R9C | D883DC0E | Refusals that say where (shape, line, box, point), a stricter prompt, the button Copy the error as a fix request | L99-P19-DESIGNER-R9C-RELEASE-20261223-214714-01a2a4df |
| 2026-12-24 09:33 | P19-DESIGNER-R9D | PASS_P19_DESIGNER_R9D | E9FF9A1F | The free layout given up: a fixed 2 x 2 Real-Time Data page, data_style with boxes and rings (AI designed look) | L99-P19-DESIGNER-R9D-RELEASE-20261224-093343-01a2a766 |
| 2026-12-24 09:52 | P19-DESIGNER-R9E | PASS_P19_DESIGNER_R9E | 21D4578A | The bar under TEMP and HUMIDITY comes back: data_style.bars (style, count, gap, height, cap, frame, track, lit) | L99-P19-DESIGNER-R9E-RELEASE-20261224-095250-01a2a777 |

Release attempts that did not install (a run that stops before the install changes nothing; runs of the stage only are not listed):
- none found

#### Offline runs of the same period (generated from local_analysis; nothing installed, no device)
- 2026-12-23 20:06 P19-BASELINE: no run.log (L99-P19-BASELINE-20261223-200658-313-0c5b1440)
- 2026-12-23 21:18 P19-DESIGNER-R9-STAGE: BLOCKED_SCRIPT_ERROR (L99-P19-DESIGNER-R9-STAGE-20261223-211810-01a2a4c4)
- 2026-12-23 21:22 P19-DESIGNER-R9B-STAGE: PASS_P19_DESIGNER_R9B_STAGE (L99-P19-DESIGNER-R9B-STAGE-20261223-212250-01a2a4c9)
- 2026-12-23 21:45 P19-DESIGNER-R9C-STAGE: PASS_P19_DESIGNER_R9C_STAGE (L99-P19-DESIGNER-R9C-STAGE-20261223-214538-01a2a4dd)
- 2026-12-24 09:30 P19-DESIGNER-R9D-STAGE: PASS_P19_DESIGNER_R9D_STAGE (L99-P19-DESIGNER-R9D-STAGE-20261224-093034-01a2a763)
- 2026-12-24 09:50 P19-DESIGNER-R9E-STAGE: PASS_P19_DESIGNER_R9E_STAGE (L99-P19-DESIGNER-R9E-STAGE-20261224-095056-01a2a775)
- 2026-12-23 20:32 P19-DEVICE-R6: PASS_OFFLINE_P19_DEVICE_R6 (L99-P19-DEVICE-R6-20261223-203234-043e901d)
- 2026-12-23 20:39 P19-DEVICE-R7: PASS_OFFLINE_P19_DEVICE_R7 (L99-P19-DEVICE-R7-20261223-203909-0c1a4798)
- 2026-12-23 19:47 P19-LAYOUT-R4: PASS_OFFLINE_P19_LAYOUT (L99-P19-LAYOUT-R4-20261223-194759-0b51a96e)
- 2026-12-23 20:52 P19-R8: PASS_R8_RECORDS_ON_BASE (L99-P19-R8-20261223-205214-d4ccb70b)
- 2026-12-23 20:12 P19-RELOCATE-DRYRUN-R5: BLOCKED_LAYOUT (L99-P19-RELOCATE-DRYRUN-R5-20261223-201246-6325814f)
- 2026-12-23 20:12 P19-RELOCATE-DRYRUN-R5: PASS_DRYRUN_P19_RELOCATE (L99-P19-RELOCATE-DRYRUN-R5-20261223-201247-076d94a4)
- 2026-12-23 19:22 P19-TELEMETRY-GRID-R3: PASS_OFFLINE_PREVIEW (L99-P19-TELEMETRY-GRID-R3-20261223-192219-7961ee84)

These are the studies for moving the live readouts of Real-Time Data on the keyboard (the owner's request of 2026-12-23): the records of the screen image, a dry run, an offline candidate with the readouts, the two stock bars and the 189 status bar records moved, and the same on the BASE image. They wrote only files in local_analysis and C:\temp\l99-work. Their scripts exist only as chat deliveries and in local_analysis: the repository holds none of their tools (the record patcher and the p19_place tool).

#### What was built (Designer and renderer only; none of it reaches a firmware image)
1. **Status Bar B** (round R9B). The clock, the badges, the percentage and the battery of the status bar move up together so that no ink reaches below row 23 (the plate ends at row 25); the owner confirmed that the icons then sit inside the plate. One lift value per drawing mode and bar shape, measured from the real sprites of every state after the ARGB4444 rounding (`statusbar.rs`, `status_lift`, cached); it is 8 px for the owner's skins. It is used by the previews of every page (`Painter::page_base`, the Page 22 previews). The status bar sprites are not part of any firmware picture (`status_values` is false in all three builder paths), so no image changes. The offline records candidate lifts the 189 status records (9 on each of 21 pages) by the same value; it was never applied.
2. **A free AI layout of Real-Time Data, skin field `data_page`** (rounds R4 to R9C, then given up). The AI placed the seven readouts, two meters, backing areas and decor shapes by coordinates; a validator checked the rules (safe area, 4 px between readouts, the glyph sizes of the keyboard, decor never touching a readout, no full plates). Round R9C made every refusal say where (the shape, the line, the box, the point) and added the button Copy the error as a fix request. The owner's own AI answers kept being refused one number at a time and the arrangements were odd; on 2026-12-23 21:55 the owner gave the free layout up. The field is still accepted (skins that have it keep working) but the prompt no longer asks for it. The sample layouts of rounds R4 to R7 were hand written JSON, not AI output.
3. **A fixed 2 x 2 arrangement with an AI designed look, skin field `data_style`** (round R9D) and **bars** (round R9E). Owner decision 2026-12-23 21:58: TEMP and HUMIDITY on the top row as boxes, CPU and GPU on the bottom row as rings, the AI designs only the look; 2026-12-24 09:38: the bar under TEMP and HUMIDITY comes back and the prompt designs it from the style (the owner's reference: a picture of HUD loading bars with blocks, leaning blocks, thin marks, end caps and frames). The AI chooses no position and no size; every value is in a list or a range (docs\SKINS.md). The owner's screenshot of 2026-12-24 10:01 shows the preview of a skin with the 2 x 2 page, bars under TEMP and HUMIDITY and two rings.
4. **The firmware builder refuses a skin with `data_page` or `data_style`** (`fwbuild.rs`): the keyboard draws the readouts of Real-Time Data itself at fixed places, so the new page art would stand behind readouts at the wrong places.

#### What the Skin tab offers now (changes since the R8 block)
- `Create a skin...`, box B: the tick box `Also design the look of the Real-Time Data boxes and rings (Page 19) for this style` (on by default; its label was not changed when the bars came in, the prompt asks for the bars too). With it on, the prompt for an AI gets the section between the markers `L99-P19-STYLE-R9E BEGIN` and `END` (inside the dialog region `L99-SKIN-PIC-R2 BEGIN` and `END` of `aula_l99_opendeck.rs`): the fixed arrangement, boxes, bars, rings, the rules, one example, and the instruction to make one consistent design. The brightness map of the picture belonged to the data_page prompt and is gone.
- After a refused answer (and after an answer that is not readable JSON) the button `Copy the error as a fix request` appears under the list of problems. It copies one text: the problems, how to read the numbers, the rule that every value must stay inside the allowed list or range, and the refused answer, with the order to change only what is listed. It disappears when the next answer is checked or installed.
- A refusal of `data_style` names the field and the value that was given (for example `data_style.bars.count must be a whole number from 4 to 40 (it is 3)`); a refusal of `data_page` names the item, the boxes, the gaps or the point (for example the line of a bracket and the readout box that it crosses).
- Render pages with skin: Real-Time Data is drawn from `data_style` (or `data_page`); every page shows Status Bar B.
- Nothing else of the tab changed.

#### Facts read from source or measured (not assumptions)
- Page 19 of the CN 1.0.1.4 screen image (`screen_v1.23`, SHA-256 903A4FBA..., 95,473,788 bytes): the page table is at 0x21DD0, the display list of Page 19 at 0x247F9, 465 bytes. The live readouts are 8 records: three clock records (formats 4, 7 and 1: time, weekday, date), digits records with the variables 0x0103 (temperature), 0x0104 (humidity), 0x0106 (CPU, two identical records) and 0x0108 (GPU); two Type 11 bars (variables 0x0104 and 0x0102, track sprite 314, 45 x 8). The reset image that the gregbrunk project starts from (4CB3FA5C..., 127,599,044 bytes) has identical Page 19 records.
- The glyphs that the keyboard draws (icon table at offset 48 of the image header): time 6 digits of 21 px and 2 colons of 19 px (164 x 32), the weekday one 70 x 22 word, the date 10 glyphs of 11 px (110 x 18), digits 10 px wide (temperature and humidity, 13 high), 14 px wide (CPU and GPU, 20 high). A digits record stores the right edge of the number as x, a clock record the left edge.
- The status bar has 9 records on each of 21 pages (189), all at the stock rows (10, 12, 11 and 14).
- The runtime image of the plug-in (`%APPDATA%\L99Live\firmware\base`) is the 4 x 4 verification image of 2026-12-11 (prefix 77C3FAA6); it has the same size as the stock image and a different hash, and the same Page 19 records. `firmware\history` is empty, so no earlier Flash 2 image is kept there (see the report P19-R8-report.txt in the run folder L99-P19-R8-20261223-205214-d4ccb70b).
- The gregbrunk project moves the readouts by editing the display records (clock, digits, progress bar) and keeps the stock widgets; its Effects are the music analyser and the key lights, not styles of the screen. The Play page below its visualiser box stays a black box that the screen draws.
- Tests at round R9E: 103 in l99-core and 141 in l99-render passed, none failed; the five smokes passed before and after the install.

#### Decisions of the owner (2026-12-23 and 2026-12-24)
- Status Bar B with a lift of 8 px: accepted.
- Real-Time Data: no free layout from the AI; the old arrangement, 2 x 2, TEMP and HUMIDITY on top as boxes, CPU and GPU below as rings, bars under TEMP and HUMIDITY; the AI designs the look from the style. Designer only: no flash for this (2026-12-23 21:07).
- Effects: recorded for later, nothing built.
- Commit and push of the Rust repository with named files (done in this step, 2026-12-24 10:01); the project repository is documentation only and is never committed.

#### Corrections to earlier statements (assistant)
- The first copy of round R9 stopped in its stage: Git for Windows has core.autocrlf=true on the owner's machine and git apply wrote CRLF into the patched files (the assistant had tested with the default setting). From R9B patches are applied with `-c core.autocrlf=false -c core.eol=lf -c core.safecrlf=false` and the result is checked for CR. Nothing was installed or changed.
- On 2026-12-23 21:01 the assistant answered a request to integrate the Page 19 design into the Designer with the steps of a flash rollback. That was a misreading: nothing is flashed.
- The free layout (data_page) was offered as the way to let the AI design the whole page. It was too free: a refusal for one number was followed by the next one. The fixed arrangement with an AI designed look replaces it.
- The stage of round R9E skipped its pictures: it looks for a skin file whose name is Gundam2 in `%APPDATA%\L99Live\skins` and found none (use `-Skin` with a skin that exists). The previews of the three styles were therefore not produced by the stage; what exists is the owner's screenshot of 2026-12-24 10:01 and the unit tests.

#### Open items
1. Real-Time Data on the keyboard: not done. The page of the keyboard does not look like the preview. It needs the page art merged into the image through the firmware builder, the readouts and the two stock bars moved (offline pieces exist, see the offline runs), the status bar records lifted, the screen CRC and a flash (Flash 3 is paused). The firmware builder refuses a skin with `data_page` or `data_style` until then.
2. Modify or update an existing skin (a route that reads an installed skin, an option on the import that replaces it with the old file going to skins_trash): not done.
3. Effects (music visualiser and key lights): not started; needs device I/O and an explicit authorisation from the owner; the first step would be an offline FFT check on recorded audio.
4. Never seen on the keyboard: a skin with a picture, see-through keys and bar, Status Bar B, the moved readouts. Whether the screen's own widgets show a see-through bar is unknown (the owner's notes: the Main page bar is solid on the device, the others are outlines; the reason is unconfirmed).
5. `data_style` has only been tried with fixtures and unit tests, not with an AI answer written from the new prompt. The stage pictures of round R9E were skipped (see the corrections).
6. The label of the tick box in box B names boxes and rings but not the bars (cosmetic).
7. An automatic correction of an AI answer was not built on purpose (it would change the design of the AI).
8. The LT size and the chunk count of pages with a photograph are not measured.

#### Rules (unchanged, and what this session added)
- Only the Rust repository is committed or pushed, only with named files (never `git add -A`), only when the owner says so. The project repository is documentation only and is never committed.
- Flash 3 and any device I/O need an explicit go from the owner. Nothing in the Skin work touches the keyboard.
- Patches for the Rust repository are applied with `-c core.autocrlf=false -c core.eol=lf -c core.safecrlf=false`. PowerShell variable names are not case sensitive (a table and a text with the same name in different case broke round R5).
- The assistant's working folder is reset between turns: scripts that need old files read their facts from the machine (logs, git, hashes), not from memory, and the gates stop the script when a file is not the one it was written for.

#### Uncommitted files of the Rust repository when this block was written (before the commit that carries this text)
- `M crates/l99-core/src/skin.rs`
- `M crates/l99-plugin/src/bin/aula_l99_opendeck.rs`
- `M crates/l99-plugin/src/fwbuild.rs`
- `M crates/l99-render/src/page22.rs`
- `M crates/l99-render/src/pages.rs`
- `M crates/l99-render/src/statusbar.rs`

#### Next chat: first task
Read this block and the newest run folders in local_analysis. Ask the owner which comes first: the Real-Time Data page on the keyboard (art merge, readouts, CRC: offline first), modifying an existing skin, or something new. Do not start Effects or any device work without an explicit go.
<!-- L99-DOC-SYNC-R9 END -->

<!-- L99-DOC-SYNC-R8 BEGIN -->
### 2026-12-23: Doc Sync R8 checkpoint (Skin work, rounds R19a to R6)

Written by L99-DOCSYNC-R8 at 2026-12-23 18:43. Where this block and an older block below disagree, this block is the newer one. The figures that come from the machine (the rounds table, the hashes, the git state) were read by the script from the run logs, the installed exe and git; the text around them is the assistant's.

#### Installed plug-in executable
- Installed: `BCE09BE651F5FA54058814D1CE54F69C7CD70114FB7EA6E17CA8066907075673` (`%APPDATA%\opendeck\plugins\com.aula.l99.sdPlugin\x86_64-pc-windows-msvc\bin\com.aula.l99.exe`). Newest run that installed it: `L99-BAR-R6-RELEASE-20261223-125601-01a2a2f9`.
- No device I/O, no firmware image and no flash in any of these rounds. Flash 3 stays paused. The Rust repository `C:\temp\l99-controller-rs` is at `4784d32fe85acbe4d9c66e2c225abbb2ce03ecbc` with 16 uncommitted files (below); nothing was committed or pushed by the assistant.

#### Rounds installed since Doc Sync R7 (generated from the run logs in local_analysis)
| When | Round | Result | Installed exe (first 8) | What it did | Run folder |
|---|---|---|---|---|---|
| 2026-12-22 14:05 | GLASS-R19A | PASS_GLASS_R19A | E80D4205 | Old per-brick Glass code removed: Glass is one global setting | L99-GLASS-R19A-RELEASE-20261222-140555-01a29e12 |
| 2026-12-22 19:00 | GLASS-R19C | PASS_GLASS_R19C | A1A58D06 | Page 22 previews follow the Glass checkbox | L99-GLASS-R19C-RELEASE-20261222-190009-01a29f20 |
| 2026-12-22 21:22 | PIC-R1 | PASS_PIC_R1 | 7A85CA68 | Skin from a picture, first version (page only) | L99-PIC-R1-RELEASE-20261222-212209-01a29fa2 |
| 2026-12-22 21:44 | PIC-R1B | PASS_PIC_R1B | 2055EC23 | Skin from a picture: readable drop-down lists | L99-PIC-R1B-RELEASE-20261222-214422-01a29fb6 |
| 2026-12-22 22:52 | PIC-R2 | PASS_PIC_R2 | 365B4CDF | A skin carries its own picture (picture field, file limit 160 KB) | L99-PIC-R2-RELEASE-20261222-225221-01a29ff4 |
| 2026-12-23 08:54 | PIC-R2B | PASS_PIC_R2B | AD0436D0 | The skin import accepts a big request (one limit function for both checks) | L99-PIC-R2B-RELEASE-20261223-085453-01a2a21c |
| 2026-12-23 09:28 | PIC-R3 | PASS_PIC_R3 | DB687D16 | No test picture, unique skin names, preview with the real cell sizes | L99-PIC-R3-RELEASE-20261223-092800-01a2a23a |
| 2026-12-23 11:28 | TILE-R4B | PASS_TILE_R4B | 2528716F | tile.opacity, the automatic suggestion, glass follows the opacity | L99-TILE-R4B-RELEASE-20261223-112816-01a2a2a8 |
| 2026-12-23 11:57 | PAGE-R5B | PASS_PAGE_R5B | ADB4679E | One dialog Create a skin: optional picture, key opacity, prompt without a picture; the old dialog is Advanced | L99-PAGE-R5B-RELEASE-20261223-115724-01a2a2c3 |
| 2026-12-23 12:56 | BAR-R6 | PASS_BAR_R6 | BCE09BE6 | title colour for the header lines and the see-through top status bar | L99-BAR-R6-RELEASE-20261223-125601-01a2a2f9 |

Release attempts that did not install (the script found them in local_analysis; a run that stops before the install changes nothing; runs of the stage only are not listed):
- 2026-12-22 21:34 PIC-R1: BLOCKED (L99-PIC-R1-RELEASE-20261222-213448-01a29fad)

#### What the Skin tab offers now
- `Create a skin...` (the first, primary button): one dialog. Step 1 is an optional background picture (file up to about 2 MB, drag and zoom into the 320 x 480 frame, 16 to 64 colours, optional smoothing) with a `No picture` button; steps 3 and 4 show the colours of the picture and the seven colours of the skin (every one can be changed; the readability rules are checked at once); `Title text` (colour of the small header lines, Automatic by default); a preview (a stand-in of the Home page with the real cell sizes); `Key opacity` (Automatic by default); `Top bar opacity` (Automatic by default); step 6 picks one of eight layouts; step 7 names the skin. Make it: A `Create and install the skin` (needs a picture; the skin is installed with its picture), or B copy a prompt for an AI and install the answer (works without a picture: the prompt then makes the AI draw a background).
- `Advanced: describe every detail with AI...`: the older dialog (per key and per gauge choices, drawn CPU and GPU pictures, Custom mode). It is not removed because Custom mode has no equivalent in the new dialog.
- `Delete a skin...` (moves the file to skins_trash, restore is possible), `Glass effect (all pages)`, `Background dimming` (0 to 100, saved with the Home layout as bg_dim), `Save global skin`, `Save page settings`, `Back to stock`.

#### Skin Pack v2 in these rounds (full list in docs\SKINS.md)
- `background` (gradient and up to 100 shapes), `picture` (a 320 x 480 indexed PNG, base64, up to 64 colours, up to 120,000 bytes), `tile.opacity` (10 to 100), `title` (a colour for the header lines), `status_opacity` (10 to 100). The skin file may be up to 160 KB (was 64 KB). The page picture is drawn first (picture, then gradient, then shapes), dimmed towards the page colour by bg_dim, then the status bar plate, the status bar sprites, the header and the tiles.
- The server accepts a request of up to 400 KB for /api/f10/skin-import and 4096 bytes for every other /api/f10/ route.

#### Facts read from source or measured (not assumptions)
- The header lines (the line above the title, the code at the top right and its underline) were painted with `secondary`; `title` is a colour of its own for them (`secondary` also paints a short line at the top of the Gaming 3D status bar). The big title uses `text`.
- The sprites of the status bar (clock, badges, percentage, battery) are drawn by `statusbar.rs` with the ink colour `text` at an alpha of 0.95 and the accent colour; they are the real sprites, not a stand-in. The plate under them covers rows 0 to 25 and takes `status_opacity`.
- The Play page below `PLAY_VIZ_TOP` is a black box on purpose: it is where the screen draws its music visualiser. A picture there shows in the preview and not on the keyboard (the gregbrunk research file of the owner says the box is drawn by the screen, cannot be moved, and that the interface file has no art for it).
- The `Effects` of the gregbrunk app are the music analyser and the key lights (direction rising, falling or off; nine colour sets; sensitivity), not styles of the screen bars. They are not part of skins and are not built here.
- The same research file reports that its own page pictures used 3 to 56 chunks of the 255 that the screen allows. No page of ours with a photograph behind keys has been measured.
- A screenshot of the owner (2026-12-23 13:27, Page 22 preview) shows the clock darker above and lighter below. The step is at the lower edge of the plate (rows 0 to 25): inside the bar the picture is mixed with the panel colour at status_opacity percent, below the bar it is not. Measured on the screenshot: the mean luminance of the picture left of the clock goes from about 84 to about 98 (of 255) within five image rows at that edge. It is not a colour error.

#### Decisions of the owner (2026-12-23)
- Key opacity, top bar opacity and title colour: the Automatic value is the default and the owner can change it by hand.
- Effects: recorded for later, nothing built. Play page black box: nothing to change.
- Only the Rust repository is committed or pushed, only on request and only with named files (no `git add -A`). The project repository is documentation only and is never committed.

#### Corrections to earlier statements (assistant)
- The first copy of round R4 expected 5 tests in one suite that has 6; its stage stopped and changed nothing (R4B fixed it). The assistant had said the count was corrected before it was.
- The first copy of round R5 used one PowerShell variable name twice (names are not case sensitive); its stage stopped after the patch step and changed nothing (R5B fixed it).
- Round PIC-R2 raised one of the two size checks of /api/f10/ and missed the other (first line of `route` in f10_trial\mod.rs); every skin over 4096 bytes was refused as F10_JSON_REQUIRED until PIC-R2B.
- The clock, the badges and the battery in the Page 22 preview of the Layout tab were first described as a stand-in; they are the real sprites of statusbar.rs. The black lower half of the Play page was first suspected to be a drawing bug; it is the visualiser box.
- The first copy of this document script (L99-DOCSYNC-R8) was lost when the assistant's working folder was reset before it could be published; this is the rewritten copy.

#### Open items
1. Round R7: modify or update an existing skin (a route that reads an installed skin, an option on the import that replaces it with the old file going to skins_trash; the page side after that).
2. Real-Time Data page: the owner asked earlier for the positions on that page to be redesigned (the assistant's own note calls it S2, moving the numbers). NOT DONE, and it was missing from the first list of open items of this block; the owner asked about it on 2026-12-23 18:38. The wording of the original request is not in the session that wrote this block: ask the owner what to change before starting. What the source shows: the page has four panels (DATA_HERO, DATA_ENV, DATA_CPU, DATA_GPU in l99-core pages.rs), the numbers of the preview are samples because the screen's own widgets draw the real values on top, and the bottom edge, the rings, the arcs and the labels of the CPU and GPU panels stay where the widgets expect them (comment in render_data). So only part of the page can be moved; which part has not been checked.
3. Flash readiness report (S3): a written list of what has to be checked before a skin with a picture is flashed (the number of chunks and the size of every page picture, the Background slot of the Home page, the status bar widgets). NOT DONE.
4. Effects (music visualiser and key lights): not started; needs device I/O and an explicit authorisation from the owner; the first step would be an offline FFT check on recorded audio, no device.
5. The lower edge of the see-through status bar shows as a step (owner, 2026-12-23 13:27 and again 18:38 with a bright blue picture: the top strip is dark and the picture is lighter from just below the clock): options are a soft edge (the plate fades out over its last rows), another opacity, or leave it; not decided. The assistant recommends the soft edge.
6. The status bar ink alpha of 0.95 (statusbar.rs) is the same for every skin; only changed if the owner asks.
7. A skin with a picture, see-through keys and a see-through bar has never been flashed; whether the screen's own widgets show a see-through bar is unknown (the owner's notes: the Main page bar is solid on the device, the others are outlines; the reason is unconfirmed).
8. The suggestions of the Automatic values were tested on synthetic pictures only; the owner's photographs (Gundam, ironman) were used in the Designer.
9. The LT size and the chunk count of pages with a photograph are not measured.
10. Commit and push of the Rust repository wait for the owner.

#### Uncommitted files of the Rust repository when this block was written
- `M crates/l99-core/src/layout.rs`
- `M crates/l99-core/src/pages.rs`
- `M crates/l99-core/src/skin.rs`
- `M crates/l99-plugin/src/bin/aula_l99_opendeck.rs`
- `M crates/l99-plugin/src/bin/designer_smoke.rs`
- `M crates/l99-plugin/src/bin/f10_trial/mod.rs`
- `D crates/l99-plugin/src/bin/glass_check.rs`
- `M crates/l99-plugin/src/fwbuild.rs`
- `M crates/l99-plugin/src/glass.rs`
- `M crates/l99-render/src/bin/render_page22.rs`
- `M crates/l99-render/src/bin/render_pages.rs`
- `M crates/l99-render/src/gaugeart.rs`
- `M crates/l99-render/src/page22.rs`
- `M crates/l99-render/src/pages.rs`
- `M crates/l99-render/src/skins.rs`
- `M crates/l99-render/src/tilestyle.rs`

#### Next chat: first task
Read this block and the newest run folders in local_analysis. Ask the owner which comes first: round R7, the Real-Time Data positions, the status bar edge, or the commit of the Rust repository. Do not start Effects or any device work without an explicit go.
<!-- L99-DOC-SYNC-R8 END -->

<!-- L99-DOC-SYNC-R7 BEGIN -->
### 2026-12-22: Doc Sync R7 checkpoint (Skin work: rounds R6 to R17 and R14B)

Run L99-WRAP-R18-RELEASE-20261222-111206-01a29d73 (an update of the first Doc Sync R7 of 2026-12-22 10:49, run L99-DOC-SYNC-R7-WRITE-20261222-104944-01a29d5f). This update records the commit 1533113 "Skin Pack v2" (pushed 2026-12-22 10:58) and the prompt fix R18. Its documentation part changed no Rust source, no installed executable, no skin file and no Git object. This checkpoint supersedes the 2026-12-21 Doc Sync R6 checkpoint where they differ (the Skin tab, Skin Pack v2, the installed plug-in executable and the open items); the rest of R6 stands. Sources: run logs under C:\temp\aula-l99-controller\local_analysis, owner screenshots, source lines that the owner pasted on 2026-12-22, and the read-only scouts L99-DOC-SCOUT-R1 and L99-DOC-SCOUT-R2-20261222-103858-2a9a9b18. Whatever was not checked says "not verified".

#### Installed plug-in executable
- Path: %APPDATA%\opendeck\plugins\com.aula.l99.sdPlugin\x86_64-pc-windows-msvc\bin\com.aula.l99.exe
- SHA-256 D30D1DAEDEED7672DF5E70FC022522CD5BA968589A71502AA7A7BA7B2D18044F, 10,408,960 bytes (R18). Source: run log of R18 (INSTALLED_AFTER_SHA256). The R18 change is the text of the prompt only.
- Earlier values of this chain, full: R14B 8EF3C94A6A86540D410750F3F1A0E8FAE6BB5621EE01C48C0D2A13BF066823DC (10,408,960 bytes; R14B log and hashes.txt of the scout), R17 7A28EF748F644AF2E9EA479ED51F8F2328DF144F65530BCE4CDCE1EC150414D4, R16 34E8CCBE3479DBFC06CE4D5DB871138C675B7A43CA4D2B9F7716827D27878856, R15 05989D324C9D811A69030E4F03D02B122203F4C3DC3436FE4DCDDB697AB3234F. Each release script keeps a hash-checked backup and a rollback command in its run folder.

#### Evidence levels at this checkpoint (Skin work)

| Item | Level |
|---|---|
| Skin Pack v2 format (schema l99-skin-pack-v2) and its checker (crates\l99-core\src\skin.rs) | Implemented, unit tested offline, installed |
| Drawn CPU and GPU pictures (gauge.cpu_art, gauge.gpu_art; crates\l99-render\src\gaugeart.rs) | Implemented, 10 unit tests (R14B log), installed; the owner saw them on his own skins in the Designer |
| Skin tab: "Create a skin with AI" (Easy mode, Custom mode, install) and "Delete a skin" | Installed; used by the owner on 2026-12-21 and 2026-12-22 (screenshots) |
| UNKNOWN_SKIN right after an install | Fixed by R16; the owner confirmed on 2026-12-22 |
| Labels of single Capsule keys inside the key | Fixed by R17; the owner confirmed on 2026-12-22 |
| Real-Time Data panels centred for every v2 skin, tall keys included (R14B) | Installed; the stage log compares one test skin before and after (first panel fill row 302 to 294 for tall keys, 294 to 294 for square keys); the owner has NOT yet confirmed it by eye on a tall-key skin |
| Any skin made with the dialog on the real screen | NOT DONE: the screen changes only after a flash; Flash 3 stays paused |
| Background (wallpaper) from a skin; editable Home labels | NOT STARTED (see Open items) |
| Commit and push of the Skin work | DONE: commit 1533113 "Skin Pack v2" on origin/main, 2026-12-22 10:58 (run L99-GIT-SKINPACKV2-COMMIT-20261222-105823-01a29d67) |
| Prompt: visible area of a drawn picture | Installed by R18 (the square about -57 to 57); not tried with an AI yet |

#### Skin rounds (all offline built, tested and installed by one-step scripts)

| Round | What it did | Run folder (local_analysis) | Result | Candidate exe |
|---|---|---|---|---|
| R1 | Skin Pack v2 foundation (schema l99-skin-pack-v2; details in the CHANGELOG.md entries of 2026-12-21). A first attempt at 14:06 was BLOCKED | L99-SKIN-V2-R1-RELEASE-20261221-141520-01a298f4 | PASS | 882FFD6A |
| R2 | Skin Pack v2, second round | L99-SKIN-V2-R2-RELEASE-20261221-145940-01a2991d | PASS | DA7D71B9 |
| R3 | Skin Pack v2, third round. A first attempt at 15:18 was BLOCKED_CHECKS | L99-SKIN-V2-R3-RELEASE-20261221-152200-01a29931 | PASS | 101A3C7C |
| R4 | Skin Pack v2, fourth round | L99-SKIN-V2-R4-RELEASE-20261221-153328-01a2993c | PASS | F853A2CA |
| R5 | Skin Pack v2, fifth round | L99-SKIN-V2-R5-RELEASE-20261221-154724-01a29949 | PASS | C05AD258 |
| R6 | Skin tab "Create a skin with AI" released; the special treatment of Page 22 removed | L99-SKIN-AI-R6-RELEASE-20261221-160905-01a2995d | PASS | 6868A0FA |
| R7 | The dialog redone as a wide dialog with pictures | L99-SKIN-AI-R7-RELEASE-20261221-162956-01a29970 | PASS | 2400AD3E |
| R8 | Drawn CPU and GPU pictures (cpu_art, gpu_art) and "Describe it myself"; example skin Deck Tech. An attempt at 19:25 was BLOCKED | L99-SKIN-ART-R8-RELEASE-20261221-192727-01a29a12 | PASS | 5949B5CB |
| R9 | Easy mode with theme cards (replaced by R11). A re-run at 20:02 was BLOCKED on purpose: the files no longer had the R8 state | L99-SKIN-EASY-R9-RELEASE-20261221-200118-01a29a31 | PASS | B24EAD3A |
| R10 | "Delete a skin" (trash folder, Undo) | L99-SKIN-DEL-R10-RELEASE-20261221-202235-01a29a45 | PASS | 47276B08 |
| R11 | Easy mode: layout and style separated (the style is typed by the owner) | L99-SKIN-LAYOUT-R11-RELEASE-20261221-205557-01a29a63 | PASS | 21965902 |
| R12 | Tall key layouts (the Gaming 3D key shape); a key-height measurement of the stage gave 89 px tall and 68 px square | L99-SKIN-TALL-R12-RELEASE-20261221-214043-01a29a8c | PASS | 2E24539F |
| R13 | After an install the dialog fires a change event on the Skin list. It did not remove UNKNOWN_SKIN. An attempt at 21:53 was BLOCKED | L99-SKIN-SYNC-R13-RELEASE-20261221-215330-01a29a98 | PASS | 12E13AB6 |
| R14 | Real-Time Data panels for tall keys. NOT installed: BLOCKED_CHECKS, only the panel-top measurement failed (see S2) | L99-SKIN-DATA-R14-RELEASE-20261221-220733-01a29aa5 | BLOCKED_CHECKS | 53C6F477 (not installed) |
| R15 | Prompt asks for one code block; name sentence moved; hint that the AI gives no preview; joins line breaks inside pasted JSON | L99-SKIN-PROMPT-R15-RELEASE-20261222-084322-01a29ceb | PASS (log pasted by the owner) | 05989D32 |
| R16 | The routes install, delete and restore empty the 30 second skin list cache; dialog asks the server and prints a Check or WARNING line | L99-SKIN-CACHE-R16-RELEASE-20261222-091010-01a29d03 | PASS | 34E8CCBE |
| R17 | Capsule layout: rounded, corner 16 (labels of single keys no longer cross the key edge); prompt sentence about pill | L99-SKIN-CAPSULE-R17-RELEASE-20261222-092902-01a29d15 | PASS | 7A28EF74 |
| R14B | Real-Time Data panels: the 124 x 124 square centred on the number for every skin with a tile style or a drawn picture; picture clipped at 57 px | L99-SKIN-DATA-R14B-RELEASE-20261222-094451-01a29d23 | PASS | 8EF3C94A |
| R18 | Prompt text of the drawing section: the visible area of a drawn picture is the square about -57 to 57 around the middle (it said -60 to 60 and a radius of 60); installed together with this documentation update | L99-WRAP-R18-RELEASE-20261222-111206-01a29d73 | PASS | D30D1DAE |

Order of the installs since R13: R13 (12E13AB6), R15 (05989D32), R16 (34E8CCBE), R17 (7A28EF74), R14B (8EF3C94A), R18 (D30D1DAE). All rounds: no COM port, no HID device, no flash. The only git write of the Skin work is the commit 1533113 below, which the owner authorised.

#### What the Skin tab offers at this checkpoint
- Skin list, "Render pages with skin" (a preview of all five pages, not saved), "Save global skin" (Layout and Home use the saved global skin), "Create a skin with AI...", "Delete a skin...".
- Create a skin with AI, Easy mode: eight layouts (Tall cut-corner "Gaming 3D shape", Tall rounded, Rounded squares, Cut-corner panels, Soft and round, Sharp and blocky, Capsule, Minimal) and a style that the owner types in his own words (example chips only fill the box). A layout fixes key shape, corner, outline, proportions, fill, status bar shape and the structure of the CPU and GPU pictures; it says nothing about colours or mood. Optional skin name, notes, and a tick box that lets the AI draw the CPU and GPU pictures.
- Custom mode: every part with pictures (key outline, corner, outline thickness, proportions Square or Tall, fill, glow, CPU picture, GPU picture, drawing mode, status bar icons), each with "AI decides", fixed values and "Describe it myself".
- The prompt (R15; its drawing section was corrected by R18 to the square -57 to 57): the AI answers with one code block that holds one JSON object; the prompt carries the format, the readability rules and an example. "Copy fix request" asks for a corrected object. The AI cannot show the keyboard screen, so it gives no preview: the preview is "Render pages with skin" after "Check and install".
- Check and install: POST /api/f10/skin-import with the session token; the plug-in's checker; the file is written to %APPDATA%\L99Live\skins and an existing name is never overwritten; line breaks inside the pasted text are joined once if the text is not valid JSON.
- Delete a skin: POST /api/f10/skin-user-list, /api/f10/skin-delete, /api/f10/skin-restore. Only valid .json files (up to 64 KB) of the skins folder are listed; a delete moves the file to %APPDATA%\L99Live\skins_trash as <seconds>_<file>.json; Undo restores the last one; the saved global skin is refused; built-in skins are not listed.
- Server side list of accepted skins: DESIGNER_SKINS, read from the skins folder at most every 30 seconds (DESIGNER_SKIN_CACHE); Render, Save skin and Save global skin answer UNKNOWN_SKIN for a name that is not in it. R16 empties the cache after a successful install, delete or restore.
- Smokes of the installed executable: --f10-selftest, --develop-smoke, --skin-import-smoke, --skin-delete-smoke, --skin-cache-smoke.

#### Findings and measured facts (S1 to S11)
- S1 UNKNOWN_SKIN. Source lines pasted by the owner (aula_l99_opendeck.rs, lines 2326 to 2353 and 2739 to 2814 on 2026-12-22): the list DESIGNER_SKINS is cached for 30 seconds and three routes (Save skin, Save global skin, Render) check it. The dialog had only added an option to the page's own list. R13 (a change event) did not cure it; waiting did not cure it either; picking another skin and then the new one did. R16 empties the cache after install, delete and restore and prints a Check or WARNING line; the owner reported "UNKNOWN_SKIN fixed". The reason why waiting did not help was never established.
- S2 Real-Time Data panels. Measured on the owner's screenshot of 2026-12-21 21:57, scaled back to the 320 x 480 screen: the CPU and GPU panels of a tall-key skin were 140 x 160, the number was 57 px below the panel top and 103 px above its bottom, so a picture centred on the number with radius up to 60 crossed the top edge by about 3 px. Square-key skins already had 124 x 124 panels. R14 (run 20261221-220733) passed its build, tests and smokes and printed first picture row 297 and panel bottom 415, but its panel-top measurement printed 280, 286 and 280 (about 292 was expected) because the search found another magenta pixel above the CPU panel; it installed nothing. R14B installed the same Rust change with a before-and-after comparison: tall keys 302 to 294, square keys 294 to 294, Night Circuit 12 pictures identical to the R8 stage (identical 12, different 0). The square-key picture also changed because the outer ring of the test skin (radius 56, width 4) now meets the 57 px clip.
- S3 Capsule. tile.shape pill takes its corner radius from the shorter side, so a single 68 x 68 key becomes a full circle and long labels (SETTINGS, SCREEN, COLOUR, NUMPAD, OPENDECK) crossed its edge, while PLAY, REAL-TIME DATA and short labels did not. R17 made the Capsule layout rounded with corner 16; the owner confirmed that the labels stay inside. The owner also observed that Capsule now looks very close to Soft and round. In the owner's Dr. Slump screenshot the long keys are large rounded rectangles, not capsules.
- S4 Label fit already exists. crates\l99-render\src\pages.rs, key_tile (lines 239 to 248 on 2026-12-22): for a key with an icon and a label, size = min(13, max(8, pw / n * 1.6)) with n = max(characters, 4); while size > 7.0 and the label is wider than pw - 8 the size drops by 0.5; the label sits at ph minus 18 percent of ph (30 percent with a sub label). A key without an icon (Numpad) draws its label at size 11 (22 for one character) with no fit.
- S5 Estimate, not verified. The assistant approximated Inter Bold with DejaVu Sans Bold for a 68 x 68 key: the circle chord at the label height is about 42 to 45 px, the labels are about 58 px wide at their current size; fitting would need 7 to 9 px type, and OPENDECK would still not fit at 7 px (about 43 px against about 39). No code was written from this estimate.
- S6 Home structures (crates\l99-core\src\pages.rs on 2026-12-22): App has label: &'static str (line 35); HomeLayout is { rows, cols, glass: Option<bool>, rects: Vec<Option<Xywh>>, headers } (lines 87 to 95); header text must be printable ASCII (32 to 126) with limits (top 20, title 16, code 22; function clean). The Designer saves the Home layout with POST /api/home to L99Live\home_layout.json (text of the page); render_home_with uses app.label (crates\l99-render\src\pages.rs line 347). Editing labels therefore needs a structure change (a String label and a saved field) and would be ASCII only if the same rule is reused. Whether a label is tied to the keyboard's touch behaviour was not examined.
- S7 Background facts (crates\l99-fw\src\interface.rs and homebar.rs): the Background (wallpaper) slot of the screen image is at 0x04180000 with capacity 0x60000; wallpaper_container builds the slot for a 320 x 480 RGB565 picture (size u32, width u16, height u16, 0, CRC-16/MODBUS u16, pixels; 307,211 bytes) and set_wallpaper writes the Home picture into it; set_page_background gives one page a 320 x 480 LT-compressed background appended after the project end; the output gate p1b_gate allows the wallpaper slot to be rewritten by the Home builder. The owner's photo of the keyboard's Screen Customizations page (2026-12-22) shows a Background section with a Default and a Customizations choice. The owner observed on 2026-12-15 that changing the Background changes the colour of the Main status bar. Skins draw a plain colour (bg) today; no skin feature writes a background picture.
- S8 AI answers. With the prompt of rounds R6 to R14 ("no explanation, no markdown, no code fences") two different AIs answered with one run of plain text, no code block and no preview; installing that text worked. Both answers (a Totoro skin) passed the colour rules and the numeric ranges when the assistant re-checked them offline against the checker's rules (not the real checker).
- S9 The owner's skins on 2026-12-22 (scout hashes.txt): Akira, DeckDark, DeckNeon, DeckTech, Dr._Slump, Dragon_Ball_Z, Gundam in %APPDATA%\L99Live\skins; 10 files in skins_trash. Saved global skin per the screenshot of 10:21: Dragon Ball Z.
- S10 Gaming 3D shape. The layout "Tall cut-corner" (chamfer, aspect fill, gradient fill, chamfer status bar) gives the key shape of the built-in Gaming 3D skin. Its 3D bevel is drawn only for the built-in skin; a skin with its own tile style is drawn flat (assistant's reading of source comments, not re-verified).
- S11 The clip of a drawn picture is a square, not a circle (crates\l99-render\src\gaugeart.rs, draw_art since R14B): the loops run over x from cx - 57 to cx + 57 and over y from 297 to 411 around the gauge centre (cx, 354), and only the free circle of radius 28 is skipped. The prompt of R15 to R17 said "the visible area is about -60 to 60 in both directions" and "anything beyond a radius of 60 is cut off too"; both were imprecise (a square, not a circle) and wrong by 3 px after R14B. R18 states the square about -57 to 57. The example picture inside the prompt and the example skin DeckTech draw bracket arcs of radius 58 (width 3) at 3 and 9 o'clock: by the assistant's geometry their middle lies outside the square and is cut while the ends stay visible (not checked on a render; the dots of radius 56 stay inside). R18 did not change the example.

#### Corrections to earlier statements (assistant)
- Early in the UNKNOWN_SKIN work the assistant guessed a short cache, then a change event, then dropped the cache after the owner saw that waiting did not help. The pasted source showed the 30 second cache and R16, which empties it, cured the problem. The R13 change-event fix was installed and was not the cure.
- A statement that R17 and R14B logs had been read was made before the logs were supplied; they were supplied later and are the source of the numbers above.
- A check of the R14B anchors first printed "0 anchors" and was reported as a pass; the pattern was wrong. It was redone with a failure on zero and all 10 anchors matched. A result of 0 in a check must be questioned.
- The assistant said that the long Home keys become capsules by themselves under rounded 16; the owner's Dr. Slump screenshot shows large rounded rectangles.
- The first R14 measurement was never a valid test of the panel top (S2).
- The assistant described the clip of a drawn picture as "clipped at 57 px from the centre" (documents of the first Doc Sync R7, and SKINS.md said "about -60 to 60 visible"); it is a square of about -57 to 57 (S11). Corrected in this update.

#### Open items (Skin work)
- Home label editing (owner idea 2026-12-22, so that long labels can be shortened and the owner has more choice): NOT STARTED. Needs a structure change (S6), a field in the saved Home layout, a Designer control and a decision whether touch behaviour is independent of the label (not verified). Numpad labels are not proposed.
- Fit of labels on single keys whose shape is a circle: not done (S4, S5); the owner decided on 2026-12-22 to change the layout, not the renderer (R17).
- Background from a skin (owner request): NOT STARTED. Needs a read-only scout of pages.rs and the Home builder first; it would change the content of a firmware image, so it is offline work only until a flash is explicitly approved.
- Prompt example: the example picture in the prompt and the skin DeckTech use bracket arcs of radius 58 whose middle is cut by the 57 px square (S11); changing them is optional and was not done.
- The owner has not confirmed the Real-Time Data page of a tall-key skin by eye after R14B.
- Capsule and Soft and round look alike (owner); no change decided.
- Designer-only Layout Auto Fit of the Layout preview: still open (from R5 and R6).
- Commit of R18 and of this documentation update: the owner decides (see Git state); the commit 1533113 holds everything up to R14B and the first Doc Sync R7.
- The folder skins_trash is not cleaned by any tool; it is emptied by hand.
- Flash 3 and every real write stay paused; no skin has been flashed.

#### Git state (the commit of 2026-12-22 10:58 and what is not committed)
- Rust repo C:\temp\l99-controller-rs, remote https://github.com/miniz3210/l99-controller-rs.git, branch main. Commit 153311390bb342cc63f4b72c7f3d3ba6e820ceb3 "Skin Pack v2" (parent 8757374df4f4df37cbad5bde9ff5714b05fed313; 21 files, 3,440 insertions, 35 deletions) was made and pushed (8757374..1533113, PUSH_OK) by L99-GIT-SKINPACKV2-COMMIT-20261222-105823-01a29d67, which the owner authorised on 2026-12-22 10:53 for that one commit. Its checks: branch main, HEAD equal to the remote main, nothing else staged, exactly the 21 named files committed, none deleted, no file left over.
- The commit holds: crates\l99-core\src\skin.rs, crates\l99-plugin\src\bin\aula_l99_opendeck.rs, crates\l99-plugin\src\bin\f10_trial\mod.rs, crates\l99-render\src\lib.rs, page22.rs, pages.rs, panel.rs, the new crates\l99-render\src\gaugeart.rs and tilestyle.rs, the four example skins assets\skins\DeckCut.json, DeckDark.json, DeckNeon.json and DeckTech.json, and eight documents (CHANGELOG.md; docs ARCHITECTURE.md, DECISIONS.md, PLUGIN.md, PROJECT_HANDOVER.md, RUST_STAGE0_SPEC.md, SKINS.md, STAGE2.md) as they were after the first Doc Sync R7 (10:49).
- Source hashes at the commit (SHA-256, from the scout of 10:38; no source file was touched between the scout and the commit): skin.rs 478B8740EA32C21FCA413D5B55DB55EBE0A31BE055ABB3B49C1CFFED7A9E2894; pages.rs B95E291571F1719309373432C5C8EB5F98EDB7D4C9F7E95281B22A366ACE4C58; gaugeart.rs 6941DAD253AAB6273BAC85AD8F33FD3284D1844E70540BBE2DA10C7BA2EB6405; tilestyle.rs 973D756FE85CDC316424B1025F71E1C6695FE01D08673B75FB4171DC4A746373; lib.rs 08EBE50130934E8E8E1B785979C97068CBEAE18ACEDD279B8DF2057443BF23C9; page22.rs ADA3A4EF6957BC98522A6CB1BF2044A4754EFB1F311C3A72AF2E907437C113E3; panel.rs F5C238560CCA3C3E5A96269DF75FBC15E26E59D8864AA53E864978B87F0B3D54; aula_l99_opendeck.rs 39C1E6E31EFCFDDDA8D0FB09AB7D5878A66BD6164C64517E54E1095DB8D532F1 (before R18; after R18 64AF51D66857E992B13985D841CC11549E734F314C3C35628BF683C41412E217); f10_trial\mod.rs CC600A511B8D9D31E9DE066E01AA160A32CDD2BD7A43E823D318C6243C41B659; assets\skins DeckCut 978F732373A79D942D5D76CCEF1566E0C87B293C8FE741E960CA926488E4E797, DeckDark B9C4CCA8BE2C18AABA2CF3A4942E2E964B41D1DADE48C84A45502B79BC36675B, DeckNeon 14598FB576A82941E3157A4553247391BC902B0617767832B28D6C57926A9A2B, DeckTech 2CAE53083CD2F2EB9B882CEA3798543557D13E3F3B037325FA0BB1E9C2259983.
- Not committed after R18 and this update: crates\l99-plugin\src\bin\aula_l99_opendeck.rs (the R18 prompt sentences) and the eight documents above (their R7 blocks were replaced in place by this update). Nothing is staged. The owner decides about a commit; a push is a separate authorisation.
- A later commit of R18 and of this update would contain exactly: crates\l99-plugin\src\bin\aula_l99_opendeck.rs, CHANGELOG.md and docs ARCHITECTURE.md, DECISIONS.md, PLUGIN.md, PROJECT_HANDOVER.md, RUST_STAGE0_SPEC.md, SKINS.md, STAGE2.md (named files only, never git add -A).
- Project repo C:\temp\aula-l99-controller: branch main is ahead of origin/main by 1; HEAD 8ea0b01 "Doc sync R5: findings F13-F25, decisions, all-Rust plan, next task P2"; many modified and untracked files (older scripts, reports, backups). Rule: this repository only receives documentation and is NOT committed.

#### Rules (unchanged, and what this session added)
- Copies: temporary files in C:\temp\l99-work; files that are committed in C:\temp\l99-controller-rs; documentation and evidence in C:\temp\aula-l99-controller (docs, CHANGELOG.md, local_analysis). Only the Rust repository is committed or pushed, only on request, only with named files.
- Scripts are PowerShell 7 and run with -NoProfile -ExecutionPolicy Bypass. A release script builds a copy, tests, checks, makes a hash-checked backup, installs, runs smokes from the installed file and rolls back by itself on a failure. It does not compare files with remembered hashes; it checks that anchors or markers match exactly once, that HEAD is the pushed commit and that files did not change between stage and release.
- No flash, no COM or HID access and no git write unless the owner explicitly authorises that action (the commit and push of 2026-12-22 10:58 were authorised in the owner's message of 10:53, for that one commit).
- The dialog and the prompt are the only places that tell the AI the format; the checker of the plug-in decides what is installed.

#### Next chat: first task
Skin work is in a stable state. One bounded task, chosen by the owner: (a) editable Home labels (design decision first), (b) a read-only scout for a skin background, (c) Designer-only Layout Auto Fit, (d) a commit of R18 and of this documentation update (named files only). Flash 3 stays paused. Read this block, then SKINS.md and PLUGIN.md of the Rust repository.
<!-- L99-DOC-SYNC-R7 END -->

<!-- L99-DOC-SYNC-R6 BEGIN -->
### 2026-12-21: Doc Sync R6 checkpoint

Run L99-DOC-SYNC-R6-20261221-120008-4722973e. Documentation only. This checkpoint supersedes the 2026-12-20 Doc Sync R5 checkpoint where they differ; earlier material below is kept as history. Evidence levels are kept apart: offline, simulation, installed, real device, firmware write. Nothing below claims a hardware result that was not observed.

#### Evidence levels at this checkpoint

| Level | Status |
|---|---|
| Offline build and unit tests | PASS. Develop flow R1 stage run L99-DEVELOP-FLOW-R1-20261221-104938-bf2256d7: cargo build exit 0; cargo test (l99-plugin, bin aula_l99_opendeck, features device,vfont) exit 0 with 3 develop unit tests; existing --f10-selftest PASS. |
| Simulation | PASS. --develop-smoke: no COM, no write; unknown profile refused; wrong, stale and replayed confirmations refused; Agree + L99 accepted in simulation only; the normal candidate is unchanged. |
| Installed | DEPLOYED. L99-DEVELOP-DEPLOY-R1-20261221-112222-01a29856, RESULT=PASS_DEPLOY: installed com.aula.l99.exe changed from 129996E1 to F0CA93E8; --f10-selftest and --develop-smoke PASS from the installed EXE. |
| Real device | Owner screenshot shows the develop page on the installed Designer (DEVELOP and HARDWARE ENABLED badges, stock verified, two pinned buttons). Not reported yet: Check only on a pinned image, Live OFF/ON dongle capture, S3 capture. |
| Firmware write | NONE in this checkpoint. Flash 3 is not done. The latest hardware-verified write remains Flash 2. |

#### Paused: owner is remote

The owner cannot do physical steps for now. Paused, not failed: the Live OFF/ON dongle baseline (L99-RAWINPUT-R4.ps1), the S3 capture and Flash 3. This sync and the commit-scope review were done instead.

#### Identities (full SHA-256)

| Item | SHA-256 | Notes |
|---|---|---|
| Installed EXE before | 129996E14645FF151EFC8F84227E5610A6FA6DFDDA8BE24D6B04C445035FC167 | Live Flash UX R1, 10,024,448 bytes |
| Installed EXE now | F0CA93E8539C8236D19642273F3556F3E4BBAF51BF0158BBF25014D40F0FB5BB | develop flow R1 plus the Send live data label, 10,095,616 bytes |
| S3 pin | 83FC11A84B55AC5CF382CF7FAC6A8C8AC88BB76308B93F8D4C02C819A05B61F6 | screen CRC32 285F0C24; S3_ONLY_AUDIT=PASS, 4 changed S3 records, 16 rectangle words; offline and simulation only |
| B0 rollback pin (Flash 2 image) | 31B3E8C3E0AA3510FE3380C65FDDC55739671EF7F59AC9DC33F2C5D743C35BEC | screen CRC32 6AC8BF83; hardware write recorded |
| f10_trial/mod.rs | B0BDFAFEDAC6D9DC4B9DC8491C5B01CF0B2E6AD96EB0C68265C50CB9D4DBEBE0 -> 2D0D677424668C9C1DC160C4A772A5DE0965874E118B0502BE46E438AE8DC53D | before and after the develop patch |
| aula_l99_opendeck.rs | F32DD431BF95CEC644085B6AF8C70E4506A17317E0343449753954345BD8B82C -> EDD0DD6E96087872E89D34132AC4045EE35AFC5F8B59DDD865453BAC3418271E | before and after the develop patch |

18-byte device profile accepted by the installed release (crates\l99-fw\src\flash_wire.rs:45): 01 17 01 24 81 00 BA EE 50 4F AA EF FF 00 21 AA EF 00.

#### Doc Sync R5 and Live label state (read-only checks L99-HANDOVER-CHECK-R1-20261221-101625-84992b8e and R2-20261221-102432-ffb5155b)

- R5: run folder L99-DOC-SYNC-R5-20261220-130912-01a29392 holds manifest.csv and backups of the 19 files but no log. All 19 files carry the R5 marker with last write 2026-12-20 13:09:12. No RESULT=PASS_DOC_SYNC line was kept, so R5 is recorded as applied, result not retained. R5 was not re-run.
- Live label: run folder L99-LIVE-LABEL-R1-20261220-131639-01a29398 holds only aula_l99_opendeck.rs.before. The source contains "Send live data" in two places (checkbox, Resume prompt) and was copied into the develop stage build, so the F0CA93E8 EXE is expected to carry it. A visual check in the installed Designer has not been reported.

#### Raw Input captures (R3 and R4)

- Three R3 captures are real: nocable-Full 08:43, nocable-Live 08:55 (only P21_1, P22_B5, HOME_VOL) and cable-Full 09:10, all on the morning of 2026-12-18, before Flash 2 (12:02) and before the Live plug-in work. In them P21 "1" and P22 B5 are INDISTINGUISHABLE; no missed or duplicate events were seen. Reference only for the old image, not a Live OFF/ON baseline.
- The R4 runs dongle-nocable-Live (2026-12-18 14:47) and dongle-s3-S3 (13:38) were SELFTEST only with no events captured. Every run under C:\temp\l99-work is a SELFTEST.
- No Live OFF/ON baseline and no S3 capture exist. The owner's dongle Live acceptance of 2026-12-19 (sustained updates, Page 22 Btn0 and Btn1 OK, 731 packets sent, 0 failed) is a functional check, not a Raw Input capture.

#### Flash 3 candidate and rollback (offline facts, no write)

- S3 pin 83FC11A8: five identical copies on disk (FLASH3-R2 and four installed-firmware builds). Provisioned for develop as %APPDATA%\L99Live\firmware\develop\DEV_S3_83FC11A8.bin.
- Rollback pin B0 = Flash 2 image 31B3E8C3: two copies on disk. Flash 2 record (flash_record.json): 2026-12-18 12:02, read-back verify MATCH, 497.8 s. Provisioned as DEV_B0_31B3E8C3.bin.
- Excluded: 2EF4D21F (FLASH3-R1, superseded) and 0E849D5B (Night Circuit, S3 off, not for S3 experiments).
- The develop images are copies; SHA-256 was checked before and after the copy and the copy never overwrites. Sources: local_analysis\installed-firmware\offline-1797607651376215200\OFFLINE_ONLY_RUST_GAMING_3D_S3_NOT_FOR_FLASH.bin and local_analysis\L99-B0-ASSET-R2-20261218-113540-01a288ef\l99build\OFFLINE_ONLY_RUST_GAMING_3D_P3B_NOT_FOR_FLASH.bin. The NOT_FOR_FLASH names are the offline naming; the develop flow identifies images by full SHA-256 only.
- Historical Designer EXEs 64CE8DCA and 364B8D23 were not found under local_analysis by the R1 check. The pairing for a write would be the installed F0CA93E8 with the two pinned images; it needs the owner's explicit confirmation and authorization first.
- The normal Firmware flow still refuses 83FC11A8 on purpose (self-test), so S3 is reachable only through #develop.
- Procedure unchanged: USB cable mode, Fn + X + 0 + 6 (screen goes black), Live stop, full 18-byte profile gate, Agree + L99, read-back CRC match, then 4F. Write verification and bootloader exit are recorded separately. No keyboard firmware, MCU or bootloader change.

#### Deploy and rollback record

- Deploy script: L99-DEVELOP-DEPLOY-R1.ps1 (a separate script, because L99-PLUGIN-DEPLOY-R1 requires an R2-format summary.json). It changes only the installed com.aula.l99.exe, with a hash-checked backup.
- Run folder: C:\temp\aula-l99-controller\local_analysis\L99-DEVELOP-DEPLOY-R1-20261221-112222-01a29856 (console-deploy.log, backup\com.aula.l99.exe = 129996E1, deploy-info.json).
- Rollback: run the same script with -RollbackFrom <that run folder> -Confirm ROLLBACK-PLUGIN (dry run first, without -Confirm; OpenDeck must be quit). Rollback has not been executed, so it is written but not qualified in practice.

#### Git state (read-only checks; no commit or push in this checkpoint)

- C:\temp\l99-controller-rs: local main and origin/main were at 846fa12 at the R1 check; the index was empty. Uncommitted modified files (12): README.md, CHANGELOG.md, docs\ARCHITECTURE.md, docs\DECISIONS.md, docs\FIRMWARE_PATCHER.md, docs\FLASH_ENGINE.md, docs\PLUGIN.md, docs\PROJECT_HANDOVER.md, docs\RUST_STAGE0_SPEC.md and, in crates\l99-plugin\src, bin\aula_l99_opendeck.rs, bin\f10_trial\mod.rs, live.rs.
- aula_l99_opendeck.rs mixes three changes: Live Flash UX, the Send live data label and the develop flow. The develop stage build was made from this combined working tree.
- This sync edits the 9 Rust repo docs again; they stay uncommitted until the owner asks. Only C:\temp\l99-controller-rs is committed or pushed, with explicit file names and never git add -A.

#### Folder and Git rules (unchanged)

| Folder | Use | Commit or push |
|---|---|---|
| C:\temp\l99-controller-rs | Official Rust repo: source, tools, tests, repo docs | The only repo that is committed or pushed, only on explicit request, only the files named for that round |
| C:\temp\aula-l99-controller | Project docs, research, evidence, handover (docs); logs, reports, manifests, patches, ZIPs and candidate EXEs (local_analysis) | Never committed or pushed; documentation sync and evidence only |
| C:\temp\l99-work | Temp: downloads, extraction, staged source, test runs, Cargo target | Never; official deliverables and evidence must not live only here |
| %APPDATA%\L99Live | Installed runtime: Designer settings, assets, fonts, firmware\stock, base, out, history, develop | Never in Git; not a temp folder |

One run ID per execution and archive; old runs are not moved or overwritten. PowerShell 7 with -ExecutionPolicy Bypass for .ps1.

#### Open items

- Paused while the owner is remote: Live OFF/ON dongle baseline (L99-RAWINPUT-R4.ps1), S3 capture, Flash 3 (needs the owner's final pairing and explicit authorization).
- Not yet reported: Check only on the S3 pin (opens no COM port); visual check that the Live tab and the Resume prompt read "Send live data".
- Develop page polish: stale "No custom firmware yet." text and an unused Delete button.
- Designer-only Auto Fit (port 47099 Layout preview only) is not implemented.
- Commit-scope review prepared (L99-COMMIT-REVIEW-R1.ps1, read-only); its result is not recorded here.
- Not done and not needing a flash: candidate tamper test, full select and delete flow, stock-to-BASE derivation (the runtime BASE is a verified historical copy).
- OpenDeck: R16 custom EXE is a historical experiment (built, not deployed); use official OpenDeck. The English upstream issue and PR texts are drafted, not posted.

#### Next chat: first task when the owner can touch the device

1. Check only on the S3 pin in #develop (no COM). 2. L99-RAWINPUT-R4.ps1 on the dongle, Live OFF then Live ON, Btn0 and Btn1 (no flash). 3. Owner confirms the final pairing (installed EXE, S3 image, B0 rollback image, 18-byte profile) and explicitly authorizes Flash 3. 4. After a write and a bootloader exit: dongle S3 capture (-Label dongle-s3 -Phase S3), Page 21 Mini Numpad, Page 22 keys, manual Resume of Live. Do not add the Main status bar background change to the S3 image without checking the final image first.
<!-- L99-DOC-SYNC-R6 END -->

<!-- L99-CURRENT-CHECKPOINT-20261219 BEGIN -->
## 2026-12-20: Doc Sync R5 checkpoint
Maintain the AULA L99 plug-in and its Designer on port 47099. Use the official OpenDeck distribution; do not build, deploy or maintain a custom opendeck.exe. Host grid sizing, first-row clipping and the bottom Property Inspector divider/collapse belong upstream. The feature request drafts are prepared, not posted.

### Live Flash UX and regression
Live Flash UX R1: Layout is the default tab; an explicit #firmware link still opens Firmware. With Live active, OK requests Stop and preflight waits for the sender to release HID; Cancel leaves Live running and does not start preflight. If this attempt stopped Live, a terminal session prompts the user to resume manually after returning to normal mode. There is no automatic resume. Agree + L99 remains the separate write confirmation. The owner accepted the UX; the successful-write reminder was exercised in simulation, not by a new hardware flash.

Owner-reported dongle regression: sustained Live updates and Page 22 Btn0/Btn1 with Live enabled passed without observed issues. This is a functional check, not a Raw Input capture or proof of all touch/HID combinations.

Live Flash UX R1 build: `L99-LIVE-FLASH-UX-R1-20261219-123522-01a28e4c`. The installed plug-in and candidate matched SHA-256 `129996E14645FF151EFC8F84227E5610A6FA6DFDDA8BE24D6B04C445035FC167` and size 10,024,448 bytes. The repeat deployment check `L99-PLUGIN-DEPLOY-R1-20261219-205408-01a29015` stopped because the EXE was already installed and changed nothing. This is not a new deployment or rollback record. The owner previously confirmed the port 47099 EXE check; the repeat check compared files on disk. Evidence stays in `C:\temp\aula-l99-controller\local_analysis`.

R1D passed offline acceptance and deployment dry run. A later Designer screenshot showed a Night Circuit candidate built from the AppData runtime, not a firmware write.

### Runtime and storage
- Maintained source and tools: `C:\temp\l99-controller-rs`. `C:\temp\l99-work` is disposable staging. Historical artifacts and evidence stay under `C:\temp\aula-l99-controller\local_analysis`; that project tree is documentation sync only, not a Git delivery target.
- Installed inputs: `%APPDATA%\L99Live\firmware\stock`, `firmware\base\screen_base.bin`, `home_layout.json`, `layout.json`, saved skin assignments and runtime assets/fonts. The latest screenshot confirms BASE, both layouts and output are under `L99Live`. `firmware\out\<build-id>` holds the image and candidate manifest; `firmware\history` is the intended flash evidence location.
- BASE is provisioned from the verified historical copy (127,599,044 bytes, SHA-256 `77C3FAA688F17B769DD8A37F078BA7A9F03372F2BF16F6C3E7D0BC562451417B`, screen CRC32 `1B424778`). It is not the stock file. Stock-to-BASE derivation has not been demonstrated. Keep the historical artifact and the migration report. The maintained migration tool is `tools\L99-FIRMWARE-RUNTIME-MIGRATE-R1.ps1` in the Rust repo.

### Verified progress and evidence
- R1D run: `L99-FIRMWARE-RUNTIME-R1D-20261219-114842-4091cc22`. `run.log` and `summary.json` record PASS, all_green=true, deployed=NO, flashed=NO, git=NONE. Workspace: 424 passed, 0 failed. Separate device,vfont suite: 175 passed, 0 failed. Release and F10 self-test passed. Missing asset and missing BASE were rejected without publishing candidates. Live migration and deploy checks were dry runs only in this run.
- Candidate EXE: `C:\temp\aula-l99-controller\local_analysis\L99-FIRMWARE-RUNTIME-R1D-20261219-114842-4091cc22\artifacts\com.aula.l99.NEW.exe`. SHA-256 `8F304D160108AE4C9B00E3A3B58EE8921B697A1E180BEABF9F6A48B97C6B01C0`. Rust engine, in-process.

| Offline fixture | Image SHA-256 | Screen CRC32 |
|---|---|---|
| hist-g3d | `A20D51E09459BC4009CE6607270CA39FEE46AD79C2A1FCE97D3B9AFAC8C1656B` | `B002EFA3` |
| hist-nc | `A41680F0E714FF7F57CE3096589FB7311FA7EDE116B04B3356E587EEB14782F6` | `5BD2DD5A` |
| glass-off | `71CF0A3F112110DF04102579C533AD88EE5489262FEF69068A3FB08DF5637385` | `D9EE7A94` |
| 4x3 | `BAE91FF260FBFEEA40DD74C4E60E78AE7D44E028D4B68099AD4975BF3684D1E5` | `28DAFF1F` |
| current-settings | `618321154BED0CBF4A6E2B0D2440F8B106229CD658E171678C6AD171E713EAA5` | `02DD9C69` |

The later Designer screenshot shows a different saved-settings build: Night Circuit, Glass ON, SHA-256 `0E849D5BB34D9FF3FF71F4B634DBFEE6A2308922E51FCCE84F24237FE6E16EE8`, CRC32 `6B7D220E`. Do not substitute historical fixture hashes for this candidate.

### Prior checkpoints
Flash 2 was previously verified on hardware through the Rust Designer trial: B0 Chrome, read-back CRC and 4F exit. Flash 3/S3 remains offline/simulation only. The saved-skin fix separated ordinary builds from S3 and moved confirmation into the Designer. R1B and R1C failed on redundant page allowlists; R1D removed that wrapper comparison, not the builder's existing checks. Candidate report SHA/CRC, structural checks and pre-write SHA/CRC remain. Do not describe the old allowlist as the current gate.

### Operating contract
- Use the existing Stock firmware > Custom firmware > Flash flow. Save global skin and layouts before building. The Rust builder uses the saved Home/Page 22 layouts and global Glass. The screenshot shows Night Circuit with Glass ON, stock Verified, and Image ready. `S3 is off` means the Page 22 overlapping-touch experiment is excluded; it does not disable normal touch or Dongle Live.
- `Check only` validates the selected candidate without COM. Image ready and Hardware enabled do not mean written. No external approval file is required by the current confirmation design. Keep the exact image/EXE and pending confirmation ID binding, full 18-byte profile gate, USB cable mode and Fn+X+0+6 prerequisite, Agree + L99, and CRC match before 4F. Cancel/timeout retains red Failed. Record verified write and bootloader exit separately. No flash is authorised by this checkpoint.

### Next actions
Next task: Designer-only Layout Auto Fit, not implemented. Fit the preview to the actual viewport width and height, keep the first row top-aligned and reachable when scrolling, and preserve logical drag/drop coordinates. Validate 4x4 and 4x3 at 1280x720 with Windows 125% scaling and a shorter window. No OpenDeck host change or firmware rebuild is required.

Open firmware checks: candidate tamper, full selection/deletion lifecycle and stock-to-BASE derivation. Flash 2 is historical hardware evidence; Flash 3/S3 remains paused. Do not write firmware or open COM for doc sync. The last confirmed Rust push is `846fa12`; no later Live Flash UX commit/push is confirmed. Only `C:\temp\l99-controller-rs` may be committed/pushed when separately requested. The project repository is documentation-only.

### Scanner requirements
Checksum scanner requirements: quick/deep modes; quick target under 30 seconds; deep cache keyed by source and patched SHA plus scanner version, algorithms and region map; native CRC, multiprocessing independent jobs, mmap/memoryview, no per-candidate full-region rescans, progress and phase timings. These are requirements, not newly measured results.

### Archived host experiment
OpenDeck R16 is a historical experiment only: Windows release build passed; UI acceptance and deployment were not performed. Artifact: `local_analysis\OPENDECK-MODERNIZE-R16-INTEGRATED-20261220-123103-01a2936f\isolated-target-01a29380\opendeck.exe`, SHA-256 `E0422854FA34F3242C1EBC1948F417B35F146344F120DB6A4A8AFA378B3F54ED`. Do not use it as the plug-in release or as a dependency.
<!-- L99-CURRENT-CHECKPOINT-20261219 END -->

Earlier material below is retained for history or design context. Use the checkpoint above for current status.


<!-- L99-DOC-SYNC-20261218-R2 -->
## 2026-12-18: Rust firmware, Flash 2/3 and plugin deployment handover

This checkpoint includes verified PC plugin replacement. OpenDeck startup and sustained dongle Live still need runtime acceptance.

### Source and storage
- Formal Rust source and maintained tools: `C:\temp\l99-controller-rs`. `main` was pushed from `f70b071` to `ee06b5a`. The Flash 3 merge was tested (424 passed, 0 failed); the recorded 85-file staged/source comparison matched. Deploy Prep subsequently changed `crates/l99-plugin/src/bin/aula_l99_opendeck.rs` to `9C8D01BE8A93AFC92A9E9CAD1E115A164A71FF68C699F6BC4F10806BA645A728`; this change is not part of `ee06b5a`. It keeps simulation wording in the installed, non-F10 Designer. The old Flash 3 R3 launcher may reject this newer source hash; do not bypass its guard.
- `C:\temp\l99-work` is disposable staging, not a source of record. Preserve reviewed build/deploy tools in the Rust repo before deleting it. Keep logs, reports, manifests, artifact copies and deployment backups under `C:\temp\aula-l99-controller\local_analysis`. Project repo is documentation sync only: do not commit or push it. Rust commits and pushes are owner-run only.

### Firmware build and UX
- Rust `l99build` builds the screen image from pinned inputs with Gaming 3D and `vfont`; Page 22 Width and saved Home layout are preserved. B0 uses the pinned Chrome PNG, not an IMG placeholder. Page 21 Mini Numpad remains. B0-only audit held all 30 pages' display/touch records unchanged and limited art changes to B0 background and icons 400/401 in both banks.
- Firmware UX uses Stock firmware > Custom firmware > Flash. Stock validation is file validation, not device version or source-package proof. Build offline image invokes Rust `l99build`; Check only does not open COM. Simulation is not a hardware write. The installed plugin is not the hardware-enabled staged Designer.
- Screen flash requires USB cable mode (Setting > Connection), then Fn+X+0+6 until the screen is black. Detect present `USB\VID_EEEF&PID_268A\TEST_1.0` and resolve its COM port, not a hardcoded port number. On this PC: COM4 bootloader, COM6 normal screen serial. Keyboard and screen update paths are separate.
- Before writing: verify the exact image hash and screen CRC, authenticate and classify the full 18-byte identity (10 handshake info bytes + 8 flash ID bytes), then Agree + L99. Bytes 9-12 are displayed (`01 17 01 24` on this unit), not used alone as a trust key. Unknown profiles are refused in the unified UX. CLI override/learning is not proof of compatibility with other hardware. No automatic device writes.
- After matching read-back CRC, send 4F on the same connection. Report write verification separately from restart. COM6 returning confirms USB mode exit, not that the display lit up. On this unit unplug USB for 5 seconds and reconnect to restore display. Do not send 4F after failed verification.

### Flash 2: verified on hardware
- Designer trial Rust backend wrote 127,599,044 bytes to screen target 0x32; read-back matched and 4F exited bootloader. Image SHA-256 `31B3E8C3E0AA3510FE3380C65FDDC55739671EF7F59AC9DC33F2C5D743C35BEC`; screen CRC32 `6AC8BF83`; Designer EXE SHA-256 `364B8D23A82710A932F0CA6C867313D8CEE9E1179E030CB612F93FEB42C09C5E`.
- Owner observed Chrome on Btn0, Btn0 emits `.`, Btn1 emits `0`, and Main/FOCUS status bar does not change when the Background changes. Real-Time Data values at boot are defaults, not proof of live sending. Keep Flash 2 image as the known-good comparison baseline.

### Flash 3: offline and simulated only
- `L99-FLASH3-R2-20261218-142145-01a28987`: `S3_ONLY_AUDIT=PASS`, records 30/30, four S3 touch records / 16 rectangle words, Page 22 background 778 changed pixels and Page 19 background 23,977 changed pixels, baseline `31B3E8C3`. Page 22 preview no longer has accent lines through the status bar; Page 19 preview separates CPU/GPU rings from the pink panel bars without moving firmware widget positions.
- Image SHA-256 `83FC11A84B55AC5CF382CF7FAC6A8C8AC88BB76308B93F8D4C02C819A05B61F6`; screen CRC32 `285F0C24`; staged Designer EXE SHA-256 `64CE8DCAF55E2D2E22BDB9F8DDDAF813E315F7BF55AB5FFB3F7B5C3A0DB72793`. Simulated unknown, success, mismatch, restart failure and cancellation passed. No Flash 3 device write or S3 HID result is recorded. Obtain separate owner approval for the exact image and EXE before writing.

### Plugin deploy and dongle live
- Deploy Prep `L99-DEPLOY-PREP-R1-20261218-145037-01a289a2`: 424 tests passed, `vfont` release build succeeded. `artifacts\com.aula.l99.NEW.exe`: 9,512,960 bytes, SHA-256 `744A5076FD8A6F45D3C0A0495D7ADD807D4C530DED1081A996F198F6C54CB8BB`. Build-root `summary.json` records build evidence and candidate hash. Deployer dry run `L99-PLUGIN-DEPLOY-R1-20261218-145753-01a289a8`: `CHECKS_PASSED=YES`, `STATUS=DRY_RUN`, nothing replaced. R8 at that checkpoint: 9,315,328 bytes, SHA-256 `B1B5B0BA6C2036B3E0B964349CA91E2DD2106F00AB610562CEE0469F584359B1`.
- Formal deployment `L99-PLUGIN-DEPLOY-R1-20261218-150244-01a289ad` completed with `STATUS=DEPLOYED`. The installed SHA-256 matched the candidate above. The R8 backup was verified at `C:\temp\aula-l99-controller\local_analysis\L99-PLUGIN-DEPLOY-R1-20261218-150244-01a289ad\backup\com.aula.l99.exe`. Use that run directory for `-RollbackFrom` with the maintained `C:\temp\l99-controller-rs\tools\L99-PLUGIN-DEPLOY-R1.ps1`. No device I/O, firmware flash, Git operation, L99Live settings change or manifest change was reported.
- Installed path: `%APPDATA%\opendeck\plugins\com.aula.l99.sdPlugin\x86_64-pc-windows-msvc\bin\com.aula.l99.exe`. Quit OpenDeck before replacement. Use the existing deployer with its verified backup and rollback, then record the actual installed SHA and deployment evidence directory. Plugin deployment does not flash the screen.
- Dongle one-shot Rust packet on `0xFF60/0x0061` was verified on the screen: CPU 42%, GPU 17%, 8 C, humidity 81%. Continuous plugin sending is not yet verified. After deployment, start OpenDeck, verify Designer loads, unplug the USB data cable, select dongle mode, enable Live, and confirm values update. Run `L99-RAWINPUT-R4.ps1 -Label dongle-nocable -Phase Live` and compare touch/HID with Live off. BT live and multi-device flash compatibility are not verified.

### Next work
1. Start OpenDeck and verify the installed plugin and Designer load; then verify sustained dongle Live and touch HID without reflashing.
2. Review and retain the deploy tool and the post-merge simulation-label fix in the formal Rust repo. Owner decides commits/pushes.
3. Keep Flash 3 separate. After explicit approval and successful write, run `L99-RAWINPUT-R4.ps1 -Label dongle-s3 -Phase S3`, keep raw events and verify overlap against the single-key control regions. Check Page 19 and Page 22 visually on hardware.
4. Checksum tooling remains bounded: quick/deep modes, quick target under 30 s, deep cache keyed by source/patched hashes plus scanner version, algorithms and region map; native CRC, multiprocessing independent jobs, mmap/memoryview, no per-candidate full-region rescans, progress and phase timings.
