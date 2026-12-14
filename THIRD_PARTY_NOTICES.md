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


## Design studied: gregbrunk/l99-control-center (MIT), InterfaceFile.swift and LTImage.swift
The screen image patcher (`crates/l99-fw`: modules `interface`, `statusbar`, `lt`) re-implements in Rust the design that the project's own Python builder and gregbrunk's `InterfaceFile.swift` and `LTImage.swift` share: open the trusted original only, append new art after the project's end and repoint both language banks, keep a list of the byte ranges an operation may change and validate it, and the layout of the LT picture container. No source code was copied. The notice is given because the behaviour follows his design.

MIT License

Copyright (c) 2026 The L99 Control Center contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

