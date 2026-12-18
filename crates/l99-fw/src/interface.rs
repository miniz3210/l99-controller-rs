//! The screen's interface file (UartTFT-II_Flash.bin): reading it, and changing it in a way that can be proven.
//!
//! This is a Rust implementation of the same design as the project's own Python builder (class `Iface`) and as gregbrunk's
//! `InterfaceFile.swift` (MIT licence, studied and re-implemented here, not copied):
//!
//! * the file is opened from the TRUSTED original only (SHA-256 and size are checked before anything else);
//! * every operation records the exact byte ranges it may change (`allowed`, with a `Kind`);
//! * `validate()` proves that no other byte differs from the original and that the size is unchanged;
//! * new art is appended after the project's end (inside the zero padding), the project size field is extended, and the icon's
//!   descriptor is pointed at it in BOTH language banks. Old pixels stay where they were, unreferenced.
//!
//! Layout (from the project's survey and gregbrunk's notes): header words (u32, little endian) 2 = page table (30 entries of
//! `display offset u32, display length u16, touch offset u32, touch length u16`), 8 / 9 = page background table and its count,
//! 12 / 13 = icon descriptor table and the icon count per bank. Two banks (English, Chinese); a descriptor is 12 bytes:
//! `address u32, width u16, height u16, size u24 | format u8 << 24` (format 0 = RGB565, 2 = ARGB4444, 3 = LT picture).
//! The active project ends at the u32 stored at 0x174; everything after it up to 0x04000000 is zero padding.
//!
//! This module never talks to a device. Writing an image to a file is done by the caller after `validate()`.

use crate::hash::{crc32_screen, sha256_hex};
use std::fmt;
use std::ops::Range;

pub const PAGE_COUNT: usize = 30;
pub const FORMAT_RGB565: usize = 0;
pub const FORMAT_ARGB4444: usize = 2;
pub const FORMAT_LT: usize = 3;
pub const PROJECT_SIZE_OFFSET: usize = 0x174;
/// The trusted original: the maintainer's `UartTFT-II_Flash.bin`, which the project's builder calls the Chinese 1.0.1.4 stock screen image.
pub const STOCK_SHA256: &str = "4CB3FA5C77EEA973A2B62CA61873F071692694F4C9A1832507FE2C8C9BA582B4";
pub const STOCK_SIZE: usize = 127_599_044;
/// New art may be placed from the project's end up to the separate images at 0x04000000.
pub const PADDING_END: usize = 0x0400_0000;
/// The Background slot (the wallpaper picked in Screen customisations) inside the file, and its capacity.
pub const WALLPAPER_BASE: usize = 0x0418_0000;
pub const WALLPAPER_CAP: usize = 0x60000;
/// A touch button as the builders use it: a touch record of 16 bytes whose type has base 1 (0x8001, 0xC001, ...).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TouchButton {
    /// start of the payload (the rectangle)
    pub offset: usize,
    pub rtype: usize,
    pub x1: usize,
    pub y1: usize,
    pub x2: usize,
    pub y2: usize,
    pub code: usize,
    pub up: usize,
    pub down: usize,
    pub goto: usize,
}

/// CRC-16/MODBUS (the check value of the Background slot container).
pub fn crc16_modbus(data: &[u8]) -> u16 {
    let mut c: u16 = 0xFFFF;
    for &b in data {
        c ^= b as u16;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xA001 } else { c >> 1 };
        }
    }
    c
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    NotStock(String),
    Refused(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::NotStock(s) => write!(f, "Not the trusted original screen image: {}", s),
            Failure::Refused(s) => write!(f, "{}", s),
        }
    }
}

impl std::error::Error for Failure {}

pub type Res<T> = Result<T, Failure>;

fn refused<T>(s: String) -> Res<T> {
    Err(Failure::Refused(s))
}

pub fn rd16(b: &[u8], o: usize) -> usize {
    (b[o] as usize) | ((b[o + 1] as usize) << 8)
}

pub fn rd32(b: &[u8], o: usize) -> usize {
    rd16(b, o) | (rd16(b, o + 2) << 16)
}

fn wr16(b: &mut [u8], o: usize, v: usize) {
    b[o] = (v & 0xFF) as u8;
    b[o + 1] = ((v >> 8) & 0xFF) as u8;
}

fn wr32(b: &mut [u8], o: usize, v: usize) {
    wr16(b, o, v & 0xFFFF);
    wr16(b, o + 2, (v >> 16) & 0xFFFF);
}

/// What a file must look like to be opened.
#[derive(Clone, Debug)]
pub struct Profile {
    pub name: &'static str,
    /// upper case hex; None only for synthetic test images and for re-opening a file this program wrote itself
    pub stock_sha256: Option<&'static str>,
    pub stock_size: usize,
    pub icon_table: Option<usize>,
    pub icon_count: Option<usize>,
    /// the art area of the original; in-place replacement (not used yet) must stay inside it
    pub art_range: Range<usize>,
    pub project_size_offset: usize,
    pub padding_end: usize,
    /// an icon whose two descriptors must have exactly these 12 bytes (an anchor that proves the tables are where they should be)
    pub anchor: Option<(usize, [u8; 12])>,
}

impl Profile {
    /// The maintainer's screen image.
    pub fn screen_a() -> Profile {
        Profile {
            name: "screen-profile-A (Chinese 1.0.1.4 stock screen image)",
            stock_sha256: Some(STOCK_SHA256),
            stock_size: STOCK_SIZE,
            icon_table: Some(0x0062_2A84),
            icon_count: Some(569),
            art_range: 0x0062_5000..0x00A3_55EC,
            project_size_offset: PROJECT_SIZE_OFFSET,
            padding_end: PADDING_END,
            // icon 341 (the Mini Numpad "1" key): 67 x 67 ARGB4444 at 0x0077C446, 8,978 bytes, the same in both banks
            anchor: Some((341, [0x46, 0xC4, 0x77, 0x00, 0x43, 0x00, 0x43, 0x00, 0x12, 0x23, 0x00, 0x02])),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub id: usize,
    pub address: usize,
    pub width: usize,
    pub height: usize,
    pub size: usize,
    pub format: usize,
}

impl Icon {
    pub fn byte_range(&self) -> Range<usize> {
        self.address..(self.address + self.size)
    }
}

/// A display record: 5 byte header (`type u16, param u16, length u8`) then the payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayRecord {
    /// start of the header
    pub rec: usize,
    /// start of the payload
    pub offset: usize,
    pub rtype: usize,
    pub length: usize,
}

/// A touch record: 3 byte header (`type u16, length u8`) then the payload (for type 0xC001 / 0x8001, 16 bytes: `x1, y1, x2, y2, code, up icon, down icon, page`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TouchRecord {
    /// start of the header
    pub rec: usize,
    /// start of the payload
    pub offset: usize,
    pub rtype: usize,
    pub length: usize,
}

/// A state icon (type 3, 14 bytes): `id, x, y, first icon, last icon, ...`. One icon per state, first to last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Indicator {
    pub offset: usize,
    pub id: usize,
    pub x: usize,
    pub y: usize,
    pub first: usize,
    pub last: usize,
}

/// A number drawn from ten digit icons (type 4, 14 bytes): `variable u16, flags u8, x u16 (right edge), y u16, digits u8, ..., first u16, last u16`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DigitWidget {
    pub offset: usize,
    pub variable: usize,
    pub x: usize,
    pub y: usize,
    pub first: usize,
    pub last: usize,
}

/// A clock (type 6, 9 bytes): `x u16, y u16, first icon u16, last icon u16, glyphs u8`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    pub offset: usize,
    pub x: usize,
    pub y: usize,
    pub first: usize,
    pub last: usize,
    pub glyphs: usize,
}

/// A page background descriptor (the same 12 byte shape as an icon descriptor).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Background {
    pub page: usize,
    pub address: usize,
    pub width: usize,
    pub height: usize,
    pub size: usize,
    pub format: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// a 12 byte icon descriptor
    Descriptor,
    /// pixel data appended after the project's end
    IconData,
    /// the project size field
    ProjectSize,
    /// a display or touch record (the status bar patch never uses this)
    Record,
    /// a page background table entry
    Background,
    /// the Background (wallpaper) slot inside the file
    Wallpaper,
}

#[derive(Clone, Debug)]
pub struct Allowed {
    pub range: Range<usize>,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub struct Change {
    pub kind: Kind,
    pub range: Range<usize>,
}

fn icon_at(buf: &[u8], table: usize, count: usize, id: usize, bank: usize) -> Res<Icon> {
    if id >= count || bank > 1 {
        return refused(format!("No icon {} in bank {}", id, bank));
    }
    let o = table + (bank * count + id) * 12;
    if o + 12 > buf.len() {
        return refused(format!("The descriptor of icon {} is outside the file", id));
    }
    let p = rd32(buf, o + 8);
    Ok(Icon { id, address: rd32(buf, o), width: rd16(buf, o + 4), height: rd16(buf, o + 6), size: p & 0xFF_FFFF, format: p >> 24 })
}

fn records_of(buf: &[u8], page_table: usize, page: usize) -> Res<Vec<DisplayRecord>> {
    if page >= PAGE_COUNT {
        return refused(format!("No page {}", page));
    }
    let e = page_table + page * 12;
    let start = rd32(buf, e);
    let len = rd16(buf, e + 4);
    let end = start + len;
    if end > buf.len() {
        return refused(format!("Page {}'s display records are outside the file. Stopped.", page));
    }
    let mut out: Vec<DisplayRecord> = Vec::new();
    let mut p = start;
    while p + 5 <= end {
        let l = (buf[p + 4] & 0x7F) as usize;
        if p + 5 + l > end {
            return refused(format!("Page {}'s display records don't add up. Stopped.", page));
        }
        out.push(DisplayRecord { rec: p, offset: p + 5, rtype: rd16(buf, p), length: l });
        p += 5 + l;
    }
    if p != end {
        return refused(format!("Page {}'s display records don't add up. Stopped.", page));
    }
    Ok(out)
}

pub struct InterfaceFile {
    profile: Profile,
    stock: Vec<u8>,
    bytes: Vec<u8>,
    icon_table: usize,
    icon_count: usize,
    page_table: usize,
    background_table: usize,
    allowed: Vec<Allowed>,
    log: Vec<String>,
}

impl InterfaceFile {
    /// Opens the trusted original (SHA-256, size, table positions and the anchor icon are all checked).
    pub fn open_trusted(bytes: Vec<u8>) -> Res<InterfaceFile> {
        InterfaceFile::open_with(bytes, Profile::screen_a())
    }

    /// Opens an image that is NOT the original but a candidate built on top of it (the merged build), pinned by the SHA-256 and the screen CRC32 that the caller names.
    /// The file is still checked for its size, the tables and the project end; only the checks that are about the ORIGINAL are replaced by the pin: the stock SHA-256, and the
    /// anchor icon (a candidate may have restyled it). From here on the opened image is the reference of every check: `stock()`, `stock_icon()`, `validate()` and the status bar
    /// gate compare with THIS image, so they prove that nothing but the planned edits differs from the pinned base.
    pub fn open_on_base_with(bytes: Vec<u8>, mut profile: Profile, base_sha256: &str, base_crc32: u32) -> Res<InterfaceFile> {
        if base_sha256.len() != 64 || !base_sha256.bytes().all(|c| c.is_ascii_hexdigit()) {
            return refused(format!("The pinned base SHA-256 '{}' is not 64 hex digits. Stopped.", base_sha256));
        }
        let got = sha256_hex(&bytes);
        if !got.eq_ignore_ascii_case(base_sha256) {
            return Err(Failure::NotStock(format!("SHA-256 {} is not the pinned base {}", got, base_sha256.to_ascii_uppercase())));
        }
        let crc = crc32_screen(&bytes);
        if crc != base_crc32 {
            return Err(Failure::NotStock(format!("screen CRC32 {:08X} is not the pinned base {:08X}", crc, base_crc32)));
        }
        profile.stock_sha256 = None;
        profile.anchor = None;
        InterfaceFile::open_with(bytes, profile)
    }

    /// `open_on_base_with` for the maintainer's screen image layout.
    pub fn open_on_base(bytes: Vec<u8>, base_sha256: &str, base_crc32: u32) -> Res<InterfaceFile> {
        InterfaceFile::open_on_base_with(bytes, Profile::screen_a(), base_sha256, base_crc32)
    }

    pub fn open_with(bytes: Vec<u8>, profile: Profile) -> Res<InterfaceFile> {
        if bytes.len() != profile.stock_size {
            return Err(Failure::NotStock(format!("{} bytes, expected {}", bytes.len(), profile.stock_size)));
        }
        if let Some(want) = profile.stock_sha256 {
            let got = sha256_hex(&bytes);
            if got != want {
                return Err(Failure::NotStock(format!("SHA-256 {}", got)));
            }
        }
        if bytes.len() < 0x200 {
            return refused("The file is too short to hold a header.".to_string());
        }
        let page_table = rd32(&bytes, 2 * 4);
        let background_table = rd32(&bytes, 8 * 4);
        let background_count = rd32(&bytes, 9 * 4);
        let icon_table = rd32(&bytes, 12 * 4);
        let icon_count = rd32(&bytes, 13 * 4);
        if let Some(t) = profile.icon_table {
            if t != icon_table {
                return refused(format!("The icon table is at 0x{:X}, expected 0x{:X}. Stopped.", icon_table, t));
            }
        }
        if let Some(c) = profile.icon_count {
            if c != icon_count {
                return refused(format!("The icon count is {}, expected {}. Stopped.", icon_count, c));
            }
        }
        if background_count != PAGE_COUNT {
            return refused(format!("The background table has {} entries, expected {}. Stopped.", background_count, PAGE_COUNT));
        }
        if page_table + PAGE_COUNT * 12 > bytes.len() || background_table + PAGE_COUNT * 12 > bytes.len() || icon_table + 2 * icon_count * 12 > bytes.len() {
            return refused("A table of the header is outside the file. Stopped.".to_string());
        }
        let end = rd32(&bytes, profile.project_size_offset);
        if end == 0 || end > profile.padding_end || end > bytes.len() {
            return refused(format!("The project end 0x{:X} is not plausible. Stopped.", end));
        }
        let stock = bytes.clone();
        let f = InterfaceFile { profile, stock, bytes, icon_table, icon_count, page_table, background_table, allowed: Vec::new(), log: Vec::new() };
        if let Some((id, want)) = f.profile.anchor {
            for bank in 0..2usize {
                if id >= f.icon_count {
                    return refused("The anchor icon is outside the icon table. Stopped.".to_string());
                }
                let o = f.descriptor_offset(id, bank);
                if f.bytes[o..o + 12] != want[..] {
                    return refused(format!("Icon {}'s descriptor is not where the profile expects it (bank {}). Stopped.", id, bank));
                }
            }
        }
        Ok(f)
    }

    // ------------------------------------------------------------------------------------------ plain access
    pub fn profile(&self) -> &Profile {
        &self.profile
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn stock(&self) -> &[u8] {
        &self.stock
    }
    pub fn icon_table(&self) -> usize {
        self.icon_table
    }
    pub fn icon_count(&self) -> usize {
        self.icon_count
    }
    pub fn page_table(&self) -> usize {
        self.page_table
    }
    pub fn background_table(&self) -> usize {
        self.background_table
    }
    pub fn allowed(&self) -> &[Allowed] {
        &self.allowed
    }
    pub fn log(&self) -> &[String] {
        &self.log
    }

    /// Test helper: replaces one byte of the working copy WITHOUT recording it as an allowed change, to prove that validation and the gate notice it.
    #[cfg(test)]
    pub(crate) fn poke(&mut self, offset: usize, value: u8) {
        self.bytes[offset] = value;
    }

    /// Test helper: flips bits of one byte of the working copy (not recorded as allowed).
    #[cfg(test)]
    pub(crate) fn xor_byte(&mut self, offset: usize, mask: u8) {
        self.bytes[offset] ^= mask;
    }

    /// The active project's current end (the original's is 0xA355EC).
    pub fn project_end(&self) -> usize {
        rd32(&self.bytes, self.profile.project_size_offset)
    }

    /// The project end of the original.
    pub fn stock_project_end(&self) -> usize {
        rd32(&self.stock, self.profile.project_size_offset)
    }

    pub fn descriptor_offset(&self, id: usize, bank: usize) -> usize {
        self.icon_table + (bank * self.icon_count + id) * 12
    }

    // ------------------------------------------------------------------------------------------ icons
    pub fn icon(&self, id: usize, bank: usize) -> Res<Icon> {
        icon_at(&self.bytes, self.icon_table, self.icon_count, id, bank)
    }

    /// The icon as the original has it.
    pub fn stock_icon(&self, id: usize, bank: usize) -> Res<Icon> {
        icon_at(&self.stock, self.icon_table, self.icon_count, id, bank)
    }

    /// The icon's current pixels (formats 0 to 2 only).
    pub fn pixels(&self, id: usize, bank: usize) -> Res<Vec<u16>> {
        let ic = self.icon(id, bank)?;
        if ic.format > 2 || ic.size != ic.width * ic.height * 2 {
            return refused(format!("Icon {} is format {}; only raw 16-bit icons are supported", id, ic.format));
        }
        if ic.address + ic.size > self.bytes.len() {
            return refused(format!("Icon {}'s data is outside the file", id));
        }
        let mut v: Vec<u16> = Vec::with_capacity(ic.width * ic.height);
        let mut a = ic.address;
        while a < ic.address + ic.size {
            v.push(rd16(&self.bytes, a) as u16);
            a += 2;
        }
        Ok(v)
    }

    /// Appends bytes after the project's end (extending it) and returns where they went.
    pub fn append_bytes(&mut self, new: &[u8], what: &str, kind: Kind) -> Res<usize> {
        if new.is_empty() {
            return refused(format!("Nothing to append for {}", what));
        }
        let start = (self.project_end() + 3) & !3usize;
        let size = new.len();
        if start + size > self.profile.padding_end || start + size > self.bytes.len() {
            return refused(format!("No room left for {}", what));
        }
        if !self.bytes[start..start + size].iter().all(|&b| b == 0) {
            return refused(format!("Space at 0x{:08X} isn't empty padding. Stopped.", start));
        }
        self.bytes[start..start + size].copy_from_slice(new);
        self.allowed.push(Allowed { range: start..start + size, kind });
        let off = self.profile.project_size_offset;
        wr32(&mut self.bytes, off, start + size);
        self.allowed.push(Allowed { range: off..off + 4, kind: Kind::ProjectSize });
        Ok(start)
    }

    /// Gives an icon new art at any size: ARGB4444 (format 2) or opaque RGB565 (format 0). The pixels go after the project's end
    /// (which is extended to cover them) and the icon's descriptor is pointed at them in both banks. Refused if the banks differ.
    pub fn place_icon(&mut self, id: usize, width: usize, height: usize, pixels: &[u16], format: usize) -> Res<usize> {
        if width == 0 || height == 0 || width > 320 || height > 480 || pixels.len() != width * height {
            return refused(format!("Icon {}: {}x{} needs {} pixels, got {}", id, width, height, width * height, pixels.len()));
        }
        if format != FORMAT_RGB565 && format != FORMAT_ARGB4444 {
            return refused(format!("Icon {}: format {} isn't supported", id, format));
        }
        let b0 = self.icon(id, 0)?;
        let b1 = self.icon(id, 1)?;
        if b0 != b1 {
            return refused(format!("Icon {} differs between the language banks; not relocating", id));
        }
        let size = pixels.len() * 2;
        let mut data: Vec<u8> = Vec::with_capacity(size);
        for p in pixels.iter() {
            data.push((*p & 0xFF) as u8);
            data.push((*p >> 8) as u8);
        }
        let start = self.append_bytes(&data, &format!("icon {}", id), Kind::IconData)?;
        for bank in 0..2usize {
            let o = self.descriptor_offset(id, bank);
            wr32(&mut self.bytes, o, start);
            wr16(&mut self.bytes, o + 4, width);
            wr16(&mut self.bytes, o + 6, height);
            wr32(&mut self.bytes, o + 8, size | (format << 24));
            self.allowed.push(Allowed { range: o..o + 12, kind: Kind::Descriptor });
        }
        self.log.push(format!("icon {}: new {}x{} {} art at 0x{:08X} ({} bytes), both banks", id, width, height, if format == 0 { "RGB565" } else { "ARGB4444" }, start, size));
        Ok(start)
    }

    // ------------------------------------------------------------------------------------------ records (read only)
    pub fn display_records(&self, page: usize) -> Res<Vec<DisplayRecord>> {
        records_of(&self.bytes, self.page_table, page)
    }

    /// The display and touch record ranges of a page (touch ranges may be empty).
    pub fn page_ranges(&self, page: usize) -> Res<(Range<usize>, Range<usize>)> {
        if page >= PAGE_COUNT {
            return refused(format!("No page {}", page));
        }
        let e = self.page_table + page * 12;
        let ds = rd32(&self.bytes, e);
        let dl = rd16(&self.bytes, e + 4);
        let ts = rd32(&self.bytes, e + 6);
        let tl = rd16(&self.bytes, e + 10);
        Ok((ds..ds + dl, ts..ts + tl))
    }

    pub fn indicators(&self, page: usize) -> Res<Vec<Indicator>> {
        let mut out: Vec<Indicator> = Vec::new();
        for r in self.display_records(page)?.iter() {
            if r.rtype == 3 && r.length == 14 {
                let w: Vec<usize> = (0..5usize).map(|k| rd16(&self.bytes, r.offset + 2 * k)).collect();
                let last = if w[4] == 0xFFFF { w[3] } else { w[4] };
                out.push(Indicator { offset: r.offset, id: w[0], x: w[1], y: w[2], first: w[3], last });
            }
        }
        Ok(out)
    }

    pub fn digit_widgets(&self, page: usize) -> Res<Vec<DigitWidget>> {
        let mut out: Vec<DigitWidget> = Vec::new();
        for r in self.display_records(page)?.iter() {
            if r.rtype == 4 && r.length == 14 {
                out.push(DigitWidget {
                    offset: r.offset,
                    variable: rd16(&self.bytes, r.offset),
                    x: rd16(&self.bytes, r.offset + 3),
                    y: rd16(&self.bytes, r.offset + 5),
                    first: rd16(&self.bytes, r.offset + 10),
                    last: rd16(&self.bytes, r.offset + 12),
                });
            }
        }
        Ok(out)
    }

    pub fn clocks(&self, page: usize) -> Res<Vec<Clock>> {
        let mut out: Vec<Clock> = Vec::new();
        for r in self.display_records(page)?.iter() {
            if r.rtype == 6 && r.length == 9 {
                out.push(Clock {
                    offset: r.offset,
                    x: rd16(&self.bytes, r.offset),
                    y: rd16(&self.bytes, r.offset + 2),
                    first: rd16(&self.bytes, r.offset + 4),
                    last: rd16(&self.bytes, r.offset + 6),
                    glyphs: self.bytes[r.offset + 8] as usize,
                });
            }
        }
        Ok(out)
    }

    /// The touch records of a page (3 byte header, see `TouchRecord`).
    pub fn touch_records(&self, page: usize) -> Res<Vec<TouchRecord>> {
        let (_d, t) = self.page_ranges(page)?;
        if t.end > self.bytes.len() {
            return refused(format!("Page {}'s touch records are outside the file. Stopped.", page));
        }
        let mut out: Vec<TouchRecord> = Vec::new();
        let mut p = t.start;
        while p + 3 <= t.end {
            let l = (self.bytes[p + 2] & 0x7F) as usize;
            if p + 3 + l > t.end {
                return refused(format!("Page {}'s touch records don't add up. Stopped.", page));
            }
            out.push(TouchRecord { rec: p, offset: p + 3, rtype: rd16(&self.bytes, p), length: l });
            p += 3 + l;
        }
        if p != t.end {
            return refused(format!("Page {}'s touch records don't add up. Stopped.", page));
        }
        Ok(out)
    }

    /// The touch buttons of a page (16 byte touch records with type base 1), in record order.
    pub fn touch_buttons(&self, page: usize) -> Res<Vec<TouchButton>> {
        let mut out: Vec<TouchButton> = Vec::new();
        for t in self.touch_records(page)?.iter() {
            if t.rtype & 0x3FFF == 1 && t.length == 16 {
                let w: Vec<usize> = (0..8usize).map(|k| rd16(&self.bytes, t.offset + 2 * k)).collect();
                out.push(TouchButton { offset: t.offset, rtype: t.rtype, x1: w[0], y1: w[1], x2: w[2], y2: w[3], code: w[4], up: w[5], down: w[6], goto: w[7] });
            }
        }
        Ok(out)
    }

    fn write_words(&mut self, at: usize, words: &[usize], kind: Kind) {
        for (k, v) in words.iter().enumerate() {
            wr16(&mut self.bytes, at + 2 * k, *v);
        }
        self.allowed.push(Allowed { range: at..at + 2 * words.len(), kind });
    }

    /// Moves the one button of `page` with `code` (and `goto`, when given) to the rectangle x, y, w, h (stored as x1, y1, x2, y2 inclusive).
    pub fn move_button(&mut self, page: usize, code: usize, goto: Option<usize>, x: usize, y: usize, w: usize, h: usize) -> Res<()> {
        let m: Vec<TouchButton> = self.touch_buttons(page)?.into_iter().filter(|b| b.code == code && goto.map_or(true, |g| b.goto == g)).collect();
        if m.len() != 1 {
            return refused(format!("Page {} has {} buttons with code {}{}; expected 1", page, m.len(), code, goto.map_or(String::new(), |g| format!(" goto {}", g))));
        }
        if w == 0 || h == 0 || x + w > 320 || y + h > 480 {
            return refused(format!("Button {}: {}x{} at ({},{}) is off screen", code, w, h, x, y));
        }
        self.write_words(m[0].offset, &[x, y, x + w - 1, y + h - 1], Kind::Record);
        self.log.push(format!("page {} button {}: -> ({},{}) {}x{}", page, code, x, y, w, h));
        Ok(())
    }

    /// Moves the one toggle button (type 0xC003, 24 bytes) of `page`.
    pub fn move_toggle(&mut self, page: usize, x: usize, y: usize, w: usize, h: usize) -> Res<()> {
        let found: Vec<usize> = self.touch_records(page)?.iter().filter(|t| t.rtype == 0xC003 && t.length == 24).map(|t| t.offset).collect();
        if found.len() != 1 {
            return refused(format!("Page {} has {} toggle buttons; expected 1", page, found.len()));
        }
        if w == 0 || h == 0 || x + w > 320 || y + h > 480 {
            return refused(format!("Toggle: {}x{} at ({},{}) is off screen", w, h, x, y));
        }
        self.write_words(found[0], &[x, y, x + w - 1, y + h - 1], Kind::Record);
        self.log.push(format!("page {} toggle: -> ({},{}) {}x{}", page, x, y, w, h));
        Ok(())
    }

    /// Points the one state icon of `page` that now uses icon `using` at new art: position x, y and first icon `first` (the range keeps its length).
    /// Every icon of the new range must have art, the same in both banks.
    pub fn set_indicator(&mut self, page: usize, using: usize, x: usize, y: usize, first: usize) -> Res<()> {
        let hits: Vec<Indicator> = self.indicators(page)?.into_iter().filter(|i| i.first == using).collect();
        if hits.len() != 1 {
            return refused(format!("Page {} has {} indicators using icon {}; expected 1", page, hits.len(), using));
        }
        let o = hits[0].offset;
        let f0 = rd16(&self.bytes, o + 6);
        let l0 = rd16(&self.bytes, o + 8);
        let single = l0 == 0xFFFF;
        let last = first + if single { 0 } else { l0 - f0 };
        for i in first..=last {
            let a = self.icon(i, 0)?;
            let b = self.icon(i, 1)?;
            if !(a.width > 0 && a.height > 0 && a == b) {
                return refused(format!("Icon {} has no art yet (or differs between banks)", i));
            }
        }
        if x >= 320 || y >= 480 {
            return refused(format!("Indicator: ({}, {}) is off screen", x, y));
        }
        if single {
            self.write_words(o + 2, &[x, y, first], Kind::Record);
        } else {
            self.write_words(o + 2, &[x, y, first, last], Kind::Record);
        }
        self.log.push(format!("page {} indicator: icon {} -> {} at ({},{})", page, using, first, x, y));
        Ok(())
    }

    /// Moves the one state icon of `page` that uses icon `using` to the front of the page's display records (drawn first). Same record count and length.
    pub fn move_indicator_to_front(&mut self, page: usize, using: usize) -> Res<()> {
        let recs = self.display_records(page)?;
        let hits: Vec<&DisplayRecord> = recs.iter().filter(|r| r.rtype == 3 && r.length == 14 && rd16(&self.bytes, r.offset + 6) == using).collect();
        if hits.len() != 1 {
            return refused(format!("Page {} has {} indicators using icon {}; expected 1", page, hits.len(), using));
        }
        let (d, _t) = self.page_ranges(page)?;
        let a = hits[0].rec;
        let z = hits[0].offset + hits[0].length;
        let mut region: Vec<u8> = self.bytes[d.clone()].to_vec();
        let rec: Vec<u8> = region[(a - d.start)..(z - d.start)].to_vec();
        region.drain((a - d.start)..(z - d.start));
        let mut out = rec;
        out.extend_from_slice(&region);
        self.bytes[d.clone()].copy_from_slice(&out);
        self.allowed.push(Allowed { range: d.clone(), kind: Kind::Record });
        if self.display_records(page)?.len() != recs.len() {
            return refused(format!("Page {}'s records don't add up after reordering. Stopped.", page));
        }
        self.log.push(format!("page {}: indicator using {} moved to the front", page, using));
        Ok(())
    }

    /// Gives `page` a full-screen background (320 x 480 RGB565), LT-compressed, appended after the project's end (padded to an even length).
    pub fn set_background(&mut self, page: usize, px: &[u16]) -> Res<(usize, Vec<u8>)> {
        if page >= PAGE_COUNT {
            return refused(format!("No page {}", page));
        }
        if rd32(&self.stock, 9 * 4) != PAGE_COUNT {
            return refused("The background table isn't 30 entries. Stopped.".to_string());
        }
        if px.len() != 320 * 480 {
            return refused("A background needs 320x480 pixels".to_string());
        }
        let lt = crate::lt::encode(px, 320, 480)?;
        if crate::lt::decode(&lt)?.pixels != px {
            return refused("LT round trip failed. Stopped.".to_string());
        }
        let mut padded = lt.clone();
        if padded.len() % 2 == 1 {
            padded.push(0);
        }
        let start = self.append_bytes(&padded, &format!("page {}'s background", page), Kind::IconData)?;
        let o = self.background_table + page * 12;
        wr32(&mut self.bytes, o, start);
        wr16(&mut self.bytes, o + 4, 320);
        wr16(&mut self.bytes, o + 6, 480);
        wr32(&mut self.bytes, o + 8, padded.len() | (FORMAT_LT << 24));
        self.allowed.push(Allowed { range: o..o + 12, kind: Kind::Background });
        self.log.push(format!("page {} background: 320x480 LT ({} chunks, {} bytes) at 0x{:08X}", page, lt[6], lt.len(), start));
        Ok((start, lt))
    }

    /// The Background slot container for a 320 x 480 RGB565 picture: size u32, width u16, height u16, 0, CRC-16/MODBUS u16, pixels.
    pub fn wallpaper_container(px: &[u16]) -> Res<Vec<u8>> {
        if px.len() != 320 * 480 {
            return refused("A wallpaper needs 320x480 pixels".to_string());
        }
        let mut pix: Vec<u8> = Vec::with_capacity(px.len() * 2);
        for v in px.iter() {
            pix.extend_from_slice(&v.to_le_bytes());
        }
        let mut c: Vec<u8> = Vec::with_capacity(pix.len() + 11);
        c.extend_from_slice(&(pix.len() as u32).to_le_bytes());
        c.extend_from_slice(&320u16.to_le_bytes());
        c.extend_from_slice(&480u16.to_le_bytes());
        c.push(0);
        c.extend_from_slice(&crc16_modbus(&pix).to_le_bytes());
        c.extend_from_slice(&pix);
        Ok(c)
    }

    /// Writes the Home picture into the Background slot (Home's status bar widgets wipe their patches from it).
    pub fn set_wallpaper(&mut self, px: &[u16]) -> Res<()> {
        let c = InterfaceFile::wallpaper_container(px)?;
        if c.len() != 307_211 || c.len() > WALLPAPER_CAP || WALLPAPER_BASE + c.len() > self.bytes.len() {
            return refused("The Background slot isn't in this file. Stopped.".to_string());
        }
        self.bytes[WALLPAPER_BASE..WALLPAPER_BASE + c.len()].copy_from_slice(&c);
        self.allowed.push(Allowed { range: WALLPAPER_BASE..WALLPAPER_BASE + c.len(), kind: Kind::Wallpaper });
        self.log.push(format!("Background slot: Home picture ({} bytes) at 0x{:08X}", c.len(), WALLPAPER_BASE));
        Ok(())
    }

    /// Changes one 16-bit word inside the display or touch records of `page`. The word must hold `expect` now (so an edit is applied
    /// only to the record it was planned for), and the two bytes are recorded as an allowed change of kind `Record`.
    pub fn set_record_u16(&mut self, page: usize, at: usize, expect: usize, value: usize) -> Res<()> {
        let (d, t) = self.page_ranges(page)?;
        let inside = (at >= d.start && at + 2 <= d.end) || (at >= t.start && at + 2 <= t.end);
        if !inside {
            return refused(format!("0x{:08X} is not inside the records of page {}. Stopped.", at, page));
        }
        if value > 0xFFFF {
            return refused(format!("{} does not fit in 16 bits. Stopped.", value));
        }
        let now = rd16(&self.bytes, at);
        if now != expect {
            return refused(format!("Page {} word at 0x{:08X} is {} (0x{:04X}), the plan expected {} (0x{:04X}). Stopped.", page, at, now, now, expect, expect));
        }
        wr16(&mut self.bytes, at, value);
        self.allowed.push(Allowed { range: at..at + 2, kind: Kind::Record });
        self.log.push(format!("page {} record word at 0x{:08X}: {} -> {}", page, at, expect, value));
        Ok(())
    }

    // ------------------------------------------------------------------------------------------ backgrounds (read only)
    pub fn background(&self, page: usize) -> Res<Background> {
        if page >= PAGE_COUNT {
            return refused(format!("No page {}", page));
        }
        let o = self.background_table + page * 12;
        let p = rd32(&self.bytes, o + 8);
        Ok(Background { page, address: rd32(&self.bytes, o), width: rd16(&self.bytes, o + 4), height: rd16(&self.bytes, o + 6), size: p & 0xFF_FFFF, format: p >> 24 })
    }

    /// The bytes of a page background (its LT picture when the format is 3).
    pub fn background_bytes(&self, page: usize) -> Res<&[u8]> {
        let b = self.background(page)?;
        if b.size == 0 || b.address + b.size > self.bytes.len() {
            return refused(format!("Page {}'s background is empty or outside the file", page));
        }
        Ok(&self.bytes[b.address..b.address + b.size])
    }

    // ------------------------------------------------------------------------------------------ checking
    fn check_same(&self, a: usize, b: usize) -> Res<()> {
        if self.bytes[a..b] == self.stock[a..b] {
            return Ok(());
        }
        let i = self.bytes[a..b].iter().zip(self.stock[a..b].iter()).position(|(x, y)| x != y).unwrap_or(0);
        refused(format!("Byte 0x{:08X} changed outside the planned edits. Stopped.", a + i))
    }

    /// Fails unless every byte that differs from the original lies inside a range an operation was allowed to change,
    /// and the file size is unchanged.
    pub fn validate(&self) -> Res<()> {
        if self.bytes.len() != self.stock.len() {
            return refused("The file size changed. Stopped.".to_string());
        }
        let mut ranges: Vec<Range<usize>> = self.allowed.iter().map(|a| a.range.clone()).collect();
        ranges.sort_by_key(|r| r.start);
        let mut pos = 0usize;
        for r in ranges.iter() {
            if r.start > pos {
                self.check_same(pos, r.start)?;
            }
            if r.end > pos {
                pos = r.end;
            }
        }
        if pos < self.bytes.len() {
            self.check_same(pos, self.bytes.len())?;
        }
        Ok(())
    }

    /// Every run of changed bytes (looked for inside the allowed ranges only; `validate()` proves there are none elsewhere).
    pub fn changes(&self) -> Vec<Change> {
        let mut out: Vec<Change> = Vec::new();
        for a in self.allowed.iter() {
            let end = a.range.end.min(self.bytes.len());
            let mut i = a.range.start;
            while i < end {
                if self.bytes[i] != self.stock[i] {
                    let s = i;
                    while i < end && self.bytes[i] != self.stock[i] {
                        i += 1;
                    }
                    out.push(Change { kind: a.kind, range: s..i });
                } else {
                    i += 1;
                }
            }
        }
        out.sort_by_key(|c| c.range.start);
        out
    }

    /// One line per kind: how many bytes were allowed to change and how many did.
    pub fn summary_lines(&self) -> Vec<String> {
        let kinds = [Kind::Descriptor, Kind::IconData, Kind::ProjectSize, Kind::Record, Kind::Background, Kind::Wallpaper];
        let changes = self.changes();
        let mut out: Vec<String> = Vec::new();
        for k in kinds.iter() {
            let allowed: usize = self.allowed.iter().filter(|a| a.kind == *k).map(|a| a.range.end - a.range.start).sum();
            let runs: Vec<&Change> = changes.iter().filter(|c| c.kind == *k).collect();
            let bytes: usize = runs.iter().map(|c| c.range.end - c.range.start).sum();
            out.push(format!("{:?}: allowed {} bytes, changed {} bytes in {} runs", k, allowed, bytes, runs.len()));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic;

    fn open() -> InterfaceFile {
        InterfaceFile::open_with(synthetic::image(), synthetic::profile()).expect("synthetic image opens")
    }

    #[test]
    fn header_tables_and_descriptors_are_read() {
        let f = open();
        assert_eq!(f.icon_count(), 569);
        assert_eq!(f.icon_table(), 0x600);
        assert_eq!(f.page_table(), 0x200);
        assert_eq!(f.project_end(), synthetic::PROJECT_END);
        let b = f.icon(14, 0).unwrap();
        assert_eq!((b.width, b.height, b.size, b.format), (36, 18, 1296, 2));
        assert_eq!(f.icon(14, 1).unwrap(), b);
        assert!(f.icon(569, 0).is_err());
        assert!(f.icon(0, 2).is_err());
        // an unused slot is empty
        assert_eq!(f.icon(100, 0).unwrap().size, 0);
    }

    #[test]
    fn wrong_size_or_hash_is_not_the_trusted_original() {
        let short = InterfaceFile::open_with(vec![0u8; 100], synthetic::profile());
        assert!(matches!(short, Err(Failure::NotStock(_))));
        let mut p = synthetic::profile();
        p.stock_sha256 = Some("0000000000000000000000000000000000000000000000000000000000000000");
        let wrong = InterfaceFile::open_with(synthetic::image(), p);
        assert!(matches!(wrong, Err(Failure::NotStock(_))));
        // the real trusted profile refuses a file of another size at once
        assert!(matches!(InterfaceFile::open_trusted(synthetic::image()), Err(Failure::NotStock(_))));
    }

    #[test]
    fn tables_that_are_not_where_the_profile_says_are_refused() {
        let mut p = synthetic::profile();
        p.icon_table = Some(0x700);
        assert!(InterfaceFile::open_with(synthetic::image(), p).is_err());
        let mut p2 = synthetic::profile();
        p2.icon_count = Some(570);
        assert!(InterfaceFile::open_with(synthetic::image(), p2).is_err());
        let mut p3 = synthetic::profile();
        p3.anchor = Some((14, [0u8; 12]));
        assert!(InterfaceFile::open_with(synthetic::image(), p3).is_err());
    }

    #[test]
    fn status_bar_records_of_page_one_are_read() {
        let f = open();
        let ind = f.indicators(1).unwrap();
        assert_eq!(ind.len(), 7);
        assert_eq!((ind[0].id, ind[0].x, ind[0].y, ind[0].first, ind[0].last), (1, 84, 10, 7, 8));
        assert_eq!((ind[5].id, ind[5].x, ind[5].y, ind[5].first, ind[5].last), (7, 256, 14, 21, 21));
        assert_eq!((ind[6].id, ind[6].x, ind[6].y, ind[6].first, ind[6].last), (8, 277, 11, 14, 20));
        let c = f.clocks(1).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].x, c[0].y, c[0].first, c[0].last, c[0].glyphs), (12, 10, 30, 43, 5));
        let d = f.digit_widgets(1).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].x, d[0].y, d[0].first, d[0].last), (253, 12, 30, 39));
        // pages without a status bar have no records, page numbers outside the table are refused
        assert!(f.display_records(6).unwrap().is_empty());
        assert!(f.display_records(24).unwrap().is_empty());
        assert!(f.display_records(30).is_err());
        assert_eq!(f.display_records(1).unwrap().len(), 9);
    }

    #[test]
    fn broken_records_are_refused() {
        let mut bytes = synthetic::image();
        // make the page table say that page 1's records are one byte shorter than they are: the last record then runs past the end
        let e = 0x200 + 12;
        let len = rd16(&bytes, e + 4);
        wr16(&mut bytes, e + 4, len - 1);
        let f = InterfaceFile::open_with(bytes, synthetic::profile()).unwrap();
        assert!(f.display_records(1).is_err());
        assert!(f.indicators(1).is_err());
        // other pages are not affected
        assert!(f.display_records(2).is_ok());
    }

    #[test]
    fn a_background_is_found_and_decoded() {
        let f = open();
        let b = f.background(1).unwrap();
        assert_eq!((b.width, b.height, b.format), (8, 4, 3));
        let d = crate::lt::decode(f.background_bytes(1).unwrap()).unwrap();
        assert_eq!(d.pixels.len(), 32);
        assert!(f.background_bytes(2).is_err());
        assert!(f.background(30).is_err());
    }

    #[test]
    fn placing_an_icon_changes_only_what_it_may() {
        let mut f = open();
        let px: Vec<u16> = (0..36 * 18).map(|i| (i * 3 + 1) as u16).collect();
        let at = f.place_icon(14, 36, 18, &px, FORMAT_ARGB4444).unwrap();
        assert_eq!(at, synthetic::PROJECT_END);
        assert_eq!(f.project_end(), synthetic::PROJECT_END + 1296);
        for bank in 0..2usize {
            let ic = f.icon(14, bank).unwrap();
            assert_eq!((ic.address, ic.width, ic.height, ic.size, ic.format), (at, 36, 18, 1296, 2));
            assert_eq!(f.pixels(14, bank).unwrap(), px);
        }
        // the stock still has the old descriptor, and the old pixels are untouched
        assert_eq!(f.stock_icon(14, 0).unwrap().address, f.stock_icon(14, 1).unwrap().address);
        assert_ne!(f.stock_icon(14, 0).unwrap().address, at);
        f.validate().unwrap();
        let kinds: Vec<Kind> = f.changes().iter().map(|c| c.kind).collect();
        assert!(kinds.contains(&Kind::Descriptor));
        assert!(kinds.contains(&Kind::IconData));
        assert!(kinds.contains(&Kind::ProjectSize));
        assert!(!kinds.contains(&Kind::Record));
        assert_eq!(f.log().len(), 1);
    }

    #[test]
    fn a_stray_byte_fails_validation_with_its_address() {
        let mut f = open();
        let px: Vec<u16> = vec![0x1234; 13 * 13];
        f.place_icon(21, 13, 13, &px, FORMAT_ARGB4444).unwrap();
        f.validate().unwrap();
        f.bytes[0x3000] ^= 0x01;
        let e = f.validate().unwrap_err();
        assert!(e.to_string().contains("0x00003000"), "{}", e);
        f.bytes[0x3000] ^= 0x01;
        f.validate().unwrap();
        // a changed record byte is also outside the allowed ranges
        let rec = f.display_records(1).unwrap()[0].offset;
        f.bytes[rec] ^= 0x01;
        assert!(f.validate().is_err());
    }

    #[test]
    fn a_wrong_file_length_fails_validation() {
        let mut f = open();
        f.bytes.push(0);
        assert!(f.validate().is_err());
    }

    #[test]
    fn icons_that_differ_between_banks_are_not_relocated() {
        let mut bytes = synthetic::image();
        let o = 0x600 + (569 + 14) * 12;
        bytes[o] ^= 0x04;
        let mut f = InterfaceFile::open_with(bytes, synthetic::profile()).unwrap();
        let px: Vec<u16> = vec![1; 36 * 18];
        let e = f.place_icon(14, 36, 18, &px, FORMAT_ARGB4444).unwrap_err();
        assert!(e.to_string().contains("differs between the language banks"), "{}", e);
        assert!(f.allowed().is_empty());
    }

    #[test]
    fn bad_icon_requests_are_refused() {
        let mut f = open();
        assert!(f.place_icon(14, 0, 18, &[], FORMAT_ARGB4444).is_err());
        assert!(f.place_icon(14, 36, 18, &[1, 2, 3], FORMAT_ARGB4444).is_err());
        assert!(f.place_icon(14, 36, 18, &vec![0u16; 36 * 18], 1).is_err());
        assert!(f.place_icon(9999, 36, 18, &vec![0u16; 36 * 18], FORMAT_ARGB4444).is_err());
        assert!(f.place_icon(14, 321, 1, &vec![0u16; 321], FORMAT_ARGB4444).is_err());
        assert!(f.allowed().is_empty());
    }

    #[test]
    fn padding_that_is_not_empty_stops_the_append() {
        let mut bytes = synthetic::image();
        bytes[synthetic::PROJECT_END + 8] = 0x55;
        let mut f = InterfaceFile::open_with(bytes, synthetic::profile()).unwrap();
        let e = f.place_icon(14, 36, 18, &vec![7u16; 36 * 18], FORMAT_ARGB4444).unwrap_err();
        assert!(e.to_string().contains("isn't empty padding"), "{}", e);
    }

    #[test]
    fn no_room_stops_the_append() {
        let mut p = synthetic::profile();
        p.padding_end = synthetic::PROJECT_END + 100;
        let mut f = InterfaceFile::open_with(synthetic::image(), p).unwrap();
        let e = f.place_icon(14, 36, 18, &vec![7u16; 36 * 18], FORMAT_ARGB4444).unwrap_err();
        assert!(e.to_string().contains("No room"), "{}", e);
        assert_eq!(f.project_end(), synthetic::PROJECT_END);
    }

    #[test]
    fn appended_art_is_aligned_to_four_bytes() {
        let mut f = open();
        let a = f.place_icon(21, 13, 13, &vec![1u16; 169], FORMAT_ARGB4444).unwrap();
        assert_eq!(a % 4, 0);
        assert_eq!(f.project_end(), a + 338);
        let b = f.place_icon(30, 11, 17, &vec![2u16; 187], FORMAT_ARGB4444).unwrap();
        // 338 bytes end at a + 338, which is not a multiple of four, so the next art starts two bytes later
        assert_eq!(b, a + 340);
        assert_eq!(b % 4, 0);
        f.validate().unwrap();
    }

    #[test]
    fn a_base_pinned_by_sha_and_crc_opens_and_becomes_the_reference() {
        use crate::hash::{crc32_screen, sha256_hex};
        let mut f0 = open();
        f0.place_icon(100, 8, 8, &vec![5u16; 64], FORMAT_ARGB4444).unwrap();
        let base: Vec<u8> = f0.bytes().to_vec();
        let sha = sha256_hex(&base);
        let crc = crc32_screen(&base);
        // an anchor that the base does not satisfy is not asked for: the base is pinned by its hashes instead
        let mut p = synthetic::profile();
        p.anchor = Some((14, [0u8; 12]));
        let mut g = InterfaceFile::open_on_base_with(base.clone(), p, &sha, crc).expect("the pinned base opens");
        assert_eq!(g.stock(), &base[..]);
        assert_eq!(g.project_end(), synthetic::PROJECT_END + 128);
        assert_eq!(g.stock_project_end(), synthetic::PROJECT_END + 128);
        assert_eq!(g.stock_icon(100, 0).unwrap().size, 128, "the base, not the original, is the reference");
        // lower case hex is the same hash
        assert!(InterfaceFile::open_on_base_with(base.clone(), synthetic::profile(), &sha.to_lowercase(), crc).is_ok());
        // a change on top of the base is checked against the base
        let at = g.place_icon(21, 13, 13, &vec![1u16; 169], FORMAT_ARGB4444).unwrap();
        assert_eq!(at, synthetic::PROJECT_END + 128);
        g.validate().unwrap();
        assert_eq!(&g.bytes()[synthetic::PROJECT_END..synthetic::PROJECT_END + 128], &base[synthetic::PROJECT_END..synthetic::PROJECT_END + 128]);
    }

    #[test]
    fn a_base_with_another_sha_crc_or_size_is_refused() {
        use crate::hash::{crc32_screen, sha256_hex};
        let base = synthetic::image();
        let sha = sha256_hex(&base);
        let crc = crc32_screen(&base);
        assert!(InterfaceFile::open_on_base_with(base.clone(), synthetic::profile(), &sha, crc).is_ok());
        let wrong_sha = "0".repeat(64);
        assert!(matches!(InterfaceFile::open_on_base_with(base.clone(), synthetic::profile(), &wrong_sha, crc), Err(Failure::NotStock(_))));
        assert!(matches!(InterfaceFile::open_on_base_with(base.clone(), synthetic::profile(), &sha, crc ^ 1), Err(Failure::NotStock(_))));
        // text that is not a SHA-256 at all
        assert!(matches!(InterfaceFile::open_on_base_with(base.clone(), synthetic::profile(), "abc", crc), Err(Failure::Refused(_))));
        assert!(matches!(InterfaceFile::open_on_base_with(base.clone(), synthetic::profile(), &"g".repeat(64), crc), Err(Failure::Refused(_))));
        // a file of another size cannot have the pinned hash
        let short = base[..base.len() - 1].to_vec();
        assert!(InterfaceFile::open_on_base_with(short, synthetic::profile(), &sha, crc).is_err());
        // a damaged file
        let mut damaged = base.clone();
        damaged[0x3000] ^= 1;
        assert!(InterfaceFile::open_on_base_with(damaged, synthetic::profile(), &sha, crc).is_err());
    }

    #[test]
    fn the_status_bar_patch_on_a_base_keeps_everything_else_of_the_base() {
        use crate::hash::{crc32_screen, sha256_hex};
        use crate::statusbar::{apply, gate};
        let mut f0 = open();
        f0.place_icon(100, 8, 8, &vec![5u16; 64], FORMAT_ARGB4444).unwrap();
        let base: Vec<u8> = f0.bytes().to_vec();
        let mut f = InterfaceFile::open_on_base_with(base.clone(), synthetic::profile(), &sha256_hex(&base), crc32_screen(&base)).unwrap();
        let other = f.icon(100, 0).unwrap();
        let rep = apply(&mut f, &synthetic::sprites()).unwrap();
        assert_eq!(rep.applied.len(), 35);
        assert_eq!(rep.data_bytes, 26_606);
        assert_eq!(rep.project_end_before, synthetic::PROJECT_END + 128);
        assert_eq!(rep.project_end_after, 0x1688A);
        assert_eq!(rep.applied[0].address, synthetic::PROJECT_END + 128);
        let g = gate(&f);
        assert!(g.ok, "{:#?}", g.lines);
        f.validate().unwrap();
        assert_eq!(f.icon(100, 0).unwrap(), other, "an icon that is not a status bar icon keeps what the base gave it");
        assert_eq!(f.icon(100, 1).unwrap(), other);
        assert_eq!(&f.bytes()[synthetic::PROJECT_END..synthetic::PROJECT_END + 128], &base[synthetic::PROJECT_END..synthetic::PROJECT_END + 128], "the art of the base is where it was");
        for s in synthetic::sprites().iter() {
            for bank in 0..2usize {
                assert_eq!(f.pixels(s.id, bank).unwrap(), s.pixels, "icon {} bank {}", s.id, bank);
            }
        }
        let kinds: Vec<Kind> = f.changes().iter().map(|c| c.kind).collect();
        assert!(!kinds.contains(&Kind::Record));
    }

    #[test]
    fn the_gate_on_a_base_notices_a_change_of_a_record_of_the_base() {
        use crate::hash::{crc32_screen, sha256_hex};
        use crate::statusbar::{apply, gate};
        let mut f0 = open();
        f0.place_icon(100, 8, 8, &vec![5u16; 64], FORMAT_ARGB4444).unwrap();
        let base: Vec<u8> = f0.bytes().to_vec();
        let mut f = InterfaceFile::open_on_base_with(base.clone(), synthetic::profile(), &sha256_hex(&base), crc32_screen(&base)).unwrap();
        apply(&mut f, &synthetic::sprites()).unwrap();
        assert!(gate(&f).ok);
        let rec = f.display_records(5).unwrap()[2].offset;
        f.xor_byte(rec, 0xFF);
        let g = gate(&f);
        assert!(!g.ok);
        assert!(g.lines.iter().any(|l| l.starts_with("FAIL")));
    }

    #[test]
    fn summary_lists_every_kind() {
        let mut f = open();
        f.place_icon(14, 36, 18, &vec![9u16; 36 * 18], FORMAT_ARGB4444).unwrap();
        let s = f.summary_lines();
        assert_eq!(s.len(), 6);
        assert!(s[0].starts_with("Descriptor"));
        assert!(s[5].contains("changed 0 bytes"));
    }

    #[test]
    fn crc16_modbus_of_the_standard_check_string() {
        assert_eq!(crc16_modbus(b"123456789"), 0x4B37);
    }

    #[test]
    fn the_wallpaper_container_has_the_slot_layout() {
        let px = vec![0x1234u16; 320 * 480];
        let c = InterfaceFile::wallpaper_container(&px).unwrap();
        assert_eq!(c.len(), 307_211);
        assert_eq!(&c[0..4], &(307_200u32).to_le_bytes());
        assert_eq!((rd16(&c, 4), rd16(&c, 6), c[8]), (320, 480, 0));
        assert_eq!(rd16(&c, 11), 0x1234);
        assert!(InterfaceFile::wallpaper_container(&px[1..]).is_err());
    }

    #[test]
    fn a_background_is_appended_as_lt_and_the_entry_points_at_it() {
        let mut f = open();
        let px: Vec<u16> = (0..320 * 480).map(|i| ((i / 320) as u16) << 5).collect();
        let (start, lt) = f.set_background(3, &px).unwrap();
        let b = f.background(3).unwrap();
        assert_eq!((b.address, b.width, b.height, b.format), (start, 320, 480, FORMAT_LT));
        assert_eq!(b.size % 2, 0);
        assert_eq!(&f.background_bytes(3).unwrap()[..lt.len()], &lt[..]);
        assert_eq!(crate::lt::decode(&lt).unwrap().pixels, px);
        f.validate().unwrap();
        assert!(f.set_background(30, &px).is_err());
    }

    #[test]
    fn indicators_move_and_reorder_without_changing_the_record_count() {
        let mut f = open();
        // give icons 450..456 art so the battery range can move there
        for i in 450..457usize {
            f.place_icon(i, 36, 18, &vec![0xF000u16; 36 * 18], FORMAT_ARGB4444).unwrap();
        }
        f.set_indicator(1, 14, 270, 12, 450).unwrap();
        let ind = f.indicators(1).unwrap();
        let batt = ind.iter().find(|i| i.id == 8).unwrap();
        assert_eq!((batt.x, batt.y, batt.first, batt.last), (270, 12, 450, 456));
        assert!(f.set_indicator(1, 14, 0, 0, 450).is_err());
        assert!(f.set_indicator(1, 450, 0, 0, 100).is_err());
        let n = f.display_records(1).unwrap().len();
        f.move_indicator_to_front(1, 450).unwrap();
        let recs = f.display_records(1).unwrap();
        assert_eq!(recs.len(), n);
        assert_eq!(recs[0].rtype, 3);
        assert_eq!(rd16(f.bytes(), recs[0].offset + 6), 450);
        f.validate().unwrap();
    }

}
