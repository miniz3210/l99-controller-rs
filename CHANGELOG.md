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
## 2026-12-22 - Doc Sync R7 (Skin Pack v2, Skin tab dialogs, Real-Time Data panels)

- Run L99-DOC-SYNC-R7-WRITE-20261222-104944-01a29d5f. Documentation only; no source file was changed by this sync. The plug-in executable installed on the owner's PC is 8EF3C94A6A86540D410750F3F1A0E8FAE6BB5621EE01C48C0D2A13BF066823DC.
- docs\SKINS.md now documents Skin Pack v2 as implemented (tile, bar, gauge, drawn pictures, readability rules); the old "Planned" section is marked superseded. docs\PLUGIN.md describes the Skin tab dialogs, the delete route and the 30 second skin list cache; docs\ARCHITECTURE.md the new modules; docs\DECISIONS.md the decisions; docs\PROJECT_HANDOVER.md the state, the rounds, findings, open items and the Git state; docs\STAGE2.md and docs\RUST_STAGE0_SPEC.md short notes.
- The source changes of this work (crates\l99-core\src\skin.rs, crates\l99-render\src\gaugeart.rs, tilestyle.rs, pages.rs, lib.rs, page22.rs, panel.rs, crates\l99-plugin\src\bin\aula_l99_opendeck.rs, f10_trial\mod.rs, assets\skins\Deck*.json) are NOT committed; HEAD is still 8757374. Commit only on explicit request, with named files.
<!-- L99-DOC-SYNC-R7 END -->
