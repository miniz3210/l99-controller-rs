//! l99build: the firmware image built in Rust (P3a), offline. NEVER opens a device.
//!
//! l99build --base <bin> --base-sha256 <64 hex> --base-crc32 <8 hex> --fonts <dir> --skin <name> --out <folder>
//!          [--home-layout <json>] [--layout22 <json>] [--glass on|off] [--compare <bin>]
//!
//! With --layout22 (P3b) Page 22 is drawn from the Designer's Width layout; without it only its plate is renewed.
//!
//! 1. Opens the pinned base (the verified 4x4 image) and builds the skin pages (fwbuild::build_pages): Page 22 plate, Numpad, Play,
//!    Home and the timer pages, Real-Time Data, with the cross-page checks.
//! 2. Re-opens that result as the base of the next stage and applies the 35 status bar sprites of the skin (statusbar::apply and its
//!    gate) and the opaque Home copies (homebar::apply_flash2 and its gate).
//! 3. Writes OFFLINE_ONLY_RUST_<SKIN>_P3A_NOT_FOR_FLASH.bin, the pictures of the pages and a report. With --compare, the record blocks of
//!    stage 1 are compared page by page with another image (for example R4, made by the earlier builder from the same base).
//! Build it with --features vfont, like the image on the device.

use l99_core::layout::parse_layout;
use l99_core::pages::{default_home_layout, parse_home_layout};
use l99_fw::hash::{crc32_screen, sha256_hex};
use l99_fw::interface::{InterfaceFile, Profile};
use l99_fw::statusbar::{apply, gate, Sprite};
use l99_plugin::fwbuild::{build_pages, compare_structure};
use l99_render::fonts::Fonts;
use l99_render::statusbar::{argb4444_words, catalogue};
use std::io::Write;
use std::path::PathBuf;


fn audit_b0(g: &InterfaceFile, path: &std::path::Path) -> Result<(), String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let old = InterfaceFile::open_on_base(b, "F51F3C3469E8FC8F7DE1029C126742ECD9CE142FF02F6835C28F814C0D88860D", 0x6B41D674).map_err(|e| e.to_string())?;
    let buttons = g.touch_buttons(22).map_err(|e| e.to_string())?;
    let hits: Vec<_> = buttons.iter().filter(|t| (t.x1,t.y1,t.x2,t.y2)==(0,80,79,179) && t.code==0x40).collect();
    if hits.len()!=1 { return Err("Expected one B0 touch record".into()); }
    let ids = [hits[0].up,hits[0].down];
    if ids!=[400,401] || ids.iter().any(|i| *i>=g.icon_count()) || g.icon_count()!=old.icon_count() { return Err("Unexpected icon table".into()); }
    for p in 0..30 {
        let (d,t)=g.page_ranges(p).map_err(|e| e.to_string())?;
        let (od,ot)=old.page_ranges(p).map_err(|e| e.to_string())?;
        if g.bytes()[d]!=old.bytes()[od] || g.bytes()[t]!=old.bytes()[ot] { return Err(format!("Page {p} records changed")); }
        let bd=g.background(p).map_err(|e| e.to_string())?;
        let ob=old.background(p).map_err(|e| e.to_string())?;
        if (bd.width,bd.height,bd.format)!=(ob.width,ob.height,ob.format) { return Err(format!("Page {p} background shape changed")); }
        if p!=22 && bd.size==0 && ob.size==0 { continue; }
        let a=g.background_bytes(p).map_err(|e| e.to_string())?;
        let b=old.background_bytes(p).map_err(|e| e.to_string())?;
        if p!=22 { if a!=b { return Err(format!("Page {p} background changed")); } continue; }
        let x=l99_fw::lt::decode(a).map_err(|e| e.to_string())?;
        let y=l99_fw::lt::decode(b).map_err(|e| e.to_string())?;
        if (x.width,x.height,y.width,y.height)!=(320,480,320,480) || x.pixels.len()!=153600 || y.pixels.len()!=153600 { return Err("Page 22 background size changed".into()); }
        let mut changed=0;
        for (i,(a,b)) in x.pixels.iter().zip(&y.pixels).enumerate() {
            if a!=b {
                if !(80..180).contains(&(i/320)) || i%320>=80 { return Err(format!("Page 22 pixel outside B0 changed: {i}")); }
                changed+=1;
            }
        }
        if changed==0 { return Err("B0 background did not change".into()); }
        println!("B0_BACKGROUND_CHANGED_PIXELS={changed}");
    }
    for i in 0..g.icon_count() {
        for bank in 0..2 {
            let x=g.icon(i,bank).map_err(|e| e.to_string())?;
            let y=old.icon(i,bank).map_err(|e| e.to_string())?;
            if (x.width,x.height,x.format,x.size)!=(y.width,y.height,y.format,y.size) { return Err(format!("Icon {i} bank {bank} shape changed")); }
            let a=g.bytes().get(x.byte_range()).ok_or("Candidate icon out of bounds")?;
            let b=old.bytes().get(y.byte_range()).ok_or("Baseline icon out of bounds")?;
            if (a!=b)!=ids.contains(&i) { return Err(format!("Unexpected pixel result for icon {i} bank {bank}")); }
        }
    }
    println!("B0_ONLY_AUDIT=PASS RECORDS=30/30 B0_ICONS={ids:?} BANKS=2");
    Ok(())
}

const B0_SHA: &str = "31B3E8C3E0AA3510FE3380C65FDDC55739671EF7F59AC9DC33F2C5D743C35BEC";
const B0_CRC: u32 = 0x6AC8BF83;

/// The only differences from the approved Flash 2 image (B0): the 16 rectangle words of the four S3 records, the top 28 rows of the Page 22
/// background (the plate without the accent lines) and rows 286..480 of the Page 19 background (the CPU and GPU panels 8 px higher).
/// Everything else (display and touch blocks of the 30 pages, the other backgrounds, both icon banks with their art) must be the same.
fn background_rows_only(g: &InterfaceFile, old: &InterfaceFile, page: usize, rows: std::ops::Range<usize>) -> Result<usize, String> {
    let a = l99_fw::lt::decode(g.background_bytes(page).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let b = l99_fw::lt::decode(old.background_bytes(page).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if (a.width, a.height, b.width, b.height) != (320, 480, 320, 480) || a.pixels.len() != 153600 || b.pixels.len() != 153600 {
        return Err(format!("S3 audit: page {page} background is not 320x480"));
    }
    let mut n = 0usize;
    for (i, (x, y)) in a.pixels.iter().zip(b.pixels.iter()).enumerate() {
        if x != y {
            if !rows.contains(&(i / 320)) { return Err(format!("S3 audit: page {page} background pixel outside rows {:?} changed (row {})", rows, i / 320)); }
            n += 1;
        }
    }
    if n == 0 { return Err(format!("S3 audit: page {page} background did not change (the fix was not applied)")); }
    Ok(n)
}
fn audit_s3(g: &InterfaceFile, path: &std::path::Path) -> Result<(), String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let old = InterfaceFile::open_on_base(b, B0_SHA, B0_CRC).map_err(|e| e.to_string())?;
    if g.icon_count() != old.icon_count() || g.bytes().len() != old.bytes().len() { return Err("S3 audit: icon table or file size differs from the approved image".into()); }
    let (mut n22, mut n19) = (0usize, 0usize);
    for p in 0..30 {
        let (d, t) = g.page_ranges(p).map_err(|e| e.to_string())?;
        let (od, ot) = old.page_ranges(p).map_err(|e| e.to_string())?;
        if g.bytes()[d] != old.bytes()[od] { return Err(format!("S3 audit: page {p} display records differ")); }
        let mut expect = old.bytes()[ot.clone()].to_vec();
        if p == 22 {
            let recs = old.touch_records(22).map_err(|e| e.to_string())?;
            if recs.len() != 19 { return Err("S3 audit: page 22 does not have 19 touch records".into()); }
            for (i, code, rect) in l99_plugin::fwbuild::S3_RECTS.iter() {
                let r = &recs[*i];
                let rel = r.offset - ot.start;
                if r.length != 16 || expect[rel..rel + 8].iter().any(|v| *v != 0) || (expect[rel + 8] as usize | (expect[rel + 9] as usize) << 8) != *code {
                    return Err(format!("S3 audit: record {i} of the approved image is not the hidden button 0x{code:02X}"));
                }
                for (k, v) in rect.iter().enumerate() { expect[rel + 2 * k] = (*v & 0xFF) as u8; expect[rel + 2 * k + 1] = (*v >> 8) as u8; }
            }
        }
        if g.bytes()[t] != expect[..] { return Err(format!("S3 audit: page {p} touch records differ from the approved image plus the S3 rectangles")); }
        let bd = g.background(p).map_err(|e| e.to_string())?;
        let ob = old.background(p).map_err(|e| e.to_string())?;
        if (bd.width, bd.height, bd.format) != (ob.width, ob.height, ob.format) { return Err(format!("S3 audit: page {p} background shape differs")); }
        if p == 22 { n22 = background_rows_only(g, &old, 22, 0..28)?; }
        else if p == 19 { n19 = background_rows_only(g, &old, 19, 286..480)?; }
        else if (bd.size != ob.size) || (bd.size > 0 && g.background_bytes(p).map_err(|e| e.to_string())? != old.background_bytes(p).map_err(|e| e.to_string())?) { return Err(format!("S3 audit: page {p} background differs")); }
    }
    for i in 0..g.icon_count() {
        for bank in 0..2 {
            let x = g.icon(i, bank).map_err(|e| e.to_string())?;
            let y = old.icon(i, bank).map_err(|e| e.to_string())?;
            if (x.width, x.height, x.format, x.size) != (y.width, y.height, y.format, y.size) { return Err(format!("S3 audit: icon {i} bank {bank} shape differs")); }
            if x.size > 0 && g.bytes().get(x.byte_range()) != old.bytes().get(y.byte_range()) { return Err(format!("S3 audit: icon {i} bank {bank} art differs")); }
        }
    }
    println!("S3_ONLY_AUDIT=PASS RECORDS=30/30 CHANGED_RECORDS=4 WORDS=16 PAGE22_PIXELS={n22} PAGE19_PIXELS={n19} BASELINE={}", &B0_SHA[..8]);
    Ok(())
}

pub(crate) fn main() {
    let code = match run() {
        Ok(c) => c,
        Err(e) => {
            println!("RESULT=FAIL {}", e);
            2
        }
    };
    std::process::exit(code);
}

fn run() -> Result<i32, String> {
    let argv: Vec<String> = std::env::args().skip(if std::env::args().nth(1).as_deref()==Some("--l99-offline-build") {2} else {1}).collect();
    let (mut base, mut bsha, mut bcrc, mut fonts, mut skin, mut out, mut home, mut cmp) = (None, None, None, None, None, None, None, None);
    let mut lay22: Option<PathBuf> = None;
    let mut assets: Option<PathBuf> = None;
    let mut b0_baseline: Option<PathBuf> = None;
    let mut s3_baseline: Option<PathBuf> = None;
    let mut hid_experiment: Option<String> = None;
    let mut glass = true;
    let mut i = 0;
    while i < argv.len() {
        let v = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", argv[i]))?;
        match argv[i].as_str() {
            "--base" => base = Some(PathBuf::from(v)),
            "--base-sha256" => bsha = Some(v),
            "--base-crc32" => bcrc = Some(v),
            "--fonts" => fonts = Some(PathBuf::from(v)),
            "--skin" => skin = Some(v),
            "--out" => out = Some(PathBuf::from(v)),
            "--home-layout" => home = Some(PathBuf::from(v)),
            "--compare" => cmp = Some(PathBuf::from(v)),
            "--layout22" => lay22 = Some(PathBuf::from(v)),
            "--assets" => assets = Some(PathBuf::from(v)),
            "--b0-baseline" => b0_baseline = Some(PathBuf::from(v)),
            "--s3-baseline" => s3_baseline = Some(PathBuf::from(v)),
            "--hid-experiment" => hid_experiment = Some(v),
            "--glass" => glass = v.eq_ignore_ascii_case("on"),
            o => return Err(format!("unknown argument {}", o)),
        }
        i += 2;
    }
    let base = base.ok_or("--base is required")?;
    let bsha = bsha.ok_or("--base-sha256 is required")?;
    let bcrc = u32::from_str_radix(bcrc.ok_or("--base-crc32 is required")?.trim_start_matches("0x"), 16).map_err(|_| "--base-crc32 is not hex".to_string())?;
    let fdir = fonts.ok_or("--fonts is required")?;
    let skin_name = skin.ok_or("--skin is required")?;
    let out = out.ok_or("--out is required")?;
    std::fs::create_dir_all(out.join("pictures")).map_err(|e| e.to_string())?;
    let sk = l99_render::skins::find(&skin_name).ok_or_else(|| format!("unknown skin {}", skin_name))?;
    let fonts = Fonts::load_dir(&fdir)?;
    let home_name = home.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "built-in default".to_string());
    let home = match &home {
        Some(p) => {
            let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {}", p.display(), e))?;
            let v: serde_json::Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
            parse_home_layout(&v)?
        }
        None => default_home_layout(),
    };
    let spec22 = match &lay22 {
        Some(p) => {
            let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {}", p.display(), e))?;
            let v: serde_json::Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
            Some(parse_layout(&v)?.0)
        }
        None => None,
    };
    let mut lines: Vec<String> = Vec::new();
    let mut say = |l: String, lines: &mut Vec<String>| {
        println!("{}", l);
        lines.push(l);
    };
    say("L99BUILD (offline; never opens a device)".to_string(), &mut lines);
    say(format!("SKIN={} TEXT_ENGINE={} GLASS={}", sk.name, fonts.engine(), glass), &mut lines);

    // ---- stage 1: pages
    let bytes = std::fs::read(&base).map_err(|e| format!("{}: {}", base.display(), e))?;
    let mut f = InterfaceFile::open_on_base(bytes, &bsha, bcrc).map_err(|e| format!("base refused: {}", e))?;
    say(format!("BASE={} SHA-256 {} CRC32 0x{:08X}", base.display(), bsha.to_uppercase(), bcrc), &mut lines);
    say(format!("HOME_LAYOUT={} LAYOUT22={}", home_name, lay22.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "none (plate only)".to_string())), &mut lines);
    let rep = build_pages(&mut f, &sk, &fonts, &home, glass, spec22.as_ref(), assets.as_deref()).map_err(|e| format!("pages refused: {}", e))?;
    for l in rep.lines.iter() {
        say(format!("  {}", l), &mut lines);
    }
    for (name, pic) in rep.pictures.iter() {
        pic.write_png(&out.join("pictures").join(format!("{}.png", name)))?;
    }
    let s3 = match hid_experiment.as_deref() {
        None => false,
        Some("s3") => true,
        Some(o) => return Err(format!("unknown HID experiment {} (only s3)", o)),
    };
    if s3 {
        if spec22.is_none() { return Err("--hid-experiment s3 needs --layout22".into()); }
        for l in l99_plugin::fwbuild::apply_s3_overlap(&mut f).map_err(|e| format!("S3 refused: {}", e))?.iter() {
            say(format!("  {}", l), &mut lines);
        }
    }
    let stage1 = f.bytes().to_vec();
    let s1_sha = sha256_hex(&stage1);
    let s1_crc = crc32_screen(&stage1);
    say(format!("STAGE1 SHA-256 {} CRC32 0x{:08X}", s1_sha, s1_crc), &mut lines);
    if let Some(c) = &cmp {
        let cb = std::fs::read(c).map_err(|e| format!("{}: {}", c.display(), e))?;
        let mut pr = Profile::screen_a();
        pr.stock_sha256 = None;
        pr.anchor = None;
        let cf = InterfaceFile::open_with(cb, pr).map_err(|e| e.to_string())?;
        say(format!("COMPARE stage 1 with {} (report, not a gate)", c.display()), &mut lines);
        for l in compare_structure(&f, &cf).map_err(|e| e.to_string())?.iter() {
            say(format!("  {}", l), &mut lines);
        }
    }
    drop(f);

    // ---- stage 2: status bar and the opaque Home copies
    let mut g = InterfaceFile::open_on_base(stage1, &s1_sha, s1_crc).map_err(|e| e.to_string())?;
    let mut sprites: Vec<Sprite> = Vec::new();
    for p in catalogue(&fonts, &sk).iter() {
        sprites.push(Sprite { id: p.icon as usize, width: p.layer.w, height: p.layer.h, pixels: argb4444_words(&p.layer) });
    }
    let ar = apply(&mut g, &sprites).map_err(|e| format!("status bar refused: {}", e))?;
    for l in ar.lines().iter() {
        say(format!("  {}", l), &mut lines);
    }
    let g1 = gate(&g);
    for l in g1.lines.iter() {
        say(format!("  SB {}", l), &mut lines);
    }
    if !g1.ok {
        say("RESULT=BLOCKED (status bar gate)".to_string(), &mut lines);
        std::fs::write(out.join("l99build_report.txt"), lines.join("\n") + "\n").map_err(|e| e.to_string())?;
        return Ok(3);
    }
    let hr = l99_fw::homebar::apply_flash2(&mut g).map_err(|e| format!("homebar refused: {}", e))?;
    for l in hr.lines.iter() {
        say(format!("  {}", l), &mut lines);
    }
    let g2 = l99_fw::homebar::gate(&g);
    for l in g2.lines.iter() {
        say(format!("  HB {}", l), &mut lines);
    }
    if !g2.ok {
        say("RESULT=BLOCKED (homebar gate)".to_string(), &mut lines);
        std::fs::write(out.join("l99build_report.txt"), lines.join("\n") + "\n").map_err(|e| e.to_string())?;
        return Ok(3);
    }
    if let Some(p) = &b0_baseline { if s3 { return Err("--b0-baseline cannot be used with --hid-experiment s3 (use --s3-baseline)".into()); } audit_b0(&g, p)?; }
    if s3 {
        match &s3_baseline { Some(p) => audit_s3(&g, p)?, None => return Err("--hid-experiment s3 needs --s3-baseline <the approved Flash 2 image>".into()) }
    }
    let fin = g.bytes().to_vec();
    let sha = sha256_hex(&fin);
    let crc = crc32_screen(&fin);
    let stage = if s3 { "S3" } else if lay22.is_some() { "P3B" } else { "P3A" };
    let name = format!("OFFLINE_ONLY_RUST_{}_{}_NOT_FOR_FLASH.bin", sk.name.replace(' ', "_").to_uppercase(), stage);
    let path = out.join(&name);
    {
        let mut fh = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
        fh.write_all(&fin).map_err(|e| e.to_string())?;
    }
    let back = std::fs::read(&path).map_err(|e| e.to_string())?;
    if sha256_hex(&back) != sha {
        return Err("the file on disk differs from the image in memory".to_string());
    }
    say(format!("IMAGE={}", path.display()), &mut lines);
    say(format!("SIZE={} SHA-256 {} SCREEN_CRC32 0x{:08X}", fin.len(), sha, crc), &mut lines);
    say("RESULT=PASS (offline image; flashing it needs the owner's authorisation)".to_string(), &mut lines);
    std::fs::write(out.join("l99build_report.txt"), lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    Ok(0)
}
