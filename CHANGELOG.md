# Changelog

<!-- L99-CURRENT-CHECKPOINT-20261219 BEGIN -->
## 2026-12-19: R1D checkpoint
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
