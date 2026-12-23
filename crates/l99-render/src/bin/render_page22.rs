//! Command line renderer for the Page 22 preview (development and acceptance tool).
//!
//! render_page22 (--sample | --layout <layout.json>) --fonts <dir> --out <dir> [--skin <name>] [--glass on|off]
//!               [--clip-glass] [--status on|off] [--assets <dir>] [--reference <png>] [--name <file stem>]

use l99_core::layout::{parse_layout, PageSpec};

use l99_render::canvas::Canvas;
use l99_render::compare::{metrics, side_by_side};
use l99_render::fonts::Fonts;
use l99_render::page22::{render_page22, sample_page22_4x4, RenderOptions};
use std::path::PathBuf;

struct Args {
    layout: Option<PathBuf>,
    sample: bool,
    skin: String,
    glass: bool,
    bg_dim: Option<i32>,
    clip_glass: bool,
    status: bool,
    fonts: Option<PathBuf>,
    assets: Option<PathBuf>,
    out: PathBuf,
    reference: Option<PathBuf>,
    name: Option<String>,
}

fn on_off(key: &str, val: &str) -> Result<bool, String> {
    match val.to_lowercase().as_str() {
        "on" | "true" | "1" => Ok(true),
        "off" | "false" | "0" => Ok(false),
        _ => Err(format!("{} must be on or off, got {}", key, val)),
    }
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        layout: None,
        sample: false,
        skin: "Night Circuit".to_string(),
        glass: true,
        bg_dim: None,
        clip_glass: false,
        status: true,
        fonts: None,
        assets: None,
        out: PathBuf::from("."),
        reference: None,
        name: None,
    };
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < argv.len() {
        let key = argv[i].as_str();
        if key == "--sample" {
            a.sample = true;
            i += 1;
            continue;
        }
        if key == "--clip-glass" {
            a.clip_glass = true;
            i += 1;
            continue;
        }
        let val = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", key))?;
        match key {
            "--layout" => a.layout = Some(PathBuf::from(val)),
            "--skin" => a.skin = val,
            "--glass" => a.glass = on_off("--glass", &val)?,
            "--bg-dim" => a.bg_dim = Some(val.trim().parse::<i32>().map_err(|_| format!("--bg-dim must be a whole number from 0 to 100, got {}", val))?.max(0).min(100)),
            "--status" => a.status = on_off("--status", &val)?,
            "--fonts" => a.fonts = Some(PathBuf::from(val)),
            "--assets" => a.assets = Some(PathBuf::from(val)),
            "--out" => a.out = PathBuf::from(val),
            "--reference" => a.reference = Some(PathBuf::from(val)),
            "--name" => a.name = Some(val),
            other => return Err(format!("unknown argument {}", other)),
        }
        i += 2;
    }
    if !a.sample && a.layout.is_none() {
        return Err("give --sample or --layout <layout.json>".to_string());
    }
    Ok(a)
}

fn run() -> Result<i32, String> {
    let a = parse_args()?;
    let sk = l99_render::skins::find(&a.skin).ok_or_else(|| format!("unknown skin '{}'; known: Factory, Night Circuit, Preset 2, Preset 3, Gaming 3D", a.skin))?;
    let fdir = a.fonts.clone().ok_or_else(|| "--fonts <folder with Inter*.ttf> is required".to_string())?;
    let fonts = Fonts::load_dir(&fdir)?;
    println!("FONT_UI={}", fonts.ui_path.display());
    match &fonts.mono_path {
        Some(p) => println!("FONT_MONO={}", p.display()),
        None => println!("FONT_MONO=none"),
    }
    println!("TEXT_ENGINE={}", fonts.engine());
    println!("SKIN={}", sk.name);
    let mut layout_bg_dim: i32 = l99_core::pages::DEFAULT_BG_DIM;
    let spec: PageSpec = if a.sample {
        println!("INPUT=built-in sample (4x4)");
        sample_page22_4x4()
    } else {
        let path = a.layout.clone().ok_or_else(|| "no layout".to_string())?;
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let text = text.trim_start_matches('\u{feff}').to_string();
        let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: not valid JSON: {}", path.display(), e))?;
        let (spec, diag) = parse_layout(&v)?;
        if let Some(d) = v.get("bg_dim").and_then(|x| x.as_i64()) {
            layout_bg_dim = d.max(0).min(100) as i32;
        }
        println!("INPUT={}", path.display());
        for n in diag.notes.iter() {
            println!("LAYOUT {}", n);
        }
        spec
    };
    std::fs::create_dir_all(&a.out).map_err(|e| format!("{}: {}", a.out.display(), e))?;
    let mut opts = RenderOptions::new(a.glass);
    opts.clip_glass = a.clip_glass;
    opts.bg_dim = a.bg_dim.unwrap_or(layout_bg_dim);
    println!("BG_DIM={}", opts.bg_dim);
    opts.status_values = a.status;
    opts.assets_dir = a.assets.clone();
    let (cv, rep) = render_page22(&spec, &fonts, &sk, &opts);
    let stem = a.name.clone().unwrap_or_else(|| format!("PAGE22_RUST_GLASS_{}", if a.glass { "ON" } else { "OFF" }));
    let file = a.out.join(format!("{}.png", stem));
    cv.write_png(&file)?;
    for w in rep.warnings.iter() {
        println!("WARN {}", w);
    }
    println!("RENDER_OK file={} tiles={} warnings={} glass={}", file.display(), rep.tiles, rep.warnings.len(), a.glass);
    if let Some(rp) = &a.reference {
        let reference = Canvas::read_png(rp)?;
        let m = metrics(&reference, &cv, &spec);
        let cmp = a.out.join(format!("compare_{}.png", stem));
        side_by_side(&reference, &cv).write_png(&cmp)?;
        println!(
            "METRICS whole={:.2} body={:.2} frame={:.2} header={:.2} status={:.2} reference={} compare={}",
            m.whole,
            m.body,
            m.frame,
            m.header,
            m.status,
            rp.display(),
            cmp.display()
        );
    }
    Ok(0)
}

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
