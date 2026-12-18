//! The Gaming 3D skin: bevelled tiles with an angular cut, extruded neon icons and the pressed state.
//!
//! A port of `render_tile`, `render_icon` (lego_gaming_icons_3d.py) and `pressed_state` (lego_gaming_render.py) of the current
//! renderer, built from the primitives that already reproduce its image library: aliased shapes on 4x supersampled planes, the
//! extended-box Gaussian blur and the Lanczos resize on premultiplied colours. The glass overlay is `glass::render_glass`.
//! Icon silhouettes come from the same instruction lists as the flat icons (`icondata`), so the letters of word / excel /
//! powerpoint use the embedded font and differ from the current renderer, which uses a system bold font.

use crate::canvas::{clip255, rnd, Layer, Rgb};
use crate::fonts::Fonts;
use crate::icondata::ops;
use crate::icons::run_ops_named;
use crate::raster::{or_into, p_ellipse, p_poly, p_wide_line, Plane};
use crate::resample::{gaussian_blur, resize_plane};

const SS: usize = 4;

pub const DEFAULT_ACCENT: Rgb = [36.0, 231.0, 243.0];
pub const DEFAULT_SECONDARY: Rgb = [233.0, 72.0, 166.0];
pub const DEFAULT_BASE: Rgb = [20.0, 28.0, 43.0];

fn mul255(a: f64, b: f64) -> f64 {
    (a * b / 255.0 + 0.5).floor()
}

fn plane_values(p: &Plane, v: f64) -> Vec<f64> {
    p.iter().map(|&b| if b { v } else { 0.0 }).collect()
}

fn composite_alpha(out: &mut Layer, alpha: &[f64], color: Rgb) {
    for i in 0..out.w * out.h {
        let a = alpha[i];
        if a > 0.0 {
            let x = i % out.w;
            let y = i / out.w;
            out.over_px(x, y, color, a as f32);
        }
    }
}

/// `ImageChops.offset`: shift with wrap-around.
pub fn offset(src: &[f64], w: usize, h: usize, dx: i64, dy: i64) -> Vec<f64> {
    let mut out = vec![0.0f64; w * h];
    if w == 0 || h == 0 {
        return out;
    }
    for y in 0..h {
        let ny = (y as i64 + dy).rem_euclid(h as i64) as usize;
        for x in 0..w {
            let nx = (x as i64 + dx).rem_euclid(w as i64) as usize;
            out[ny * w + nx] = src[y * w + x];
        }
    }
    out
}

/// `ImageChops.subtract` with scale 1 and offset 0.
fn subtract(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.iter().zip(b.iter()).map(|(x, y)| clip255(x - y)).collect()
}

fn blur8(src: &[f64], w: usize, h: usize, r: f64) -> Vec<f64> {
    gaussian_blur(src, w, h, r).iter().map(|v| clip255(rnd(*v))).collect()
}

/// Row value of `Image.linear_gradient("L")` resized to a height of `hh`.
fn grad_row(y: usize, hh: usize) -> f64 {
    clip255(rnd((y as f64 + 0.5) * 256.0 / hh as f64 - 0.5))
}

fn cut_poly(ww: usize, hh: usize) -> Vec<(f64, f64)> {
    let cut = (ww.min(hh) / 6) as f64;
    let (wf, hf) = (ww as f64, hh as f64);
    vec![(cut, 0.0), (wf - 1.0, 0.0), (wf - 1.0, hf - 1.0 - cut), (wf - 1.0 - cut, hf - 1.0), (0.0, hf - 1.0), (0.0, cut)]
}

fn polyline(ww: usize, hh: usize, pts: &[(f64, f64)], wd: i32) -> Plane {
    let mut p: Plane = vec![false; ww * hh];
    let mut i = 0;
    while i + 1 < pts.len() {
        or_into(&mut p, &p_wide_line(ww, hh, pts[i].0, pts[i].1, pts[i + 1].0, pts[i + 1].1, wd));
        i += 1;
    }
    p
}

/// A bevelled tile with an angular cut, a neon rim and a top accent bar (`render_tile`).
pub fn render_tile(w: usize, h: usize, accent: Rgb, secondary: Rgb, base: Rgb) -> Layer {
    let ww = w * SS;
    let hh = h * SS;
    let n = ww * hh;
    let cut = ww.min(hh) / 6;
    let r = (SS * 3) as i64;
    let poly = cut_poly(ww, hh);
    let shape = plane_values(&p_poly(ww, hh, &poly), 255.0);
    let mut img = Layer::new(ww, hh);
    for y in 0..hh {
        let g = grad_row(y, hh);
        let mut c: Rgb = [0.0; 3];
        for k in 0..3 {
            let v = base[k] as f64;
            c[k] = clip255((v * 1.9 - v * 1.1 * g / 255.0).floor()) as f32;
        }
        for x in 0..ww {
            if shape[y * ww + x] > 0.0 {
                img.set_px(x, y, c, 255.0);
            }
        }
    }
    let hi = subtract(&shape, &offset(&shape, ww, hh, r, r));
    let hi_a: Vec<f64> = hi.iter().map(|p| (p * 0.55).floor()).collect();
    composite_alpha(&mut img, &hi_a, accent);
    let lo = subtract(&shape, &offset(&shape, ww, hh, -r, -r));
    let lo_a: Vec<f64> = lo.iter().map(|p| (p * 0.7).floor()).collect();
    composite_alpha(&mut img, &lo_a, [0.0, 0.0, 0.0]);
    let mut closed = poly.clone();
    closed.push(poly[0]);
    let rim = polyline(ww, hh, &closed, (SS * 2) as i32);
    let bar = polyline(ww, hh, &[((cut + SS * 6) as f64, (SS * 5) as f64), ((ww as f64) - (SS * 8) as f64, (SS * 5) as f64)], (SS * 3) as i32);
    for i in 0..n {
        let (x, y) = (i % ww, i / ww);
        if rim[i] {
            img.set_px(x, y, accent, 255.0);
        }
    }
    for i in 0..n {
        let (x, y) = (i % ww, i / ww);
        if bar[i] {
            img.set_px(x, y, secondary, 255.0);
        }
    }
    img.resized(w, h)
}

/// The silhouette of an icon on an s x s plane (0..255); unknown names use the game pad, like the current renderer.
fn silhouette(name: &str, s: usize, fonts: Option<&Fonts>) -> Vec<f64> {
    match ops(name) {
        Some(list) => run_ops_named(name, list, s, fonts),
        None => match ops("game") {
            Some(list) => run_ops_named("game", list, s, fonts),
            None => vec![0.0; s * s],
        },
    }
}

/// An extruded, bevel-lit icon with a neon glow (`render_icon`), size x size.
pub fn render_icon(name: &str, size: usize, accent: Rgb, secondary: Rgb, fonts: Option<&Fonts>) -> Layer {
    let size = size.max(1);
    let s = size * SS;
    let n = s * s;
    let mask = silhouette(name, s, fonts);
    let ms = ((s as f64) * 0.78) as usize;
    let small = resize_plane(&mask, s, s, ms.max(1), ms.max(1));
    let mut m = vec![0.0f64; n];
    let off = (s - ms) / 2;
    let oy = off as i64 - (s / 40) as i64;
    for y in 0..ms {
        let ty = oy + y as i64;
        if ty < 0 || ty >= s as i64 {
            continue;
        }
        for x in 0..ms {
            let tx = off + x;
            if tx < s {
                m[ty as usize * s + tx] = small[y * ms + x];
            }
        }
    }
    let mut out = Layer::new(s, s);
    // 1. neon glow
    let glow = blur8(&m, s, s, s as f64 / 14.0);
    let glow_a: Vec<f64> = glow.iter().map(|p| (p * 0.75).floor()).collect();
    composite_alpha(&mut out, &glow_a, accent);
    // 2. extrusion, darker secondary towards the back
    let depth = (s / 22).max(2);
    for i in (1..=depth).rev() {
        let layer = offset(&m, s, s, i as i64, i as i64);
        let t = i as f64 / depth as f64;
        let mut col: Rgb = [0.0; 3];
        for k in 0..3 {
            col[k] = (secondary[k] as f64 * (0.35 + 0.25 * (1.0 - t))).floor() as f32;
        }
        composite_alpha(&mut out, &layer, col);
    }
    // 3. face with a vertical gradient (light top, accent bottom)
    for y in 0..s {
        let g = grad_row(y, s);
        let mut col: Rgb = [0.0; 3];
        for k in 0..3 {
            let v = accent[k] as f64;
            col[k] = clip255((255.0 - (255.0 - v) * (0.35 + 0.65 * g / 255.0)).floor()) as f32;
        }
        for x in 0..s {
            let a = m[y * s + x];
            if a > 0.0 {
                out.over_px(x, y, col, a as f32);
            }
        }
    }
    // 4. bevel highlight (top left) and shade (bottom right)
    let d = (s / 60 + 1) as i64;
    let hi = blur8(&subtract(&m, &offset(&m, s, s, d, d)), s, s, 1.0);
    let hi_a: Vec<f64> = hi.iter().map(|p| (p * 0.9).floor()).collect();
    composite_alpha(&mut out, &hi_a, [255.0, 255.0, 255.0]);
    let lo = blur8(&subtract(&m, &offset(&m, s, s, -d, -d)), s, s, 1.0);
    let lo_a: Vec<f64> = lo.iter().map(|p| (p * 0.5).floor()).collect();
    composite_alpha(&mut out, &lo_a, [0.0, 0.0, 0.0]);
    // 5. specular gloss on the upper half
    let sf = s as f64;
    let gl = p_ellipse(s, s, -sf * 0.2, -sf * 0.55, sf * 1.2, sf * 0.45);
    let mut gloss = vec![0.0f64; n];
    for i in 0..n {
        gloss[i] = mul255(if gl[i] { 70.0 } else { 0.0 }, m[i]);
    }
    composite_alpha(&mut out, &gloss, [255.0, 255.0, 255.0]);
    out.resized(size, size)
}

/// The pressed variant of a rendered tile (`pressed_state`): darker, 2 px lower, accent inner rim. Same size.
pub fn pressed_state(tile: &Layer, accent: Rgb) -> Layer {
    let (w, h) = (tile.w, tile.h);
    let mut dark = tile.clone();
    for v in dark.rgb.iter_mut() {
        *v = (0.62f32 * *v).floor();
    }
    let mut out = Layer::new(w, h);
    out.over(0, 2, &dark);
    if w >= 6 && h >= 8 {
        let (x0, y0, x1, y1) = (2usize, 4usize, w - 3, h - 3);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let edge = y <= y0 + 1 || y + 1 >= y1 || x <= x0 + 1 || x + 1 >= x1;
                if edge {
                    out.set_px(x, y, accent, 200.0);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_wraps_around() {
        let v: Vec<f64> = (0..6).map(|i| i as f64).collect();
        assert_eq!(offset(&v, 3, 2, 1, 0), vec![2.0, 0.0, 1.0, 5.0, 3.0, 4.0]);
        assert_eq!(offset(&v, 3, 2, 0, 1), vec![3.0, 4.0, 5.0, 0.0, 1.0, 2.0]);
        assert_eq!(offset(&v, 3, 2, -1, -1), vec![4.0, 5.0, 3.0, 1.0, 2.0, 0.0]);
    }

    #[test]
    fn gradient_rows_span_the_range() {
        assert_eq!(grad_row(0, 256), 0.0);
        assert_eq!(grad_row(255, 256), 255.0);
        assert!(grad_row(200, 400) > 120.0 && grad_row(200, 400) < 136.0);
    }

    #[test]
    fn a_tile_has_the_cut_corners_the_rim_and_the_bar() {
        let t = render_tile(74, 94, DEFAULT_ACCENT, DEFAULT_SECONDARY, DEFAULT_BASE);
        assert_eq!((t.w, t.h), (74, 94));
        assert!(t.a[0] < 40.0, "top left corner is cut");
        assert!(t.a[93 * 74 + 73] < 40.0, "bottom right corner is cut");
        assert!(t.a[93 * 74] > 200.0, "bottom left corner is solid");
        let mid = 47 * 74 + 37;
        assert!(t.a[mid] > 250.0);
        let mut accent_like = 0;
        for y in 0..94 {
            let i = y * 74 + 73;
            if t.a[i] > 200.0 && t.rgb[i * 3 + 1] > 150.0 && t.rgb[i * 3 + 2] > 150.0 {
                accent_like += 1;
            }
        }
        assert!(accent_like > 40, "the right edge carries the accent rim ({})", accent_like);
        let bar = 5 * 74 + 37;
        assert!(t.rgb[bar * 3] > 150.0 && t.rgb[bar * 3 + 1] < 140.0, "the top bar is the secondary colour");
    }

    #[test]
    fn an_icon_has_ink_glow_and_is_transparent_at_the_corners() {
        for name in ["chrome", "lock", "settings", "play", "no-such-icon"].iter() {
            let ic = render_icon(name, 48, DEFAULT_ACCENT, DEFAULT_SECONDARY, None);
            assert_eq!((ic.w, ic.h), (48, 48));
            let ink: f64 = ic.a.iter().map(|v| *v as f64).sum();
            assert!(ink > 255.0 * 300.0, "{} has too little ink", name);
            assert!(ic.a[0] < 30.0, "{} corner should be (nearly) transparent", name);
        }
    }

    #[test]
    fn the_pressed_state_is_darker_lower_and_has_the_rim() {
        let t = render_tile(74, 94, DEFAULT_ACCENT, DEFAULT_SECONDARY, DEFAULT_BASE);
        let p = pressed_state(&t, DEFAULT_ACCENT);
        assert_eq!((p.w, p.h), (74, 94));
        assert_eq!(p.a[74 * 4 + 2], 200.0);
        assert_eq!(p.rgb[(74 * 4 + 2) * 3 + 1], DEFAULT_ACCENT[1]);
        let c = 50 * 74 + 37;
        let src = 48 * 74 + 37;
        assert!(p.rgb[c * 3 + 2] <= t.rgb[src * 3 + 2]);
        assert!(p.a[0] == 0.0 && p.a[74] == 0.0, "the top two rows are empty after the shift");
    }
}
