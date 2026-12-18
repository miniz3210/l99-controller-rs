//! l99build: the firmware image built in Rust (P3a), offline. NEVER opens a device.
//!
//! l99build --base <bin> --base-sha256 <64 hex> --base-crc32 <8 hex> --fonts <dir> --skin <name> --out <folder>
//!          [--home-layout <json>] [--glass on|off] [--compare <bin>]
//!
//! 1. Opens the pinned base (the verified 4x4 image) and builds the skin pages (fwbuild::build_pages): Page 22 plate, Numpad, Play,
//!    Home and the timer pages, Real-Time Data, with the cross-page checks.
//! 2. Re-opens that result as the base of the next stage and applies the 35 status bar sprites of the skin (statusbar::apply and its
//!    gate) and the opaque Home copies (homebar::apply_flash2 and its gate).
//! 3. Writes OFFLINE_ONLY_RUST_<SKIN>_P3A_NOT_FOR_FLASH.bin, the pictures of the pages and a report. With --compare, the record blocks of
//!    stage 1 are compared page by page with another image (for example R4, made by the earlier builder from the same base).
//! Build it with --features vfont, like the image on the device.

use l99_core::pages::{default_home_layout, parse_home_layout};
use l99_fw::hash::{crc32_screen, sha256_hex};
use l99_fw::interface::{InterfaceFile, Profile};
use l99_fw::statusbar::{apply, gate, Sprite};
use l99_plugin::fwbuild::{build_pages, compare_structure};
use l99_render::fonts::Fonts;
use l99_render::statusbar::{argb4444_words, catalogue};
use std::io::Write;
use std::path::PathBuf;

fn main() {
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
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let (mut base, mut bsha, mut bcrc, mut fonts, mut skin, mut out, mut home, mut cmp) = (None, None, None, None, None, None, None, None);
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
    let home = match &home {
        Some(p) => {
            let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {}", p.display(), e))?;
            let v: serde_json::Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
            parse_home_layout(&v)?
        }
        None => default_home_layout(),
    };
    let mut lines: Vec<String> = Vec::new();
    let mut say = |l: String, lines: &mut Vec<String>| {
        println!("{}", l);
        lines.push(l);
    };
    say("L99BUILD P3a (offline; never opens a device)".to_string(), &mut lines);
    say(format!("SKIN={} TEXT_ENGINE={} GLASS={}", sk.name, fonts.engine(), glass), &mut lines);

    // ---- stage 1: pages
    let bytes = std::fs::read(&base).map_err(|e| format!("{}: {}", base.display(), e))?;
    let mut f = InterfaceFile::open_on_base(bytes, &bsha, bcrc).map_err(|e| format!("base refused: {}", e))?;
    say(format!("BASE={} SHA-256 {} CRC32 0x{:08X}", base.display(), bsha.to_uppercase(), bcrc), &mut lines);
    let rep = build_pages(&mut f, &sk, &fonts, &home, glass).map_err(|e| format!("pages refused: {}", e))?;
    for l in rep.lines.iter() {
        say(format!("  {}", l), &mut lines);
    }
    for (name, pic) in rep.pictures.iter() {
        pic.write_png(&out.join("pictures").join(format!("{}.png", name)))?;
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
    let fin = g.bytes().to_vec();
    let sha = sha256_hex(&fin);
    let crc = crc32_screen(&fin);
    let name = format!("OFFLINE_ONLY_RUST_{}_P3A_NOT_FOR_FLASH.bin", sk.name.replace(' ', "_").to_uppercase());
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
