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
