//! A small SYNTHETIC screen image for tests. It is NOT firmware: it only has the same structure as the real interface file
//! (header words, page table, records, a 569 icon table with two banks, a project end and zero padding), so that the patcher and
//! its checks can be tested without the 127 MB original.

use crate::interface::{Profile, PAGE_COUNT};
use crate::lt::tiny_lt;
use crate::statusbar::{Sprite, STATUS_ICON_IDS};

pub const LEN: usize = 0x40000;
pub const PROJECT_END: usize = 0x10000;
pub const PADDING_END: usize = 0x3F000;
pub const PAGE_TABLE: usize = 0x200;
pub const BG_TABLE: usize = 0x400;
pub const ICON_TABLE: usize = 0x600;
pub const ICON_COUNT: usize = 569;
pub const RECORDS: usize = 0x4000;
pub const ART: usize = 0x8000;
pub const BG_DATA: usize = 0x7800;
pub const TOUCH: usize = 0x7000;

/// The size of the status bar icons, as the survey of the real image found them.
pub fn status_icon_size(id: usize) -> Option<(usize, usize)> {
    match id {
        1..=4 => Some((25, 22)),
        5..=13 => Some((21, 20)),
        14..=20 => Some((36, 18)),
        21 => Some((13, 13)),
        30..=43 => Some((11, 17)),
        _ => None,
    }
}

/// The pages that have a status bar in the real image.
pub fn status_pages() -> Vec<usize> {
    let mut v: Vec<usize> = (1..=5usize).collect();
    v.extend(8..=23usize);
    v
}

pub fn profile() -> Profile {
    Profile {
        name: "synthetic test image",
        stock_sha256: None,
        stock_size: LEN,
        icon_table: Some(ICON_TABLE),
        icon_count: Some(ICON_COUNT),
        art_range: ART..PROJECT_END,
        project_size_offset: 0x174,
        padding_end: PADDING_END,
        anchor: None,
    }
}

fn w16(b: &mut Vec<u8>, o: usize, v: usize) {
    b[o] = (v & 0xFF) as u8;
    b[o + 1] = ((v >> 8) & 0xFF) as u8;
}

fn w32(b: &mut Vec<u8>, o: usize, v: usize) {
    w16(b, o, v & 0xFFFF);
    w16(b, o + 2, (v >> 16) & 0xFFFF);
}

fn words(v: &[usize]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    for x in v.iter() {
        out.push((*x & 0xFF) as u8);
        out.push(((*x >> 8) & 0xFF) as u8);
    }
    out
}

fn record(rtype: usize, payload: &[u8]) -> Vec<u8> {
    let mut r: Vec<u8> = vec![(rtype & 0xFF) as u8, ((rtype >> 8) & 0xFF) as u8, 0, 0, payload.len() as u8];
    r.extend_from_slice(payload);
    r
}

/// The records of a page that has a status bar: the clock, seven indicators and the battery digits.
fn status_records() -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    // clock: x, y, first icon, last icon, glyph count
    let mut clock = words(&[12, 10, 30, 43]);
    clock.push(5);
    out.extend(record(6, &clock));
    let inds: [(usize, usize, usize, usize, usize); 7] =
        [(1, 84, 10, 7, 8), (2, 109, 10, 9, 13), (3, 135, 10, 5, 6), (4, 160, 10, 3, 4), (5, 186, 10, 1, 2), (7, 256, 14, 21, 0xFFFF), (8, 277, 11, 14, 20)];
    for (id, x, y, first, last) in inds.iter() {
        let count_minus_one = if *last == 0xFFFF { 0 } else { *last - *first };
        out.extend(record(3, &words(&[*id, *x, *y, *first, *last, 0, count_minus_one])));
    }
    // battery digits: variable, flags, right edge, y, digit count, two unknown bytes, first icon, last icon
    let mut digits: Vec<u8> = Vec::new();
    digits.extend(words(&[6]));
    digits.push(0);
    digits.extend(words(&[253, 12]));
    digits.push(3);
    digits.extend(words(&[0, 30, 39]));
    out.extend(record(4, &digits));
    out
}

/// The synthetic image.
pub fn image() -> Vec<u8> {
    let mut b: Vec<u8> = vec![0u8; LEN];
    w32(&mut b, 2 * 4, PAGE_TABLE);
    w32(&mut b, 8 * 4, BG_TABLE);
    w32(&mut b, 9 * 4, PAGE_COUNT);
    w32(&mut b, 12 * 4, ICON_TABLE);
    w32(&mut b, 13 * 4, ICON_COUNT);
    w32(&mut b, 0x174, PROJECT_END);
    // the status bar icons with their art, one after the other in the art area
    let mut data = ART;
    for id in STATUS_ICON_IDS.iter() {
        let (w, h) = status_icon_size(*id).expect("status icon");
        let size = w * h * 2;
        data = (data + 3) & !3usize;
        for bank in 0..2usize {
            let o = ICON_TABLE + (bank * ICON_COUNT + *id) * 12;
            w32(&mut b, o, data);
            w16(&mut b, o + 4, w);
            w16(&mut b, o + 6, h);
            w32(&mut b, o + 8, size | (2usize << 24));
        }
        for i in 0..w * h {
            w16(&mut b, data + 2 * i, (*id * 257 + i) & 0xFFFF);
        }
        data += size;
    }
    // page records
    let status = status_pages();
    let recs = status_records();
    let mut cursor = RECORDS;
    for page in 0..PAGE_COUNT {
        let e = PAGE_TABLE + page * 12;
        let len = if status.contains(&page) { recs.len() } else { 0 };
        if len > 0 {
            b[cursor..cursor + len].copy_from_slice(&recs);
        }
        w32(&mut b, e, cursor);
        w16(&mut b, e + 4, len);
        w32(&mut b, e + 6, TOUCH);
        w16(&mut b, e + 10, 0);
        cursor += len;
    }
    // backgrounds: page 1 has a tiny LT picture, the others are empty
    let lt = tiny_lt();
    b[BG_DATA..BG_DATA + lt.len()].copy_from_slice(&lt);
    for page in 0..PAGE_COUNT {
        let o = BG_TABLE + page * 12;
        if page == 1 {
            w32(&mut b, o, BG_DATA);
            w16(&mut b, o + 4, 8);
            w16(&mut b, o + 6, 4);
            w32(&mut b, o + 8, lt.len() | (3usize << 24));
        }
    }
    b
}

/// A full set of new sprites for the 35 status bar icons, with the stock sizes and a recognisable pattern.
pub fn sprites() -> Vec<Sprite> {
    let mut v: Vec<Sprite> = Vec::new();
    for id in STATUS_ICON_IDS.iter() {
        let (w, h) = status_icon_size(*id).expect("status icon");
        let pixels: Vec<u16> = (0..w * h).map(|i| ((*id * 31 + i * 7) & 0xFFFF) as u16).collect();
        v.push(Sprite { id: *id, width: w, height: h, pixels });
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_fits_in_the_image() {
        assert!(ICON_TABLE + 2 * ICON_COUNT * 12 < RECORDS);
        assert!(RECORDS + 21 * 166 < TOUCH);
        assert!(TOUCH < BG_DATA);
        assert!(BG_DATA + tiny_lt().len() < ART);
        assert!(ART < PROJECT_END && PROJECT_END < PADDING_END && PADDING_END < LEN);
    }

    #[test]
    fn there_are_35_status_icons_and_21_status_pages() {
        assert_eq!(STATUS_ICON_IDS.len(), 35);
        assert_eq!(status_pages().len(), 21);
        let total: usize = STATUS_ICON_IDS.iter().map(|i| status_icon_size(*i).map(|(w, h)| w * h * 2).unwrap_or(0)).sum();
        assert_eq!(total, 26_606);
        assert_eq!(status_records().len(), 166);
    }

    #[test]
    fn the_original_icon_art_ends_inside_the_project() {
        let b = image();
        let mut data = ART;
        for id in STATUS_ICON_IDS.iter() {
            let (w, h) = status_icon_size(*id).unwrap();
            data = ((data + 3) & !3usize) + w * h * 2;
        }
        assert_eq!(data, 0xE80A);
        assert!(data < PROJECT_END);
        assert!(b[PROJECT_END..PADDING_END].iter().all(|&x| x == 0));
    }
}
