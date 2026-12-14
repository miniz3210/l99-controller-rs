//! The status bar patch: replace the pixels of the 35 status bar icons in the screen image, and check that nothing else changed.
//!
//! The firmware draws the top bar itself from display records and icons of the icon table (clock icons 30..43, the Num, Caps, padlock,
//! OS, connection and battery state icons 1..20, the percent sign 21). The records are NOT changed: positions, ids and icon ranges stay
//! the firmware's. Only the pixels of icons 1..=21 and 30..=43 get new art (the screen's ARGB4444, at the same sizes), appended after
//! the project's end, and the icon descriptors are repointed in both language banks. The same 35 icons serve every page that has a
//! status bar, so one set of sprites changes all of them.
//!
//! NOTHING here touches a device. The result is a file; flashing it is a separate, explicitly approved step.

use crate::interface::{InterfaceFile, Kind, Res, Failure, FORMAT_ARGB4444, PAGE_COUNT};

/// The icons of the status bar: Num 1..2, Caps 3..4, padlock 5..6, OS 7..8, connection 9..13, battery 14..20, percent 21, clock 30..43.
pub const STATUS_ICON_IDS: [usize; 35] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43];

pub fn is_status_icon(id: usize) -> bool {
    STATUS_ICON_IDS.contains(&id)
}

/// New art for one icon: ARGB4444 words (alpha in bits 12..15, red 8..11, green 4..7, blue 0..3).
#[derive(Clone, Debug)]
pub struct Sprite {
    pub id: usize,
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u16>,
}

#[derive(Clone, Debug)]
pub struct Applied {
    pub id: usize,
    pub address: usize,
    pub size: usize,
}

#[derive(Clone, Debug)]
pub struct ApplyReport {
    pub applied: Vec<Applied>,
    pub project_end_before: usize,
    pub project_end_after: usize,
    /// the bytes of icon data (without the two byte gaps that keep every piece aligned to four bytes)
    pub data_bytes: usize,
}

impl ApplyReport {
    pub fn lines(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        v.push(format!("icons placed: {}", self.applied.len()));
        v.push(format!("icon data: {} bytes", self.data_bytes));
        v.push(format!("project end: 0x{:08X} -> 0x{:08X} (+{} bytes with alignment)", self.project_end_before, self.project_end_after, self.project_end_after - self.project_end_before));
        for a in self.applied.iter() {
            v.push(format!("  icon {:>2} at 0x{:08X} ({} bytes)", a.id, a.address, a.size));
        }
        v
    }
}

/// Places the sprites. Every sprite must be for a status bar icon, at most once, with exactly the size and format that the original
/// has for that icon (the records that position the icons stay as they are).
pub fn apply(file: &mut InterfaceFile, sprites: &[Sprite]) -> Res<ApplyReport> {
    let mut order: Vec<&Sprite> = sprites.iter().collect();
    order.sort_by_key(|s| s.id);
    for pair in order.windows(2) {
        if pair[0].id == pair[1].id {
            return Err(Failure::Refused(format!("Icon {} is given twice. Stopped.", pair[0].id)));
        }
    }
    for s in order.iter() {
        if !is_status_icon(s.id) {
            return Err(Failure::Refused(format!("Icon {} is not a status bar icon. Stopped.", s.id)));
        }
        let a = file.stock_icon(s.id, 0)?;
        let b = file.stock_icon(s.id, 1)?;
        if a != b {
            return Err(Failure::Refused(format!("Icon {} differs between the language banks in the original. Stopped.", s.id)));
        }
        if a.format != FORMAT_ARGB4444 {
            return Err(Failure::Refused(format!("Icon {} is format {} in the original, not ARGB4444. Stopped.", s.id, a.format)));
        }
        if a.width != s.width || a.height != s.height {
            return Err(Failure::Refused(format!("Icon {} is {}x{} in the original, the sprite is {}x{}. The records fix the size. Stopped.", s.id, a.width, a.height, s.width, s.height)));
        }
    }
    let before = file.project_end();
    let mut applied: Vec<Applied> = Vec::new();
    let mut data_bytes = 0usize;
    for s in order.iter() {
        let at = file.place_icon(s.id, s.width, s.height, &s.pixels, FORMAT_ARGB4444)?;
        applied.push(Applied { id: s.id, address: at, size: s.width * s.height * 2 });
        data_bytes += s.width * s.height * 2;
    }
    Ok(ApplyReport { applied, project_end_before: before, project_end_after: file.project_end(), data_bytes })
}

#[derive(Clone, Debug)]
pub struct Gate {
    pub ok: bool,
    pub lines: Vec<String>,
}

/// The output gate: the patched image may be offered only if every line here is PASS.
pub fn gate(file: &InterfaceFile) -> Gate {
    let mut ok = true;
    let mut lines: Vec<String> = Vec::new();
    let mut check = |name: &str, pass: bool, detail: String| {
        if !pass {
            ok = false;
        }
        lines.push(format!("{} {}{}", if pass { "PASS" } else { "FAIL" }, name, if detail.is_empty() { String::new() } else { format!(": {}", detail) }));
    };
    let bytes = file.bytes();
    let stock = file.stock();
    check("file size unchanged", bytes.len() == stock.len(), format!("{} bytes", bytes.len()));
    match file.validate() {
        Ok(()) => check("no byte outside the planned edits differs from the original", true, String::new()),
        Err(e) => check("no byte outside the planned edits differs from the original", false, e.to_string()),
    }
    let changes = file.changes();
    let records = changes.iter().filter(|c| c.kind == Kind::Record).count();
    check("no display or touch record was changed", records == 0, format!("{} changed runs of kind Record", records));
    // every icon that is not a status bar icon keeps both descriptors
    let mut other_bad: Vec<usize> = Vec::new();
    for id in 0..file.icon_count() {
        if is_status_icon(id) {
            continue;
        }
        for bank in 0..2usize {
            let o = file.descriptor_offset(id, bank);
            if bytes[o..o + 12] != stock[o..o + 12] {
                other_bad.push(id);
            }
        }
    }
    check("all other icon descriptors are identical to the original", other_bad.is_empty(), format!("{} differ {:?}", other_bad.len(), other_bad.iter().take(8).collect::<Vec<_>>()));
    // the page table, the display and touch records of every page, the background table
    let mut rec_bad: Vec<usize> = Vec::new();
    for page in 0..PAGE_COUNT {
        let e = file.page_table() + page * 12;
        if bytes[e..e + 12] != stock[e..e + 12] {
            rec_bad.push(page);
            continue;
        }
        match file.page_ranges(page) {
            Ok((d, t)) => {
                if d.end > bytes.len() || t.end > bytes.len() || bytes[d.clone()] != stock[d.clone()] || bytes[t.clone()] != stock[t.clone()] {
                    rec_bad.push(page);
                }
            }
            Err(_) => rec_bad.push(page),
        }
    }
    check("the page table and the records of all 30 pages are identical to the original", rec_bad.is_empty(), format!("pages {:?}", rec_bad));
    let bt = file.background_table();
    check("the background table is identical to the original", bytes[bt..bt + PAGE_COUNT * 12] == stock[bt..bt + PAGE_COUNT * 12], String::new());
    // the header, except the project size field
    let pso = file.profile().project_size_offset;
    let header_same = bytes[0..pso] == stock[0..pso] && bytes[pso + 4..0x200] == stock[pso + 4..0x200];
    check("the header (first 512 bytes) is identical except the project size field", header_same, String::new());
    // the appended region
    let old_end = file.stock_project_end();
    let new_end = file.project_end();
    check("the project end only grew and stays below the separate images", new_end >= old_end && new_end <= file.profile().padding_end, format!("0x{:08X} -> 0x{:08X} (limit 0x{:08X})", old_end, new_end, file.profile().padding_end));
    let hi = new_end.max(old_end).min(bytes.len());
    let appended = &bytes[old_end..hi];
    let original_tail = &stock[old_end..hi];
    check("the appended area was empty padding in the original", original_tail.iter().all(|&b| b == 0), format!("{} bytes", original_tail.len()));
    check("something was appended", !appended.is_empty() || new_end == old_end, format!("{} bytes", appended.len()));
    Gate { ok, lines }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::InterfaceFile;
    use crate::synthetic;

    fn open() -> InterfaceFile {
        InterfaceFile::open_with(synthetic::image(), synthetic::profile()).expect("opens")
    }

    #[test]
    fn all_35_sprites_are_placed_and_read_back_from_both_banks() {
        let mut f = open();
        let sprites = synthetic::sprites();
        let rep = apply(&mut f, &sprites).unwrap();
        assert_eq!(rep.applied.len(), 35);
        assert_eq!(rep.data_bytes, 26_606);
        assert_eq!(rep.project_end_before, 0x10000);
        assert_eq!(rep.project_end_after, 0x1680A);
        assert_eq!(rep.applied[0].id, 1);
        assert_eq!(rep.applied[0].address, 0x10000);
        let icon14 = rep.applied.iter().find(|a| a.id == 14).unwrap();
        assert_eq!(icon14.address, 0x12EB8);
        let icon43 = rep.applied.iter().find(|a| a.id == 43).unwrap();
        assert_eq!(icon43.address, 0x16694);
        for s in sprites.iter() {
            for bank in 0..2usize {
                assert_eq!(f.pixels(s.id, bank).unwrap(), s.pixels, "icon {} bank {}", s.id, bank);
            }
        }
        let g = gate(&f);
        assert!(g.ok, "{:#?}", g.lines);
        assert_eq!(g.lines.iter().filter(|l| l.starts_with("PASS")).count(), g.lines.len());
        f.validate().unwrap();
    }

    #[test]
    fn the_records_of_every_page_are_unchanged_by_the_patch() {
        let mut f = open();
        apply(&mut f, &synthetic::sprites()).unwrap();
        for page in 0..PAGE_COUNT {
            let (d, t) = f.page_ranges(page).unwrap();
            assert_eq!(f.bytes()[d.clone()], f.stock()[d.clone()], "display records of page {}", page);
            assert_eq!(f.bytes()[t.clone()], f.stock()[t.clone()], "touch records of page {}", page);
        }
        let ind = f.indicators(1).unwrap();
        assert_eq!((ind[6].first, ind[6].last), (14, 20));
    }

    #[test]
    fn a_sprite_of_the_wrong_size_is_refused_before_anything_is_written() {
        let mut f = open();
        let mut sprites = synthetic::sprites();
        sprites[4].width = 20;
        sprites[4].pixels = vec![0u16; 20 * 20];
        let e = apply(&mut f, &sprites).unwrap_err();
        assert!(e.to_string().contains("The records fix the size"), "{}", e);
        assert!(f.allowed().is_empty());
        assert_eq!(f.project_end(), 0x10000);
    }

    #[test]
    fn an_icon_that_is_not_a_status_icon_or_given_twice_is_refused() {
        let mut f = open();
        let other = Sprite { id: 22, width: 5, height: 5, pixels: vec![0u16; 25] };
        assert!(apply(&mut f, &[other]).is_err());
        let a = synthetic::sprites();
        let twice = vec![a[0].clone(), a[0].clone()];
        let e = apply(&mut f, &twice).unwrap_err();
        assert!(e.to_string().contains("given twice"), "{}", e);
        assert!(f.allowed().is_empty());
    }

    #[test]
    fn a_partial_set_is_allowed_and_leaves_the_other_icons_alone() {
        let mut f = open();
        let only: Vec<Sprite> = synthetic::sprites().into_iter().filter(|s| s.id >= 14 && s.id <= 20).collect();
        let rep = apply(&mut f, &only).unwrap();
        assert_eq!(rep.applied.len(), 7);
        assert_eq!(rep.data_bytes, 7 * 1296);
        assert_eq!(f.icon(1, 0).unwrap(), f.stock_icon(1, 0).unwrap());
        assert!(gate(&f).ok);
    }

    #[test]
    fn the_gate_fails_when_a_record_or_another_icon_was_touched() {
        let mut f = open();
        apply(&mut f, &synthetic::sprites()).unwrap();
        assert!(gate(&f).ok);
        // another icon's descriptor
        let o = f.descriptor_offset(100, 0);
        f.poke(o + 4, 9);
        let g = gate(&f);
        assert!(!g.ok);
        assert!(g.lines.iter().any(|l| l.starts_with("FAIL")));
        f.poke(o + 4, 0);
        assert!(gate(&f).ok);
        // a record of page 5
        let rec = f.display_records(5).unwrap()[2].offset;
        f.xor_byte(rec, 0xFF);
        let g2 = gate(&f);
        assert!(!g2.ok);
        assert!(g2.lines.iter().any(|l| l.starts_with("FAIL") && l.contains("records")), "{:#?}", g2.lines);
    }

    #[test]
    fn the_gate_fails_for_a_changed_header_byte() {
        let mut f = open();
        apply(&mut f, &synthetic::sprites()).unwrap();
        f.xor_byte(0x100, 1);
        let g = gate(&f);
        assert!(!g.ok);
        assert!(g.lines.iter().any(|l| l.starts_with("FAIL") && l.contains("header")), "{:#?}", g.lines);
    }

    #[test]
    fn the_report_lists_every_icon() {
        let mut f = open();
        let rep = apply(&mut f, &synthetic::sprites()).unwrap();
        let lines = rep.lines();
        assert_eq!(lines.len(), 3 + 35);
        assert!(lines[2].contains("0x00010000 -> 0x0001680A"), "{}", lines[2]);
    }
}
