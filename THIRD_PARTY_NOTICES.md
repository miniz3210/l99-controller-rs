# Third-party notices

This file lists material that this repository copies or embeds, with its licence. Add an entry before committing any such material.

## Code copied from other projects
None so far. The design of the Designer (header layout, page structure, skin approach) was studied from
`gregbrunk/l99-control-center` (MIT License, "Copyright (c) 2026 The L99 Control Center contributors") and is re-implemented here, not copied.
If code, text or assets from that repository are copied or translated later (the flash transport is planned to be), add its full MIT notice here first.

## Fonts
Both fonts are used under the SIL Open Font License 1.1. The font files and the licence texts are in `assets/fonts`.

- Inter: `Inter-Variable.ttf`, licence `Inter-OFL.txt`. Copyright 2020 The Inter Project Authors (https://github.com/rsms/inter)
- JetBrains Mono: `JetBrainsMono-Variable.ttf`, licence `JetBrainsMono-OFL.txt`. Copyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono)

Do not commit a font without its licence file.

## Rust crates
The renderer uses `fontdue`, `png` and `serde_json` (and `ttf-parser` with the `vfont` feature). Their licences are those of the crates; run `cargo tree` for the list.

## Firmware
No original firmware is stored or distributed by this repository. Users supply their own original `.bin`; the application checks it against a SHA-256 trust list.
