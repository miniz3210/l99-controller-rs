# l99-controller-rs

Rust-only controller and web Designer for the AULA L99 touchscreen keyboard: layout, icons, skins and (later) a guarded firmware flow, in one executable.

Status: skeleton. Nothing here is released, and nothing in this repository has been flashed to a device.

## Goals
- Download and play: one executable, no Python and no other tools at run time.
- OpenDeck performs the actions; this project provides the Designer and the L99 screen artwork.
- The user supplies their own original screen `.bin`. The app verifies it by SHA-256 against a trust list and never ships original firmware.
- No flash starts without a typed confirmation.

## Layout
- `crates/l99-core` layout, 12-unit grid, skin parameters
- `crates/l99-render` preview renderer
- `crates/l99-fw` firmware trust list (no flash code yet)
- `crates/l99-plugin` plugin executable (skeleton)
- `docs/` specification and decisions

## Build
```
cargo build
cargo test
```

## Warning
Flashing a custom screen image can leave the screen unusable. Recovery is not guaranteed. Read `docs/RUST_STAGE0_SPEC.md` section 2.8 before using any flash feature once it exists.

## Licence
MIT, see `LICENSE`. Third-party material: see `THIRD_PARTY_NOTICES.md`.
