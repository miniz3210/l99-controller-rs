# The OpenDeck plugin and Designer (crate l99-plugin)

<!-- L99-DOC-SYNC-R9 BEGIN -->
### 2026-12-24: Doc Sync R9, the Designer (rounds R9B to R9E)

- `Create a skin...`, box B (Ask an AI for the look): the tick box `Also design the look of the Real-Time Data boxes and rings (Page 19) for this style` (on by default) adds a Page 19 section to the prompt: the fixed 2 x 2 arrangement, `data_style.boxes`, `data_style.bars`, `data_style.rings`, the rule that every field is optional and that no position or size may be written, one consistent design, and an example. The section sits between the markers `L99-P19-STYLE-R9E BEGIN` and `END` inside the dialog region of `aula_l99_opendeck.rs`; it replaces the data_page section of round R9B (markers `L99-P19-LAYOUT-R9`) that asked for coordinates and a brightness map.
- A refused answer (or one that is not readable JSON) shows the list of problems and the button `Copy the error as a fix request`: one text with the problems, how to read the numbers, the rule that every value stays inside the allowed list or range, and the refused answer, with the order to change only what is listed. It disappears when the next answer is checked. The answer of an AI is never corrected by the program.
- The checks run on the server (`/api/f10/skin-import`, the validator in l99-core); a refusal of `data_style` names the field and the value, a refusal of `data_page` the item, the boxes, the gaps or the point. A skin with a `data_page` or a `data_style` installs and can be previewed, and is refused by the Firmware tab: `this skin has a Real-Time Data layout (data_page or data_style): it is shown in the Designer preview only ...`.
- Render pages with skin: the Real-Time Data page is drawn from `data_style` (or `data_page`); all pages show Status Bar B (the status bar sprites moved up together by the lift measured from the sprites: 8 px for the owner's skins).
- The previews are stand-ins: the keyboard draws the clock, the readouts and its own bars at the stock places. Whether and how the readouts can be moved in an image is the open item 1 of the handover.
<!-- L99-DOC-SYNC-R9 END -->

<!-- L99-DOC-SYNC-R8 BEGIN -->
### 2026-12-23: Doc Sync R8, the Designer (rounds R19a to R6)

- The Skin tab starts with `Create a skin...` (one dialog: optional background picture, colours, title text, key opacity, top bar opacity, eight layouts, create and install, or a prompt for an AI and installing its answer). `Advanced: describe every detail with AI...` is the older dialog. The two dialogs share the installed-skin list and the 30 second skin list cache (an install, a delete and a restore empty it).
- Routes: `POST /api/render` takes `{skin, layout, glass?, bg_dim?}` (the Page 22 preview; `glass` and `bg_dim` are the values of the page and are not saved by it); `POST /api/skin/render-pages` and `/api/home/render` use the posted Home layout, whose `glass` and `bg_dim` are used for the four pages. `POST /api/home` refuses a `bg_dim` that is not a whole number from 0 to 100 (`BG_DIM_INVALID`). `GET /api/glass` and the tool `glass_check` no longer exist (the Glass setting is one checkbox saved with the Home layout).
- `POST /api/f10/skin-import` accepts up to 400 KB (one function, `f10_body_limit`, is used by both size checks); every other `/api/f10/` route accepts 4096 bytes. Answers: 400 `F10_JSON_REQUIRED` (not a POST or not JSON), 413 `F10_BODY_TOO_LARGE` (over the limit of the route), 403 `F10_ORIGIN_OR_SIZE` (wrong origin, or too large for the outer check). The skin text may be up to 160 KB.
- The preview of the dialog draws the reduced picture behind a stand-in of the Home page (real cell sizes, the chosen key shape, see-through keys and bar); it is not the real renderer. The real renderer shows in `Render pages with skin` and in the Layout tab (Page 22).
- The Automatic values: key opacity is the lowest value (not below 25) at which the label text still has a contrast of 4.5 on the twelve keys of Home (the arithmetic of `suggest_opacity` in l99-core); top bar opacity is the lowest value at which the time reads with 4.5 and the battery colours with 3; title text keeps `secondary` when it reads with 3 over the picture behind the two header lines, else takes the best of accent, text and white.
- Create (A) needs a picture. Without one, only B works. The answer of an AI to a prompt with a picture gets the picture, the seven colours, the key opacity, the title and the top bar opacity from the page; an answer without a picture is installed as it is (a taken name gets a number).
<!-- L99-DOC-SYNC-R8 END -->

<!-- L99-DOC-SYNC-R7 BEGIN -->
### 2026-12-22: Doc Sync R7 checkpoint (Skin work: rounds R6 to R17 and R14B)

Run L99-WRAP-R18-RELEASE-20261222-111206-01a29d73 (an update of the first Doc Sync R7 of 2026-12-22 10:49, run L99-DOC-SYNC-R7-WRITE-20261222-104944-01a29d5f). This update records the commit 1533113 "Skin Pack v2" (pushed 2026-12-22 10:58) and the prompt fix R18. Its documentation part changed no Rust source, no installed executable, no skin file and no Git object. This checkpoint supersedes the 2026-12-21 Doc Sync R6 checkpoint where they differ (the Skin tab, Skin Pack v2, the installed plug-in executable and the open items); the rest of R6 stands. Sources: run logs under C:\temp\aula-l99-controller\local_analysis, owner screenshots, source lines that the owner pasted on 2026-12-22, and the read-only scouts L99-DOC-SCOUT-R1 and L99-DOC-SCOUT-R2-20261222-103858-2a9a9b18. Whatever was not checked says "not verified".

#### What the Skin tab offers at this checkpoint
- Skin list, "Render pages with skin" (a preview of all five pages, not saved), "Save global skin" (Layout and Home use the saved global skin), "Create a skin with AI...", "Delete a skin...".
- Create a skin with AI, Easy mode: eight layouts (Tall cut-corner "Gaming 3D shape", Tall rounded, Rounded squares, Cut-corner panels, Soft and round, Sharp and blocky, Capsule, Minimal) and a style that the owner types in his own words (example chips only fill the box). A layout fixes key shape, corner, outline, proportions, fill, status bar shape and the structure of the CPU and GPU pictures; it says nothing about colours or mood. Optional skin name, notes, and a tick box that lets the AI draw the CPU and GPU pictures.
- Custom mode: every part with pictures (key outline, corner, outline thickness, proportions Square or Tall, fill, glow, CPU picture, GPU picture, drawing mode, status bar icons), each with "AI decides", fixed values and "Describe it myself".
- The prompt (R15; its drawing section was corrected by R18 to the square -57 to 57): the AI answers with one code block that holds one JSON object; the prompt carries the format, the readability rules and an example. "Copy fix request" asks for a corrected object. The AI cannot show the keyboard screen, so it gives no preview: the preview is "Render pages with skin" after "Check and install".
- Check and install: POST /api/f10/skin-import with the session token; the plug-in's checker; the file is written to %APPDATA%\L99Live\skins and an existing name is never overwritten; line breaks inside the pasted text are joined once if the text is not valid JSON.
- Delete a skin: POST /api/f10/skin-user-list, /api/f10/skin-delete, /api/f10/skin-restore. Only valid .json files (up to 64 KB) of the skins folder are listed; a delete moves the file to %APPDATA%\L99Live\skins_trash as <seconds>_<file>.json; Undo restores the last one; the saved global skin is refused; built-in skins are not listed.
- Server side list of accepted skins: DESIGNER_SKINS, read from the skins folder at most every 30 seconds (DESIGNER_SKIN_CACHE); Render, Save skin and Save global skin answer UNKNOWN_SKIN for a name that is not in it. R16 empties the cache after a successful install, delete or restore.
- Smokes of the installed executable: --f10-selftest, --develop-smoke, --skin-import-smoke, --skin-delete-smoke, --skin-cache-smoke.

#### UNKNOWN_SKIN (S1)
- S1 UNKNOWN_SKIN. Source lines pasted by the owner (aula_l99_opendeck.rs, lines 2326 to 2353 and 2739 to 2814 on 2026-12-22): the list DESIGNER_SKINS is cached for 30 seconds and three routes (Save skin, Save global skin, Render) check it. The dialog had only added an option to the page's own list. R13 (a change event) did not cure it; waiting did not cure it either; picking another skin and then the new one did. R16 empties the cache after install, delete and restore and prints a Check or WARNING line; the owner reported "UNKNOWN_SKIN fixed". The reason why waiting did not help was never established.
<!-- L99-DOC-SYNC-R7 END -->

<!-- L99-DOC-SYNC-R6 BEGIN -->
### 2026-12-21: Doc Sync R6 checkpoint

Run L99-DOC-SYNC-R6-20261221-120008-4722973e. Documentation only. This checkpoint supersedes the 2026-12-20 Doc Sync R5 checkpoint where they differ; earlier material below is kept as history. Evidence levels are kept apart: offline, simulation, installed, real device, firmware write. Nothing below claims a hardware result that was not observed.

#### Plug-in state at this checkpoint

- Installed com.aula.l99.exe: F0CA93E8539C8236D19642273F3556F3E4BBAF51BF0158BBF25014D40F0FB5BB (develop flow R1 plus the Send live data label). Previous installed EXE 129996E1 (Live Flash UX R1) is kept as the backup of the deploy run.
- Live tab: the checkbox and the Resume prompt are meant to read "Send live data" (source has it in two places; visual check pending). Live behaviour is unchanged; Live stays OFF until switched on.
- Live Flash UX R1 (unchanged): Layout opens by default and #firmware still opens Firmware. With Live running, Flash asks OK or Cancel; OK stops Live and waits for the sender to release HID before the preflight; Cancel leaves Live alone. After the session the Resume must be done by hand.
- Develop: open http://127.0.0.1:47099/#develop in a new tab. It shows a DEVELOP badge and two pinned image buttons. Use Check only; do not start a flash without the owner's explicit authorization.
<!-- L99-DOC-SYNC-R6 END -->

<!-- L99-CURRENT-CHECKPOINT-20261219 BEGIN -->
## 2026-12-20: Doc Sync R5 checkpoint
Live Flash UX R1: Layout is the default tab; an explicit #firmware link still opens Firmware. With Live active, OK requests Stop and preflight waits for the sender to release HID; Cancel leaves Live running and does not start preflight. If this attempt stopped Live, a terminal session prompts the user to resume manually after returning to normal mode. There is no automatic resume. Agree + L99 remains the separate write confirmation. The owner accepted the UX; the successful-write reminder was exercised in simulation, not by a new hardware flash.

Owner-reported dongle regression: sustained Live updates and Page 22 Btn0/Btn1 with Live enabled passed without observed issues. This is a functional check, not a Raw Input capture or proof of all touch/HID combinations.
<!-- L99-CURRENT-CHECKPOINT-20261219 END -->

Earlier material below is retained for history or design context. Use the checkpoint above for current status.


One program, `aula_l99_opendeck`, is the OpenDeck plugin `com.aula.l99` and hosts the web Designer on `http://127.0.0.1:47099/` (localhost only, Host check, JSON only).
It is the Rust plugin that is installed today, moved into this repository and changed in four ways: no Python, user skins, a Firmware tab, and a Live tab.

## Previews: no Python, no second program
The Designer draws the Page 22, Home, Play, Real-Time Data and Numpad previews with the same code as the tools `render_page22` and `render_pages`.
With the default feature `inproc` that code is compiled into the plugin: `build.rs` reads the two tool sources from `crates/l99-render/src/bin`, changes four things (see
`src/cli_transform.rs`: `main` is renamed, `run` becomes public, the arguments come from `cli_args`, the printed lines are collected) and includes the result as modules.
The smoke test `designer_smoke` draws everything both ways (in the plugin and with the separate tools) and compares the pictures byte by byte.
Without the feature (`--no-default-features`) the Designer starts the tools from a `tools` folder instead.
The font Inter is embedded; it is written once to `%APPDATA%\L99Live\runtime\fonts` unless a folder with an Inter font is named in `designer.json` (`fonts_dir`).

## Skins
The five built-in skins and the Skin Pack files of `%APPDATA%\L99Live\skins` (see SKINS.md). Files that are refused are shown with their reasons on the Skin tab.

## Firmware tab (offline)
`/api/firmware`, `/api/firmware/original`, `/api/firmware/build`. The user names the original `UartTFT-II_Flash.bin`; it is checked against the trusted size and SHA-256
(a verified copy can be kept in `%APPDATA%\L99Live\firmware\stock`). A build draws the 35 status bar sprites of the chosen skin, appends them to a copy of the original, runs the output gate,
reads the new art back from both language banks, compares the bar drawn from the image with the preview, and writes ONE new file
`OFFLINE_ONLY_STATUSBAR_<skin>_<time>_NOT_FOR_FLASH.bin` to `%APPDATA%\L99Live\firmware\out` (never overwriting). "Check only" does everything except writing the file.
Nothing here flashes or talks to a device. The same code as the command line tool `sbpatch` (`firmware_build.rs`).

## Live tab: the only part that touches the keyboard
Sends the clock, the CPU and GPU load and the weather to the wired keyboard (USB 0C45:800A, vendor collection 0xFF13:1, 64 byte feature reports) so that the keyboard's clock and the
screen's Real-Time Data page show them. Ported from the maintainer's command line live sender (user-tested on 2026-12-11); the packet layout is the one of gregbrunk's KeyboardProtocol (MIT).
* OFF by default. Nothing is sent, and no device is opened, until the user switches it on in the Live tab (a confirmation is asked, and the request must carry `confirm: true`). The setting is
  saved in `%APPDATA%\L99Live\config.toml`; only a saved `enabled = true` makes the plugin start sending when OpenDeck starts.
* "Preview packet" shows the values and the bytes and uses no device. "Send one packet now" (confirmed) opens the device once.
* Only the opcodes 0x18, 0x28, 0x02 (and 0x78, not used) can be sent. The sender retries every 5 seconds while the device cannot be opened (cable not connected, or the vendor program
  DeviceDriver.exe is running and holds the device).
* The OpenWeatherMap key is stored in the Windows credential store (service L99Live) and never shown or returned; Open-Meteo needs no key.
* Not included: the 2.4G dongle (05AC:024F) and Bluetooth, temperatures of the CPU and GPU (no validated source), keyboard lighting effects, the audio spectrum feed.

## HTTP routes added to the Designer
| Route | Method | What |
|---|---|---|
| `/api/firmware` | GET | trust data, the original, skins, images built |
| `/api/firmware/original` | POST | check (and keep a copy of) the original |
| `/api/firmware/build` | POST | build an offline image or check only (`dry_run`) |
| `/api/live` | GET | settings, state, whether a key is stored (never the key) |
| `/api/live/config` | POST | change settings; switching on needs `confirm: true` |
| `/api/live/key` | POST | store the weather key |
| `/api/live/preview` | POST | packet values and bytes, no device |
| `/api/live/send-once` | POST | one packet to the keyboard, needs `confirm: true` |
| `/api/live/stop` | POST | switch sending off |
All POST bodies must be JSON; the existing Host check applies to every route.

## Deployment (not part of this repository's tests)
One executable plus the plugin manifest. Build with `cargo build --release -p l99-plugin --features vfont`, name the executable as the installed one, keep a backup of the old one, close OpenDeck,
copy, start OpenDeck. The first Designer preview writes the font to the runtime folder. The files in `%APPDATA%\L99Live` (`designer.json`, `grid.json`, `layout.json`, `home_layout.json`, `config.toml`, `skins`) are kept.

## Tests
`cargo test --workspace` runs the 45 tests of the plugin core (Designer API, IPC, layout validation) and the tests of every module here: live packet bytes and settings, the routes (including that nothing
is switched on or sent without a confirmation), the offline image build on a synthetic screen image, the embedded font, the build transformation. No test opens a device or the network.

<!-- GLASS-R1 -->
## Global Glass (one setting for every page)

The only control is the checkbox "Glass effect (all pages)" on the Designer's Skin tab. It is saved as `glass` in `%APPDATA%\L99Live\home_layout.json`.
* Home, Play, Real-Time Data and Numpad follow it directly.
* Page 22 keeps a Glass flag on every brick in `layout.json` (the screen builder reads them). They now follow the global setting:
  after every successful save of page settings or of a layout the page calls `POST /api/glass/sync`, which sets every brick to the global value. A backup
  `layout.json.pre_global_glass_<time>` is made first, the file is replaced atomically, and nothing is written when the bricks already agree.
* A Page 22 preview draws Glass as the bricks say when they agree with each other (so an unsaved choice of the Skin tab shows at once); when they disagree
  (an older layout with per-brick Glass) the saved global setting wins.
* The Layout tab's per-brick Glass checkbox is greyed out ("global: Skin tab"); whatever it held is overwritten at the next save.
* Nothing changes by itself: until page settings or a layout is saved the files stay as they are, and a note under the checkbox says when the pages differ
  (for example Home OFF and Page 22 ON) and what to press.
* `GET /api/glass` returns the state (`global`, `page22_bricks`, `page22_on`, `consistent`, `message`). The tool `glass_check --dir <folder> [--set-global on|off] [--sync]`
  shows and, on a COPY of the files only (it refuses the live folder), changes the setting; the build script uses it to test the chain on copies of your own files.

<!-- GLASS-R4 -->
## Global Glass, round 2: ON by default and one click to unify

* **Default ON.** When `home_layout.json` has no `glass` value (or the value is not true or false), Glass is ON for every page; a Page 22 brick without a Glass flag counts as ON.
  The Home, Play, Real-Time Data and Numpad previews and the Page 22 preview use that default (`glass::home_effective`, `glass::global_or_default`). A saved `true` or `false` is
  never overruled by the default.
* **One click to unify.** The Skin tab has the button "Apply Glass ON to all pages" (a confirmation is asked first). It calls `POST /api/glass/apply` with `{"glass": true, "confirm": true}`:
  `home_layout.json` gets `glass: true` (backup `home_layout.json.pre_global_glass_<time>` first, atomic write, every other field kept) and every brick of `layout.json` is set to ON
  (backup `layout.json.pre_global_glass_<time>` first). Nothing is written, and no backup is made, for a file that already has the value. The page reloads afterwards.
  The route needs a saved Home layout (`409 NO_HOME_LAYOUT` otherwise) and refuses a request without `confirm: true`. The button is greyed out when everything already is ON.
* Per-brick Glass of the Layout tab stays greyed out; the checkbox "Glass effect (all pages)" with Save page settings is still the way to switch Glass OFF for every page.
* `POST /api/glass/sync` (called by the page after every saved Home setting or layout) uses the same global value, the default included.
* `glass_check --dir <copy> [--set-global on|off] [--sync] [--apply on|off]` runs the same code on a COPY of the files (it refuses the live folder); the build script tests the chain with it.
* Known limit: the value that the Home tab itself shows when NO Home layout has been saved yet comes from the Home layout default of the plugin source, which this change does not alter.

<!-- LIVE-LOCATION-R5 -->
## Live tab: no built-in location, Open-Meteo by default, and a place search

* **No place is built in.** The location name, latitude and longitude are empty by default (the settings file `config.toml` has no `lat` and `lon` until a place is chosen). The default weather
  source is Open-Meteo (no key). A source that is already saved in an existing `config.toml` is never changed.
* **Without a location no weather is requested at all** (no network use for it); the Live status says so. The clock, CPU and GPU still work.
* **Finding a place.** The Live tab has "Find your location": type a town or city, press Search (or Enter), choose one of up to five places (name, country, coordinates rounded to 4 decimals);
  the three fields are filled and are saved with "Save settings". The latitude and longitude can also be typed; both must be set or both empty, and they are checked in the page before saving.
  "Clear location" empties the three fields (press Save settings to keep that).
* **What goes over the network, and when.** The text typed in the search box goes to the weather source chosen in the Live tab (Open-Meteo by default; OpenWeatherMap only when it is chosen and a key
  is stored) ONLY when Search is pressed. Nothing uses the computer's location or the IP address. The route is `POST /api/live/search` with `{"q": "<place>", "service": "open-meteo"}`;
  a request that is not JSON, has no text, text outside 2 to 80 characters, control characters, or a service that is not one of the two is refused before anything is sent.
* **Keys.** The weather key is still kept in the Windows credential store and never returned. Error texts of the network library, which contain the whole address with `appid=<key>`, are now cleaned
  (`live_search::redact`) before they are stored or shown.
* `live_search_try --q <place> [--service open-meteo|openweathermap]` runs one real search from the command line (it only sends that text); the build script runs it only when asked (`-TrySearch`).

<!-- DOC-SYNC: 20261214-FULL-R2 -->
## Current behaviour (2026-12-14, evening)

The sections above were written step by step; where they differ from this one, this one is right.

* **Tabs:** Layout, Home, Skin, Settings, Firmware, Live. The plugin keeps the OpenDeck integration, the IPC pipe and the Designer API of the earlier plugin (45 tests travel with it).
* **Previews:** drawn inside the plugin by the code of `render_pages` and `render_page22`; the font Inter is embedded and written once to `%APPDATA%\L99Live\runtime\fonts` (a folder named in `designer.json` as `fonts_dir` wins). A test draws every page both ways (in the plugin and with the separate programs) and compares the pictures byte by byte.
* **Glass:** one global setting, ON when nothing is saved. The Skin tab's checkbox with "Save page settings" is the only control; "Apply Glass ON to all pages" asks first, saves `glass: true` in `home_layout.json` and sets every Page 22 brick to ON (backups `*.pre_global_glass_<time>` first; nothing is written for a file that already has the value). Page 22 bricks follow the global value after every saved setting or layout. The per-brick Glass checkbox of the Layout tab is greyed out.
* **Live tab:** off by default, wired keyboard only. Open-Meteo is the default weather source; the location name, latitude and longitude are empty until you choose a place ("Find your location": type a town or city, press Search, choose one of up to five places, Save settings; or type the coordinates, both or none). Without a location no weather is requested. A saved OpenWeatherMap source or location in an existing `config.toml` is kept. "Clear location" empties the three fields.
* **What goes over the network:** only the text of a place search (when Search is pressed) and, while live sending is on and a location is set, the weather request, both to the source chosen in the Live tab.
* **Routes added since the first version:** `GET /api/glass`, `POST /api/glass/sync`, `POST /api/glass/apply` (needs `confirm: true` and a saved Home layout), `POST /api/live/search`. All POST bodies must be JSON and the Host check applies to every route.

### Install and roll back (manual)

1. Quit OpenDeck from its tray icon.
2. Keep a copy of `%APPDATA%\opendeck\plugins\com.aula.l99.sdPlugin\x86_64-pc-windows-msvc\bin\com.aula.l99.exe`.
3. Build with `cargo build --release -p l99-plugin --features vfont`, copy `aula_l99_opendeck.exe` over that file, start OpenDeck, open `http://127.0.0.1:47099/`.
4. To roll back, quit OpenDeck and copy the old file back. The manifest and `%APPDATA%\L99Live` are not touched by either step.

### Known limits and observations

* The Live tab's sending and the Firmware tab have not been run against a device by this work.
* The Page 22 preview draws the glass unclipped (the Stage 2 pages clip it); aligning them is open.
* The Gaming 3D skin is drawn in the Neon style (its 3D art is not ported), so a Page 22 preview in that skin reports one warning.
* On the Skin tab the note "Unsaved changes" has been seen right after the page loaded; its cause has not been investigated.
* The plugin's image backend is still the earlier mock: OpenDeck button images do not reach the physical screen.
* The Home tab's own default layout (used when no Home layout has been saved) has Glass ON in this version.
* Nothing audits the licences of the plugin's dependencies yet; see THIRD_PARTY_NOTICES.md.


<!-- DOC-SYNC: 20261215-R6 -->
## Firmware tab, round 2 (stock, simulated flash) and the Skin tab (2026-12-15)

**Skin tab.** "Render pages with skin" previews the skin chosen in the list on all five pages, whatever is saved; Page 22 and the other four pages use the same skin and the same Glass value (the checkbox, saved or not). A note says which skin is previewed and which is saved; "Save global skin" keeps it. The "Apply Glass ON to all pages" button is removed (the checkbox with Save page settings does the same, and can also switch Glass off); the route `/api/glass/apply` stays. A Home layout without a Glass value means ON everywhere.

**Firmware tab.** Paths are shown with `%USERPROFILE%` instead of the account name.
1. *Stock firmware.* Open or drop your original `UartTFT-II_Flash.bin`; "Check hash" compares its size and SHA-256 with the trusted original in the browser; "Copy to stock" sends the file in pieces (`/api/flash/stock/begin`, `chunk`, `finish`); the plugin hashes the pieces as they arrive and keeps the file in `%USERPROFILE%\AppData\Roaming\L99Live\firmware\stock` only if size and SHA-256 equal the trusted original. The time of the check is recorded (`stock.json`), so the file does not have to be opened again; "Re-check stock" hashes it again on the PC.
2. *Custom firmware.* "Build offline image" and "Check only" are the same as before and need a verified stock.
3. *Flash.* The button is enabled when the stock is verified and an image built here is chosen. **This version only SIMULATES the flash** (a SIMULATION tag is shown and nothing is sent to any device, no route exists that starts a flash, and no flash record is written). Before it starts, `/api/flash/prepare` re-checks the chosen image against the verified stock file (an independent check: the image must be exactly your stock firmware with the status bar sprites found in the image applied to it, so any other changed byte shows up) and the page shows the image name, SHA-256, screen CRC32, the estimated time, what is and is not changed, and asks for "Agree" and the word L99. A HUD style progress bar shows the stages Connect, Transfer, Verify, Done and, at the end, "unplug the USB cable, wait 5 seconds, plug it in again". "Simulate a failure at 60 %" shows the failed state.
The estimated time is 10 minutes (the owner's figure) until a real flash has been measured. After a real flash the tab shows the last flash (time, duration, speed) and uses its speed for the estimate; it reads `result` "OK", `bytes` and `duration_s` from `flash_state.json`, which this version never writes.

**Real-Time Data preview.** The CPU and GPU rings are HUD style gauges: 30 segments over 270 degrees that follow the sample value, in the skin's colours. On the screen the firmware draws the number; a ring that follows the value is not known to exist there.

Routes added: `GET /api/flash/state`, `POST /api/flash/stock/begin`, `/stock/chunk`, `/stock/finish`, `/stock/abort`, `/stock/recheck`, `/api/flash/prepare`. The render routes accept an optional `skin` in the request.
<!-- DOC-SYNC: 20261215-R7 -->
## Firmware tab, round 3 (2026-12-15): one column, top to bottom

* The tab is one column of three steps. A step that is done shows a check mark and a one line summary; a step that cannot start yet is dimmed and says why ("Complete step 1 first.").
* **1 Stock firmware.** Drop or open `UartTFT-II_Flash.bin`, Check hash, Copy to stock. When the stock is verified the step shows the time of the check, the file name, the full SHA-256 and the folder (long values wrap; each has a Copy button) and the drop zone is hidden; Re-check stock hashes the file again on the PC.
* **2 Custom firmware.** There is no skin list of its own: the status bar uses the saved skin of the Skin tab (the same skin as all pages; "Change skin" opens the Skin tab). Build offline image and Check only; the gate lines are in a folded "Check details"; the newest image is chosen automatically.
* **3 Flash.** "Put the screen in update mode first: press Fn + X + 0 + 6 on the keyboard. The screen goes black." The flash is still a SIMULATION (warning, Agree and the word L99, the HUD bars, power cycle at the end).
* The flash engine that a real flash will use is in `l99-fw` ([FLASH_ENGINE.md](FLASH_ENGINE.md)); the page does not use it yet.

<!-- DOC-SYNC: 20261215-FULL-R3 -->
## Current behaviour (2026-12-15)

The sections above were written step by step; where they differ from this one, this one is right.

* **Tabs:** Layout, Home, Skin, Settings, Firmware, Live. The plugin keeps the OpenDeck integration, the IPC pipe and the Designer API of the earlier plugin (45 tests travel with it).
* **Skin tab:** "Render pages with skin" draws the skin chosen in the list on all five pages (Page 22 and the other four use the same skin and the same Glass value, saved or not) and says which skin is previewed and which is saved. "Save global skin" keeps it. Glass is one global setting, ON by default, with the checkbox and "Save page settings"; the per-brick Glass checkbox of the Layout tab is greyed out.
* **Firmware tab:** one column of three steps. 1 Stock firmware: open or drop `UartTFT-II_Flash.bin`, Check hash, Copy to stock (sent in pieces, hashed while it arrives, kept in `%USERPROFILE%\AppData\Roaming\L99Live\firmware\stock` only if it equals the trusted original, time of the check recorded); once verified the step shows the time, the file, the full SHA-256 and the folder, each with a Copy button, and the file is not opened again. 2 Custom firmware: the status bar of the saved skin, Build offline image, Check only, the gate lines folded, the newest image chosen automatically. 3 Flash: **a simulation**.
* **The simulated flash:** before it starts, `POST /api/flash/prepare` checks the chosen image against the verified stock (stock plus the sprites found in the image must give the image byte for byte), and the page shows the image name, SHA-256, screen CRC32, the estimate, what is and is not changed, and asks for "Agree" and the word L99. A HUD style progress bar shows Connect, Transfer, Verify, Done, and at the end "unplug the USB cable, wait 5 seconds, plug it in again". Nothing is sent to any device, no route starts a flash, and no flash record is written.
* **The estimate:** 10 minutes until a real flash has been measured; the tab then shows the last flash (time, duration, speed) and uses that speed. It reads `result` "OK", `bytes` and `duration_s` from `flash_state.json`, which only a real flash will write.
* **Live tab:** off by default, wired keyboard only. Open-Meteo is the default weather source; the location is empty until the user chooses a place ("Find your location": type a town or city, Search, choose one of up to five places, Save settings; or type the coordinates, both or none). Without a location no weather is requested.
* **Real-Time Data preview:** HUD style CPU and GPU gauges that follow the sample value; on the screen the firmware draws the number and the ring.
* **Routes:** `GET /api/flash/state`, `POST /api/flash/stock/begin`, `/stock/chunk`, `/stock/finish`, `/stock/abort`, `/stock/recheck`, `/api/flash/prepare`; `GET /api/glass`, `POST /api/glass/sync`, `/api/glass/apply`; `POST /api/live/search`; the earlier routes of the Firmware and Live tabs. All POST bodies must be JSON and the Host check applies to every route.

### Known limits and observations

* The Live tab's sending and the Firmware tab have not been run against a device by this work.
* The Page 22 preview draws the glass unclipped (the Stage 2 pages clip it); aligning them is open.
* The Gaming 3D skin is drawn in the Neon style (its 3D art is not ported), so a Page 22 preview in that skin reports one warning.
* The plugin's image backend is still the earlier mock: OpenDeck button images do not reach the physical screen.
* The flash engine ([FLASH_ENGINE.md](FLASH_ENGINE.md)) is not used by the page yet: the page's simulation is its own script.
<!-- DOC-SYNC: 20261215-R8 -->
## Firmware tab, round 4 (2026-12-15): one custom firmware, and deleting

* **One custom firmware.** "Build offline image" builds into a staging folder next to the images folder. When the image has passed all its checks it is moved into place and only then are the older images removed, so a build that fails leaves the previous custom firmware as it was. "Check only" writes and removes nothing. Step 2 shows one line: the skin the image was built with (read from its file name), the time of the build and its size; when that skin is not the saved skin it says SKIN DIFFERS and what to do.
* **Delete custom firmware** (step 2) removes every `OFFLINE_ONLY_..._NOT_FOR_FLASH.bin` in the images folder and what a build left in its staging folder. **Remove stock** (step 1) removes the verified copy `UartTFT-II_Flash-<8 hex digits>.bin` in the stock folder, what an interrupted copy left there, and the two records (`stock.json`, `firmware.json`). Both ask for the word DELETE, refuse while a build or a copy is running, never touch other files (the original that the user opened, the other files of the folders, `flash_state.json`), and write one line without a path to `firmware\delete.log`.
* Routes: `POST /api/flash/stock/delete` and `POST /api/flash/custom/delete` with `{"confirm": true, "word": "DELETE"}`. The images in `GET /api/flash/state` carry `skin_key`, `skin_name` and `built_at`.
* Lines of the check details that named the staging folder or the profile folder show the images folder and `%USERPROFILE%`.

<!-- DOC-SYNC: 20261215-FULL-R5 -->
## Limit of the Firmware tab (2026-12-15)

Step 2 still builds only the original plus the status bar of the saved skin. An image flashed from it would lose the Page 22 Width layout, the Home layout, the page pictures and anything else of a merged image. The tab will build the merged image when the Rust pipeline (P3) exists; until then do not flash from it.
