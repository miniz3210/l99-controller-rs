//! sbprobe: READ-ONLY survey of the trusted original screen image, for step B (writing the status bar into the firmware).
//!
//! sbprobe --stock <UartTFT-II_Flash.bin> --out <folder>
//!
//! It only READS the image. It never writes to it, never opens a COM port or USB device, never runs a flash tool, never uses the network.
//! It checks that the original is what the patcher expects (hash, tables, the 35 status bar icons, the records of the status bar pages, the
//! room for new art), looks at the page backgrounds behind the status bar, and writes pictures of the factory sprites.
//! Result lines: PROBE_RESULT=PASS or PROBE_RESULT=BLOCKED with the reasons.

use l99_fw::hash::{crc32_screen, sha256_hex};
use l99_fw::interface::{InterfaceFile, FORMAT_ARGB4444, PADDING_END, PAGE_COUNT, STOCK_SIZE};
use l99_fw::lt;
use l99_plugin::sbtools::{canvas_from_rgb565, demo_states, fnv, layer_from_words, placement, scale, sprite_sheet, stack, Report};
use l99_render::canvas::{Canvas, Layer};
use l99_render::statusbar::{icon_ids, icon_size};
use std::collections::HashMap;
use std::path::PathBuf;

/// The status bar indicators the survey of the trusted image found: id, x, y, first icon, last icon.
const EXPECTED_IND: [(usize, usize, usize, usize, usize); 7] =
    [(1, 84, 10, 7, 8), (2, 109, 10, 9, 13), (3, 135, 10, 5, 6), (4, 160, 10, 3, 4), (5, 186, 10, 1, 2), (7, 256, 14, 21, 21), (8, 277, 11, 14, 20)];

fn main() {
    let code = match run() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("ERROR: {}", e);
            2
        }
    };
    std::process::exit(code);
}

fn run() -> Result<i32, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut stock: Option<PathBuf> = None;
    let mut out = PathBuf::from(".");
    let mut cmp_image: Option<PathBuf> = None;
    let mut cmp_label = "other image".to_string();
    let mut i = 0;
    while i < argv.len() {
        let key = argv[i].as_str();
        let val = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", key))?;
        match key {
            "--stock" => stock = Some(PathBuf::from(val)),
            "--out" => out = PathBuf::from(val),
            "--other" => cmp_image = Some(PathBuf::from(val)),
            "--other-label" => cmp_label = val,
            other => return Err(format!("unknown argument {}", other)),
        }
        i += 2;
    }
    let stock = stock.ok_or_else(|| "--stock <UartTFT-II_Flash.bin> is required".to_string())?;
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
    let mut r = Report::new();
    let mut blocked: Vec<String> = Vec::new();
    let t0 = std::time::Instant::now();

    let bytes = std::fs::read(&stock).map_err(|e| format!("{}: {}", stock.display(), e))?;
    r.line("SBPROBE (read only: the image is only read)");
    r.line(format!("IMAGE={}", stock.display()));
    r.line(format!("SIZE={} (the trusted size is {})", bytes.len(), STOCK_SIZE));
    r.line(format!("SHA256={}", sha256_hex(&bytes)));
    r.line(format!("CRC32_SCREEN=0x{:08X} (of the whole file; the survey of 2026-12-14 found 0x4DEEF87B)", crc32_screen(&bytes)));
    let f = match InterfaceFile::open_trusted(bytes) {
        Ok(f) => f,
        Err(e) => {
            r.line(format!("BLOCKED: {}", e));
            r.line("PROBE_RESULT=BLOCKED");
            r.save(&out.join("sbprobe.txt"))?;
            return Ok(3);
        }
    };
    r.line(format!("OPENED_AS_TRUSTED=YES ({})", f.profile().name));
    r.line(format!("ICON_TABLE=0x{:08X} ICON_COUNT={} PAGE_TABLE=0x{:08X} BACKGROUND_TABLE=0x{:08X}", f.icon_table(), f.icon_count(), f.page_table(), f.background_table()));
    r.line(format!("PROJECT_END=0x{:08X} (new art may go from there to 0x{:08X})", f.project_end(), PADDING_END));
    r.line("ANCHOR: icon 341 (the Mini Numpad '1' key) has the expected descriptor in both banks");

    // ------------------------------------------------------------------------------------------ icons
    r.line("");
    r.line("ICONS (the 35 status bar icons, bank 0; bank 1 must be identical)");
    let mut sum = 0usize;
    let mut layers: HashMap<u16, Layer> = HashMap::new();
    for id16 in icon_ids() {
        let id = id16 as usize;
        let pair = (f.icon(id, 0), f.icon(id, 1));
        let (a, b) = match pair {
            (Ok(a), Ok(b)) => (a, b),
            _ => {
                blocked.push(format!("icon {} cannot be read", id));
                continue;
            }
        };
        let mut notes: Vec<String> = Vec::new();
        if a != b {
            notes.push("THE TWO LANGUAGE BANKS DIFFER".to_string());
            blocked.push(format!("icon {}: the two language banks differ", id));
        }
        if a.format != FORMAT_ARGB4444 {
            notes.push(format!("format {} is not ARGB4444", a.format));
            blocked.push(format!("icon {}: format {} is not ARGB4444", id, a.format));
        }
        if a.size != a.width * a.height * 2 {
            notes.push("size is not width x height x 2".to_string());
            blocked.push(format!("icon {}: size {} is not {}x{}x2", id, a.size, a.width, a.height));
        }
        match icon_size(id16) {
            Some((w, h)) => {
                if (a.width, a.height) != (w, h) {
                    notes.push(format!("the preview draws {}x{}", w, h));
                    blocked.push(format!("icon {}: the image has {}x{}, the preview draws {}x{}", id, a.width, a.height, w, h));
                }
            }
            None => {
                blocked.push(format!("icon {}: the preview has no size for it", id));
            }
        }
        if a.address + a.size > f.project_end() {
            notes.push("data lies beyond the project end".to_string());
            blocked.push(format!("icon {}: data lies beyond the project end", id));
        }
        sum += a.size;
        r.line(format!(
            "  icon {:>2} {:>2}x{:<2} format {} size {:>4} at 0x{:08X}  {}",
            id,
            a.width,
            a.height,
            a.format,
            a.size,
            a.address,
            if notes.is_empty() { "ok".to_string() } else { notes.join("; ") }
        ));
        if let Ok(px) = f.pixels(id, 0) {
            layers.insert(id16, layer_from_words(a.width, a.height, &px));
        }
    }
    r.line(format!("ICON_DATA_TOTAL={} bytes (the patch writes this much new art)", sum));

    // ------------------------------------------------------------------------------------------ room for new art
    r.line("");
    r.line("ROOM FOR NEW ART");
    let end = f.project_end();
    let start = (end + 3) & !3usize;
    let limit = PADDING_END.min(f.bytes().len());
    let first_nonzero = if start < limit { f.bytes()[start..limit].iter().position(|&b| b != 0) } else { None };
    match first_nonzero {
        None => r.line(format!("  padding 0x{:08X}..0x{:08X} is all zero ({} bytes free)", start, limit, limit.saturating_sub(start))),
        Some(p) => {
            r.line(format!("  the padding is NOT empty: first non-zero byte at 0x{:08X}", start + p));
            blocked.push(format!("the padding is not empty at 0x{:08X}", start + p));
        }
    }
    let need = sum + 35 * 3;
    r.line(format!("  needed at most {} bytes (art plus alignment), free {}", need, limit.saturating_sub(start)));
    if limit.saturating_sub(start) < need {
        blocked.push("not enough free padding for the 35 icons".to_string());
    }

    // ------------------------------------------------------------------------------------------ records
    r.line("");
    r.line("RECORDS (indicators 7, clock, battery digits) on every page");
    let mut status_pages: Vec<usize> = Vec::new();
    let mut digits_somewhere = false;
    let mut page1_ok = false;
    for page in 0..PAGE_COUNT {
        let got = (f.indicators(page), f.clocks(page), f.digit_widgets(page));
        let (ind, clk, dig) = match got {
            (Ok(a), Ok(b), Ok(c)) => (a, b, c),
            _ => {
                r.line(format!("  page {:>2}: the records cannot be read", page));
                blocked.push(format!("page {}: the records cannot be read", page));
                continue;
            }
        };
        let mut found = 0usize;
        let mut missing: Vec<String> = Vec::new();
        for (id, x, y, first, last) in EXPECTED_IND.iter() {
            if ind.iter().any(|n| n.id == *id && n.x == *x && n.y == *y && n.first == *first && n.last == *last) {
                found += 1;
            } else if ind.iter().any(|n| n.id == *id) {
                missing.push(format!("indicator {} is different", id));
            } else {
                missing.push(format!("indicator {} missing", id));
            }
        }
        let clock_ok = clk.iter().any(|c| c.x == 12 && c.y == 10 && c.first == 30 && c.last == 43 && c.glyphs == 5);
        let digits_ok = dig.iter().any(|d| d.x == 253 && d.y == 12 && d.first == 30 && d.last == 39);
        if found > 0 || clock_ok || digits_ok {
            status_pages.push(page);
        }
        if page == 1 {
            page1_ok = found == 7 && clock_ok;
        }
        if digits_ok {
            digits_somewhere = true;
        }
        r.line(format!(
            "  page {:>2}: indicators {}/7, clock {}, battery digits {}{}",
            page,
            found,
            if clock_ok { "ok" } else { "-" },
            if digits_ok { "ok" } else { "-" },
            if found > 0 && !missing.is_empty() { format!("  ({})", missing.join(", ")) } else { String::new() }
        ));
    }
    r.line(format!("STATUS_BAR_PAGES={:?} ({} pages)", status_pages, status_pages.len()));
    if !page1_ok {
        blocked.push("page 1 does not have all 7 indicators and the clock at the expected positions".to_string());
    }
    if !digits_somewhere {
        blocked.push("no page has the battery digits widget at the expected position (right edge 253, y 12)".to_string());
    }

    // ------------------------------------------------------------------------------------------ backgrounds
    r.line("");
    r.line("BACKGROUNDS behind the status bar (top 40 rows of every status bar page, if the picture is an LT picture)");
    let mut groups: Vec<(u64, Vec<usize>, Canvas)> = Vec::new();
    let mut detail_done = false;
    for page in status_pages.iter() {
        let page = *page;
        let bg = match f.background(page) {
            Ok(b) => b,
            Err(e) => {
                r.line(format!("  page {:>2}: {}", page, e));
                continue;
            }
        };
        let desc = format!("page {:>2}: 0x{:08X} {}x{} size {} format {}", page, bg.address, bg.width, bg.height, bg.size, bg.format);
        if bg.format != 3 {
            r.line(format!("  {} (not an LT picture, not decoded)", desc));
            continue;
        }
        let raw = match f.background_bytes(page) {
            Ok(b) => b,
            Err(e) => {
                r.line(format!("  {} ({})", desc, e));
                continue;
            }
        };
        let dec = match lt::decode(raw) {
            Ok(d) => d,
            Err(e) => {
                r.line(format!("  {} ({})", desc, e));
                continue;
            }
        };
        let rows = 40usize.min(dec.height);
        let band = 34usize.min(dec.height);
        let hash = fnv(&dec.pixels[..band * dec.width]);
        r.line(format!("  {} decoded, top band hash {:016X}", desc, hash));
        if !detail_done {
            detail_done = true;
            r.line(format!("  rows of page {} (distinct colours, left / middle / right pixel as RGB565):", page));
            for y in 18..band {
                let row = &dec.pixels[y * dec.width..(y + 1) * dec.width];
                let mut distinct: Vec<u16> = Vec::new();
                for v in row.iter() {
                    if !distinct.contains(v) {
                        distinct.push(*v);
                    }
                }
                r.line(format!("    row {:>2}: {:>3} colours, 0x{:04X} / 0x{:04X} / 0x{:04X}", y, distinct.len(), row[0], row[dec.width / 2], row[dec.width - 1]));
            }
        }
        let existing = groups.iter().position(|g| g.0 == hash);
        match existing {
            Some(k) => groups[k].1.push(page),
            None => {
                let cv = canvas_from_rgb565(dec.width, rows, &dec.pixels[..rows * dec.width]);
                groups.push((hash, vec![page], cv));
            }
        }
    }
    for (k, g) in groups.iter().enumerate() {
        r.line(format!("  PLATE_GROUP {}: pages {:?} have the same top band", k, g.1));
    }
    if !groups.is_empty() {
        let rows: Vec<Canvas> = groups.iter().map(|g| scale(&g.2, 2)).collect();
        let file = out.join("PLATE_TOP_GROUPS.png");
        stack(&rows, 6).write_png(&file)?;
        r.line(format!("  PLATE_TOP_GROUPS.png written ({} groups, first group on top)", groups.len()));
        let big = scale(&groups[0].2, 4);
        big.write_png(&out.join("PLATE_FIRST_GROUP_4X.png"))?;
    }
    // the Background slot that the Home page may use to wipe the patches under its widgets
    let slot = 0x0418_0000usize;
    let cap = 0x6_0000usize;
    if slot + cap <= f.bytes().len() {
        let s = &f.bytes()[slot..slot + cap];
        let nz = s.iter().filter(|&&b| b != 0).count();
        r.line(format!("  BACKGROUND_SLOT 0x{:08X}: {} of {} bytes are not zero", slot, nz, cap));
        if nz > 0 {
            let size = (s[0] as usize) | ((s[1] as usize) << 8) | ((s[2] as usize) << 16) | ((s[3] as usize) << 24);
            let w = (s[4] as usize) | ((s[5] as usize) << 8);
            let h = (s[6] as usize) | ((s[7] as usize) << 8);
            if size == 307_200 && w == 320 && h == 480 && s.len() >= 11 + size {
                let mut px: Vec<u16> = Vec::with_capacity(320 * 40);
                for k in 0..320 * 40 {
                    px.push((s[11 + 2 * k] as u16) | ((s[12 + 2 * k] as u16) << 8));
                }
                scale(&canvas_from_rgb565(320, 40, &px), 3).write_png(&out.join("BACKGROUND_SLOT_TOP.png"))?;
                r.line("  BACKGROUND_SLOT_TOP.png written (the slot holds a 320 x 480 picture)");
            } else {
                r.line("  the slot is not empty but does not look like a 320 x 480 picture container");
            }
        }
    }

    // ------------------------------------------------------------------------------------------ pictures of the factory sprites
    r.line("");
    if let Some(op) = cmp_image.as_ref() {
        r.line("");
        r.line(format!("COMPARE the page backgrounds behind the status bar with: {} ({})", cmp_label, op.display()));
        match std::fs::read(op) {
            Err(e) => r.line(format!("  cannot read it: {}", e)),
            Ok(ob) => {
                let mut prof = l99_fw::interface::Profile::screen_a();
                prof.stock_sha256 = None;
                prof.anchor = None;
                match InterfaceFile::open_with(ob, prof) {
                    Err(e) => r.line(format!("  not opened as a screen image: {}", e)),
                    Ok(g) => {
                        r.line(format!("  SHA-256 {}", sha256_hex(g.bytes())));
                        r.line(format!("  project end 0x{:08X} (the original's is 0x{:08X})", g.project_end(), f.project_end()));
                        let bytes_hash = |x: &[u8]| -> u64 {
                            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
                            for v in x.iter() {
                                h ^= *v as u64;
                                h = h.wrapping_mul(0x0000_0100_0000_01B3);
                            }
                            h
                        };
                        let top = |data: Option<&[u8]>, fmt: usize| -> Option<u64> {
                            if fmt != 3 {
                                return None;
                            }
                            let d = lt::decode(data?).ok()?;
                            let rows_n = 34usize.min(d.height);
                            Some(fnv(&d.pixels[..rows_n * d.width]))
                        };
                        let mut different: Vec<usize> = Vec::new();
                        let mut shown = false;
                        for page in status_pages.iter() {
                            let page = *page;
                            let (a, b) = match (f.background(page), g.background(page)) {
                                (Ok(a), Ok(b)) => (a, b),
                                _ => {
                                    r.line(format!("  page {:>2}: a background descriptor cannot be read", page));
                                    continue;
                                }
                            };
                            let same_desc = a == b;
                            let pa = f.background_bytes(page).ok();
                            let pb = g.background_bytes(page).ok();
                            let pic = match (pa, pb) {
                                (Some(x), Some(y)) => {
                                    if x.len() == y.len() && bytes_hash(x) == bytes_hash(y) {
                                        "same"
                                    } else {
                                        "DIFFERENT"
                                    }
                                }
                                (None, None) => "neither has a picture",
                                _ => "DIFFERENT (only one has a picture)",
                            };
                            let ta = top(pa, a.format);
                            let tb = top(pb, b.format);
                            let band_state = match (ta, tb) {
                                (Some(x), Some(y)) => {
                                    if x == y {
                                        "same"
                                    } else {
                                        "DIFFERENT"
                                    }
                                }
                                (None, Some(_)) => "DIFFERENT (only the other has a picture)",
                                (Some(_), None) => "DIFFERENT (only the original has a picture)",
                                (None, None) => "no picture to compare",
                            };
                            let flag = !same_desc || pic.starts_with("DIFFERENT") || band_state.starts_with("DIFFERENT");
                            if flag {
                                different.push(page);
                            }
                            r.line(format!(
                                "  page {:>2}: original fmt {} size {} | other fmt {} size {} | picture bytes {} | top 34 rows {}",
                                page, a.format, a.size, b.format, b.size, pic, band_state
                            ));
                            if flag && !shown && b.format == 3 {
                                if let Some(y) = pb {
                                    if let Ok(d) = lt::decode(y) {
                                        shown = true;
                                        r.line(format!("  rows 18..34 of the other image's page {} (distinct colours, left / middle / right pixel as RGB565):", page));
                                        let last = 34usize.min(d.height);
                                        for yy in 18..last {
                                            let row = &d.pixels[yy * d.width..(yy + 1) * d.width];
                                            let mut distinct: Vec<u16> = Vec::new();
                                            for v in row.iter() {
                                                if !distinct.contains(v) {
                                                    distinct.push(*v);
                                                }
                                            }
                                            r.line(format!("    row {:>2}: {:>3} colours, 0x{:04X} / 0x{:04X} / 0x{:04X}", yy, distinct.len(), row[0], row[d.width / 2], row[d.width - 1]));
                                        }
                                        let rows_n = 40usize.min(d.height);
                                        let cv = canvas_from_rgb565(d.width, rows_n, &d.pixels[..rows_n * d.width]);
                                        let file = out.join(format!("OTHER_PAGE{}_TOP.png", page));
                                        scale(&cv, 3).write_png(&file)?;
                                        r.line(format!("  {} written (top 40 rows at 3x)", file.display()));
                                    }
                                }
                            }
                        }
                        r.line(format!("  status bar pages whose background differs from the original: {:?}", different));
                        r.line("  (the status bar patch changes no background; this shows what the other image drew behind the bars)");
                    }
                }
            }
        }
    }
    r.line("");
    r.line("PICTURES of the factory sprites");
    let mut ordered: Vec<u16> = layers.keys().cloned().collect();
    ordered.sort();
    let sheet_layers: Vec<Layer> = ordered.iter().map(|k| layers[k].clone()).collect();
    sprite_sheet(&sheet_layers, [40.0, 40.0, 48.0]).write_png(&out.join("STOCK_ICONS_SHEET.png"))?;
    r.line(format!("  STOCK_ICONS_SHEET.png written ({} icons, ids {:?})", ordered.len(), ordered));
    let mut rows: Vec<Canvas> = Vec::new();
    for (_label, st) in demo_states().iter() {
        let mut cv = Canvas::new(320, 34, [10.0, 12.0, 18.0]);
        for (id, x, y) in placement(st).iter() {
            if let Some(l) = layers.get(id) {
                cv.over_layer(*x, *y, l);
            }
        }
        rows.push(scale(&cv, 3));
    }
    stack(&rows, 6).write_png(&out.join("STOCK_BAR_STATES.png"))?;
    r.line("  STOCK_BAR_STATES.png written: the factory sprites placed as the records say, on a neutral plate (the device's plate is not drawn here)");

    // ------------------------------------------------------------------------------------------ result
    r.line("");
    for b in blocked.iter() {
        r.line(format!("BLOCKED_BECAUSE: {}", b));
    }
    r.line(format!("PROBE_RESULT={}", if blocked.is_empty() { "PASS" } else { "BLOCKED" }));
    r.line("READ_ONLY=YES (the image was only read)");
    r.line(format!("ELAPSED_MS={}", t0.elapsed().as_millis()));
    r.save(&out.join("sbprobe.txt"))?;
    Ok(if blocked.is_empty() { 0 } else { 3 })
}
