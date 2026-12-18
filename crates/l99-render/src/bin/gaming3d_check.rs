//! gaming3d_check: draws the Gaming 3D tiles, icons and pressed states with the Rust port and, when a folder of reference
//! pictures made by the current renderer is given, measures the difference of every picture (development and acceptance tool).
//!
//! gaming3d_check --out <dir> [--ref <dir>] [--fonts <dir>]
//!
//! Every picture is composited over the Gaming 3D page colour (7, 11, 20) and written as <name>.png. With --ref, the file of the
//! same name in that folder is compared: mean and largest channel difference and the share of pixels that differ by more than 16.
//! A side-by-side picture (Rust left, reference right) is written as <name>_vs.png. Nothing here touches a device.

use l99_render::canvas::{Canvas, Layer};
use l99_render::fonts::Fonts;
use l99_render::gaming3d::{pressed_state, render_icon, render_tile, DEFAULT_ACCENT, DEFAULT_BASE, DEFAULT_SECONDARY};
use l99_render::glass::render_glass;
use std::path::{Path, PathBuf};

const BG: [f32; 3] = [7.0, 11.0, 20.0];
pub const TILES: [(usize, usize); 4] = [(74, 94), (106, 100), (160, 100), (320, 100)];
pub const ICONS: [&str; 20] = [
    "email", "chrome", "teams", "calendar", "word", "excel", "powerpoint", "onedrive", "explorer", "calc", "notepad", "screenshot",
    "copy", "paste", "lock", "settings", "mute", "play", "prev", "next",
];
pub const ICON_SIZES: [usize; 2] = [30, 48];

fn on_bg(l: &Layer) -> Canvas {
    let mut c = Canvas::new(l.w, l.h, BG);
    c.over_layer(0, 0, l);
    c
}

fn diff(a: &Canvas, b: &Canvas) -> Result<(f64, f64, f64), String> {
    if a.w != b.w || a.h != b.h {
        return Err(format!("size {}x{} vs reference {}x{}", a.w, a.h, b.w, b.h));
    }
    let mut sum = 0.0f64;
    let mut max = 0.0f64;
    let mut big = 0usize;
    for y in 0..a.h {
        for x in 0..a.w {
            let p = a.get_u8(x, y);
            let q = b.get_u8(x, y);
            let mut m = 0.0f64;
            for k in 0..3 {
                let d = (p[k] as f64 - q[k] as f64).abs();
                sum += d;
                if d > m {
                    m = d;
                }
            }
            if m > max {
                max = m;
            }
            if m > 16.0 {
                big += 1;
            }
        }
    }
    let n = (a.w * a.h) as f64;
    Ok((sum / (n * 3.0), max, big as f64 * 100.0 / n))
}

fn side(a: &Canvas, b: &Canvas) -> Canvas {
    let mut c = Canvas::new(a.w * 2 + 4, a.h.max(b.h), [255.0, 0.0, 255.0]);
    for y in 0..a.h {
        for x in 0..a.w {
            let v = a.get(x, y);
            c.fill_rect_incl(x as i32, y as i32, x as i32, y as i32, v);
        }
    }
    for y in 0..b.h {
        for x in 0..b.w {
            let v = b.get(x, y);
            let xx = (a.w + 4 + x) as i32;
            c.fill_rect_incl(xx, y as i32, xx, y as i32, v);
        }
    }
    c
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

fn run() -> Result<i32, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut out: Option<PathBuf> = None;
    let mut refd: Option<PathBuf> = None;
    let mut fonts_dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < argv.len() {
        let v = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", argv[i]))?;
        match argv[i].as_str() {
            "--out" => out = Some(PathBuf::from(v)),
            "--ref" => refd = Some(PathBuf::from(v)),
            "--fonts" => fonts_dir = Some(PathBuf::from(v)),
            o => return Err(format!("unknown argument {}", o)),
        }
        i += 2;
    }
    let out = out.ok_or("--out is required")?;
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
    let fonts = match &fonts_dir {
        Some(d) => Some(Fonts::load_dir(d)?),
        None => None,
    };
    let mut pics: Vec<(String, Layer)> = Vec::new();
    for (w, h) in TILES.iter() {
        let t = render_tile(*w, *h, DEFAULT_ACCENT, DEFAULT_SECONDARY, DEFAULT_BASE);
        pics.push((format!("pressed_{}x{}", w, h), pressed_state(&t, DEFAULT_ACCENT)));
        let mut tg = t.clone();
        tg.over(0, 0, &render_glass(*w, *h));
        pics.push((format!("tile_glass_{}x{}", w, h), tg));
        pics.push((format!("tile_{}x{}", w, h), t));
    }
    for s in ICON_SIZES.iter() {
        for name in ICONS.iter() {
            pics.push((format!("icon_{}_{}", name, s), render_icon(name, *s, DEFAULT_ACCENT, DEFAULT_SECONDARY, fonts.as_ref())));
        }
    }
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("GAMING3D_CHECK pictures {} fonts {}", pics.len(), if fonts.is_some() { "yes" } else { "no (letter icons have no letters)" }));
    let mut compared = 0usize;
    let mut worst = 0.0f64;
    for (name, l) in pics.iter() {
        let c = on_bg(l);
        c.write_png(&out.join(format!("{}.png", name)))?;
        if let Some(r) = &refd {
            let p: &Path = &r.join(format!("{}.png", name));
            if !p.is_file() {
                lines.push(format!("MISSING_REF {}", name));
                continue;
            }
            let rc = Canvas::read_png(p)?;
            match diff(&c, &rc) {
                Ok((mean, max, big)) => {
                    compared += 1;
                    if mean > worst {
                        worst = mean;
                    }
                    lines.push(format!("DIFF {:<28} mean {:>6.2}  max {:>5.0}  pixels>16 {:>6.2}%", name, mean, max, big));
                    side(&c, &rc).write_png(&out.join(format!("{}_vs.png", name)))?;
                }
                Err(e) => lines.push(format!("SIZE_MISMATCH {} {}", name, e)),
            }
        }
    }
    if refd.is_some() {
        lines.push(format!("COMPARED {} WORST_MEAN {:.2}", compared, worst));
    }
    lines.push("RESULT=DONE (report only; acceptance is the owner's visual check of the _vs pictures)".to_string());
    for l in lines.iter() {
        println!("{}", l);
    }
    std::fs::write(out.join("gaming3d_report.txt"), lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    Ok(0)
}
