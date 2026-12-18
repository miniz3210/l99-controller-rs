//! Flash 2 edits on a pinned base image, made AFTER the status bar patch (`statusbar::apply`):
//!
//! 1. OPAQUE STATUS BAR FOR THE HOME FAMILY (pages 1, 2, 3). On these pages each status bar widget wipes the patch behind it with the
//!    Background the user picked in Screen customisations (owner observation 2026-12-15: changing the Background changes the colour of the
//!    Main status bar; gregbrunk FINDINGS say the same for Home). The 35 shared sprites have transparent pixels, so that Background shows
//!    through. Here the Home family gets its OWN copies of the 35 sprites in empty icon slots, composited over the page's full-screen
//!    picture (icon 371 on page 1, 369 on pages 2 and 3), opaque RGB565, and only the status bar records of pages 1, 2 and 3 are pointed
//!    at them. Every other page keeps the shared transparent sprites. Nothing is guessed about the firmware's compositing: an opaque
//!    sprite covers its whole patch.
//!    The clock and the battery percent share the digit icons 30..39 at different heights and at varying x, so their copies are drawn
//!    over one colour per row; the build refuses unless the picture is (nearly) uniform along each row under every place a digit can sit
//!    (at most one step of RGB565 per channel), and the report says how big the largest difference was.
//! 2. PROBE RECORDS HIDDEN. The two probe touch records of page 22 (codes 0x41 and 0x2F, in the status bar strip; they produce no output)
//!    get the rectangle 0,0,0,0, the same way the Width layout hides its unused buttons. Record count and lengths stay the same.
//!
//! Record words are changed only through `InterfaceFile::set_record_u16`, which checks the old value. NOTHING here touches a device.

use crate::interface::{rd16, Failure, InterfaceFile, Kind, Res, FORMAT_ARGB4444, FORMAT_RGB565, PAGE_COUNT};
use crate::statusbar::{is_status_icon, Gate, STATUS_ICON_IDS};

/// The Home family pages and the full-screen picture each one draws first.
pub const HOME_PAGES: [(usize, usize); 3] = [(1, 371), (2, 369), (3, 369)];
/// The page that holds the probe records.
pub const PROBE_PAGE: usize = 22;
/// The probe records as they are in the flashed image: code and rectangle x1, y1, x2, y2.
pub const PROBES: [(usize, [usize; 4]); 2] = [(0x41, [164, 4, 235, 37]), (0x2F, [244, 4, 315, 37])];
/// Largest allowed difference, per RGB565 channel step, between the row colour used for a digit copy and any picture pixel it stands for.
pub const ROW_TOLERANCE: usize = 1;

/// The empty slot that holds the Home family copy of a status bar icon. Ranges stay contiguous (an indicator names first..last).
pub fn slot_for(id: usize) -> Option<usize> {
    match id {
        1..=6 => Some(457 + id),   // Num, Caps, padlock pairs -> 458..463
        7 | 8 => Some(439 + id),   // OS pair -> 446, 447
        9..=13 => Some(432 + id),  // connection -> 441..445
        14..=20 => Some(436 + id), // battery -> 450..456
        21 => Some(448),           // percent sign
        30..=43 => Some(451 + id), // digits and colon frames -> 481..494
        _ => None,
    }
}

fn refused<T>(s: String) -> Res<T> {
    Err(Failure::Refused(s))
}

fn split565(v: u16) -> (usize, usize, usize) {
    (((v >> 11) & 31) as usize, ((v >> 5) & 63) as usize, (v & 31) as usize)
}

/// Difference of two RGB565 colours: the largest per-channel step difference.
pub fn delta565(a: u16, b: u16) -> usize {
    let (r1, g1, b1) = split565(a);
    let (r2, g2, b2) = split565(b);
    r1.abs_diff(r2).max(g1.abs_diff(g2)).max(b1.abs_diff(b2))
}

/// One ARGB4444 pixel over one RGB565 pixel, result RGB565 (rounded).
pub fn over(src: u16, bg: u16) -> u16 {
    let a = ((src >> 12) & 15) as u32;
    let s = [((src >> 8) & 15) as u32 * 17, ((src >> 4) & 15) as u32 * 17, (src & 15) as u32 * 17];
    let (br, bgc, bb) = split565(bg);
    let b = [(br as u32 * 255 + 15) / 31, (bgc as u32 * 255 + 31) / 63, (bb as u32 * 255 + 15) / 31];
    let mut o = [0u32; 3];
    for k in 0..3 {
        o[k] = (s[k] * a + b[k] * (15 - a) + 7) / 15;
    }
    let r5 = (o[0] * 31 + 127) / 255;
    let g6 = (o[1] * 63 + 127) / 255;
    let b5 = (o[2] * 31 + 127) / 255;
    ((r5 << 11) | (g6 << 5) | b5) as u16
}

struct Picture {
    width: usize,
    height: usize,
    px: Vec<u16>,
}

impl Picture {
    fn at(&self, x: usize, y: usize) -> Res<u16> {
        if x >= self.width || y >= self.height {
            return refused(format!("({}, {}) is outside the {}x{} picture. Stopped.", x, y, self.width, self.height));
        }
        Ok(self.px[y * self.width + x])
    }
}

/// Where a digit can sit: a band of the picture of one page.
struct Span {
    pic: usize,
    x0: usize,
    x1: usize,
    y: usize,
    clock: bool,
}

/// The status bar records of one Home family page that point at the shared icons.
struct PageUse {
    page: usize,
    /// payload offset, first, last, single
    indicators: Vec<(usize, usize, usize, bool, usize, usize)>,
    clock: (usize, usize, usize, usize),
    digits: (usize, usize, usize, usize),
}

fn page_use(file: &InterfaceFile, page: usize) -> Res<PageUse> {
    let b = file.bytes();
    let mut indicators: Vec<(usize, usize, usize, bool, usize, usize)> = Vec::new();
    for i in file.indicators(page)?.iter() {
        if is_status_icon(i.first) {
            if !is_status_icon(i.last) {
                return refused(format!("Page {} indicator at 0x{:08X} runs from status icon {} to {}. Stopped.", page, i.offset, i.first, i.last));
            }
            let single = rd16(b, i.offset + 8) == 0xFFFF;
            indicators.push((i.offset, i.first, i.last, single, i.x, i.y));
        }
    }
    if indicators.len() != 7 {
        return refused(format!("Page {} has {} status bar indicators, expected 7. Stopped.", page, indicators.len()));
    }
    let clocks: Vec<_> = file.clocks(page)?.into_iter().filter(|c| c.first == 30 && c.last == 43).collect();
    if clocks.len() != 1 {
        return refused(format!("Page {} has {} status bar clocks (icons 30..43), expected 1. Stopped.", page, clocks.len()));
    }
    let digits: Vec<_> = file.digit_widgets(page)?.into_iter().filter(|d| d.first == 30 && d.last == 39).collect();
    if digits.len() != 1 {
        return refused(format!("Page {} has {} battery percent numbers (icons 30..39), expected 1. Stopped.", page, digits.len()));
    }
    let c = &clocks[0];
    let d = &digits[0];
    let count = b[d.offset + 7] as usize;
    Ok(PageUse { page, indicators, clock: (c.offset, c.x, c.y, c.glyphs), digits: (d.offset, d.x, d.y, count) })
}

#[derive(Clone, Debug)]
pub struct Flash2Report {
    pub lines: Vec<String>,
    /// (status icon, slot) for every copy placed
    pub placed: Vec<(usize, usize)>,
    pub record_words: usize,
    pub max_row_delta: usize,
}

/// Checks that every target slot is empty in both banks and that no record word of any page names it.
pub fn check_slots(file: &InterfaceFile) -> Res<()> {
    let targets: Vec<usize> = STATUS_ICON_IDS.iter().map(|i| slot_for(*i).unwrap_or(0)).collect();
    for (k, s) in targets.iter().enumerate() {
        if *s == 0 {
            return refused(format!("Status icon {} has no slot. Stopped.", STATUS_ICON_IDS[k]));
        }
        for bank in 0..2usize {
            let ic = file.icon(*s, bank)?;
            if ic.width != 0 || ic.height != 0 || ic.size != 0 {
                return refused(format!("Slot {} (bank {}) is not empty: {}x{}, {} bytes. Stopped.", s, bank, ic.width, ic.height, ic.size));
            }
        }
    }
    let b = file.bytes();
    for page in 0..PAGE_COUNT {
        let (d, t) = file.page_ranges(page)?;
        for r in [d, t].iter() {
            let mut a = r.start;
            while a + 2 <= r.end {
                let w = rd16(b, a);
                if targets.contains(&w) {
                    return refused(format!("Page {} has the word {} at 0x{:08X}; slot {} may be in use. Stopped.", page, w, a, w));
                }
                a += 1;
            }
        }
    }
    Ok(())
}

/// The opaque copies, the record edits for pages 1, 2, 3 and the hidden probe records.
pub fn apply_flash2(file: &mut InterfaceFile) -> Res<Flash2Report> {
    let mut lines: Vec<String> = Vec::new();
    check_slots(file)?;
    lines.push("slots: 35 target slots are empty in both banks and named by no record".to_string());

    // ---- the pictures and where the shared icons are drawn
    let mut pics: Vec<Picture> = Vec::new();
    let mut uses: Vec<PageUse> = Vec::new();
    for (k, (page, pic)) in HOME_PAGES.iter().enumerate() {
        let a = file.icon(*pic, 0)?;
        let b = file.icon(*pic, 1)?;
        if a != b || a.format != FORMAT_RGB565 || a.width != 320 || a.height == 0 {
            return refused(format!("Page {}'s picture {} is not one 320-wide RGB565 icon in both banks ({}x{}, format {}). Stopped.", page, pic, a.width, a.height, a.format));
        }
        pics.push(Picture { width: a.width, height: a.height, px: file.pixels(*pic, 0)? });
        let u = page_use(file, *page)?;
        lines.push(format!("page {}: picture {} ({}x{}), 7 indicators, clock at ({}, {}), battery percent right edge {} at y {} with {} digits", page, pic, a.width, a.height, u.clock.1, u.clock.2, u.digits.1, u.digits.2, u.digits.3));
        let _ = k;
        uses.push(u);
    }

    // digit widths
    let mut dw = 0usize;
    let mut dh = 0usize;
    for id in 30..=43usize {
        let ic = file.icon(id, 0)?;
        dw = dw.max(ic.width);
        dh = dh.max(ic.height);
    }
    let mut spans: Vec<Span> = Vec::new();
    for (k, u) in uses.iter().enumerate() {
        let (_o, cx, cy, glyphs) = u.clock;
        spans.push(Span { pic: k, x0: cx, x1: (cx + glyphs * dw).min(320), y: cy, clock: true });
        let (_o2, rx, ry, n) = u.digits;
        spans.push(Span { pic: k, x0: rx.saturating_sub(n * dw), x1: (rx + 1).min(320), y: ry, clock: false });
    }

    // ---- the opaque copies
    let mut placed: Vec<(usize, usize)> = Vec::new();
    let mut max_delta = 0usize;
    for id in STATUS_ICON_IDS.iter() {
        let ic = file.icon(*id, 0)?;
        if ic.format != FORMAT_ARGB4444 {
            return refused(format!("Status icon {} is format {}, not ARGB4444. Stopped.", id, ic.format));
        }
        let (w, h) = (ic.width, ic.height);
        let spr = file.pixels(*id, 0)?;
        let mut bg = vec![0u16; w * h];
        if (30..=43).contains(id) {
            let first = &spans[0];
            for yy in 0..h {
                let reference = pics[first.pic].at(first.x0, first.y + yy)?;
                for s in spans.iter() {
                    if !s.clock && *id > 39 {
                        continue;
                    }
                    for x in s.x0..s.x1 {
                        let c = pics[s.pic].at(x, s.y + yy)?;
                        let d = delta565(c, reference);
                        max_delta = max_delta.max(d);
                        if d > ROW_TOLERANCE {
                            return refused(format!("Digit icon {}: the picture is not uniform along row {} (x {}, page {}: difference {} RGB565 steps, limit {}). Stopped.", id, s.y + yy, x, HOME_PAGES[s.pic].0, d, ROW_TOLERANCE));
                        }
                    }
                }
                for xx in 0..w {
                    bg[yy * w + xx] = reference;
                }
            }
        } else {
            let mut places: Vec<(usize, usize, usize)> = Vec::new();
            for (k, u) in uses.iter().enumerate() {
                for (_o, f, l, _s, x, y) in u.indicators.iter() {
                    if *id >= *f && *id <= *l {
                        places.push((k, *x, *y));
                    }
                }
            }
            if places.is_empty() {
                return refused(format!("Status icon {} is not drawn on pages 1, 2, 3. Stopped.", id));
            }
            let (p0, x0, y0) = places[0];
            for yy in 0..h {
                for xx in 0..w {
                    let c = pics[p0].at(x0 + xx, y0 + yy)?;
                    for (pk, px, py) in places.iter().skip(1) {
                        let c2 = pics[*pk].at(*px + xx, *py + yy)?;
                        if c2 != c {
                            return refused(format!("Status icon {}: the pictures differ under it (page {} vs page {} at +{},+{}). Stopped.", id, HOME_PAGES[p0].0, HOME_PAGES[*pk].0, xx, yy));
                        }
                    }
                    bg[yy * w + xx] = c;
                }
            }
        }
        let opaque: Vec<u16> = spr.iter().zip(bg.iter()).map(|(s, b)| over(*s, *b)).collect();
        let slot = slot_for(*id).unwrap_or(0);
        file.place_icon(slot, w, h, &opaque, FORMAT_RGB565)?;
        placed.push((*id, slot));
    }
    lines.push(format!("copies: 35 opaque RGB565 copies placed in slots 441..494; largest row difference under the digits: {} RGB565 step(s)", max_delta));

    // ---- the records of pages 1, 2, 3
    let mut words = 0usize;
    for u in uses.iter() {
        for (o, f, l, single, _x, _y) in u.indicators.iter() {
            let nf = slot_for(*f).unwrap_or(0);
            let nl = slot_for(*l).unwrap_or(0);
            if nl < nf || nl - nf != l - f {
                return refused(format!("The slots of icons {}..{} are not contiguous. Stopped.", f, l));
            }
            file.set_record_u16(u.page, o + 6, *f, nf)?;
            words += 1;
            if !*single {
                file.set_record_u16(u.page, o + 8, *l, nl)?;
                words += 1;
            }
        }
        let (co, _, _, _) = u.clock;
        file.set_record_u16(u.page, co + 4, 30, slot_for(30).unwrap_or(0))?;
        file.set_record_u16(u.page, co + 6, 43, slot_for(43).unwrap_or(0))?;
        let (dof, _, _, _) = u.digits;
        file.set_record_u16(u.page, dof + 10, 30, slot_for(30).unwrap_or(0))?;
        file.set_record_u16(u.page, dof + 12, 39, slot_for(39).unwrap_or(0))?;
        words += 4;
    }
    lines.push(format!("records: {} words changed on pages 1, 2, 3", words));

    // ---- the probes
    let probe_lines = hide_probes(file)?;
    if probe_lines.iter().any(|l| l.starts_with("probe 0x")) {
        words += 8;
    }
    lines.extend(probe_lines);
    Ok(Flash2Report { lines, placed, record_words: words, max_row_delta: max_delta })
}

/// Sets the rectangle of the two probe records of page 22 to 0,0,0,0. Each probe must be found exactly once, with the expected rectangle.
pub fn hide_probes(file: &mut InterfaceFile) -> Res<Vec<String>> {
    let recs = file.touch_records(PROBE_PAGE)?;
    let present: usize = PROBES
        .iter()
        .map(|(code, _)| recs.iter().filter(|r| r.rtype == 0xC001 && r.length == 16 && rd16(file.bytes(), r.offset + 8) == *code).count())
        .sum();
    if present == 0 {
        // an image built without the probe stage (the Rust pipeline) has nothing to hide
        return Ok(vec!["probes: page 22 has no probe record, nothing to hide".to_string()]);
    }
    let mut plan: Vec<(usize, usize, [usize; 4])> = Vec::new();
    for (code, rect) in PROBES.iter() {
        let hits: Vec<usize> = recs
            .iter()
            .filter(|r| r.rtype == 0xC001 && r.length == 16 && rd16(file.bytes(), r.offset + 8) == *code)
            .map(|r| r.offset)
            .collect();
        if hits.len() != 1 {
            return refused(format!("Page {} has {} touch records with code 0x{:02X}, expected 1. Stopped.", PROBE_PAGE, hits.len(), code));
        }
        for k in 0..4usize {
            let now = rd16(file.bytes(), hits[0] + 2 * k);
            if now != rect[k] {
                return refused(format!("Probe 0x{:02X}: word {} is {}, expected {}. Stopped.", code, k, now, rect[k]));
            }
        }
        plan.push((hits[0], *code, *rect));
    }
    let mut lines: Vec<String> = Vec::new();
    for (o, code, rect) in plan.iter() {
        for k in 0..4usize {
            file.set_record_u16(PROBE_PAGE, o + 2 * k, rect[k], 0)?;
        }
        lines.push(format!("probe 0x{:02X}: rectangle {:?} -> [0, 0, 0, 0]", code, rect));
    }
    Ok(lines)
}

/// The Flash 2 gate, run after `apply_flash2` (the status bar gate of `statusbar` runs BEFORE it, while no record has changed).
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
    check("file size unchanged", bytes.len() == stock.len(), String::new());
    match file.validate() {
        Ok(()) => check("no byte outside the planned edits differs from the base", true, String::new()),
        Err(e) => check("no byte outside the planned edits differs from the base", false, e.to_string()),
    }
    // page table, background table, header
    let pt = file.page_table();
    check("the page table is identical to the base", bytes[pt..pt + PAGE_COUNT * 12] == stock[pt..pt + PAGE_COUNT * 12], String::new());
    let bt = file.background_table();
    check("the background table is identical to the base", bytes[bt..bt + PAGE_COUNT * 12] == stock[bt..bt + PAGE_COUNT * 12], String::new());
    let pso = file.profile().project_size_offset;
    check("the header is identical except the project size field", bytes[0..pso] == stock[0..pso] && bytes[pso + 4..0x200] == stock[pso + 4..0x200], String::new());
    // records: only display of 1, 2, 3 and touch of 22
    let mut bad: Vec<String> = Vec::new();
    for page in 0..PAGE_COUNT {
        match file.page_ranges(page) {
            Ok((d, t)) => {
                let home = HOME_PAGES.iter().any(|(p, _)| *p == page);
                if !home && bytes[d.clone()] != stock[d.clone()] {
                    bad.push(format!("display {}", page));
                }
                if page != PROBE_PAGE && bytes[t.clone()] != stock[t.clone()] {
                    bad.push(format!("touch {}", page));
                }
            }
            Err(e) => bad.push(format!("page {}: {}", page, e)),
        }
    }
    check("records changed only in the display records of pages 1, 2, 3 and the touch records of page 22", bad.is_empty(), format!("{:?}", bad));
    // descriptors: only the 35 status icons and their 35 slots
    let mut other: Vec<usize> = Vec::new();
    for id in 0..file.icon_count() {
        let planned = is_status_icon(id) || STATUS_ICON_IDS.iter().any(|s| slot_for(*s) == Some(id));
        if planned {
            continue;
        }
        for bank in 0..2usize {
            let o = file.descriptor_offset(id, bank);
            if bytes[o..o + 12] != stock[o..o + 12] {
                other.push(id);
                break;
            }
        }
    }
    check("no other icon descriptor changed", other.is_empty(), format!("{:?}", other.iter().take(8).collect::<Vec<_>>()));
    // the Home family no longer names a shared status icon; the copies are opaque and sized like the shared icons
    let mut left: Vec<String> = Vec::new();
    for (page, _pic) in HOME_PAGES.iter() {
        if let Ok(inds) = file.indicators(*page) {
            for i in inds.iter() {
                if is_status_icon(i.first) {
                    left.push(format!("page {} indicator {} -> {}", page, i.id, i.first));
                }
            }
        }
        if let Ok(cs) = file.clocks(*page) {
            for c in cs.iter() {
                if c.first == 30 {
                    left.push(format!("page {} clock", page));
                }
            }
        }
        if let Ok(ds) = file.digit_widgets(*page) {
            for d in ds.iter() {
                if d.first == 30 {
                    left.push(format!("page {} battery percent", page));
                }
            }
        }
    }
    check("pages 1, 2, 3 name only the opaque copies", left.is_empty(), format!("{:?}", left));
    let mut copy_bad: Vec<usize> = Vec::new();
    for id in STATUS_ICON_IDS.iter() {
        let s = slot_for(*id).unwrap_or(0);
        match (file.icon(*id, 0), file.icon(s, 0), file.icon(s, 1)) {
            (Ok(a), Ok(b), Ok(c)) => {
                if b != c || b.format != FORMAT_RGB565 || b.width != a.width || b.height != a.height {
                    copy_bad.push(s);
                }
            }
            _ => copy_bad.push(s),
        }
    }
    check("every copy is RGB565, the same size as its shared icon, the same in both banks", copy_bad.is_empty(), format!("{:?}", copy_bad));
    // probes hidden, record count of page 22 unchanged
    let mut probe_ok = true;
    let mut detail = String::new();
    match file.touch_records(PROBE_PAGE) {
        Ok(recs) => {
            for (code, _rect) in PROBES.iter() {
                let hits: Vec<usize> = recs.iter().filter(|r| r.rtype == 0xC001 && r.length == 16 && rd16(bytes, r.offset + 8) == *code).map(|r| r.offset).collect();
                if hits.len() > 1 || (hits.len() == 1 && (0..4usize).any(|k| rd16(bytes, hits[0] + 2 * k) != 0)) {
                    probe_ok = false;
                    detail.push_str(&format!("0x{:02X} ", code));
                }
            }
        }
        Err(e) => {
            probe_ok = false;
            detail = e.to_string();
        }
    }
    check("no probe record of page 22 can be touched (hidden with 0,0,0,0 or absent)", probe_ok, detail);
    let records = file.changes().iter().filter(|c| c.kind == Kind::Record).count();
    check("some record words changed", records > 0, format!("{} runs", records));
    Gate { ok, lines }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::InterfaceFile;
    use crate::statusbar::apply;
    use crate::synthetic;

    const PIC_H: usize = 40;

    fn row_colour(y: usize) -> u16 {
        // a gentle vertical gradient: green rises one step every 4 rows, blue one step every 8 rows
        (((y / 4) as u16) << 5) | ((y / 8) as u16)
    }

    fn w16(b: &mut Vec<u8>, o: usize, v: usize) {
        b[o] = (v & 0xFF) as u8;
        b[o + 1] = ((v >> 8) & 0xFF) as u8;
    }

    /// The synthetic image plus the two Home pictures and three touch records on page 22 (the two probes and one button).
    fn base_bytes(picture: &dyn Fn(usize, usize) -> u16) -> Vec<u8> {
        let mut f = InterfaceFile::open_with(synthetic::image(), synthetic::profile()).unwrap();
        let px: Vec<u16> = (0..320 * PIC_H).map(|i| picture(i % 320, i / 320)).collect();
        f.place_icon(371, 320, PIC_H, &px, FORMAT_RGB565).unwrap();
        f.place_icon(369, 320, PIC_H, &px, FORMAT_RGB565).unwrap();
        let mut b = f.bytes().to_vec();
        let recs: [[usize; 8]; 3] = [[164, 4, 235, 37, 0x41, 0xFFFF, 0xFFFF, 0xFFFF], [244, 4, 315, 37, 0x2F, 0xFFFF, 0xFFFF, 0xFFFF], [0, 80, 79, 179, 0x40, 0xFFFF, 0xFFFF, 0xFFFF]];
        let mut o = synthetic::TOUCH;
        for r in recs.iter() {
            w16(&mut b, o, 0xC001);
            b[o + 2] = 16;
            for (k, v) in r.iter().enumerate() {
                w16(&mut b, o + 3 + 2 * k, *v);
            }
            o += 19;
        }
        let e = synthetic::PAGE_TABLE + PROBE_PAGE * 12;
        w16(&mut b, e + 10, 57);
        b
    }

    fn open(picture: &dyn Fn(usize, usize) -> u16) -> InterfaceFile {
        let mut f = InterfaceFile::open_with(base_bytes(picture), synthetic::profile()).unwrap();
        apply(&mut f, &synthetic::sprites()).unwrap();
        f
    }

    #[test]
    fn slots_are_contiguous_and_distinct() {
        let mut seen: Vec<usize> = STATUS_ICON_IDS.iter().map(|i| slot_for(*i).unwrap()).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 35);
        assert_eq!(slot_for(1), Some(458));
        assert_eq!(slot_for(6), Some(463));
        assert_eq!(slot_for(7), Some(446));
        assert_eq!(slot_for(9), Some(441));
        assert_eq!(slot_for(13), Some(445));
        assert_eq!(slot_for(14), Some(450));
        assert_eq!(slot_for(20), Some(456));
        assert_eq!(slot_for(21), Some(448));
        assert_eq!(slot_for(30), Some(481));
        assert_eq!(slot_for(43), Some(494));
        assert_eq!(slot_for(22), None);
    }

    #[test]
    fn over_is_the_background_for_transparent_and_the_sprite_for_opaque() {
        assert_eq!(over(0x0FFF, 0x1234), 0x1234);
        assert_eq!(over(0xF000, 0xFFFF), 0x0000);
        assert_eq!(over(0xFFFF, 0x0000), 0xFFFF);
        assert_eq!(delta565(0x0020, 0x0040), 1);
        assert_eq!(delta565(0xF800, 0x0000), 31);
    }

    #[test]
    fn the_home_family_gets_opaque_copies_and_the_gate_passes() {
        let mut f = open(&|_x, y| row_colour(y));
        let rep = apply_flash2(&mut f).unwrap();
        assert_eq!(rep.placed.len(), 35);
        assert!(rep.max_row_delta <= ROW_TOLERANCE);
        // 7 indicators: 6 ranges (2 words) + 1 single (1 word) = 13, clock 2, digits 2 -> 17 per page, 3 pages, + 8 probe words
        assert_eq!(rep.record_words, 17 * 3 + 8);
        let g = gate(&f);
        assert!(g.ok, "{:#?}", g.lines);
        for (page, _) in HOME_PAGES.iter() {
            let inds = f.indicators(*page).unwrap();
            let batt = inds.iter().find(|i| i.id == 8).unwrap();
            assert_eq!((batt.first, batt.last), (450, 456));
            let pct = inds.iter().find(|i| i.id == 7).unwrap();
            assert_eq!((pct.first, pct.last), (448, 448));
            assert_eq!(f.clocks(*page).unwrap()[0].first, 481);
            let d = f.digit_widgets(*page).unwrap();
            assert_eq!((d[0].first, d[0].last), (481, 490));
        }
        // a page outside the Home family keeps the shared icons
        let i5 = f.indicators(5).unwrap();
        assert_eq!(i5.iter().find(|i| i.id == 8).unwrap().first, 14);
        // a fully transparent sprite pixel shows the picture, an opaque one shows the sprite
        let spr = f.pixels(14, 0).unwrap();
        let copy = f.pixels(450, 0).unwrap();
        let (x, y) = (277usize, 11usize);
        let w = f.icon(14, 0).unwrap().width;
        for (k, s) in spr.iter().enumerate() {
            let bgc = row_colour(y + k / w);
            let _ = x;
            assert_eq!(copy[k], over(*s, bgc));
        }
    }

    #[test]
    fn a_picture_that_is_not_uniform_under_the_digits_is_refused() {
        let mut f = open(&|x, y| if x == 40 && y == 15 { 0xFFFF } else { row_colour(y) });
        let e = apply_flash2(&mut f).unwrap_err();
        assert!(e.to_string().contains("not uniform"), "{}", e);
    }

    #[test]
    fn a_used_slot_is_refused_before_anything_is_written() {
        let mut f = open(&|_x, y| row_colour(y));
        f.place_icon(441, 2, 2, &[0u16; 4], FORMAT_RGB565).unwrap();
        let before = f.project_end();
        let e = apply_flash2(&mut f).unwrap_err();
        assert!(e.to_string().contains("Slot 441"), "{}", e);
        assert_eq!(f.project_end(), before);
    }

    #[test]
    fn an_image_without_probe_records_needs_no_hiding() {
        let mut f = InterfaceFile::open_with(synthetic::image(), synthetic::profile()).unwrap();
        let l = hide_probes(&mut f).unwrap();
        assert!(l[0].contains("no probe record"), "{:?}", l);
    }

    #[test]
    fn a_probe_with_another_rectangle_is_refused() {
        let mut b = base_bytes(&|_x, y| row_colour(y));
        w16(&mut b, synthetic::TOUCH + 3, 165);
        let mut f = InterfaceFile::open_with(b, synthetic::profile()).unwrap();
        let e = hide_probes(&mut f).unwrap_err();
        assert!(e.to_string().contains("expected 164"), "{}", e);
    }

    #[test]
    fn the_gate_fails_when_another_page_record_changes() {
        let mut f = open(&|_x, y| row_colour(y));
        apply_flash2(&mut f).unwrap();
        let o = f.indicators(5).unwrap()[0].offset;
        f.set_record_u16(5, o + 2, 84, 85).unwrap();
        let g = gate(&f);
        assert!(!g.ok);
        assert!(g.lines.iter().any(|l| l.starts_with("FAIL records")), "{:#?}", g.lines);
    }

    #[test]
    fn set_record_u16_checks_the_old_value_and_the_page() {
        let mut f = open(&|_x, y| row_colour(y));
        let o = f.indicators(1).unwrap()[0].offset;
        assert!(f.set_record_u16(1, o + 2, 999, 1).is_err());
        assert!(f.set_record_u16(6, o + 2, 84, 85).is_err());
        assert!(f.set_record_u16(1, o + 2, 84, 0x1_0000).is_err());
        f.set_record_u16(1, o + 2, 84, 85).unwrap();
        assert_eq!(f.indicators(1).unwrap()[0].x, 85);
        f.validate().unwrap();
    }
}
