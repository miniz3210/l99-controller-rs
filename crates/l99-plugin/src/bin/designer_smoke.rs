//! designer_smoke: runs the exact code of the plugin's Designer that draws the previews and builds offline images, without OpenDeck and without a device.
//!
//! designer_smoke --fonts <dir> --out <dir> --skin <name> [--tools <dir>] [--layout <layout.json>] [--home-layout <home_layout.json>] [--assets <dir>]
//!                [--stock <UartTFT-II_Flash.bin>]
//! * previews: draws the pages and Page 22 the way the plugin does (in the plugin when built with `inproc`, else with the tools of `--tools`);
//! * with `inproc` AND `--tools`: draws everything a second way too, with the separate programs, and compares the pictures byte by byte;
//! * with `--stock`: builds the status bar image of the skin from the user's original as a DRY RUN (nothing is written) and prints the checks.
//! It only writes into --out and only reads the other files.

use l99_core::skin;
use l99_plugin::designer_render::{default_backend, ensure_fonts, png_size, render_page22_with, render_pages_with, resolve_fonts, Backend};
use l99_plugin::glass::{effective_page22, home_effective};
use l99_plugin::firmware_build::build_trusted;
use std::path::{Path, PathBuf};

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

fn read_json(p: &Path) -> Result<serde_json::Value, String> {
    let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {}", p.display(), e))?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {}", p.display(), e))
}

fn same_files(a: &Path, b: &Path, names: &[&str]) -> (usize, Vec<String>) {
    let mut equal = 0usize;
    let mut diff: Vec<String> = Vec::new();
    for n in names.iter() {
        match (std::fs::read(a.join(n)), std::fs::read(b.join(n))) {
            (Ok(x), Ok(y)) if x == y => equal += 1,
            (Ok(_), Ok(_)) => diff.push(format!("{} differs", n)),
            _ => diff.push(format!("{} missing in one of the folders", n)),
        }
    }
    (equal, diff)
}

fn run() -> Result<i32, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let (mut tools, mut fonts, mut out, mut skin_name) = (String::new(), String::new(), PathBuf::from("."), "Preset 3".to_string());
    let (mut layout, mut home, mut assets, mut stock) = (None::<PathBuf>, None::<PathBuf>, PathBuf::new(), None::<PathBuf>);
    let mut i = 0;
    while i < argv.len() {
        let key = argv[i].as_str();
        let val = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", key))?;
        match key {
            "--tools" => tools = val,
            "--fonts" => fonts = val,
            "--out" => out = PathBuf::from(val),
            "--skin" => skin_name = val,
            "--layout" => layout = Some(PathBuf::from(val)),
            "--home-layout" => home = Some(PathBuf::from(val)),
            "--assets" => assets = PathBuf::from(val),
            "--stock" => stock = Some(PathBuf::from(val)),
            other => return Err(format!("unknown argument {}", other)),
        }
        i += 2;
    }
    let tools_dir = PathBuf::from(&tools);
    let fonts_dir = ensure_fonts(&resolve_fonts(&fonts, None, Path::new("."))).map_err(|e| format!("FONTS_NOT_AVAILABLE {}", e))?;
    println!("BACKEND={:?} FONTS={} TOOLS={}", default_backend(), fonts_dir.display(), if tools.is_empty() { "(not given)".to_string() } else { tools.clone() });
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
    let mut failed = 0;
    let page_names = ["EMULATED_PAGE01_WITH_WIDGETS.png", "EMULATED_PAGE01.png", "EMULATED_PAGE18.png", "EMULATED_PAGE19_WITH_WIDGETS.png", "EMULATED_PAGE21.png"];
    let have_tools = !tools.is_empty();

    if let Some(h) = home.as_ref() {
        let v = read_json(h)?;
        let glass = home_effective(&v);
        let dir = out.join("pages");
        match render_pages_with(default_backend(), &tools_dir, &fonts_dir, h, &dir, &skin_name, glass) {
            Ok(log) => {
                println!("PAGES_OK skin={} glass={} {}", skin_name, glass, log);
                for n in page_names.iter() {
                    println!("  {} size={:?}", n, png_size(&dir.join(n)));
                }
            }
            Err(e) => {
                println!("PAGES_FAILED {}", e);
                failed += 1;
            }
        }
        if cfg!(feature = "inproc") && have_tools {
            let dir2 = out.join("pages_spawn");
            match render_pages_with(Backend::Spawn, &tools_dir, &fonts_dir, h, &dir2, &skin_name, glass) {
                Ok(_) => {
                    let (eq, diff) = same_files(&dir, &dir2, &page_names);
                    println!("PAGES_INPROC_EQUALS_TOOL equal={} of {} {}", eq, page_names.len(), if diff.is_empty() { "PASS".to_string() } else { format!("FAIL {:?}", diff) });
                    if !diff.is_empty() {
                        failed += 1;
                    }
                }
                Err(e) => {
                    println!("PAGES_TOOL_FAILED {}", e);
                    failed += 1;
                }
            }
        }
    }
    if let Some(l) = layout.as_ref() {
        let v = read_json(l)?;
        let glass = effective_page22(l.parent().unwrap_or(Path::new(".")), &v);
        let dir = out.join("page22");
        match render_page22_with(default_backend(), &tools_dir, &fonts_dir, &assets, l, &dir, &skin_name, glass) {
            Ok(log) => {
                println!("PAGE22_OK skin={} glass={} {}", skin_name, glass, log);
                println!("  PAGE22_FULL_320x480.png size={:?}", png_size(&dir.join("PAGE22_FULL_320x480.png")));
            }
            Err(e) => {
                println!("PAGE22_FAILED {}", e);
                failed += 1;
            }
        }
        if cfg!(feature = "inproc") && have_tools {
            let dir2 = out.join("page22_spawn");
            match render_page22_with(Backend::Spawn, &tools_dir, &fonts_dir, &assets, l, &dir2, &skin_name, glass) {
                Ok(_) => {
                    let (eq, diff) = same_files(&dir, &dir2, &["PAGE22_FULL_320x480.png"]);
                    println!("PAGE22_INPROC_EQUALS_TOOL equal={} of 1 {}", eq, if diff.is_empty() { "PASS".to_string() } else { format!("FAIL {:?}", diff) });
                    if !diff.is_empty() {
                        failed += 1;
                    }
                }
                Err(e) => {
                    println!("PAGE22_TOOL_FAILED {}", e);
                    failed += 1;
                }
            }
        }
    }
    if let Some(sp) = stock.as_ref() {
        match l99_render::skins::find(&skin_name) {
            None => {
                println!("FIRMWARE_BUILD_SKIPPED unknown skin {}", skin_name);
                failed += 1;
            }
            Some(sk) => {
                let r = build_trusted(sp, &fonts_dir, &sk, None);
                for l in r.lines.iter() {
                    println!("firmware | {}", l);
                }
                println!("FIRMWARE_BUILD_RESULT={} skin={} sha256={} crc32=0x{:08X}", if r.ok { "PASS" } else { "FAIL" }, skin::norm_name(&skin_name), r.sha256, r.crc32);
                if !r.ok {
                    failed += 1;
                }
            }
        }
    }
    println!("SMOKE_RESULT={}", if failed == 0 { "PASS" } else { "FAIL" });
    Ok(if failed == 0 { 0 } else { 3 })
}
