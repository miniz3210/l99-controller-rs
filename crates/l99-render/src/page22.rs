//! Page 22 (OpenDeck) preview: status bar, unified header, one tile per brick (icon, label, glass).
//! Every element follows the current renderer pixel for pixel, except text (Inter instead of Segoe UI) and the
//! Gaming 3D skin (its 3D tiles and icons are not ported yet and are drawn in the Neon style).

use crate::canvas::{clip255, decode_png, rnd, Canvas, Layer, Mask, Rgb};
use crate::fonts::{Fonts, BASELINE_K};
use crate::glass::render_glass;
use crate::icons::{flat_icon_alpha, icon_key, IconKind};
use crate::raster::p_wide_line;
use crate::resample::gaussian_blur;
use crate::tiles::tile_layer;
use l99_core::layout::{unit_rect, Brick, PageSpec, SCREEN_H, SCREEN_W};
use l99_core::skin::{SkinMode, SkinParams};
use std::collections::HashMap;
use std::path::PathBuf;

pub struct RenderOptions {
    /// the single global Glass switch
    pub glass: bool,
    /// clip the glass to the rounded tile (the current renderer lets a little grey show at two tile corners)
    pub clip_glass: bool,
    /// folder with custom icon images (`asset:<file>` in a brick's icon)
    pub assets_dir: Option<PathBuf>,
    /// draw the clock, badges and battery in the status bar (the Designer preview does; the firmware draws them itself)
    pub status_values: bool,
    /// Background dimming in percent: 0 shows the background picture of a skin at full strength, 100 hides it
    pub bg_dim: i32,
}

impl RenderOptions {
    pub fn new(glass: bool) -> RenderOptions {
        RenderOptions { glass, clip_glass: false, assets_dir: None, status_values: true, bg_dim: l99_core::pages::DEFAULT_BG_DIM }
    }
}

#[derive(Debug, Default)]
pub struct RenderReport {
    pub tiles: usize,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor {
    Left,
    Middle,
    Right,
}

// ---------------------------------------------------------------------------------------------------- text
fn text_pos(fonts: &Fonts, txt: &str, x: f32, y_mid: f32, size: f32, anchor: Anchor, bold: bool) -> (Mask, i32, i32) {
    let w = fonts.width(txt, size, bold);
    let start = match anchor {
        Anchor::Left => x,
        Anchor::Middle => x - w / 2.0,
        Anchor::Right => x - w,
    };
    let baseline = y_mid + BASELINE_K * size;
    fonts.run_at(txt, start, baseline, size, bold)
}

fn draw_text_cv(cv: &mut Canvas, fonts: &Fonts, txt: &str, x: f32, y_mid: f32, size: f32, color: Rgb, anchor: Anchor, bold: bool) {
    if txt.is_empty() {
        return;
    }
    let (m, x0, y0) = text_pos(fonts, txt, x, y_mid, size, anchor, bold);
    cv.blend_mask(x0, y0, &m, color);
}

fn draw_text_layer(l: &mut Layer, fonts: &Fonts, txt: &str, x: f32, y_mid: f32, size: f32, color: Rgb, anchor: Anchor, bold: bool) {
    if txt.is_empty() {
        return;
    }
    let (m, x0, y0) = text_pos(fonts, txt, x, y_mid, size, anchor, bold);
    l.blend_mask(x0, y0, &m, color);
}

// ---------------------------------------------------------------------------------------------------- status bar and header
fn status_bar(cv: &mut Canvas, sk: &SkinParams) {
    let w = SCREEN_W as i32;
    let snap = crate::tilestyle::status_snapshot(cv, sk);
    match sk.mode {
        SkinMode::Gaming3D => {
            for y in 0..26usize {
                let v = clip255(rnd((y as f64 + 0.5) * 256.0 / 26.0 - 0.5));
                let mut c = [0.0f32; 3];
                for k in 0..3 {
                    let a = sk.panel[k] as f64;
                    let b = sk.bg[k] as f64;
                    c[k] = (a + (b - a) * v / 255.0).floor() as f32;
                }
                cv.fill_rect_incl(0, y as i32, w, y as i32, c);
            }
            let lines: [(&[(f64, f64)], Rgb); 2] = [
                (&[(0.0, 25.0), (112.0, 25.0), (120.0, 21.0), (200.0, 21.0), (208.0, 25.0), (319.0, 25.0)], sk.accent),
                (&[(124.0, 2.0), (196.0, 2.0)], sk.secondary),
            ];
            for (pts, col) in lines.iter() {
                let mut i = 0;
                while i + 1 < pts.len() {
                    let pl = p_wide_line(SCREEN_W as usize, SCREEN_H as usize, pts[i].0, pts[i].1, pts[i + 1].0, pts[i + 1].1, 2);
                    for j in 0..pl.len() {
                        if pl[j] {
                            let x = (j % SCREEN_W as usize) as i32;
                            let y = (j / SCREEN_W as usize) as i32;
                            cv.fill_rect_incl(x, y, x, y, *col);
                        }
                    }
                    i += 1;
                }
            }
        }
        SkinMode::Neon => {
            cv.fill_rect_incl(0, 0, w, 26, sk.bg);
            // glow: a 3 px line, every channel blurred on its own, then composited with the blurred alpha
            let (gw, gh) = (SCREEN_W as usize, 40usize);
            let line = p_wide_line(gw, gh, 0.0, 25.0, SCREEN_W as f64, 25.0, 3);
            let mut planes: Vec<Vec<f64>> = Vec::new();
            for k in 0..4 {
                let v = if k < 3 { sk.accent[k] as f64 } else { 220.0 };
                let p: Vec<f64> = line.iter().map(|&b| if b { v } else { 0.0 }).collect();
                let blurred = gaussian_blur(&p, gw, gh, 2.0);
                planes.push(blurred.iter().map(|&x| clip255(rnd(x))).collect());
            }
            let mut glow = Layer::new(gw, gh);
            for i in 0..gw * gh {
                glow.rgb[i * 3] = planes[0][i] as f32;
                glow.rgb[i * 3 + 1] = planes[1][i] as f32;
                glow.rgb[i * 3 + 2] = planes[2][i] as f32;
                glow.a[i] = planes[3][i] as f32;
            }
            cv.over_layer(0, 0, &glow);
            cv.fill_rect_incl(0, 25, w, 25, sk.accent);
        }
        SkinMode::Flat => {
            cv.fill_rect_incl(0, 0, w, 25, sk.panel);
            cv.fill_rect_incl(0, 25, w, 25, sk.rim);
        }
    }
    crate::tilestyle::status_mix(cv, &snap, sk);
}

fn header(cv: &mut Canvas, fonts: &Fonts, sk: &SkinParams, top: &str, title: &str, code: &str) {
    let tc = sk.title.unwrap_or(sk.secondary);
    cv.fill_rect_incl(12, 44, 14, 75, sk.accent);
    if !top.is_empty() {
        draw_text_cv(cv, fonts, top, 22.0, 52.0, 10.0, tc, Anchor::Left, true);
    }
    let t = title.to_uppercase();
    if !t.is_empty() {
        let size = if t.chars().count() > 10 { 17.0 } else { 22.0 };
        draw_text_cv(cv, fonts, &t, 20.0, 70.0, size, sk.accent, Anchor::Left, true);
        draw_text_cv(cv, fonts, &t, 22.0, 70.0, size, sk.text, Anchor::Left, true);
    }
    if !code.is_empty() {
        let size = if code.chars().count() <= 19 { 8.0 } else { 7.0 };
        draw_text_cv(cv, fonts, code, 196.0, 72.0, size, tc, Anchor::Left, false);
        cv.fill_rect_incl(196, 79, 308, 79, tc);
    }
}

// ---------------------------------------------------------------------------------------------------- tiles
/// Padding between a tile edge and its icon box, and the limits of the label band (PADDING, MIN_LABEL_BAND and
/// MAX_LABEL_BAND of the current renderer's lego_grid_profile.py).
const PADDING: i32 = 6;
const MIN_LABEL_BAND: i32 = 14;
const MAX_LABEL_BAND: i32 = 24;

fn label_band(rect_h: i32) -> i32 {
    let v = (rect_h as f64 * 0.2).round() as i32;
    v.min(MAX_LABEL_BAND).max(MIN_LABEL_BAND)
}

/// Icon box inside a tile of w x h as (x, y, side): the rule of lego_grid_profile.icon_box.
/// The box starts 6 px inside the tile; a label at the bottom takes a band off the bottom; the box is the largest square
/// that fits, centred; with a centred label the square is 70 % of that and sits a little higher.
/// `show_label` is true when the brick has a label text and the label is switched on.
pub fn icon_box(w: i32, h: i32, show_label: bool, label_position: &str) -> (i32, i32, i32) {
    let ix1 = PADDING;
    let iy1 = PADDING;
    let ix2 = w - PADDING;
    let mut iy2 = h - PADDING;
    if show_label && label_position == "bottom" {
        iy2 -= label_band(h);
    }
    let aw = (ix2 - ix1).max(1);
    let ah = (iy2 - iy1).max(1);
    let mut side = aw.min(ah);
    let centred = show_label && label_position == "center";
    if centred {
        side = ((side as f64 * 0.7) as i32).max(1);
    }
    let cx = (ix1 + ix2).div_euclid(2);
    let mut cy = (iy1 + iy2).div_euclid(2);
    if centred {
        cy = iy1 + side.div_euclid(2) + (ah - side).div_euclid(4).max(0);
    }
    (cx - side.div_euclid(2), cy - side.div_euclid(2), side)
}

/// Centre of the label text inside a tile of w x h (lego_grid_profile.label_anchor).
pub fn label_anchor(w: i32, h: i32, label_position: &str) -> (i32, i32) {
    if label_position == "center" {
        return (w.div_euclid(2), h.div_euclid(2));
    }
    (w.div_euclid(2), h - PADDING - label_band(h).div_euclid(2))
}

fn load_asset(dir: &PathBuf, name: &str) -> Result<Layer, String> {
    let n = name.trim();
    let ok_name = n.len() >= 5
        && n.len() <= 104
        && n.to_lowercase().ends_with(".png")
        && n[..n.len() - 4].chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !ok_name {
        return Err(format!("custom icon '{}' is not a plain .png file name (only PNG is read)", n));
    }
    let p = dir.join(n);
    let meta = std::fs::metadata(&p).map_err(|e| format!("{}: {}", p.display(), e))?;
    if meta.len() > 12 * 1024 * 1024 {
        return Err(format!("{} is larger than 12 MiB", p.display()));
    }
    let bytes = std::fs::read(&p).map_err(|e| format!("{}: {}", p.display(), e))?;
    let (w, h, rgba) = decode_png(&bytes)?;
    Ok(Layer::from_rgba8(w, h, &rgba))
}

fn draw_brick_cell(
    fonts: &Fonts,
    sk: &SkinParams,
    b: &Brick,
    tw: usize,
    th: usize,
    opts: &RenderOptions,
    glass_cache: &mut HashMap<(usize, usize), Layer>,
    rep: &mut RenderReport,
) -> Layer {
    let mut tile = if sk.mode == SkinMode::Gaming3D && sk.tile.is_none() {
        crate::gaming3d::render_tile(tw, th, sk.accent, sk.secondary, sk.panel)
    } else {
        match sk.tile.as_ref() {
            Some(st) => crate::tilestyle::styled_tile_layer(tw, th, st, sk.panel, sk.rim),
            None => tile_layer(tw, th, sk.mode, sk.panel, sk.rim),
        }
    };
    let has_label = b.label_enabled && !b.label.is_empty();
    let (ix, iy, side) = icon_box(tw as i32, th as i32, has_label, &b.label_position);
    let side_u = side.max(1) as usize;
    let mut placeholder: Option<String> = None;
    match icon_key(&b.icon, b.position) {
        IconKind::Skin(name) if sk.mode == SkinMode::Gaming3D && sk.tile.is_none() => {
            let l = crate::gaming3d::render_icon(&name, side_u.max(8), sk.accent, sk.secondary, Some(fonts));
            tile.over(ix, iy, &l);
        }
        IconKind::Skin(name) => {
            let a = match flat_icon_alpha(&name, side_u, Some(fonts)) {
                Some(a) => a,
                None => flat_icon_alpha("game", side_u, Some(fonts)).unwrap_or_else(|| vec![0.0; side_u * side_u]),
            };
            let mut l = Layer::new(side_u, side_u);
            for i in 0..side_u * side_u {
                l.rgb[i * 3] = icon_colour(sk)[0];
                l.rgb[i * 3 + 1] = icon_colour(sk)[1];
                l.rgb[i * 3 + 2] = icon_colour(sk)[2];
                l.a[i] = a[i] as f32;
            }
            tile.over(ix, iy, &l);
        }
        IconKind::Asset(file) => {
            let loaded = match &opts.assets_dir {
                Some(d) => load_asset(d, &file),
                None => Err("no assets folder given".to_string()),
            };
            match loaded {
                Ok(img) => {
                    let sc = (side_u as f64 / img.w as f64).min(side_u as f64 / img.h as f64);
                    let nw = ((img.w as f64 * sc).round() as usize).max(1);
                    let nh = ((img.h as f64 * sc).round() as usize).max(1);
                    let small = img.resized(nw, nh);
                    tile.over(ix + (side_u as i32 - nw as i32) / 2, iy + (side_u as i32 - nh as i32) / 2, &small);
                }
                Err(e) => {
                    rep.warnings.push(format!("Btn {}: {} (drawing IMG instead)", b.btn, e));
                    placeholder = Some("IMG".to_string());
                }
            }
        }
        IconKind::Text(t) => {
            placeholder = Some(t.chars().take(2).collect());
        }
    }
    if let Some(t) = placeholder {
        let cx = ix as f32 + side as f32 / 2.0;
        let cy = iy as f32 + side as f32 / 2.0;
        draw_text_layer(&mut tile, fonts, &t, cx, cy, 14.0, sk.accent, Anchor::Middle, true);
    }
    if has_label {
        if b.label_position != "bottom" && b.label_position != "center" {
            rep.warnings.push(format!("Btn {}: label position '{}' is drawn at the bottom", b.btn, b.label_position));
        }
        let text: String = b.label.trim().chars().take(10).collect();
        let size = (((tw as f64) * 0.12) as i32).max(8).min(12) as f32;
        let (lx, ly) = label_anchor(tw as i32, th as i32, &b.label_position);
        draw_text_layer(&mut tile, fonts, &text, lx as f32, ly as f32, size, sk.text, Anchor::Middle, true);
    }
    if opts.glass {
        if !glass_cache.contains_key(&(tw, th)) {
            glass_cache.insert((tw, th), render_glass(tw, th));
        }
        let g = &glass_cache[&(tw, th)];
        if opts.clip_glass || sk.tile.is_some() {
            let mut c = g.clone();
            if let Some(st) = sk.tile.as_ref() {
                if st.opacity < 100 {
                    let k = crate::tilestyle::opacity_factor(st);
                    for a in c.a.iter_mut() {
                        *a = (*a * k).round();
                    }
                }
            }
            for i in 0..tw * th {
                if tile.a[i] <= 0.0 {
                    c.a[i] = 0.0;
                }
            }
            tile.over(0, 0, &c);
        } else {
            tile.over(0, 0, g);
        }
    }
    tile
}

/// Skin Pack v2: `tile.aspect` square draws the tile as a square of the shorter side, centred in its cell, and `tile.inset` keeps space free
/// around it. The touch area is not changed (it is the whole cell). Skins without a v2 tile draw exactly as before.
fn draw_brick(
    fonts: &Fonts,
    sk: &SkinParams,
    b: &Brick,
    tw: usize,
    th: usize,
    opts: &RenderOptions,
    glass_cache: &mut HashMap<(usize, usize), Layer>,
    rep: &mut RenderReport,
) -> Layer {
    let st = match sk.tile.as_ref() {
        Some(s) => s,
        None => return draw_brick_cell(fonts, sk, b, tw, th, opts, glass_cache, rep),
    };
    let (mut cw, mut ch, mut ox, mut oy) = (tw, th, 0usize, 0usize);
    if st.aspect == l99_core::skin::TileAspect::Square {
        let s = tw.min(th);
        ox = (tw - s) / 2;
        oy = (th - s) / 2;
        cw = s;
        ch = s;
    }
    let inset = st.inset as usize;
    if inset > 0 && cw > 2 * inset + 12 && ch > 2 * inset + 12 {
        ox += inset;
        oy += inset;
        cw -= 2 * inset;
        ch -= 2 * inset;
    }
    if cw == tw && ch == th {
        return draw_brick_cell(fonts, sk, b, tw, th, opts, glass_cache, rep);
    }
    let inner = draw_brick_cell(fonts, sk, b, cw, ch, opts, glass_cache, rep);
    let mut out = Layer::new(tw, th);
    out.over(ox as i32, oy as i32, &inner);
    out
}

pub fn render_page22(spec: &PageSpec, fonts: &Fonts, sk: &SkinParams, opts: &RenderOptions) -> (Canvas, RenderReport) {
    let mut rep = RenderReport::default();
    let mut cv = Canvas::new(SCREEN_W as usize, SCREEN_H as usize, sk.bg);
    crate::gaugeart::draw_background(&mut cv, sk, opts.bg_dim);
    top_plate(&mut cv, sk);
    if opts.status_values {
        crate::statusbar::draw_sprites_lifted(&mut cv, fonts, sk, &crate::statusbar::TbState::default());
    }
    header(&mut cv, fonts, sk, &spec.header_top, &spec.header_title, &spec.header_code);
    let rows = if spec.rows == 0 { 4 } else { spec.rows };
    let mut glass_cache: HashMap<(usize, usize), Layer> = HashMap::new();
    for b in spec.bricks.iter() {
        let r = unit_rect(b.x, b.y, b.w, b.h, rows);
        if r.width() < 12 || r.height() < 12 {
            rep.warnings.push(format!("Btn {}: tile {}x{} is too small, skipped", b.btn, r.width(), r.height()));
            continue;
        }
        let tile = draw_brick(fonts, sk, b, r.width() as usize, r.height() as usize, opts, &mut glass_cache, &mut rep);
        cv.over_layer(r.x1, r.y1, &tile);
        rep.tiles += 1;
    }
    (cv, rep)
}

/// One drawn tile of a Page 22 picture: the brick, the rectangle the tile was drawn at, and the tile itself.
pub struct DrawnTile {
    pub brick: Brick,
    pub rect: l99_core::layout::Rect,
    pub tile: Layer,
}

/// The Page 22 picture and every drawn tile, for the firmware image (the up and pressed art of each button come from these).
/// The same drawing as `render_page22`; a tile that is too small is an error here, because the firmware needs its art.
/// The top 26 rows of the firmware picture: the page plate only, like the plate of the other pages (`Painter::plate`). `status_bar` also
/// draws an accent line across the bar and a short secondary line at the top; the screen's own status bar sprites are drawn over this
/// picture, so on the device those lines run through the icons (seen on Page 22 on 2026-12-18). The Designer preview keeps `status_bar`.
fn status_plate(cv: &mut Canvas, sk: &SkinParams) {
    let w = SCREEN_W as i32;
    let snap = crate::tilestyle::status_snapshot(cv, sk);
    match sk.mode {
        SkinMode::Gaming3D => {
            for y in 0..26usize {
                let v = ((y as f64 + 0.5) * 256.0 / 26.0 - 0.5 + 0.5).floor().max(0.0).min(255.0);
                let mut c = [0.0f32; 3];
                for k in 0..3 {
                    let a = sk.panel[k] as f64;
                    let b = sk.bg[k] as f64;
                    c[k] = (a + (b - a) * v / 255.0).floor() as f32;
                }
                cv.fill_rect_incl(0, y as i32, w, y as i32, c);
            }
        }
        SkinMode::Flat => cv.fill_rect_incl(0, 0, w, 25, sk.panel),
        SkinMode::Neon => cv.fill_rect_incl(0, 0, w, 25, sk.bg),
    }
    crate::tilestyle::status_mix(cv, &snap, sk);
}

pub fn render_page22_tiles(spec: &PageSpec, fonts: &Fonts, sk: &SkinParams, opts: &RenderOptions) -> Result<(Canvas, Vec<DrawnTile>), String> {
    let mut rep = RenderReport::default();
    let mut cv = Canvas::new(SCREEN_W as usize, SCREEN_H as usize, sk.bg);
    crate::gaugeart::draw_background(&mut cv, sk, opts.bg_dim);
    status_plate(&mut cv, sk);
    if opts.status_values {
        crate::statusbar::draw_sprites_lifted(&mut cv, fonts, sk, &crate::statusbar::TbState::default());
    }
    header(&mut cv, fonts, sk, &spec.header_top, &spec.header_title, &spec.header_code);
    let rows = if spec.rows == 0 { 4 } else { spec.rows };
    let mut glass_cache: HashMap<(usize, usize), Layer> = HashMap::new();
    let mut out: Vec<DrawnTile> = Vec::new();
    for b in spec.bricks.iter() {
        let r = unit_rect(b.x, b.y, b.w, b.h, rows);
        if r.width() < 12 || r.height() < 12 {
            return Err(format!("Btn {}: tile {}x{} is too small for the firmware", b.btn, r.width(), r.height()));
        }
        let tile = draw_brick(fonts, sk, b, r.width() as usize, r.height() as usize, opts, &mut glass_cache, &mut rep);
        cv.over_layer(r.x1, r.y1, &tile);
        if !rep.warnings.is_empty() { return Err(rep.warnings.join("; ")); }
        out.push(DrawnTile { brick: b.clone(), rect: r, tile });
    }
    Ok((cv, out))
}

/// The built-in sample: a 4 x 4 page with the default icons, labels "Open URL" and "Edge" on the first two tiles.
pub fn sample_page22_4x4() -> PageSpec {
    let mut spec = PageSpec::new(4);
    for i in 0..16u32 {
        let label = match i {
            0 => "Open URL",
            1 => "Edge",
            _ => "",
        };
        spec.bricks.push(Brick {
            btn: i as i32,
            position: i as i32,
            x: (i % 4) * 3,
            y: i / 4,
            w: 3,
            h: 1,
            icon: format!("icon_{:02}", i),
            label: label.to_string(),
            label_enabled: true,
            label_position: "bottom".to_string(),
        });
    }
    spec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_firmware_plate_has_no_accent_or_secondary_line() {
        let sk = l99_core::skin::by_name("Gaming 3D").unwrap();
        let mut cv = Canvas::new(SCREEN_W as usize, SCREEN_H as usize, sk.bg);
        status_plate(&mut cv, &sk);
        for y in 0..26usize {
            for x in [0usize, 50, 160, 300, 319].iter() {
                let c = cv.get_u8(*x, y);
                assert_ne!(c, [sk.accent[0] as u8, sk.accent[1] as u8, sk.accent[2] as u8], "accent colour at ({}, {})", x, y);
                assert_ne!(c, [sk.secondary[0] as u8, sk.secondary[1] as u8, sk.secondary[2] as u8], "secondary colour at ({}, {})", x, y);
            }
        }
        // the same gradient as the plate of the other pages: first row near the panel colour, last row near the page colour
        let top = cv.get_u8(160, 0);
        let bottom = cv.get_u8(160, 25);
        assert!(top[2] >= bottom[2]);
        let mut with_lines = Canvas::new(SCREEN_W as usize, SCREEN_H as usize, sk.bg);
        status_bar(&mut with_lines, &sk);
        assert_ne!(with_lines.get_u8(50, 25), cv.get_u8(50, 25), "the preview bar keeps its accent line");
    }

    #[test]
    fn icon_box_and_label_anchor_equal_the_current_grid_profile() {
        // values computed with lego_grid_profile.icon_box and label_anchor on the rectangle (0, 0, w, h)
        assert_eq!(icon_box(74, 94, false, "bottom"), (6, 16, 62));
        assert_eq!(icon_box(74, 94, true, "bottom"), (6, 6, 62));
        assert_eq!(icon_box(74, 94, true, "center"), (16, 15, 43));
        assert_eq!(icon_box(74, 94, true, "top"), (6, 16, 62));
        assert_eq!(icon_box(101, 127, true, "bottom"), (6, 7, 89));
        assert_eq!(icon_box(101, 127, false, "bottom"), (6, 19, 89));
        assert_eq!(icon_box(314, 127, true, "bottom"), (112, 6, 91));
        assert_eq!(icon_box(154, 194, true, "bottom"), (6, 14, 142));
        assert_eq!(icon_box(154, 194, true, "center"), (28, 26, 99));
        assert_eq!(icon_box(74, 394, true, "bottom"), (6, 154, 62));
        assert_eq!(icon_box(60, 40, true, "bottom"), (23, 6, 14));
        assert_eq!(icon_box(100, 100, true, "center"), (20, 12, 61));
        assert_eq!(label_anchor(74, 94, "bottom"), (37, 79));
        assert_eq!(label_anchor(74, 94, "center"), (37, 47));
        assert_eq!(label_anchor(101, 127, "bottom"), (50, 109));
        assert_eq!(label_anchor(154, 194, "bottom"), (77, 176));
        assert_eq!(label_anchor(60, 40, "bottom"), (30, 27));
        assert_eq!(label_anchor(154, 194, "center"), (77, 97));
    }

    #[test]
    fn sample_has_sixteen_tiles_with_the_known_rectangles() {
        let s = sample_page22_4x4();
        assert_eq!(s.bricks.len(), 16);
        let r = unit_rect(s.bricks[5].x, s.bricks[5].y, s.bricks[5].w, s.bricks[5].h, s.rows);
        assert_eq!((r.x1, r.y1, r.x2, r.y2), (83, 183, 157, 277));
    }

    #[test]
    fn page_without_fonts_is_not_possible_but_with_fonts_every_tile_is_drawn() {
        let dir = match crate::fonts::test_font_dir() {
            Some(d) => d,
            None => return,
        };
        let fonts = match Fonts::load_dir(&dir) {
            Ok(f) => f,
            Err(_) => return,
        };
        let sk = l99_core::skin::by_name("Preset 3").unwrap();
        let (cv, rep) = render_page22(&sample_page22_4x4(), &fonts, &sk, &RenderOptions::new(false));
        assert_eq!(rep.tiles, 16);
        assert_eq!((cv.w, cv.h), (320, 480));
        // the accent bar and the underline of the header, and the status bar line
        assert_eq!(cv.get_u8(13, 60), [57, 255, 136]);
        assert_eq!(cv.get_u8(200, 79), [0, 179, 255]);
        assert_eq!(cv.get_u8(5, 25), [57, 255, 136]);
        // background between tiles
        assert_eq!(cv.get_u8(79, 130), [6, 18, 12]);
    }
}

/// The top 26 rows of the Page 22 preview. A Skin Pack v2 skin (a tile style is present) gets the plain page plate, like Home, Play, Numpad and
/// Real-Time Data and like the firmware picture (`status_plate`): the accent line of `status_bar` is a copy of the old Designer and ran through the status
/// bar icons on the device. The five built-in skins and the version 1 files keep `status_bar`, so their pictures are not changed.
fn top_plate(cv: &mut Canvas, sk: &SkinParams) {
    if sk.tile.is_some() {
        status_plate(cv, sk);
    } else {
        status_bar(cv, sk);
    }
}

#[cfg(test)]
mod plate_tests {
    use super::*;
    use l99_core::skin::{by_name, TileStyle};

    #[test]
    fn a_v2_skin_gets_the_plain_plate_and_the_other_skins_keep_the_preview_line() {
        let mut sk = by_name("Preset 3").unwrap();
        let accent = [sk.accent[0] as u8, sk.accent[1] as u8, sk.accent[2] as u8];
        let mut old = Canvas::new(SCREEN_W as usize, SCREEN_H as usize, sk.bg);
        top_plate(&mut old, &sk);
        assert_eq!(old.get_u8(5, 25), accent);
        sk.tile = Some(TileStyle::default());
        let mut v2 = Canvas::new(SCREEN_W as usize, SCREEN_H as usize, sk.bg);
        top_plate(&mut v2, &sk);
        let mut plate = Canvas::new(SCREEN_W as usize, SCREEN_H as usize, sk.bg);
        status_plate(&mut plate, &sk);
        for x in [0usize, 5, 160, 319].iter() {
            assert_ne!(v2.get_u8(*x, 25), accent, "x {}", x);
            assert_eq!(v2.get_u8(*x, 25), plate.get_u8(*x, 25), "x {}", x);
        }
    }
}

/// The colour of the Page 22 icons: the accent colour, or, for a Skin Pack v2 tile with `icon_tone` below 100, a mix of the tile colour and the accent colour
/// (a quieter icon, so the sixteen large icons of this page do not outshine the other pages). Built-in skins and version 1 files always get the accent colour.
fn icon_colour(sk: &SkinParams) -> Rgb {
    match sk.tile.as_ref() {
        Some(t) if t.icon_tone < 100 => {
            let k = t.icon_tone as f32 / 100.0;
            [sk.panel[0] + (sk.accent[0] - sk.panel[0]) * k, sk.panel[1] + (sk.accent[1] - sk.panel[1]) * k, sk.panel[2] + (sk.accent[2] - sk.panel[2]) * k]
        }
        _ => sk.accent,
    }
}

#[cfg(test)]
mod tone_tests {
    use super::*;
    use l99_core::skin::{by_name, TileStyle};

    #[test]
    fn the_page_22_icon_colour_follows_the_tone_only_for_a_v2_tile() {
        let mut sk = by_name("Preset 3").unwrap();
        assert_eq!(icon_colour(&sk), sk.accent);
        sk.tile = Some(TileStyle::default());
        assert_eq!(icon_colour(&sk), sk.accent);
        sk.tile = Some(TileStyle { icon_tone: 50, ..TileStyle::default() });
        let c = icon_colour(&sk);
        for k in 0..3 {
            let want = sk.panel[k] + (sk.accent[k] - sk.panel[k]) * 0.5;
            assert!((c[k] - want).abs() < 0.01, "channel {}: {} against {}", k, c[k], want);
        }
    }
}
