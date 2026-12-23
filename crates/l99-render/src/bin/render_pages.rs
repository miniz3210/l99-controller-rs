//! Command line renderer for the Stage 2 pages (development and acceptance tool).
//!
//! render_pages --fonts <dir> --out <dir> [--page all|home|play|numpad|data] [--skin <name>] [--home-layout <home_layout.json>]
//!              [--glass on|off] [--clip-glass on|off] [--text on|off] [--status on|off] [--name <file stem>]
//! Glass is on and clipped by default.

use l99_core::pages::{default_home_layout, parse_home_layout, HomeLayout};

use l99_render::fonts::Fonts;
use l99_render::pages::{montage, PageOptions, Painter};
use std::path::PathBuf;

struct Args {
    page: String,
    skin: String,
    fonts: Option<PathBuf>,
    out: PathBuf,
    home_layout: Option<PathBuf>,
    glass: bool,
    clip: bool,
    text: bool,
    status: bool,
    bg_dim: Option<i32>,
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
        page: "all".to_string(),
        skin: "Preset 3".to_string(),
        fonts: None,
        out: PathBuf::from("."),
        home_layout: None,
        glass: true,
        clip: true,
        text: true,
        status: true,
        bg_dim: None,
        name: None,
    };
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < argv.len() {
        let key = argv[i].as_str();
        let val = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", key))?;
        match key {
            "--page" => a.page = val.to_lowercase(),
            "--skin" => a.skin = val,
            "--fonts" => a.fonts = Some(PathBuf::from(val)),
            "--out" => a.out = PathBuf::from(val),
            "--home-layout" => a.home_layout = Some(PathBuf::from(val)),
            "--glass" => a.glass = on_off(key, &val)?,
            "--clip-glass" => a.clip = on_off(key, &val)?,
            "--text" => a.text = on_off(key, &val)?,
            "--status" => a.status = on_off(key, &val)?,
            "--bg-dim" => a.bg_dim = Some(val.trim().parse::<i32>().map_err(|_| format!("--bg-dim must be a whole number from 0 to 100, got {}", val))?.max(0).min(100)),
            "--name" => a.name = Some(val),
            other => return Err(format!("unknown argument {}", other)),
        }
        i += 2;
    }
    Ok(a)
}

fn load_layout(a: &Args) -> Result<HomeLayout, String> {
    match &a.home_layout {
        None => {
            println!("HOME_LAYOUT=built-in (4 columns, 3 rows)");
            Ok(default_home_layout())
        }
        Some(p) => {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {}", p.display(), e))?;
            let text = text.trim_start_matches('\u{feff}').to_string();
            let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: not valid JSON: {}", p.display(), e))?;
            let h = parse_home_layout(&v).map_err(|e| format!("{}: {}", p.display(), e))?;
            println!("HOME_LAYOUT={} cols={} rows={} saved_glass={:?}", p.display(), h.cols, h.rows, h.glass);
            Ok(h)
        }
    }
}

fn run() -> Result<i32, String> {
    let a = parse_args()?;
    let sk = l99_render::skins::find(&a.skin).ok_or_else(|| format!("unknown skin '{}'; known: Factory, Night Circuit, Preset 2, Preset 3, Gaming 3D", a.skin))?;
    let fdir = a.fonts.clone().ok_or_else(|| "--fonts <folder with Inter*.ttf> is required".to_string())?;
    let fonts = Fonts::load_dir(&fdir)?;
    println!("TEXT_ENGINE={}", fonts.engine());
    println!("SKIN={} GLASS={} CLIP_GLASS={} TEXT={} STATUS={}", sk.name, a.glass, a.clip, a.text, a.status);
    let lay = load_layout(&a)?;
    std::fs::create_dir_all(&a.out).map_err(|e| format!("{}: {}", a.out.display(), e))?;
    let mut opts = PageOptions::new();
    opts.glass = a.glass;
    opts.bg_dim = a.bg_dim.unwrap_or_else(|| lay.bg_dim.unwrap_or(l99_core::pages::DEFAULT_BG_DIM));
    println!("BG_DIM={}", opts.bg_dim);
    opts.clip_glass = a.clip;
    opts.text = a.text;
    opts.status_values = a.status;
    let tag = format!("{}_GLASS_{}{}", sk.name.replace(' ', "_"), if a.glass { "ON" } else { "OFF" }, if a.text { "" } else { "_NOTEXT" });
    let mut painter = Painter::new(&fonts, &sk, &opts);
    let want = |p: &str| a.page == "all" || a.page == p;
    let mut made: Vec<(&str, l99_render::canvas::Canvas)> = Vec::new();
    if want("home") {
        let t = std::time::Instant::now();
        let cv = painter.render_home(&lay);
        println!("PAGE home {} ms", t.elapsed().as_millis());
        made.push(("HOME", cv));
    }
    if want("play") {
        let t = std::time::Instant::now();
        let cv = painter.render_play(&lay.headers);
        println!("PAGE play {} ms", t.elapsed().as_millis());
        made.push(("PLAY", cv));
    }
    if want("data") {
        let t = std::time::Instant::now();
        let cv = painter.render_data(&lay.headers);
        println!("PAGE data {} ms", t.elapsed().as_millis());
        made.push(("DATA", cv));
    }
    if want("numpad") {
        let t = std::time::Instant::now();
        let cv = painter.render_numpad(&lay.headers);
        println!("PAGE numpad {} ms", t.elapsed().as_millis());
        made.push(("NUMPAD", cv));
    }
    if made.is_empty() {
        return Err(format!("unknown --page {}", a.page));
    }
    for w in painter.warnings.iter() {
        println!("WARN {}", w);
    }
    for (n, cv) in made.iter() {
        let stem = match &a.name {
            Some(s) => format!("{}_{}", s, n),
            None => format!("{}_{}", n, tag),
        };
        let file = a.out.join(format!("{}.png", stem));
        cv.write_png(&file)?;
        println!("PAGE_OK {} file={}", n, file.display());
    }
    if made.len() > 1 {
        let refs: Vec<&l99_render::canvas::Canvas> = made.iter().map(|m| &m.1).collect();
        let m = montage(&refs);
        let file = a.out.join(format!("{}.png", a.name.clone().unwrap_or_else(|| format!("FOUR_{}", tag))));
        m.write_png(&file)?;
        println!("MONTAGE_OK file={}", file.display());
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
