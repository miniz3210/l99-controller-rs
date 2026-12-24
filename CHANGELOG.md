# Changelog

<!-- L99-CURRENT-CHECKPOINT-20261219 BEGIN -->
## 2026-12-20: Doc Sync R5 checkpoint
- Recorded accepted Live Flash UX R1, installed EXE identity and owner-confirmed Dongle Live regression.
- Restricted future work to the L99 plug-in/Designer. Archived the undeployed OpenDeck R16 experiment and recorded Designer Auto Fit as pending.

### 2026-12-19: R1D
- Passed R1D offline runtime acceptance: historical Gaming 3D and Night Circuit reproduction, Glass OFF, 4x3, current settings, and missing-input refusal.
- Observed a Night Circuit build in the installed Designer using AppData inputs and output. No new firmware write recorded.
- Consolidated migration, rollback evidence, current UX and remaining acceptance checks.
<!-- L99-CURRENT-CHECKPOINT-20261219 END -->


<!-- L99-DOC-SYNC-20261218-R2 -->
## 2026-12-18 - Rust Firmware UX and Flash 3 preparation
- Merged and pushed Rust firmware/Designer work at `ee06b5a`; workspace 424 passed, 0 failed. Kept the post-merge installed-plugin simulation-label fix separate.
- Verified Flash 2 through the Rust Designer backend, including read-back CRC, 4F exit and the Chrome icon on Btn0. Display recovery still needs USB power cycle on this unit.
- Validated Flash 3 offline: S3 touch-record experiment, clean Page 22 status plate, and separated Page 19 gauge rings and panel bars. Simulation passed; no Flash 3 hardware write recorded.
- Deployed the `vfont` PC plugin after a successful dry run; verified the installed SHA-256 and the R8 rollback backup. No firmware or settings changes. Dongle single-packet display verified; plugin startup, sustained Live and HID coexistence pending.

<!-- L99-DOC-SYNC-R6 BEGIN -->
## 2026-12-21 - Doc Sync R6 (develop flow R1 and handover state)

- Develop flow R1: stage L99-DEVELOP-FLOW-R1-20261221-104938-bf2256d7 PASS_DEVELOP_STAGE (build, 3 unit tests, --f10-selftest, --develop-smoke; no COM, no write). Deployed by L99-DEVELOP-DEPLOY-R1-20261221-112222-01a29856 (PASS_DEPLOY): installed EXE 129996E1 -> F0CA93E8 (10,095,616 bytes). Entry #develop on port 47099; pinned images S3 83FC11A8 (CRC 285F0C24) and B0 31B3E8C3 (CRC 6AC8BF83); normal flow and OpenDeck unchanged.
- Runtime write in the stage run: hash-checked copies of the two pinned images in %APPDATA%\L99Live\firmware\develop.
- Doc Sync R5: applied 2026-12-20 13:09, no PASS line was kept. Live label (Send live data): source changed, built into F0CA93E8, visual check pending.
- Raw Input: only R3 reference captures from the morning of 2026-12-18 exist; R4 runs are SELFTEST only. No Live OFF/ON baseline, no S3 capture.
- Not done (owner remote): dongle baseline, S3 capture, Flash 3. Rust repo changes are uncommitted; commit and push only on request.
<!-- L99-DOC-SYNC-R6 END -->

<!-- L99-DOC-SYNC-R7 BEGIN -->
## 2026-12-22 - Doc Sync R7 (updated): commit 1533113 and the prompt fix R18

- Run L99-WRAP-R18-RELEASE-20261222-111206-01a29d73 (an update of the first Doc Sync R7 entry). The documents of this repository were committed in 153311390bb342cc63f4b72c7f3d3ba6e820ceb3 "Skin Pack v2" and pushed on 2026-12-22 10:58, together with the source of the Skin work (skin.rs, gaugeart.rs, tilestyle.rs, pages.rs, lib.rs, page22.rs, panel.rs, aula_l99_opendeck.rs, f10_trial\mod.rs) and the four example skins.
- R18 (installed executable D30D1DAEDEED7672DF5E70FC022522CD5BA968589A71502AA7A7BA7B2D18044F): the drawing section of the prompt in crates\l99-plugin\src\bin\aula_l99_opendeck.rs says that the visible area of a drawn picture is the square about -57 to 57. This change and the documents of this update are NOT committed yet; commit only on explicit request, with named files.
- docs\PROJECT_HANDOVER.md has the rounds table, the findings S1 to S11, the open items and the Git state; docs\SKINS.md the format; docs\PLUGIN.md the dialogs, the delete route and the 30 second skin list cache.
<!-- L99-DOC-SYNC-R7 END -->

<!-- L99-DOC-SYNC-R8 BEGIN -->
## 2026-12-23 - Doc Sync R8 (Skin work: rounds R19a to R6)
- Run L99-DOCSYNC-R8-RELEASE-20261223-184340-01a2a437. Documents written: docs\SKINS.md, docs\PLUGIN.md, docs\ARCHITECTURE.md, README.md, docs\PROJECT_HANDOVER.md and this file in the Rust repository; CHANGELOG.md and docs\AULA_L99_SKIN_WORK_HANDOVER_20261223.md in the project repository. No code, no exe, no git write, no device.
- Installed exe at the time: BCE09BE6 (first 8); newest installing run: L99-BAR-R6-RELEASE-20261223-125601-01a2a2f9. The rounds table of the handover was generated from the run logs.
- Not done: modifying an existing skin (R7); the Real-Time Data page positions (S2); the flash readiness report (S3); Effects; the soft edge of the see-through status bar; a flash of a skin with a picture. Commit and push of the Rust repository wait for the owner.
<!-- L99-DOC-SYNC-R8 END -->

<!-- L99-DOC-SYNC-R9 BEGIN -->
## 2026-12-24 - Doc Sync R9 (Skin work: rounds R9B to R9E) and the commit of their code
- Run L99-DOCSYNC-R9-RELEASE-20261224-102004-01a2a790. Documents written: docs\SKINS.md, docs\PLUGIN.md, docs\ARCHITECTURE.md, README.md, docs\PROJECT_HANDOVER.md and this file in the Rust repository; CHANGELOG.md and docs\AULA_L99_SKIN_WORK_HANDOVER_20261224.md in the project repository. In the same step the six code files of rounds R9B to R9E and the six documents of the Rust repository were committed (message: Add AI-designed Real-Time Data page styles, bars and status bar lift; sync R9 docs) and pushed to main. No exe, no device, no firmware image; the project repository is not committed.
- Installed exe at the time: 21D4578A (first 8); newest installing run: L99-P19-DESIGNER-R9E-RELEASE-20261224-095250-01a2a777. The tables of the handover were generated from the run logs.
- Built in these rounds: Status Bar B in every preview; the data_page validator and its messages; the fix request button; data_style (boxes, rings) and bars; the firmware builder refuses a skin with a Real-Time Data layout.
- Not done: the Real-Time Data page on the keyboard (art merge, moved readouts, CRC, flash); modifying an existing skin; Effects.
<!-- L99-DOC-SYNC-R9 END -->
