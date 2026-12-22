# L99 Rust-only plan: Stage 0 specification (DRAFT v0.4, 2026-12-13)

<!-- L99-DOC-SYNC-R7 BEGIN -->
### 2026-12-22: Doc Sync R7 checkpoint (Skin work: rounds R6 to R17 and R14B)

Run L99-WRAP-R18-RELEASE-20261222-111206-01a29d73 (an update of the first Doc Sync R7 of 2026-12-22 10:49, run L99-DOC-SYNC-R7-WRITE-20261222-104944-01a29d5f). This update records the commit 1533113 "Skin Pack v2" (pushed 2026-12-22 10:58) and the prompt fix R18. Its documentation part changed no Rust source, no installed executable, no skin file and no Git object. This checkpoint supersedes the 2026-12-21 Doc Sync R6 checkpoint where they differ (the Skin tab, Skin Pack v2, the installed plug-in executable and the open items); the rest of R6 stands. Sources: run logs under C:\temp\aula-l99-controller\local_analysis, owner screenshots, source lines that the owner pasted on 2026-12-22, and the read-only scouts L99-DOC-SCOUT-R1 and L99-DOC-SCOUT-R2-20261222-103858-2a9a9b18. Whatever was not checked says "not verified".

#### Status of package P5 (style engine) at this checkpoint
P5 in the table of this file says "Not started". It is partly done: Skin Pack v2 (tile, bar, gauge and drawn pictures), the validating import, the fixed AI prompt and the Designer dialogs are installed (see SKINS.md, PLUGIN.md and the project handover). Not done from the P5 plan as far as this checkpoint's evidence shows: background style, type, header and icon style. The table below is history and is not edited.
<!-- L99-DOC-SYNC-R7 END -->

<!-- L99-DOC-SYNC-R6 BEGIN -->
### 2026-12-21: Doc Sync R6 checkpoint

Run L99-DOC-SYNC-R6-20261221-120008-4722973e. Documentation only. This checkpoint supersedes the 2026-12-20 Doc Sync R5 checkpoint where they differ; earlier material below is kept as history. Evidence levels are kept apart: offline, simulation, installed, real device, firmware write. Nothing below claims a hardware result that was not observed.

#### Status note

No change to the Stage 0 specification itself at this checkpoint. Current state: the develop flow R1 (pinned S3 and B0 images, #develop) is deployed in the installed Designer; no firmware write has happened since Flash 2; Flash 3 is paused. See the PROJECT_HANDOVER checkpoint of the same date.
<!-- L99-DOC-SYNC-R6 END -->

<!-- L99-CURRENT-CHECKPOINT-20261219 BEGIN -->
## 2026-12-20: Doc Sync R5 checkpoint
Maintain the AULA L99 plug-in and its Designer on port 47099. Use the official OpenDeck distribution; do not build, deploy or maintain a custom opendeck.exe. Host grid sizing, first-row clipping and the bottom Property Inspector divider/collapse belong upstream. The feature request drafts are prepared, not posted.

Live Flash UX R1: Layout is the default tab; an explicit #firmware link still opens Firmware. With Live active, OK requests Stop and preflight waits for the sender to release HID; Cancel leaves Live running and does not start preflight. If this attempt stopped Live, a terminal session prompts the user to resume manually after returning to normal mode. There is no automatic resume. Agree + L99 remains the separate write confirmation. The owner accepted the UX; the successful-write reminder was exercised in simulation, not by a new hardware flash.

R1D passed offline acceptance and the deployment dry run. The later Designer screenshot shows a Night Circuit candidate built from the AppData runtime. The screenshot does not prove a firmware write. Flash remains paused.

Flash 2 was previously verified on hardware through the Rust Designer trial: B0 Chrome, read-back CRC and 4F exit. Flash 3/S3 remains offline/simulation only. The saved-skin fix separated ordinary builds from S3 and moved confirmation into the Designer. R1B and R1C failed on redundant page allowlists; R1D removed that wrapper comparison, not the builder's existing checks. Candidate report SHA/CRC, structural checks and pre-write SHA/CRC remain. Do not describe the old allowlist as the current gate.

- Use the existing Stock firmware > Custom firmware > Flash flow. Save global skin and layouts before building. The Rust builder uses the saved Home/Page 22 layouts and global Glass. The screenshot shows Night Circuit with Glass ON, stock Verified, and Image ready. `S3 is off` means the Page 22 overlapping-touch experiment is excluded; it does not disable normal touch or Dongle Live.
- `Check only` validates the selected candidate without COM. Image ready and Hardware enabled do not mean written. No external approval file is required by the current confirmation design. Keep the exact image/EXE and pending confirmation ID binding, full 18-byte profile gate, USB cable mode and Fn+X+0+6 prerequisite, Agree + L99, and CRC match before 4F. Cancel/timeout retains red Failed. Record verified write and bootloader exit separately. No flash is authorised by this checkpoint.
<!-- L99-CURRENT-CHECKPOINT-20261219 END -->

Earlier material below is retained for history or design context. Use the checkpoint above for current status.


Status: draft for approval. Nothing here is implemented, built, deployed or flashed.
Items marked [DEFAULT] are proposals, not decisions. Items marked [NEEDS EVIDENCE] cannot be finalised from what has been seen.

Changes from v0.3: the trust list is keyed by the original .bin only (the official EXE hash is an optional origin note); the user enters update mode by hand (FN+X+0+6) and the app detects the serial port; the flash transport is the owner's own l99_conditional_transport (to be ported to Rust, not yet inspected); recovery rewritten to restore screen resources only and to promise nothing more; open questions renumbered.

## 1. Decisions taken by the owner

| # | Decision |
|---|---|
| D1 | Rust only, single EXE, download and play. No Python, Pillow, system fonts or external tools at run time. |
| D2 | The user builds and flashes the screen image on their own PC. |
| D3 | The user supplies the original screen firmware (the .bin). The app verifies it by hash against a trust list. The app never ships the original firmware. |
| D4 | The trust list is embedded with include_str! and is also editable by the user from Settings. |
| D5 | One original .bin for now. More are added later by extending the trust list. The final list only needs a few hashes. |
| D6 | Hash and checksum checks follow the current project method (SHA-256 of the whole file plus the screen CRC). Equivalence with gregbrunk is not confirmed (see section 9). |
| D7 | Firmware files live under the plugin folder %APPDATA%\opendeck\plugins\com.aula.l99.sdPlugin. |
| D8 | No automatic flash. Flashing starts only from the Designer Firmware tab after verification and a typed confirmation. |
| D9 | Existing Python scripts and the deployed D2, D3, D4 fixes stay as they are until the Rust renderer replaces them. |
| D10 | The recovery file is the same trusted original .bin the user imported. It restores screen resources only (see 2.8). |
| D11 | The Designer has one place where the user uploads the trusted .bin, verifies it, sees that the L99 is in flash mode (port detected), then flashes, with progress and a clear success or failure message. |
| D12 | The user prepares the .bin. The app does not unpack any official EXE. The trust list is keyed by the .bin hash, not by the official EXE. |
| D13 | Fonts: Inter and JetBrains Mono (the ones gregbrunk uses), embedded in the EXE. |
| D14 | The user enters flash mode by hand (FN+X+0+6). The app detects that the L99 serial port (for example COM4 on the owner's PC) has appeared and treats that as "flash mode detected". |
| D15 | The flash transport is the owner's own l99_conditional_transport (used for the earlier flashes, not the official updater). It is the basis of the Rust transport. |
| D16 | Working rule: no more single fixes. All functions are integrated first, then fixed and verified as a batch. Firmware stays paused until the owner explicitly approves the one consolidated flash. |

## 2. Firmware trust model

### 2.1 Trust list: built-in plus user (reconciling D4)
include_str! is compiled into the EXE, so on its own it cannot be edited at run time. Design:
- Built-in list trust_builtin.json, embedded with include_str!. Entries have source "project". Not editable in the UI.
- User list firmware\trust_user.json next to the imported files. Edited from Settings. Entries have source "user".
- Effective list = built-in plus user. If a hash exists in both, the built-in entry wins.

### 2.2 Why a user entry needs an extra gate
A hash only proves that the file is the one the user named. It does not prove that our patch offsets, CRC regions and touch tables fit that firmware.

| Entry source | Build offline image | Flash |
|---|---|---|
| project | allowed after hash and structure checks pass | typed confirmation |
| user | allowed only if the structure check of its profile passes | typed confirmation plus the warning "version not verified by the project" |

A user entry must name an existing profile (offsets and region map used by the patcher). A user cannot invent a profile in the UI. [DEFAULT]

### 2.3 The first (and only) built-in entry
```json
{
  "schema": "l99-trust-v1",
  "entries": [
    {
      "id": "screen-uarttft-ii-flash-A",
      "target": "screen",
      "label": "UartTFT-II_Flash.bin (screen resources)",
      "version": "unconfirmed",
      "file_name": "UartTFT-II_Flash.bin",
      "size_bytes": 127599044,
      "sha256": "4CB3FA5C77EEA973A2B62CA61873F071692694F4C9A1832507FE2C8C9BA582B4",
      "origin_note": {
        "package": "L99 reset firmware 2026.5.25 (per a public research repository, not confirmed by the owner)",
        "screen_reset_exe_sha256": "8D52849AFEFEADF3A5D28A5E226F2C7A372A9376E1286F35C286D9B820D1AE84",
        "extracted_with": "evbunpack"
      },
      "profile": "screen-profile-A",
      "source": "project"
    }
  ]
}
```
- Measured on the owner's PC: C:\temp\aula-l99-controller\firmware\UartTFT-II_Flash.bin, 127,599,044 bytes, SHA-256 above.
- The official screen reset EXE on the owner's PC measured SHA-256 8D52849A...AE84 (C:\temp\aula-l99-firmware-versions\screen_reset\screen_isp\L99 keyboard Screen reset firmware.exe). It is only an origin note; nothing is verified against it (D12).
- A public research repository (softce/aula-l99-research, docs/recovery.md) lists the same two hashes for the screen reset EXE and for UartTFT-II_Flash.bin. That is external corroboration of the hashes, not proof that the file suits the owner's device.
- version stays "unconfirmed" until the owner states it. The project baseline Chinese 1.0.1.4 came from the owner's notes and is not tied to this hash by any evidence seen.
- target is "screen" or "keyboard". Screen and keyboard firmware are separate upgrade paths and must never be mixed. Only "screen" entries are accepted. Keyboard firmware is not supported in this version. [DEFAULT]
- Adding a version later means one new entry (file name, size, SHA-256, label) plus a verified profile.

### 2.4 Import flow (used by the Firmware tab, section 3)
1. The user picks a .bin.
2. Size is compared with the sizes in the effective list. No match: reject, nothing is hashed.
3. SHA-256 is computed by streaming (no 120 MB read into memory), with progress.
4. Hash in the effective list: continue. Not in the list: reject with "not in the trust list" and the computed hash.
5. Structure check for the entry's profile: expected markers at expected offsets, record table readable, internal screen CRC matches. Failure rejects the file.
6. The file is copied to firmware\<sha256>.bin, marked read-only. firmware\firmware_state.json records hash, size, import time and trust entry id.
7. Before every build, and again immediately before a flash, the hash of the stored copy is computed. A mismatch blocks the action and offers re-import.
The stored name is the hash, so an existing file is never overwritten with different content.

### 2.5 Firmware states
| State | Message (EN) | Build | Flash |
|---|---|---|---|
| NoFirmware | "No original firmware imported." | no | no |
| SizeNotInList | "File size does not match any trusted version." | no | no |
| HashNotInList | "Not in the trust list. SHA-256: ..." | no | no |
| StructureFailed | "Hash matches but the structure check failed." | no | no |
| Trusted(project) | "Verified: <label>" | yes | yes, with confirmation |
| Trusted(user) | "Trusted by you, not verified by the project" | only if structure passes | yes, with warning |
| StoredCopyChanged | "Stored firmware no longer matches its hash." | no | no |

### 2.6 Output gate before an image is offered for flashing
All must pass, otherwise the image is not offered as flashable:
- Changed byte ranges are inside the allowed region map of the profile.
- Screen CRC and whole-file SHA-256 are computed and shown.
- Touch table: records valid, no overlap, untouched pages keep their records.
- Mini Numpad and all untouched pages are byte-identical to the trusted original.
- The image keeps NOT_FOR_FLASH in its name until the user passes the Firmware tab gate.

### 2.7 Folder layout (inside the plugin folder)
```
com.aula.l99.sdPlugin\
  firmware\
    <sha256>.bin            imported original (read-only)
    firmware_state.json     import record
    trust_user.json         optional, user entries
  output\                   generated offline images, reports, flash_events.jsonl
```
Risk not yet checked: OpenDeck may replace or clean the plugin folder when the plugin is updated, which would remove imported firmware. %APPDATA%\L99Live\firmware already holds user data and would be safer. [DEFAULT: follow D7; owner may switch]

### 2.8 Recovery path (D10), corrected
Recovery image = the verified, unmodified original .bin stored in firmware\, the same file every custom image is built from.
- The Firmware tab has "Flash custom image" and "Restore original screen resources". Restore needs no build step. It is the same function as "Back to stock".
- Both use the same checks: re-hash of the stored copy, state Trusted, flash mode detected, typed confirmation.
- "Flash custom image" is disabled unless the stored original passes the re-hash at that moment, so a custom flash cannot start while the recovery file is missing or damaged.
- The app never edits, moves or deletes the stored original.

What this solves: the recovery file is always available whenever flashing is possible.
What this does NOT promise:
- It restores the screen resources (UartTFT-II_Flash.bin) only. It does not restore the keyboard firmware and it does not restore the screen MCU executable code.
- It does not prove the device can be reflashed after a bad image. That depends on the device and its update mode.
- A public research repository records that a full reset package is not a complete backup of a particular board and that universal hardware recovery is unverified, and that resetting the keyboard part did not undo a modified screen resource on its specimen. The UI must say that restoring depends on the device still entering flash mode.
Recovery drill: only with the owner's explicit approval. [NEEDS EVIDENCE]

## 3. Designer "Firmware" tab

One tab, one linear flow. Nothing is written to the device until step 5.

### 3.1 Layout
```
Firmware
 1  Original firmware      [Choose .bin]        status: Verified | not imported
 2  Image to flash         ( ) Custom image (latest build)   ( ) Restore original screen resources
 3  Flash mode             "Hold FN, then press X, 0, 6"      status: Waiting | Detected on COMx | Lost
 4  Safety                 [x] I understand: do not unplug or shut down during the update
 5  Flash                  [Flash]  (enabled only when 1, 2, 3 and 4 are all OK)
    Progress bar, stage name, bytes written / total, elapsed time
    Result box: success or failure message
```

### 3.2 Step 1: trusted .bin
Uses section 2.4. The tab shows file name, size, computed SHA-256 and the matching trust entry. A rejected file shows the exact reason from the state table.

### 3.3 Step 3: flash mode detection (D14)
- The user presses FN+X+0+6 on the keyboard. The app does not send anything to put the device in flash mode.
- The app watches the list of serial ports. When the L99 screen port appears it shows "Flash mode detected on COMx". The port name is detected, not fixed; COM4 is the owner's example.
- Detection uses the USB VID and PID of the device in flash mode. [NEEDS EVIDENCE: VID and PID in flash mode. Public sources give VID EEEF PID 268A for the normal CDC-ACM screen controller; that is not necessarily flash mode.]
- If the port disappears the status becomes "Lost" and Flash is disabled.
- If several candidate ports exist, the user picks one.
- If a handshake is needed beyond the port appearing, it follows what l99_conditional_transport does. [NEEDS EVIDENCE]
- Detection opens no port for writing and writes nothing to flash.
- If nothing appears the tab says: "Flash mode not detected. Hold FN, press X, 0, 6 (the official update procedure). If nothing happens, check your keyboard's own update instructions." Another public source reports that on one specimen FN+X+0+6 did not work and holding FN+Space about five seconds did; that is not verified on the owner's keyboard.

### 3.4 Step 5: flash
- Enabled only if: firmware state is Trusted, stored-copy hash re-verified within the last 60 s, image selected and its output gate passed (2.6), flash mode detected, safety box ticked.
- The user types FLASH to confirm. Restore requires typing RESTORE.
- During the flash: the Flash button and other write actions are disabled; the PC is asked to stay awake [DEFAULT]; the progress bar shows real progress (bytes acknowledged by the device), not a timer.
- The vendor guide says the screen update takes about 10 minutes and must not be interrupted. The tab shows that as a hint, but the bar follows the actual transfer.

### 3.5 Progress stages (names are placeholders until the transport is read)
Preparing, Erasing, Writing (percent), Verifying, Finishing, Done. The stage names follow the real transport.

### 3.6 Result messages
| Outcome | Message (EN) | What the app does |
|---|---|---|
| Success | "Flash complete. Unplug and reconnect the USB cable, then check the screen." | Asks the user to confirm the screen result; only then writes the Last Flash Record (3.7). |
| Device lost | "Connection lost during <stage> at <percent>%. Do not unplug the keyboard. Re-enter flash mode and flash again." | Records an event with stage, bytes and time. Offers Retry and Restore original. |
| Verify failed | "Written data did not match the image." | Same as above. |
| Rejected by device | "The device rejected the image: <device message>." | Same, and shows the device code. |
| Cancelled by user | "Stopped. The device may be in an incomplete state. Flash again before leaving it." | Cancel is allowed only in stages where the transport says it is safe. [NEEDS EVIDENCE] |
| App closed during flash | On next start: "A flash did not finish. Re-enter flash mode and flash again." | Detected from a flash_in_progress.json marker written at the start and removed at the end. |
The app never reports success unless the device reported success. A failed or interrupted flash is never recorded as a completed flash.

### 3.7 Last Flash Record
Written only after success and the user's confirmation. Fields: image SHA-256, screen CRC, build id, trust entry id, port, start and end time, outcome. A draft image is never recorded as flashed. Existing history: the R4 all-pages image (SHA-256 10147E76763EFFC30E0428FB94243FEA6D7D8E59352E34DFD40B7D5CB196BDC7, screen CRC 211077A5) was flashed in run L99-R13-SKIN-ALLPAGES-FLASH-20261211-175007-01a2663a, per the project handover.

### 3.8 Event log
output\flash_events.jsonl: one line per stage change and per error. It never contains API keys. It is what the user attaches when asking for help.

## 4. Other functions in the Rust batch

### 4.1 Auto Refresh (Settings)
- Controls: On/Off switch; number input; unit Seconds or Minutes.
- Stored in designer.json as auto_refresh { enabled, interval_seconds }.
- [DEFAULT] On, 30 s, minimum 5 s, maximum 3600 s. Out of range values are clamped with a message.
- Off: no polling. The "Refresh OpenDeck actions" button still works.
- Refresh updates the Checks panel and OpenDeck-driven labels only. It never overwrites a label the user typed and never discards unsaved edits.
- Paused while the browser tab is hidden. Never more than one request in flight.
- Checks panel shows "Auto refresh: every N s" and the last check time.
- Acceptance: persists across restart; changing it needs no OpenDeck restart (to be verified); with Off, no poll requests appear for 60 s.
- Current state: the Designer polls OpenDeck bindings every 3 s (project note R3-1); the poll code itself has not been read.

### 4.2 Layout tab
- Canvas uses 100/COLS percent per unit (fixed in EXE DBD2CC2A, carried into the Rust build).
- All 4 rows visible at 100% browser zoom. [NEEDS EVIDENCE] owner result of the Ctrl+0 test; suspected cause is the 320 px minimum width.
- Brick panel text no longer mentions per-brick Glass.
- Saving through the new EXE must keep Btn IDs, labels, icons and actions of the legacy layout. [NOT YET TESTED]

### 4.3 Skin tab
- All five previews use one skin. Until "Save global skin" is pressed the heading says "Preview (not saved)". (Cause of today's confusion: the OpenDeck preview used the dropdown value, the other four used the saved value.)
- One global Glass switch. Status bar and header never change with Glass.

### 4.4 Skin Pack (import)
- Skin = mode (flat, neon, gaming3d) plus seven colours bg, panel, rim, accent, secondary, text, sub. In the five existing skins rim equals accent.
- File: {"schema":"l99-skin-pack-v1","name":"<=16 chars","mode":"...","bg":"#RRGGBB",...}.
- Import validates schema, name, hex format and contrast (text on panel >= 7:1, sub on bg >= 4.5:1, accent on bg >= 4.5:1). The contrast limits are design values.
- [DEFAULT] User skins are stored in skins\ as JSON and listed after the five built-in ones; a user skin cannot reuse a built-in name.

### 4.5 Weather and Real-Time Data
- Settings: provider, location, API key, update interval. The API key is masked in every API response and never logged.
- The existing Rust live sender (clock, CPU and GPU usage, weather) and the Wired HID transport are reused.
- CPU temperature: the fixed 47 value and the OpenHardwareMonitorServer AMD GPU crash remain separate open items.
- Real-Time Data panels follow the global Glass in the preview. A firmware image only includes Page 19 changes after the Page 19 task.

## 5. Fonts (D13)
- Inter and JetBrains Mono, both under the SIL Open Font License 1.1. The OFL allows bundling and embedding the fonts in software, provided the licence text and copyright notice travel with them, the fonts are not sold on their own, and modified versions do not use the reserved font names.
- Take the font files and licence texts from the upstream projects and ship both licence files with the app. The licence of gregbrunk's own repository was not checked.
- The gregbrunk folder holds Inter-Variable.ttf and JetBrainsMono-Variable.ttf (variable fonts). [NEEDS EVIDENCE: whether the chosen Rust font crate can select weights from a variable font; if not, static instances are generated.]
- Rendering will differ slightly from the Pillow output and from the R4 art already flashed. This only shows after the next flash.

## 6. Rust renderer stages and acceptance

| Stage | Scope | Acceptance |
|---|---|---|
| 1 | Page 22 preview in Rust: rounded panels, text with Inter and JetBrains Mono, icons, custom image icons, Glass, unified header | Side by side with the current Python output; owner approves visually. No byte-identical requirement. |
| 2 | Home, Play, Numpad, Real-Time Data, Page 22 for all three skin modes and Glass | Same. Status bar and header unaffected by Glass. |
| 3a | Firmware import and trust (section 2) | Tests: right hash, wrong hash, wrong size, structure failure, changed stored copy, user entry. |
| 3b | Framebuffer codec, CRC, touch table, patcher | Byte for byte against the existing Python output as oracle. |
| 3c | Output gate and recovery (2.6, 2.8) | A known good image passes; deliberately broken images are rejected; Restore original works from a cold start. |
| 3d | Flash mode detection and flash (section 3), ported from l99_conditional_transport | Tested first against a simulated serial device; real hardware only with the owner's explicit approval. |
| 4 | Remove every Python call, relative paths only | The whole app works with no python on PATH. |
Stages 1 and 2 need no firmware file.

## 7. Not in this version
- Keyboard firmware.
- Linux and macOS (architecture stays portable; Windows only is supported).
- Live icon refresh on the physical screen (V2.0).
- Any flash that starts without the typed confirmation.

## 8. Closed by the owner
- Origin of the first hash and the package hash (note only).
- One .bin for now; the trust list is keyed by the .bin.
- Recovery uses the same trusted .bin.
- One Designer flow: upload, verify, flash mode detected, flash, progress, messages.
- The user prepares the .bin; the user enters flash mode with FN+X+0+6 and the app detects the port.
- Fonts from gregbrunk's set.
- The earlier flashes used the owner's own l99_conditional_transport.

## 9. Open questions and evidence list
- Q1 (largest). The content of l99_conditional_transport: transport type, commands, chunking, acknowledgements, errors, what is safe to cancel, and what "conditional" means. Not inspected yet. A read-only collection script (flashproto) is the next step.
- Q2. VID and PID of the screen controller in flash mode.
- Q3. Version name of the first trust entry (owner to confirm).
- Q4. gregbrunk's recovery approach: the owner asked to follow it; its source was not found among the files listed so far (tools\ holds Aula_L99_Linux-main, evbunpack-main, levetop_downloads, patch_engine_p1, softce-aula-l99-research, ProcessMonitor). Candidate notes to read: tools\patch_engine_p1\RECOVERY_REPORT.md, PATCH_SAFETY_REPORT.md, COMBINED_PATCH_DESIGN.md, and tools\softce-aula-l99-research\docs\recovery.md, protocol.md, validation.md.
- Q5. Where the current method and gregbrunk compute and compare the screen CRC (algorithm and region).
- Q6. Recovery drill (2.8).
- Q7. Browser zoom result for the Layout height.
- Q8. OpenDeck behaviour on plugin update (does it clean unknown folders).
- Q9. Font crate and variable-font handling (section 5).


## 11. Status bar (STATUSBAR-AB-R1)

- Decision (2026-12-14): the top bar follows the skin. Step A (done): the preview draws the device's own sprite layout (clock digits, colon, percent, connection, Caps/Lock/OS chips, seven battery states) with shapes per skin mode. Details: docs/STATUSBAR.md.
- Step B (REQUIRED, not done): write the same sprites into the screen image in the one consolidated flash. Prerequisites: read-only evidence of the indicator records and protected ranges in the user's own trusted .bin (project notes: NOT_ESTABLISHED), the sprite storage format, a patcher with an output gate, and a preview-equals-install test.
- Source studied: gregbrunk/l99-control-center (MIT), `TopBarKit`, `topbar.swift`, `themes.swift`, `Skins.swift`, `SkinFonts.swift`. If code or the sprite layout is copied later, its MIT notice goes into THIRD_PARTY_NOTICES.md.
- Also noted from that source: his top bar can use a different style from the page (`SkinSection.topBar`), with a contrast warning (ratio under 3 reads poorly). Not done here: this project has one global skin.
- Also noted: Inter has an optical-size axis (opsz 14 to 32) that gregbrunk sets; this project uses only wght. A candidate for small text.



## 12. Status bar decisions (STATUSBAR-A1-R1)

- A1 (2026-12-14): the Rust preview is the reference for the top bar. The Python Designer preview is not changed; it is replaced when the Rust renderer takes over.
- The connection indicator has five states in the screen's order: cable, receiver, BT1, BT2, BT3. The preview can show all of them (`Conn`). The BT names are the owner's wording; gregbrunk labels the channels 1 to 3 with signal arcs. Which one matches the device is read from the owner's firmware.
- Step B (write the sprites into the firmware in the one consolidated flash) remains REQUIRED. It starts with the read-only survey of the trusted .bin (L99-SBSURVEY-R1.ps1). See docs/STATUSBAR.md.



## 13. Status bar: the screen's own layout (STATUSBAR-A2-R1)

- Evidence (read-only survey of the trusted .bin, 2026-12-14): the status bar is made of 8 records and 35 icons (1..21 and 30..43, ARGB4444) shared by 21 pages; positions and sizes are in docs/STATUSBAR.md. The earlier preview layout (gregbrunk's) is replaced by this one.
- The connection indicator has five real states: USB, 2.4G, BT1, BT2, BT3 (BT1 to BT3 are text sprites in the firmware).
- The project's own builder names the hash 4CB3FA5C...82B4 "the Chinese 1.0.1.4 stock screen image": the version label of the first trust entry is therefore "Chinese 1.0.1.4" (evidence: the builder's refusal message).
- Step B (write the sprites into the firmware in the one consolidated flash) stays REQUIRED; the allowed change set is 35 icon descriptors in both language banks, 26,606 bytes of appended icon data and the project size field; the records do not change.



## 14. Firmware patcher, first version (FWPATCH-R1)

- `l99-fw` now opens the trusted original and patches it in a provable way (`InterfaceFile`: allowed ranges plus `validate()`; `place_icon`: append after the project end, repoint both language banks). The design is the one of the project's own Python builder and of gregbrunk's `InterfaceFile.swift` (MIT), re-implemented in Rust.
- The status bar patch (step B) is implemented offline: 35 icons, 70 descriptors, 26,606 bytes of ARGB4444 data and the project size field; the records do not change. Tools: `sbprobe` (read only) and `sbpatch` (offline image, `--dry-run`). Output gate and checks: docs/FIRMWARE_PATCHER.md.
- Still REQUIRED: the Firmware tab (the status bar as part of the one consolidated image, typed confirmation) and the supervised device check. No flash was made and none is allowed without the owner's explicit approval.
- Open: the plate behind the status bar (see the page background pictures written by sbprobe); the on/off meaning of the Caps, Num and padlock icon pairs.



## 15. Skin Pack (SKINS-R1)

- Decision (2026-12-14): the status bar is drawn completely new for each skin (option X). Skins can be added later without code: Skin Pack JSON files (schema l99-skin-pack-v1) in %APPDATA%\L99Live\skins, checked by readability rules (docs/SKINS.md). A new shape family needs code (BarShape).
- Skins are one global choice, the screen image is always built from the trusted original, a different skin means a new image and a flash through the Firmware tab.

## 16. Where the work stands (STATUS-20261214-DOCS-R1)

State on 2026-12-14. This section summarises the stages; the sections above are the plan and keep their original wording.

| Stage | State |
|---|---|
| 1 Page 22 preview | Done. See STAGE1.md |
| 2 Home, Play, Numpad, Real-Time Data (sample values) | Done. See STAGE2.md |
| Status bar, preview | Done: the screen's own records and sprites, per skin. See STATUSBAR.md |
| Skins | Five built-in skins and Skin Pack files. See SKINS.md |
| 3a Firmware import and trust | Partly: the trust list is built in with one entry and the original is opened only after its SHA-256, size and tables are checked; the import flow and the state file are not written |
| 3b Image codec, CRC, patcher | Partly: SHA-256, the screen CRC32, the ARGB4444 icon codec, the interface file reader and `place_icon` are done; page background encoding and the touch table are not |
| 3c Output gate | Done for the status bar patch |
| 3d Flash transport | Not started. No flash code and no device access exist in this repository |
| Firmware tab and supervised device check | Not done; they need the owner's explicit approval |
| 4 No Python | Not started: the Designer and the OpenDeck plugin are not in this repository yet |

Open items: what the all-pages image flashed on 2026-12-11 drew behind the status bar; the on and off meaning of the Caps, Num and padlock icon pairs; the final verify value for a patched image (the two images flashed on 2026-12-11 reported the CRC32 of the image, the original did not); labels on the narrow Home tiles; the Page 22 glass default; fonts embedded in the executable; live values for Real-Time Data.

<!-- DOC-SYNC: 20261214-FULL-R2 -->
## 18. Where the work stands, evening of 2026-12-14

This section replaces the stage table of section 16 where they differ.

| Stage | State |
|---|---|
| 1 Page 22 preview | Done |
| 2 Home, Play, Numpad, Real-Time Data (sample values) | Done |
| Status bar, skins, Skin Pack | Done (offline) |
| Glass | Done: one global setting, ON by default, one-click apply |
| 3a Firmware import and trust | Partly: the trust list and the checks on the original are built in and used by the Firmware tab; a stored state file for several firmware versions is not written |
| 3b Image codec, CRC, patcher | Partly: the status bar patch is done; page backgrounds, a new Page 22 and Home layout in a full image, and the touch table are not |
| 3c Output gate | Done for the status bar patch |
| 3d Flash transport | Not started. No flash code and no device access for the screen exist in this repository |
| 4 No Python | Partly: the plugin and Designer are in Rust and the previews no longer start Python. The full screen image builds of earlier work still use the maintainer's Python builder |
| Firmware tab | Offline builds exist; the flash step and a supervised device check are not built |
| Live data | Built (off by default, wired keyboard only); not yet run on a device by this work |
| Designer | Six tabs; the open items of the earlier Designer list (Auto Refresh, Layout fit and similar) are not done |

Open items: what the all-pages image flashed on 2026-12-11 drew behind the status bar; the on and off meaning of the Caps, Num and padlock icon pairs; the final verify value for a patched image; keyboard effects, audio spectrum, upload and library, 2.4G dongle and Bluetooth (protocol evidence needed first); the licence audit of the dependencies; OpenDeck images to the physical Page 22.


<!-- DOC-SYNC: 20261215-R6 -->
## 19. Correction on the flash verify (2026-12-15)

Sections 16 and 18 list "the final verify value for a patched image" as open. That item is closed: the device answers the verify step with `7E 31` (match) or `7E 32` (mismatch); `7E 30` carries no CRC. According to the project record, the later flashes of 2026-12-11 (the 4x4 image and the all-pages image) completed, and the first reading of the `7E 30` reply as a running CRC was a misreading of the reply. The flash transport itself is still not part of this repository (stage 3d); the Firmware tab only simulates it.
<!-- DOC-SYNC: 20261215-R7 -->
## 20. The flash engine without a wire layer (2026-12-15)

Stage 3d is split. The part that does not depend on the bytes of the protocol is done and tested: `l99-fw::flash` (state machine, progress and time left, retries, cancelling, the verify answer, the record) and `l99-fw::flash_sim` (a simulated link and clock); see docs/FLASH_ENGINE.md. The wire layer (a real `FlashLink` for the wired screen) is not written: it needs the maintainer's installer and the logs of the flashes of 2026-12-11 as its source, and it will come with replay tests built from those logs. No code in this repository opens the screen's port.

<!-- DOC-SYNC: 20261215-FULL-R3 -->
## 21. Where the work stands, 2026-12-15

This section replaces the stage tables of sections 16 and 18 where they differ.

| Stage | State |
|---|---|
| 1 Page 22 preview, 2 Home, Play, Numpad, Real-Time Data | Done (the Real-Time Data page has HUD style gauges in the preview) |
| Status bar, skins, Skin Pack, Glass | Done (offline) |
| 3a Firmware import and trust | Done for one firmware version: the trusted original is checked, kept as stock and recorded by the Firmware tab |
| 3b Image codec, CRC, patcher | Partly: the status bar patch is done; page backgrounds, a new Page 22 and Home layout in a full image, and the touch table are not |
| 3c Output gate | Done for the status bar patch, plus the check of an image against the stock before a flash |
| 3d Flash transport | Split. The engine (progress, retries, cancelling, the verify answer, the record) is done and tested with a simulated link. The wire layer (a real link) is not written; it needs logs of real flashes as its source and will come with replay tests. No code in this repository opens the screen's port |
| 4 No Python | Done for the plugin and the Designer (the previews no longer start Python) |
| Firmware tab | One column; stock flow, offline builds and a simulated flash; the real flash is not built |
| Live data | Built (off by default, wired keyboard only); not yet run on a device by this work |

Open items: the wire layer and a first supervised flash (the owner's explicit approval); what the all-pages image flashed on 2026-12-11 drew behind the status bar; the on and off meaning of the Caps, Num and padlock icon pairs; keyboard effects, audio spectrum, upload and library, 2.4G dongle and Bluetooth (protocol evidence needed first); a read-only probe of the Real-Time Data page's records to decide what the screen can draw for the CPU and GPU; the licence audit of the dependencies; OpenDeck images to the physical Page 22.

<!-- DOC-SYNC: 20261215-FULL-R4 -->
## Hardware observation, 2026-12-15

The first image with the status bar sprites was flashed and accepted by the screen (its verify answer matched the offline CRC32 of the image). The outputs of the touch pages did not change: the Numpad page and the OpenDeck page typed what they typed before. The status bar sprites appear on the Music, Numpad and OpenDeck pages; the Home page shows a different style, cause open (see [STATUSBAR.md](STATUSBAR.md)). The flash engine of this repository has still never sent a packet to a device: the flash was made with the maintainer's own installer. Open items: the cause of the Home page's status bar style; a transport for the engine and a supervised first flash with it; what the page with the live CPU and GPU data should look like (the firmware draws its numbers and rings).

<!-- DOC-SYNC: 20261215-FULL-R5 -->
## Stage plan after the all-Rust decision (2026-12-15)

| Package | Content | State |
|---|---|---|
| P1a | LT encoder, background and Background-slot writers, record edits, units | Done; checked against a reference image |
| P1b | Page 22 Width, Home tiles and Page 19 writers; structural, icon art and byte range gates | Done; acceptance against the reference image passes |
| homebar | Opaque status bar copies for pages 1, 2, 3; hidden probes | Written; unit tests only |
| P2 | Gaming 3D page drawing in `l99-render`: pages 1, 2, 3, 18, 19, 21, 22, the 3D icons, the header and glass | Next. Acceptance: a pixel difference report per page against the reference drawing, side by side pictures, the maintainer's visual check |
| P3 | One Rust pipeline (`l99build`): layout JSON and skin to the final image with every gate; the Designer's Firmware tab calls it (today it builds stock plus status bar only) | Not started |
| P4 | A `WireTransport` for the real port behind a `device` Cargo feature: Windows device identity check, port discovery, preflight list, known image list | Not started |
| P5 | Style engine: skin schema v2 and an AI prompt with a validating import (see SKINS.md) | Not started |

Rules: the second flash only after P3 and P4, with the maintainer's explicit authorisation and the typed confirmation; every sbpatch build that must match a flashed image uses `--features vfont`; the test count is `cargo test --workspace`, currently 396 passed, 0 failed.
