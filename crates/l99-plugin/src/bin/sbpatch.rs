//! sbpatch: builds an OFFLINE image with the status bar in the chosen skin, from the trusted original, and proves what it changed.
//!
//! sbpatch --stock <UartTFT-II_Flash.bin> --fonts <dir> --skin <name> --out <report folder> [--image-out <folder>] [--dry-run]
//! sbpatch --base <a candidate image> --base-sha256 <64 hex> --base-crc32 <8 hex> --fonts <dir> --skin <name> --out <report folder> [--image-out <folder>] [--dry-run] [--flash2]
//!
//! --flash2 (base mode only): after the status bar patch and its gate, l99_fw::homebar gives the Home family pages 1, 2, 3 opaque copies of the 35 sprites
//! (the Main status bar no longer shows the Background picked in Screen customisations) and hides the two probe records of page 22; its own gate must pass.
//! The file is then written as OFFLINE_ONLY_MERGED_<SKIN>_FLASH2_NOT_FOR_FLASH.bin.
//!
//! BASE MODE (--base): the status bar sprites go on top of a candidate that the project built from the original (the merged build with the Width layouts, the skin on every page and the probe
//! records), pinned by its SHA-256 and screen CRC32. Every check then compares with THAT image: nothing but the 70 icon descriptors, the new sprite data after the candidate's project end and the
//! project size field may differ from it. The file is written as OFFLINE_ONLY_MERGED_<SKIN>_STATUSBAR_NOT_FOR_FLASH.bin.
//!
//! What it does: opens the trusted original (SHA-256 and tables are checked), draws the 35 status bar sprites of the skin, rounds them to
//! the screen's ARGB4444, appends them after the project's end and repoints the 35 icon descriptors in both language banks. The records
//! (positions, ids, icon ranges) are not changed. Then the output gate checks that nothing else differs from the original, the new art is
//! read back from both banks, and the status bar drawn from the image's own pixels is compared with the preview.
//!
//! The image is written (unless --dry-run) as OFFLINE_ONLY_STATUSBAR_<skin>_NOT_FOR_FLASH.bin into --image-out, which must not already
//! hold that file. THIS TOOL NEVER FLASHES AND NEVER OPENS A DEVICE. The original file is only read.


use l99_fw::hash::{crc32_screen, sha256_hex};
use l99_fw::interface::{InterfaceFile, Profile};
use l99_fw::statusbar::{apply, gate, Sprite};
use l99_plugin::sbtools::{demo_states, layer_from_words, placement, scale, sprite_sheet, stack, Report};
use l99_render::canvas::{Canvas, Layer};
use l99_render::fonts::Fonts;
use l99_render::statusbar::{argb4444_words, catalogue, draw_plate, draw_sprites, placed};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;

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
    let mut base: Option<PathBuf> = None;
    let mut base_sha: Option<String> = None;
    let mut base_crc: Option<String> = None;
    let mut fonts_dir: Option<PathBuf> = None;
    let mut out = PathBuf::from(".");
    let mut image_out: Option<PathBuf> = None;
    let mut skin_name = "Preset 3".to_string();
    let mut dry_run = false;
    let mut flash2 = false;
    let mut i = 0;
    while i < argv.len() {
        let key = argv[i].as_str();
        if key == "--dry-run" {
            dry_run = true;
            i += 1;
            continue;
        }
        if key == "--flash2" {
            flash2 = true;
            i += 1;
            continue;
        }
        let val = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", key))?;
        match key {
            "--stock" => stock = Some(PathBuf::from(val)),
            "--base" => base = Some(PathBuf::from(val)),
            "--base-sha256" => base_sha = Some(val),
            "--base-crc32" => base_crc = Some(val),
            "--fonts" => fonts_dir = Some(PathBuf::from(val)),
            "--skin" => skin_name = val,
            "--out" => out = PathBuf::from(val),
            "--image-out" => image_out = Some(PathBuf::from(val)),
            other => return Err(format!("unknown argument {}", other)),
        }
        i += 2;
    }
    let on_base = base.is_some();
    if flash2 && !on_base {
        return Err("--flash2 needs --base (it edits the merged candidate, never the original)".to_string());
    }
    if on_base == stock.is_some() {
        return Err("give exactly one of --stock <UartTFT-II_Flash.bin> and --base <image> (with --base-sha256 and --base-crc32)".to_string());
    }
    let (base_sha_text, base_crc_value) = if on_base {
        let s = base_sha.ok_or_else(|| "--base needs --base-sha256 <64 hex digits>".to_string())?;
        let c = base_crc.ok_or_else(|| "--base needs --base-crc32 <8 hex digits>".to_string())?;
        let v = u32::from_str_radix(c.trim_start_matches("0x"), 16).map_err(|_| format!("--base-crc32 {} is not hex", c))?;
        (s, v)
    } else {
        (String::new(), 0u32)
    };
    let stock: PathBuf = match (stock, base) {
        (Some(s), None) => s,
        (None, Some(b)) => b,
        _ => return Err("give exactly one of --stock and --base".to_string()),
    };
    let fdir = fonts_dir.ok_or_else(|| "--fonts <folder with Inter*.ttf> is required".to_string())?;
    let sk = l99_render::skins::find(&skin_name).ok_or_else(|| format!("unknown skin '{}'; known: the five built-in skins and the files in the skins folder", skin_name))?;
    let fonts = Fonts::load_dir(&fdir)?;
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
    let tag = sk.name.replace(' ', "_");
    let mut r = Report::new();
    let report_file = out.join(format!("sbpatch_{}.txt", tag));
    let t0 = std::time::Instant::now();

    r.line("SBPATCH (offline image, never flashes, never opens a device)");
    r.line(format!("SKIN={} TEXT_ENGINE={}", sk.name, fonts.engine()));
    r.line(format!("{}={}", if on_base { "BASE" } else { "STOCK" }, stock.display()));
    r.line(format!("MODE={}", if dry_run { "dry run: nothing is written" } else { "write an OFFLINE_ONLY ... NOT_FOR_FLASH image" }));
    let bytes = std::fs::read(&stock).map_err(|e| format!("{}: {}", stock.display(), e))?;
    let opened = if on_base { InterfaceFile::open_on_base(bytes, &base_sha_text, base_crc_value) } else { InterfaceFile::open_trusted(bytes) };
    let mut file = match opened {
        Ok(f) => f,
        Err(e) => {
            r.line(format!("BLOCKED: {}", e));
            r.line("PATCH_RESULT=BLOCKED");
            r.save(&report_file)?;
            return Ok(3);
        }
    };
    if on_base {
        r.line(format!("OPENED_ON_PINNED_BASE=YES (SHA-256 {}, screen CRC32 0x{:08X}; every check below compares with THIS image, not with the original)", base_sha_text.to_uppercase(), base_crc_value));
    } else {
        r.line(format!("OPENED_AS_TRUSTED=YES ({})", file.profile().name));
    }
    r.line(format!("PROJECT_END_BEFORE=0x{:08X}", file.project_end()));

    // ------------------------------------------------------------------------------------------ the sprites of the skin
    let cat = catalogue(&fonts, &sk);
    let mut sprites: Vec<Sprite> = Vec::new();
    for p in cat.iter() {
        sprites.push(Sprite { id: p.icon as usize, width: p.layer.w, height: p.layer.h, pixels: argb4444_words(&p.layer) });
    }
    r.line(format!("SPRITES_DRAWN={}", sprites.len()));
    let rep = match apply(&mut file, &sprites) {
        Ok(rp) => rp,
        Err(e) => {
            r.line(format!("BLOCKED: {}", e));
            r.line("PATCH_RESULT=BLOCKED");
            r.save(&report_file)?;
            return Ok(3);
        }
    };
    r.line("");
    r.line("PATCH");
    for l in rep.lines() {
        r.line(l);
    }

    // ------------------------------------------------------------------------------------------ the output gate
    r.line("");
    r.line("OUTPUT GATE");
    let g = gate(&file);
    for l in g.lines.iter() {
        r.line(l.clone());
    }
    for l in file.summary_lines() {
        r.line(l);
    }
    let mut blocked: Vec<String> = Vec::new();
    if !g.ok {
        blocked.push("the output gate has a FAIL line".to_string());
    }

    // ------------------------------------------------------------------------------------------ read back from both banks
    r.line("");
    r.line("READBACK of the new art from the patched image (both language banks)");
    let mut rt_bad = 0usize;
    let mut cache: HashMap<u16, Layer> = HashMap::new();
    for s in sprites.iter() {
        for bank in 0..2usize {
            match file.pixels(s.id, bank) {
                Ok(px) => {
                    if px != s.pixels {
                        rt_bad += 1;
                    }
                    if bank == 0 {
                        cache.insert(s.id as u16, layer_from_words(s.width, s.height, &px));
                    }
                }
                Err(_) => {
                    rt_bad += 1;
                }
            }
        }
    }
    r.line(format!("  icons read back: {} x 2 banks, differences: {}", sprites.len(), rt_bad));
    if rt_bad > 0 {
        blocked.push(format!("{} icon read-backs differ from the sprites", rt_bad));
    }

    // ------------------------------------------------------------------------------------------ preview equals install
    r.line("");
    r.line("PREVIEW EQUALS INSTALL: the bar drawn from the image's own pixels against the preview (rows 0..34), six states");
    let mut diff_total = 0usize;
    let mut place_bad = 0usize;
    let mut rows: Vec<Canvas> = Vec::new();
    for (label, st) in demo_states().iter() {
        let mut prev = Canvas::new(320, 34, sk.bg);
        draw_plate(&mut prev, &sk);
        draw_sprites(&mut prev, &fonts, &sk, st);
        let mut inst = Canvas::new(320, 34, sk.bg);
        draw_plate(&mut inst, &sk);
        let want = placement(st);
        for (id, x, y) in want.iter() {
            if let Some(l) = cache.get(id) {
                inst.over_layer(*x, *y, l);
            }
        }
        let got: Vec<(u16, i32, i32)> = placed(&fonts, &sk, st).iter().map(|p| (p.icon, p.x, p.y)).collect();
        if got != want {
            place_bad += 1;
        }
        let mut d = 0usize;
        for y in 0..34usize {
            for x in 0..320usize {
                if prev.get_u8(x, y) != inst.get_u8(x, y) {
                    d += 1;
                }
            }
        }
        diff_total += d;
        r.line(format!("  {:<52} differing pixels {}", label, d));
        rows.push(scale(&inst, 3));
    }
    r.line(format!("  total differing pixels: {}; states whose placement differs from the preview's: {}", diff_total, place_bad));
    if diff_total > 0 || place_bad > 0 {
        blocked.push("the status bar drawn from the image differs from the preview".to_string());
    }
    stack(&rows, 6).write_png(&out.join(format!("STATUSBAR_FROM_IMAGE_{}.png", tag)))?;
    let mut ids: Vec<u16> = cache.keys().cloned().collect();
    ids.sort();
    let sheet: Vec<Layer> = ids.iter().map(|k| cache[k].clone()).collect();
    sprite_sheet(&sheet, [40.0, 40.0, 48.0]).write_png(&out.join(format!("NEW_SPRITES_{}.png", tag)))?;
    r.line(format!("  pictures written: STATUSBAR_FROM_IMAGE_{}.png and NEW_SPRITES_{}.png", tag, tag));

    // ------------------------------------------------------------------------------------------ Flash 2 edits (after the status bar gate)
    if flash2 {
        r.line("");
        r.line("FLASH2 EDITS: opaque status bar copies for pages 1, 2, 3; probe records of page 22 hidden");
        match l99_fw::homebar::apply_flash2(&mut file) {
            Ok(rep2) => {
                for l in rep2.lines.iter() {
                    r.line(format!("  {}", l));
                }
                r.line(format!("  FLASH2_RECORD_WORDS={} FLASH2_COPIES={} FLASH2_MAX_ROW_DELTA={}", rep2.record_words, rep2.placed.len(), rep2.max_row_delta));
            }
            Err(e) => blocked.push(format!("flash2 edits refused: {}", e)),
        }
        r.line("");
        r.line("FLASH2 GATE");
        let g2 = l99_fw::homebar::gate(&file);
        for l in g2.lines.iter() {
            r.line(l.clone());
        }
        for l in file.summary_lines() {
            r.line(l);
        }
        if !g2.ok {
            blocked.push("the flash2 gate has a FAIL line".to_string());
        }
    }

    // ------------------------------------------------------------------------------------------ the image
    let sha = sha256_hex(file.bytes());
    let crc = crc32_screen(file.bytes());
    let total = file.bytes().len();
    r.line("");
    r.line("IMAGE");
    r.line(format!("  size {} bytes", total));
    r.line(format!("  SHA-256 {}", sha));
    r.line(format!("  screen CRC32 0x{:08X}", crc));
    r.line(format!("  PROJECT_END_AFTER=0x{:08X}", file.project_end()));
    if !blocked.is_empty() {
        for b in blocked.iter() {
            r.line(format!("BLOCKED_BECAUSE: {}", b));
        }
        r.line("PATCH_RESULT=BLOCKED (no image was written)");
        r.save(&report_file)?;
        return Ok(3);
    }
    if dry_run {
        r.line("DRY_RUN: no image was written");
    } else {
        let dir = image_out.ok_or_else(|| "--image-out <folder> is required unless --dry-run".to_string())?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        let name = if on_base && flash2 {
            format!("OFFLINE_ONLY_MERGED_{}_FLASH2_NOT_FOR_FLASH.bin", tag.to_uppercase())
        } else if on_base {
            format!("OFFLINE_ONLY_MERGED_{}_STATUSBAR_NOT_FOR_FLASH.bin", tag.to_uppercase())
        } else {
            format!("OFFLINE_ONLY_STATUSBAR_{}_NOT_FOR_FLASH.bin", tag)
        };
        let path = dir.join(&name);
        {
            let mut fh = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
            fh.write_all(file.bytes()).map_err(|e| format!("{}: {}", path.display(), e))?;
            fh.flush().map_err(|e| format!("{}: {}", path.display(), e))?;
        }
        r.line(format!("  WRITTEN={}", path.display()));
        // the new art once more, from the file on disk through a fresh parser
        drop(file);
        let back = std::fs::read(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let same = sha256_hex(&back) == sha;
        r.line(format!("  READBACK_FILE_SHA256_EQUAL={}", same));
        if !same {
            blocked.push("the file on disk differs from the image in memory".to_string());
        }
        let mut profile = Profile::screen_a();
        profile.stock_sha256 = None;
        if on_base {
            profile.anchor = None;
        }
        match InterfaceFile::open_with(back, profile) {
            Ok(g2) => {
                let mut bad = 0usize;
                for s in sprites.iter() {
                    for bank in 0..2usize {
                        match g2.pixels(s.id, bank) {
                            Ok(px) => {
                                if px != s.pixels {
                                    bad += 1;
                                }
                            }
                            Err(_) => {
                                bad += 1;
                            }
                        }
                    }
                }
                r.line(format!("  REOPENED_FROM_DISK=YES, icon read-back differences: {}", bad));
                if bad > 0 {
                    blocked.push("the reopened file has different icon pixels".to_string());
                }
                let ind = g2.indicators(1).map(|v| v.len()).unwrap_or(0);
                r.line(format!("  page 1 still has {} indicators", ind));
            }
            Err(e) => {
                r.line(format!("  REOPEN FAILED: {}", e));
                blocked.push("the written file could not be reopened".to_string());
            }
        }
    }
    r.line("");
    r.line("NOTES");
    if on_base {
        r.line("  - BASE MODE: the image is the pinned base plus the 35 status bar sprites. After a flash the screen must answer the verify step with 7E 31 and the screen CRC32 above;");
        r.line("    the CRC32 of the base is NOT the one to expect.");
    }
    r.line("  - The image is for OFFLINE use. Flashing it is a separate step that needs the owner's explicit approval, a verified original,");
    r.line("    the device identity check and the typed confirmation of the Firmware tab. Nothing here talks to a device.");
    r.line("  - The final verify value that the screen reports after a flash is the CRC32 of the image for the modified images flashed on 2026-12-11;");
    r.line("    for the original it was a different value (0x6209D25F). Expect the image CRC32 above, but a supervised first flash must confirm it.");
    r.line("  - Which icon of a pair is the on state (Caps, Num, padlock) and the battery thresholds are the firmware's; the sprites only give each state a picture.");
    for b in blocked.iter() {
        r.line(format!("BLOCKED_BECAUSE: {}", b));
    }
    r.line(format!("PATCH_RESULT={}", if blocked.is_empty() { "PASS" } else { "BLOCKED" }));
    r.line(format!("ELAPSED_MS={}", t0.elapsed().as_millis()));
    r.save(&report_file)?;
    Ok(if blocked.is_empty() { 0 } else { 3 })
}
