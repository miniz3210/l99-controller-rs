//! P3a: the skin pages of the firmware image, built in Rust (no Python at run time).
//!
//! A port of `build_all` of the project's earlier builder (l99_skin_allpages_build.py with the Home layout of l99_home_layout_build.py),
//! step for step, on a pinned base image (the verified 4x4 image): the Page 22 plate, Numpad (keys up and pressed), Play, Home with the
//! timer pages, Real-Time Data, then the cross-page checks. The pictures come from `l99_render::pages::Painter`, the edits from
//! `l99_fw::interface` and `l99_fw::p1b`. Page 22: with a layout (P3b), the whole page is drawn from it (`page22_width`, a port of
//! `render_art` and `build` of l99_page22_fw_build.py on the 4x4 base); without one, only the plate over the base picture. The status bar
//! sprites and the opaque Home copies are applied afterwards on the result (see the l99build tool). Nothing here opens a device.

use l99_core::layout::PageSpec;
use l99_core::pages::{numpad_keys, HomeLayout, Xywh, APPS, HOME_BAR, PLAY_NEXT, PLAY_PP, PLAY_PREV, PLAY_VOL};
use l99_core::skin::SkinParams;
use l99_fw::interface::{rd16, Failure, InterfaceFile, Res, FORMAT_ARGB4444, FORMAT_RGB565, PAGE_COUNT};
use l99_fw::p1b::{apply_home_tiles, apply_page19_art, HomeTile};
use l99_render::canvas::{Canvas, Layer};
use l99_render::fonts::Fonts;
use l99_render::page22::{render_page22_tiles, RenderOptions};
use l99_render::pages::{PageOptions, Painter};
use l99_render::raster::p_rrect;
use l99_render::statusbar::argb4444_words;
use std::collections::{BTreeMap, BTreeSet};

pub const HOME_PICTURE: usize = 371;
pub const TIMER_PICTURE: usize = 369;
/// Slots the earlier builder checked by hand as free although a record word names them.
pub const CHECKED_BY_HAND: [usize; 15] = [378, 379, 380, 381, 383, 384, 385, 389, 399, 438, 464, 479, 480, 496, 544];
pub const CHANGED_PAGES: [usize; 7] = [1, 2, 3, 18, 19, 21, 22];

fn refuse<T>(s: impl Into<String>) -> Res<T> {
    Err(Failure::Refused(s.into()))
}

/// RGB565 of a canvas, rows from the top (`to565` of the builder: the top bits of each 8-bit channel).
pub fn to565(c: &Canvas) -> Vec<u16> {
    let mut v = Vec::with_capacity(c.w * c.h);
    for y in 0..c.h {
        for x in 0..c.w {
            let p = c.get_u8(x, y);
            v.push((((p[0] as u16) >> 3) << 11) | (((p[1] as u16) >> 2) << 5) | ((p[2] as u16) >> 3));
        }
    }
    v
}

/// RGB565 of a part of a canvas.
pub fn crop565(c: &Canvas, x: usize, y: usize, w: usize, h: usize) -> Res<Vec<u16>> {
    if w == 0 || h == 0 || x + w > c.w || y + h > c.h {
        return refuse(format!("crop {}x{} at ({},{}) is outside the {}x{} page", w, h, x, y, c.w, c.h));
    }
    let mut v = Vec::with_capacity(w * h);
    for yy in y..y + h {
        for xx in x..x + w {
            let p = c.get_u8(xx, yy);
            v.push((((p[0] as u16) >> 3) << 11) | (((p[1] as u16) >> 2) << 5) | ((p[2] as u16) >> 3));
        }
    }
    Ok(v)
}

fn u(v: i32) -> Res<usize> {
    if v < 0 {
        return refuse(format!("negative coordinate {}", v));
    }
    Ok(v as usize)
}

fn xywh(r: &Xywh) -> Res<(usize, usize, usize, usize)> {
    Ok((u(r.x)?, u(r.y)?, u(r.w)?, u(r.h)?))
}

/// Which pages use each icon (`decoded_references` of the builder).
pub fn decoded_references(f: &InterfaceFile) -> Res<BTreeMap<usize, BTreeSet<usize>>> {
    let n = f.icon_count();
    let b = f.bytes();
    let mut out: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    let mut add = |a: usize, z: usize, page: usize, out: &mut BTreeMap<usize, BTreeSet<usize>>| {
        if a == 0xFFFF || a >= n {
            return;
        }
        let z = if z == 0xFFFF || z < a || z >= n { a } else { z };
        for i in a..=z {
            out.entry(i).or_default().insert(page);
        }
    };
    for page in 0..PAGE_COUNT {
        for r in f.display_records(page)?.iter() {
            let o = r.offset;
            match (r.rtype, r.length) {
                (3, 14) => add(rd16(b, o + 6), rd16(b, o + 8), page, &mut out),
                (4, 14) => add(rd16(b, o + 10), rd16(b, o + 12), page, &mut out),
                (6, 9) => add(rd16(b, o + 4), rd16(b, o + 6), page, &mut out),
                (11, 19) => {
                    add(rd16(b, o + 6), 0xFFFF, page, &mut out);
                    add(rd16(b, o + 17), 0xFFFF, page, &mut out);
                }
                _ => {}
            }
        }
        for t in f.touch_records(page)?.iter() {
            if t.rtype & 0x3FFF == 1 && t.length == 16 {
                add(rd16(b, t.offset + 10), 0xFFFF, page, &mut out);
                add(rd16(b, t.offset + 12), 0xFFFF, page, &mut out);
            }
        }
    }
    Ok(out)
}

/// Every icon a record may name (`referenced_icons` of the builder: decoded records by their rules, every other record word by word).
pub fn referenced_icons(f: &InterfaceFile) -> Res<BTreeSet<usize>> {
    let n = f.icon_count();
    let b = f.bytes();
    let mut refs: BTreeSet<usize> = BTreeSet::new();
    let rng = |a: usize, z: usize, refs: &mut BTreeSet<usize>| {
        if a == 0xFFFF || a >= n {
            return;
        }
        let z = if z == 0xFFFF { a } else { z };
        if a <= z && z < n {
            for i in a..=z {
                refs.insert(i);
            }
        } else {
            refs.insert(a);
        }
    };
    let every = |o: usize, l: usize, refs: &mut BTreeSet<usize>| {
        if l < 2 {
            return;
        }
        for k in 0..l - 1 {
            let v = rd16(b, o + k);
            if v < n {
                refs.insert(v);
            }
        }
    };
    for page in 0..PAGE_COUNT {
        for r in f.display_records(page)?.iter() {
            let o = r.offset;
            match (r.rtype, r.length) {
                (3, 14) => rng(rd16(b, o + 6), rd16(b, o + 8), &mut refs),
                (4, 14) => rng(rd16(b, o + 10), rd16(b, o + 12), &mut refs),
                (6, 9) => rng(rd16(b, o + 4), rd16(b, o + 6), &mut refs),
                (11, 19) => {
                    rng(rd16(b, o + 6), rd16(b, o + 6), &mut refs);
                    rng(rd16(b, o + 17), rd16(b, o + 17), &mut refs);
                }
                _ => every(o, r.length, &mut refs),
            }
        }
        for t in f.touch_records(page)?.iter() {
            if t.rtype & 0x3FFF == 1 && t.length == 16 {
                rng(rd16(b, t.offset + 10), rd16(b, t.offset + 10), &mut refs);
                rng(rd16(b, t.offset + 12), rd16(b, t.offset + 12), &mut refs);
            } else {
                every(t.offset, t.length, &mut refs);
            }
        }
    }
    Ok(refs)
}

/// Icons without art in both banks that no record names (`free_slots` of the builder).
pub fn free_slots(f: &InterfaceFile) -> Res<Vec<usize>> {
    let refs = referenced_icons(f)?;
    let mut out = Vec::new();
    for i in 0..f.icon_count() {
        let a = f.icon(i, 0)?;
        if a.width == 0 && a.height == 0 && a.size == 0 && f.icon(i, 1)? == a && !refs.contains(&i) {
            out.push(i);
        }
    }
    Ok(out)
}

/// Type, length, code and target page of every touch record; other records by their bytes (a toggle without its rectangle).
pub fn touch_signature(f: &InterfaceFile, page: usize) -> Res<Vec<(usize, usize, Vec<u8>)>> {
    let b = f.bytes();
    let mut out = Vec::new();
    for t in f.touch_records(page)?.iter() {
        if t.rtype & 0x3FFF == 1 && t.length == 16 {
            let mut k = rd16(b, t.offset + 8).to_le_bytes().to_vec();
            k.extend_from_slice(&rd16(b, t.offset + 14).to_le_bytes());
            out.push((t.rtype, t.length, k));
        } else {
            let skip = if t.rtype == 0xC003 && t.length == 24 { 8 } else { 0 };
            out.push((t.rtype, t.length, b[t.offset + skip..t.offset + t.length].to_vec()));
        }
    }
    Ok(out)
}

fn claim_free(f: &InterfaceFile, ids: &[usize], what: &str, used: &mut BTreeSet<usize>) -> Res<()> {
    let mut safe: BTreeSet<usize> = free_slots(f)?.into_iter().collect();
    safe.extend(CHECKED_BY_HAND.iter().copied());
    for i in ids.iter() {
        if !safe.contains(i) {
            return refuse(format!("Icon slot {} ({}) isn't free. Stopped.", i, what));
        }
        if !used.insert(*i) {
            return refuse(format!("Icon slot {} ({}) is claimed twice. Stopped.", i, what));
        }
    }
    Ok(())
}

fn owned(refs: &BTreeMap<usize, BTreeSet<usize>>, ids: &[usize], page: usize, used: &mut BTreeSet<usize>) -> Res<()> {
    for i in ids.iter() {
        let pages = refs.get(i).cloned().unwrap_or_default();
        if pages.len() != 1 || !pages.contains(&page) {
            return refuse(format!("Icon {} is used by pages {:?}, not only page {}. Stopped.", i, pages, page));
        }
        used.insert(*i);
    }
    Ok(())
}

/// A rounded bar sprite of Page 19 (ARGB4444, aliased like the builder's rounded_rectangle).
fn bar_sprite(w: usize, h: usize, color: [f32; 3]) -> Vec<u16> {
    let radius = (h / 2).max(1) as i32;
    let plane = p_rrect(w, h, 0.0, 0.0, (w as f64) - 1.0, (h as f64) - 1.0, radius);
    let mut l = Layer::new(w, h);
    for (i, v) in plane.iter().enumerate() {
        if *v {
            l.set_px(i % w, i / w, color, 255.0);
        }
    }
    argb4444_words(&l)
}

/// Page 22 from a Width layout on the 4x4 base: the page picture, then for every brick the button at its OpenDeck position gets the
/// cell rectangle (l99_fw::units, as the touch records of the device) and new up and pressed art in the icons it already owns; every
/// other button of 0..17 gets the rectangle 0,0,0,0 and no icons. Codes, target pages, the Home button (record 18) and the record count
/// stay. Returns the lines for the report and the page picture.
pub fn page22_width(f: &mut InterfaceFile, spec: &PageSpec, sk: &SkinParams, fonts: &Fonts, glass: bool, bg_dim: i32, assets: Option<&std::path::Path>) -> Res<(Vec<String>, Canvas)> {
    let rows = if spec.rows == 0 { 4 } else { spec.rows as usize };
    if rows != 3 && rows != 4 {
        return refuse(format!("Page 22: {} rows; the Width layout has 3 or 4", rows));
    }
    let mut bricks: Vec<l99_fw::units::Brick> = Vec::new();
    for b in spec.bricks.iter() {
        if b.btn < 0 {
            return refuse(format!("Page 22: brick id {} is negative", b.btn));
        }
        bricks.push(l99_fw::units::Brick { x: b.x as usize, y: b.y as usize, w: b.w as usize, h: b.h as usize, btn: b.btn as usize });
    }
    l99_fw::units::check(rows, &bricks)?;
    let mut ro = RenderOptions::new(glass);
    ro.bg_dim = bg_dim;
    ro.status_values = false;
    ro.assets_dir = assets.map(|p| p.to_path_buf());
    let (page, tiles) = render_page22_tiles(spec, fonts, sk, &ro).map_err(|e| Failure::Refused(e))?;
    let recs = f.touch_records(22)?;
    if recs.len() != 19 {
        return refuse(format!("Page 22 has {} touch records; expected 19", recs.len()));
    }
    let b = f.bytes().to_vec();
    for (i, r) in recs.iter().enumerate().take(16) {
        if r.rtype & 0x3FFF != 1 || r.length != 16 || rd16(&b, r.offset + 8) != 0x40 - i {
            return refuse(format!("Page 22 touch record {} is not the button with code 0x{:02X}", i, 0x40 - i));
        }
    }
    if rd16(&b, recs[18].offset + 14) != 1 {
        return refuse("Page 22 touch record 18 is not the Home button (goto 1)");
    }
    let refs = decoded_references(f)?;
    let mut used: BTreeSet<usize> = BTreeSet::new();
    let mut plan: Vec<(usize, [usize; 4], usize, usize, Vec<u16>, Vec<u16>, usize, usize)> = Vec::new();
    // with a background picture the pressed state must show the picture, not the plain page colour, where the tile does not cover it
    let bg_only: Option<Canvas> = if sk.background.is_some() || sk.picture.is_some() {
        let mut c = Canvas::new(page.w, page.h, sk.bg);
        l99_render::pages::draw_page_background(&mut c, sk, bg_dim);
        Some(c)
    } else {
        None
    };
    for t in tiles.iter() {
        let ub = l99_fw::units::Brick { x: t.brick.x as usize, y: t.brick.y as usize, w: t.brick.w as usize, h: t.brick.h as usize, btn: t.brick.btn as usize };
        let pos = ub.open_deck_position();
        if pos >= 16 || !used.insert(pos) {
            return refuse(format!("Page 22: OpenDeck position {} is invalid or used twice", pos));
        }
        let rect = l99_fw::units::touch_rect(&ub, rows);
        let (x1, y1, x2, y2) = (rect[0], rect[1], rect[2] + 1, rect[3] + 1);
        let up_id = rd16(&b, recs[pos].offset + 10);
        let dn_id = rd16(&b, recs[pos].offset + 12);
        for id in [up_id, dn_id].iter() {
            let pages = refs.get(id).cloned().unwrap_or_default();
            if *id >= f.icon_count() || pages.len() != 1 || !pages.contains(&22) || f.icon(*id, 0)? != f.icon(*id, 1)? {
                return refuse(format!("Page 22 button {}: icon {} is not owned by page 22 alone (pages {:?})", pos, id, pages));
            }
        }
        let up = crop565(&page, x1, y1, x2 - x1, y2 - y1)?;
        let mut pr = page.clone();
        let (tx1, ty1) = (t.rect.x1, t.rect.y1);
        pr.fill_rect_incl(tx1, ty1, tx1 + t.tile.w as i32 - 1, ty1 + t.tile.h as i32 - 1, sk.bg);
        if let Some(bgc) = bg_only.as_ref() {
            for yy in ty1.max(0)..(ty1 + t.tile.h as i32).min(pr.h as i32) {
                for xx in tx1.max(0)..(tx1 + t.tile.w as i32).min(pr.w as i32) {
                    let i = (yy as usize * pr.w + xx as usize) * 3;
                    pr.px[i] = bgc.px[i];
                    pr.px[i + 1] = bgc.px[i + 1];
                    pr.px[i + 2] = bgc.px[i + 2];
                }
            }
        }
        pr.over_layer(tx1, ty1, &l99_render::gaming3d::pressed_state(&t.tile, sk.accent));
        let down = crop565(&pr, x1, y1, x2 - x1, y2 - y1)?;
        plan.push((pos, rect, x2 - x1, y2 - y1, up, down, up_id, dn_id));
    }
    let mut lines: Vec<String> = Vec::new();
    f.set_background(22, &to565(&page))?;
    for (pos, rect, w, h, up, down, up_id, dn_id) in plan.iter() {
        f.place_icon(*up_id, *w, *h, up, FORMAT_RGB565)?;
        f.place_icon(*dn_id, *w, *h, down, FORMAT_RGB565)?;
        let o = recs[*pos].offset;
        for k in 0..4usize {
            let now = rd16(f.bytes(), o + 2 * k);
            if now != rect[k] {
                f.set_record_u16(22, o + 2 * k, now, rect[k])?;
            }
        }
        lines.push(format!("page 22 button {}: rectangle {:?}, icons {} / {}", pos, rect, up_id, dn_id));
    }
    for i in 0..18usize {
        if used.contains(&i) {
            continue;
        }
        let r = &recs[i];
        if r.rtype & 0x3FFF != 1 || r.length != 16 {
            continue;
        }
        let o = r.offset;
        for k in 0..4usize {
            let now = rd16(f.bytes(), o + 2 * k);
            if now != 0 {
                f.set_record_u16(22, o + 2 * k, now, 0)?;
            }
        }
        for k in [5usize, 6usize].iter() {
            let now = rd16(f.bytes(), o + 2 * k);
            if now != 0xFFFF {
                f.set_record_u16(22, o + 2 * k, now, 0xFFFF)?;
            }
        }
    }
    lines.push(format!("page 22: {} buttons drawn from the layout ({} rows), {} records hidden, record 18 (Home) kept", plan.len(), rows, 18 - plan.len()));
    Ok((lines, page))
}

/// HID experiment S3 (Flash 3): do two touch records on the same place give one key press or two? Four records of Page 22 that the Width
/// layout hides (positions 9, 13, 14 and 15, codes 0x37 `+`, 0x33 `-`, 0x32 `*`, 0x31 `/`) get a rectangle in the status bar strip:
/// region A (164,4)-(235,37) holds `-` and `*` on top of each other; region B holds `+` (244..290) and `/` (270..315), which overlap in
/// x 270..290. Nothing else changes: no icon, no code, no page jump, no record added or removed. Each record must be hidden now.
pub const S3_RECTS: [(usize, usize, [usize; 4]); 4] = [(9, 0x37, [244, 4, 290, 37]), (13, 0x33, [164, 4, 235, 37]), (14, 0x32, [164, 4, 235, 37]), (15, 0x31, [270, 4, 315, 37])];

pub fn apply_s3_overlap(f: &mut InterfaceFile) -> Res<Vec<String>> {
    let recs = f.touch_records(22)?;
    if recs.len() != 19 {
        return refuse(format!("S3: Page 22 has {} touch records; expected 19", recs.len()));
    }
    let b = f.bytes().to_vec();
    for (i, code, _) in S3_RECTS.iter() {
        let r = &recs[*i];
        let hidden = r.rtype & 0x3FFF == 1
            && r.length == 16
            && rd16(&b, r.offset + 8) == *code
            && (0..4usize).all(|k| rd16(&b, r.offset + 2 * k) == 0)
            && rd16(&b, r.offset + 10) == 0xFFFF
            && rd16(&b, r.offset + 12) == 0xFFFF
            && rd16(&b, r.offset + 14) == 0xFFFF;
        if !hidden {
            return refuse(format!("S3: Page 22 record {} is not the hidden button with code 0x{:02X}", i, code));
        }
    }
    let mut lines = Vec::new();
    for (i, code, rect) in S3_RECTS.iter() {
        let o = recs[*i].offset;
        for k in 0..4usize {
            f.set_record_u16(22, o + 2 * k, 0, rect[k])?;
        }
        lines.push(format!("S3 record {} (code 0x{:02X}): rectangle {:?}", i, code, rect));
    }
    Ok(lines)
}

/// What the page stage made, for the report and the pictures.
pub struct PagesReport {
    pub blank: usize,
    pub lines: Vec<String>,
    /// (name, picture) of every page drawn
    pub pictures: Vec<(String, Canvas)>,
}

/// The page stage. `file` must be opened on the pinned base.
pub fn build_pages(f: &mut InterfaceFile, sk: &SkinParams, fonts: &Fonts, home: &HomeLayout, glass: bool, p22: Option<&PageSpec>, assets: Option<&std::path::Path>) -> Res<PagesReport> {
    let mut lines: Vec<String> = Vec::new();
    let mut pictures: Vec<(String, Canvas)> = Vec::new();
    let refs = decoded_references(f)?;
    let mut sig_before = Vec::new();
    for p in 0..PAGE_COUNT {
        sig_before.push(touch_signature(f, p)?);
    }
    let mut used: BTreeSet<usize> = BTreeSet::new();
    let free: Vec<usize> = free_slots(f)?.into_iter().filter(|i| *i != HOME_PICTURE && *i != TIMER_PICTURE).collect();
    let blank = match free.first() {
        Some(b) => *b,
        None => return refuse("no free icon slot for the transparent blank"),
    };
    claim_free(f, &[blank], "blank", &mut used)?;
    f.place_icon(blank, 1, 1, &[0u16], FORMAT_ARGB4444)?;
    lines.push(format!("blank: icon {} (1x1 transparent)", blank));

    let mut opts = PageOptions::new();
    opts.glass = glass;
    let bg_dim = home.bg_dim.unwrap_or(l99_core::pages::DEFAULT_BG_DIM);
    opts.bg_dim = bg_dim;
    opts.status_values = false;
    let mut painter = Painter::new(fonts, sk, &opts);
    let hd = home.headers.clone();

    // ---- Page 22: drawn from the Width layout (P3b), or the plate (rows 0..79) over the base's own Page 22 picture
    if let Some(spec) = p22 {
        let (l22, pic) = page22_width(f, spec, sk, fonts, glass, bg_dim, assets)?;
        lines.extend(l22);
        pictures.push(("page22_opendeck".to_string(), pic));
    } else {
    let raw = f.background_bytes(22)?.to_vec();
    let d = l99_fw::lt::decode(&raw)?;
    if d.width != 320 || d.height != 480 || d.pixels.len() != 320 * 480 {
        return refuse("Page 22's background is not a 320x480 picture");
    }
    // the rest of this picture is the stock one, so the plate is drawn without the background picture of the skin (no seam at row 80)
    let mut o22 = PageOptions::new();
    o22.glass = glass;
    o22.status_values = false;
    o22.bg_dim = 100;
    let top = Painter::new(fonts, sk, &o22).page_top("< HOME", hd.p22.title.as_str(), hd.p22.code.as_str());
    let mut px22 = to565(&top);
    px22.truncate(320 * 80);
    px22.extend_from_slice(&d.pixels[320 * 80..]);
    f.set_background(22, &px22)?;
    lines.push("page 22: plate rows 0..79 over the base picture".to_string());
    }

    // ---- Page 21: Numpad
    let ids21: Vec<usize> = (319..353).collect();
    owned(&refs, &ids21, 21, &mut used)?;
    let (up, down) = painter.render_numpad_pair(&hd);
    f.set_background(21, &to565(&up))?;
    let btns: Vec<_> = f.touch_buttons(21)?.into_iter().filter(|b| b.up != 0xFFFF).collect();
    let mut codes: Vec<usize> = btns.iter().map(|b| b.code).collect();
    codes.sort();
    if codes != (48..65).collect::<Vec<usize>>() {
        return refuse(format!("Page 21's keys aren't codes 48..64: {:?}", codes));
    }
    for k in numpad_keys().iter() {
        let (x, y, w, h) = xywh(&k.rect)?;
        let code = k.code as usize;
        let b = match btns.iter().find(|b| b.code == code) {
            Some(b) => b.clone(),
            None => return refuse(format!("Page 21 has no key with code {}", code)),
        };
        f.move_button(21, code, None, x, y, w, h)?;
        f.place_icon(b.up, w, h, &crop565(&up, x, y, w, h)?, FORMAT_RGB565)?;
        f.place_icon(b.down, w, h, &crop565(&down, x, y, w, h)?, FORMAT_RGB565)?;
    }
    f.set_indicator(21, 318, 0, 0, blank)?;
    f.set_indicator(21, 119, 0, 0, blank)?;
    lines.push("page 21: 17 keys moved, up and pressed art placed".to_string());
    pictures.push(("page21_numpad_up".to_string(), up));
    pictures.push(("page21_numpad_down".to_string(), down));

    // ---- Page 18: Play
    let ids18: Vec<usize> = (206..212).collect();
    owned(&refs, &ids18, 18, &mut used)?;
    let play = painter.render_play(&hd);
    f.set_background(18, &to565(&play))?;
    for (code, iid, r) in [(32usize, 208usize, PLAY_PREV), (33usize, 209usize, PLAY_NEXT)].iter() {
        let (x, y, w, h) = xywh(r)?;
        f.move_button(18, *code, Some(0xFFFF), x, y, w, h)?;
        f.place_icon(*iid, w, h, &crop565(&play, x, y, w, h)?, FORMAT_RGB565)?;
    }
    let (x, y, w, h) = xywh(&PLAY_PP)?;
    f.move_toggle(18, x, y, w, h)?;
    for iid in [210usize, 211usize].iter() {
        f.place_icon(*iid, w, h, &crop565(&play, x, y, w, h)?, FORMAT_RGB565)?;
    }
    f.set_indicator(18, 210, x, y, 210)?;
    let (vx, vy, vw, vh) = xywh(&PLAY_VOL)?;
    f.move_button(18, 34, None, vx, vy, 88, vh)?;
    f.move_button(18, 35, None, vx + 88, vy, vw - 176, vh)?;
    f.move_button(18, 36, None, vx + vw - 88, vy, 88, vh)?;
    for iid in [206usize, 207usize, 119usize].iter() {
        f.set_indicator(18, *iid, 0, 0, blank)?;
    }
    lines.push("page 18: buttons moved, prev / next / play art placed".to_string());
    pictures.push(("page18_play".to_string(), play));

    // ---- Pages 1, 2, 3: Home and the two timer pages
    claim_free(f, &[HOME_PICTURE, TIMER_PICTURE], "Home/timer picture", &mut used)?;
    owned(&refs, &[561], 2, &mut used)?;
    owned(&refs, &[562], 3, &mut used)?;
    let home_c = painter.render_home_with(home, true, None);
    let hpx = to565(&home_c);
    f.set_background(1, &hpx)?;
    f.set_wallpaper(&hpx)?;
    f.place_icon(HOME_PICTURE, 320, 480, &hpx, FORMAT_RGB565)?;
    let mut tiles: Vec<HomeTile> = Vec::new();
    for (i, app) in APPS.iter().enumerate() {
        let rect = match home.rects.get(i).cloned().flatten() {
            Some(r) => Some(xywh(&r)?),
            None => None,
        };
        tiles.push(HomeTile { app: app.key.to_string(), rect });
    }
    let n = apply_home_tiles(f, &tiles)?;
    lines.push(format!("page 1: {} rectangle words of the ten apps changed", n));
    let (bx, by, bw, bh) = xywh(&HOME_BAR)?;
    for (i, code) in [0x22usize, 0x23, 0x24, 0xF120].iter().enumerate() {
        let x = (bx as f64 + bw as f64 / 4.0 * i as f64) as usize;
        f.move_button(1, *code, None, x, by, (bw as f64 / 4.0) as usize, bh)?;
    }
    f.set_indicator(1, 0, 0, 0, HOME_PICTURE)?;
    f.move_indicator_to_front(1, HOME_PICTURE)?;
    f.set_indicator(1, 560, 0, 0, blank)?;
    let base_t = painter.render_home_with(home, false, None);
    let tpx = to565(&base_t);
    f.place_icon(TIMER_PICTURE, 320, 480, &tpx, FORMAT_RGB565)?;
    for (page, pill, label, code) in [(2usize, 561usize, "FOCUS", 0xF121usize), (3usize, 562usize, "BREAK", 32usize)].iter() {
        f.set_background(*page, &tpx)?;
        let pimg = painter.render_home_with(home, false, Some(*label));
        f.place_icon(*pill, bw, bh, &crop565(&pimg, bx, by, bw, bh)?, FORMAT_RGB565)?;
        f.set_indicator(*page, *pill, bx, by, *pill)?;
        f.move_button(*page, *code, Some(1), bx, by, bw, bh)?;
        f.set_indicator(*page, 0, 0, 0, TIMER_PICTURE)?;
        f.move_indicator_to_front(*page, TIMER_PICTURE)?;
        pictures.push((format!("page{:02}_{}", page, label.to_lowercase()), pimg));
    }
    lines.push("pages 1, 2, 3: Home, Background slot, timer pictures and pills".to_string());
    pictures.push(("page01_home".to_string(), home_c));

    // ---- Page 19: Real-Time Data
    let disp19: Vec<(usize, usize)> = f.display_records(19)?.iter().map(|r| (r.rtype, r.length)).collect();
    let ids19: Vec<usize> = (314..317).collect();
    owned(&refs, &ids19, 19, &mut used)?;
    let mut must4444: Vec<usize> = (213..248).collect();
    must4444.extend(260..270);
    must4444.extend(280..290);
    must4444.extend([310usize, 312, 313].iter().copied());
    for i in must4444.iter() {
        if f.icon(*i, 0)?.format != FORMAT_ARGB4444 {
            return refuse(format!("page 19 sprite {} is not ARGB4444. Stopped.", i));
        }
    }
    if sk.data_page.is_some() || sk.data_style.is_some() {
        return refuse("this skin has a Real-Time Data layout (data_page or data_style): it is shown in the Designer preview only. The firmware builder does not move the Page 19 readouts yet, so the skin cannot be built into an image. Remove data_page from the skin or wait for the next round. Stopped.");
    }
    let data = painter.render_data_firmware(&hd);
    let mut sprites: Vec<(usize, Vec<u16>)> = Vec::new();
    for i in 314..317usize {
        let ic = f.icon(i, 0)?;
        let col = if i == 314 { sk.panel } else { sk.accent };
        sprites.push((i, bar_sprite(ic.width, ic.height, col)));
    }
    apply_page19_art(f, &to565(&data), &sprites, blank)?;
    let after19: Vec<(usize, usize)> = f.display_records(19)?.iter().map(|r| (r.rtype, r.length)).collect();
    if after19 != disp19 {
        return refuse("page 19 display record list changed");
    }
    lines.push("page 19: background, sprites 314..316, title and back hidden".to_string());
    pictures.push(("page19_data".to_string(), data));

    // ---- checks
    f.validate()?;
    for p in 0..PAGE_COUNT {
        if touch_signature(f, p)? != sig_before[p] {
            return refuse(format!("page {}: a touch record changed type, length, code or target page. Stopped.", p));
        }
    }
    let after = decoded_references(f)?;
    let keys: BTreeSet<usize> = refs.keys().chain(after.keys()).copied().collect();
    for i in keys.iter() {
        let a: BTreeSet<usize> = refs.get(i).cloned().unwrap_or_default().into_iter().filter(|p| !CHANGED_PAGES.contains(p)).collect();
        let z: BTreeSet<usize> = after.get(i).cloned().unwrap_or_default().into_iter().filter(|p| !CHANGED_PAGES.contains(p)).collect();
        if a != z {
            return refuse(format!("icon {}: untouched pages changed {:?} -> {:?}", i, a, z));
        }
    }
    lines.push("checks: validate, touch signatures of all 30 pages, icon users of the untouched pages".to_string());
    Ok(PagesReport { blank, lines, pictures })
}

/// Record blocks of two images compared page by page (a report for the acceptance, not a gate).
pub fn compare_structure(a: &InterfaceFile, b: &InterfaceFile) -> Res<Vec<String>> {
    let mut out = Vec::new();
    for p in 0..PAGE_COUNT {
        let (ad, at) = a.page_ranges(p)?;
        let (bd, bt) = b.page_ranges(p)?;
        let d_eq = a.bytes()[ad.clone()] == b.bytes()[bd.clone()];
        let t_eq = a.bytes()[at.clone()] == b.bytes()[bt.clone()];
        let ba = a.background(p)?;
        let bb = b.background(p)?;
        let bg_eq = (ba.width, ba.height, ba.format) == (bb.width, bb.height, bb.format);
        out.push(format!(
            "{} page {:02}: display {} ({} / {} bytes), touch {} ({} / {} bytes), background {}",
            if d_eq && t_eq { "SAME" } else { "DIFF" },
            p,
            if d_eq { "same" } else { "differs" },
            ad.len(),
            bd.len(),
            if t_eq { "same" } else { "differs" },
            at.len(),
            bt.len(),
            if bg_eq { "same kind" } else { "differs" }
        ));
    }
    let mut desc_diff = 0usize;
    for i in 0..a.icon_count().min(b.icon_count()) {
        let x = a.icon(i, 0)?;
        let y = b.icon(i, 0)?;
        if (x.width, x.height, x.format) != (y.width, y.height, y.format) {
            desc_diff += 1;
        }
    }
    out.push(format!("icons whose size or format differ: {}", desc_diff));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb565_takes_the_top_bits() {
        let mut c = Canvas::new(2, 1, [255.0, 255.0, 255.0]);
        c.fill_rect_incl(1, 0, 1, 0, [8.0, 4.0, 8.0]);
        assert_eq!(to565(&c), vec![0xFFFF, 0x0821]);
        assert_eq!(crop565(&c, 1, 0, 1, 1).unwrap(), vec![0x0821]);
        assert!(crop565(&c, 1, 0, 2, 1).is_err());
    }

    #[test]
    fn a_bar_sprite_is_rounded_and_opaque_inside() {
        let s = bar_sprite(20, 8, [255.0, 0.0, 0.0]);
        assert_eq!(s.len(), 160);
        assert_eq!(s[4 * 20 + 10], 0xFF00);
        assert_eq!(s[0], 0, "the corner is outside the rounded shape");
    }

    #[test]
    fn the_synthetic_image_has_free_slots_and_references() {
        let f = InterfaceFile::open_with(l99_fw::synthetic::image(), l99_fw::synthetic::profile()).unwrap();
        let refs = referenced_icons(&f).unwrap();
        let free = free_slots(&f).unwrap();
        assert!(!free.is_empty());
        assert!(free.iter().all(|i| !refs.contains(i)));
        let dec = decoded_references(&f).unwrap();
        assert!(dec.keys().all(|i| refs.contains(i)));
        for p in 0..PAGE_COUNT {
            assert!(touch_signature(&f, p).is_ok());
        }
    }
}


#[cfg(test)]
mod bg_lt_tests {
    use super::*;
    use l99_core::skin::{by_name, ArtColour, Background, BgGradient, BgGradientKind, BgShape};

    fn skin(b: Background) -> SkinParams {
        let mut sk = by_name("Night Circuit").unwrap();
        let leaked: &'static Background = Box::leak(Box::new(b));
        sk.background = Some(leaked);
        sk
    }

    /// The size and the number of chunks of the LT picture of a page that holds only the background of the skin.
    fn lt_of(sk: &SkinParams, dim: i32) -> (usize, usize) {
        let mut cv = Canvas::new(320, 480, sk.bg);
        l99_render::pages::draw_page_background(&mut cv, sk, dim);
        let px = to565(&cv);
        let lt = l99_fw::lt::encode(&px, 320, 480).unwrap();
        (lt.len(), lt[6] as usize)
    }

    fn pretty() -> Background {
        Background {
            gradient: Some(BgGradient { kind: BgGradientKind::Vertical, from: ArtColour::Hex(11, 15, 20), to: ArtColour::Hex(29, 18, 51), steps: 24 }),
            shapes: vec![
                BgShape::Glow { x: 2600, y: 700, r: 100, spread: 900, strength: 450, alpha: 100, c: ArtColour::Accent },
                BgShape::Dots { x: 0, y: 1200, w: 3200, h: 3600, step: 200, size: 10, alpha: 50, c: ArtColour::Dim },
                BgShape::Line { x1: 0, y1: 4200, x2: 3200, y2: 3800, w: 15, alpha: 40, c: ArtColour::Rim },
            ],
        }
    }

    #[test]
    fn a_normal_background_stays_small_in_the_lt_picture_of_a_page() {
        let sk = skin(pretty());
        let plain = lt_of(&by_name("Night Circuit").unwrap(), 0);
        let (size, chunks) = lt_of(&sk, 0);
        println!("LT of a page: plain colour {} bytes in {} chunk(s); gradient, glow, dots and a line {} bytes in {} chunk(s)", plain.0, plain.1, size, chunks);
        assert!(chunks <= 40, "{} chunks", chunks);
        assert!(size < 400_000, "{} bytes", size);
    }

    #[test]
    fn a_dimming_of_100_gives_the_same_lt_picture_as_no_background() {
        let sk = skin(pretty());
        let plain = lt_of(&by_name("Night Circuit").unwrap(), 0);
        assert_eq!(lt_of(&sk, 100), plain);
        let dimmed = lt_of(&sk, 60);
        println!("LT of a page with the dimming at 60 percent: {} bytes in {} chunk(s)", dimmed.0, dimmed.1);
        assert!(dimmed.1 <= 40);
    }
}
