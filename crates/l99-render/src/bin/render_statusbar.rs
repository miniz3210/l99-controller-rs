//! Renders the status bar of the preview for the five skins, so that its shapes can be judged on their own.
//!
//! render_statusbar --fonts <dir> --out <dir> [--skin all|<name>] [--raw on|off]
//! Writes, per skin, STATUSBAR_STATES_<skin>.png (six states at 3x: receiver, cable, BT1, BT2, BT3, empty battery),
//! STATUSBAR_SPRITES_<skin>.png (all 35 sprites at 4x) with STATUSBAR_SPRITES_<skin>.txt (icon numbers, names, sizes, slots),
//! and STATUSBAR_ALL_SKINS.png (default state of every skin). The sprites are rounded to the screen's ARGB4444 unless --raw on.

use l99_core::skin::SkinParams;
use l99_render::canvas::Canvas;
use l99_render::fonts::Fonts;
use l99_render::statusbar::{catalogue, draw_plate, draw_sprites, draw_sprites_raw, quantise_argb4444, Conn, TbState};
use std::path::PathBuf;

fn on_off(key: &str, val: &str) -> Result<bool, String> {
    match val.to_lowercase().as_str() {
        "on" | "true" | "1" => Ok(true),
        "off" | "false" | "0" => Ok(false),
        _ => Err(format!("{} must be on or off, got {}", key, val)),
    }
}

fn scale(src: &Canvas, k: usize) -> Canvas {
    let mut out = Canvas::new(src.w * k, src.h * k, [0.0, 0.0, 0.0]);
    for y in 0..out.h {
        for x in 0..out.w {
            let s = ((y / k) * src.w + x / k) * 3;
            let o = (y * out.w + x) * 3;
            out.px[o] = src.px[s];
            out.px[o + 1] = src.px[s + 1];
            out.px[o + 2] = src.px[s + 2];
        }
    }
    out
}

fn blit(dst: &mut Canvas, src: &Canvas, x0: usize, y0: usize) {
    for y in 0..src.h {
        for x in 0..src.w {
            if x0 + x < dst.w && y0 + y < dst.h {
                let s = (y * src.w + x) * 3;
                let o = ((y0 + y) * dst.w + x0 + x) * 3;
                dst.px[o] = src.px[s];
                dst.px[o + 1] = src.px[s + 1];
                dst.px[o + 2] = src.px[s + 2];
            }
        }
    }
}

fn stack(rows: &[Canvas], gap: usize) -> Canvas {
    let w = rows.iter().map(|r| r.w).max().unwrap_or(1);
    let h: usize = rows.iter().map(|r| r.h).sum::<usize>() + gap * rows.len().saturating_sub(1);
    let mut out = Canvas::new(w, h, [30.0, 30.0, 30.0]);
    let mut y = 0;
    for r in rows.iter() {
        blit(&mut out, r, 0, y);
        y += r.h + gap;
    }
    out
}

fn bar_canvas(fonts: &Fonts, sk: &SkinParams, st: &TbState, raw: bool) -> Canvas {
    // the bar is 34 rows: the screen's sprites reach down to row 32
    let mut cv = Canvas::new(320, 34, sk.bg);
    draw_plate(&mut cv, sk);
    if raw {
        draw_sprites_raw(&mut cv, fonts, sk, st);
    } else {
        draw_sprites(&mut cv, fonts, sk, st);
    }
    cv
}

fn states() -> Vec<(&'static str, TbState)> {
    let d = TbState::default();
    vec![
        ("default: receiver 2.4G", d.clone()),
        ("cable, Caps and Num on, Mac, padlock closed, full", TbState { conn: Conn::Cable, caps: true, num: true, mac: true, padlock: true, pct: 100, ..d.clone() }),
        ("BT1, Caps on", TbState { conn: Conn::Bt(1), caps: true, hour: 9, minute: 30, ..d.clone() }),
        ("BT2, low battery", TbState { conn: Conn::Bt(2), hour: 7, minute: 5, pct: 12, ..d.clone() }),
        ("BT3, charging", TbState { conn: Conn::Bt(3), hour: 23, minute: 59, pct: 60, charging: true, ..d.clone() }),
        ("empty battery", TbState { hour: 0, minute: 0, pct: 5, ..d.clone() }),
    ]
}

fn sprite_sheet(fonts: &Fonts, sk: &SkinParams, raw: bool, txt: &mut String) -> Canvas {
    let cat = catalogue(fonts, sk);
    let mut tiles: Vec<Canvas> = Vec::new();
    for p in cat.iter() {
        let mut layer = p.layer.clone();
        if !raw {
            quantise_argb4444(&mut layer);
        }
        let mut t = Canvas::new(layer.w + 6, layer.h + 6, sk.bg);
        t.over_layer(3, 3, &layer);
        tiles.push(scale(&t, 4));
        txt.push_str(&format!("{}  {}x{}  slot x={} y={}\n", p.name, p.layer.w, p.layer.h, p.x, p.y));
    }
    let width = 1240usize;
    let mut positions: Vec<(usize, usize)> = Vec::new();
    let (mut x, mut y, mut row_h) = (8usize, 8usize, 0usize);
    for t in tiles.iter() {
        if x + t.w + 8 > width {
            x = 8;
            y += row_h + 8;
            row_h = 0;
        }
        positions.push((x, y));
        x += t.w + 8;
        row_h = row_h.max(t.h);
    }
    let mut sheet = Canvas::new(width, y + row_h + 8, [30.0, 30.0, 30.0]);
    for (i, t) in tiles.iter().enumerate() {
        blit(&mut sheet, t, positions[i].0, positions[i].1);
    }
    sheet
}

fn run() -> Result<i32, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let (mut fonts_dir, mut out, mut skin_arg, mut raw) = (None, PathBuf::from("."), "all".to_string(), false);
    let mut i = 0;
    while i < argv.len() {
        let key = argv[i].as_str();
        let val = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", key))?;
        match key {
            "--fonts" => fonts_dir = Some(PathBuf::from(val)),
            "--out" => out = PathBuf::from(val),
            "--skin" => skin_arg = val,
            "--raw" => raw = on_off(key, &val)?,
            other => return Err(format!("unknown argument {}", other)),
        }
        i += 2;
    }
    let fdir = fonts_dir.ok_or_else(|| "--fonts <folder with Inter*.ttf> is required".to_string())?;
    let fonts = Fonts::load_dir(&fdir)?;
    println!("TEXT_ENGINE={}", fonts.engine());
    println!("SPRITES={}", if raw { "raw (not rounded)" } else { "rounded to ARGB4444, as the screen shows them" });
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
    let skins: Vec<SkinParams> = if skin_arg.to_lowercase() == "all" {
        let (all, problems) = l99_render::skins::all_with_user();
        for p in problems.iter() {
            println!("SKIN_PROBLEM {}", p);
        }
        all
    } else {
        vec![l99_render::skins::find(&skin_arg).ok_or_else(|| format!("unknown skin '{}'", skin_arg))?]
    };
    let mut firsts: Vec<Canvas> = Vec::new();
    for sk in skins.iter() {
        let tag = sk.name.replace(' ', "_");
        let mut rows: Vec<Canvas> = Vec::new();
        for (label, st) in states().iter() {
            let cv = bar_canvas(&fonts, sk, st, raw);
            if label.starts_with("default") {
                firsts.push(scale(&cv, 3));
            }
            rows.push(scale(&cv, 3));
        }
        let file = out.join(format!("STATUSBAR_STATES_{}.png", tag));
        stack(&rows, 6).write_png(&file)?;
        println!("STATES_OK {} file={}", sk.name, file.display());
        let mut names = String::new();
        let sheet = sprite_sheet(&fonts, sk, raw, &mut names);
        let sfile = out.join(format!("STATUSBAR_SPRITES_{}.png", tag));
        sheet.write_png(&sfile)?;
        std::fs::write(out.join(format!("STATUSBAR_SPRITES_{}.txt", tag)), names).map_err(|e| e.to_string())?;
        println!("SPRITES_OK {} file={}", sk.name, sfile.display());
    }
    if firsts.len() > 1 {
        let file = out.join("STATUSBAR_ALL_SKINS.png");
        stack(&firsts, 6).write_png(&file)?;
        println!("ALL_SKINS_OK file={}", file.display());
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
