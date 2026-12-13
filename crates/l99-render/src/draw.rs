//! Drawing primitives for the Page 22 preview: tile, glass, header and text.
//! Every formula mirrors the Python prototype that was calibrated against the current renderer's output.

use crate::canvas::{Canvas, Mask, Rgb};
use crate::fonts::Fonts;
use fontdue::Font;
use l99_core::layout::{round_half_up, Rect};
use l99_core::skin::SkinParams;

pub const RADIUS: f32 = 8.0;
pub const RIM: f32 = 2.0;

// ------------------------------------------------------------------ tile
pub fn tile_base(cv: &mut Canvas, r: Rect, sk: &SkinParams) {
    let outer = Mask::rounded_rect(r.width() as usize, r.height() as usize, RADIUS, 0.0);
    cv.blend_mask(r.x1, r.y1, &outer, sk.panel);
}

/// The glossy overlay as a list of white-overlay alpha layers, composited in order inside the rim.
pub fn glass_layers(w: usize, h: usize) -> Vec<Mask> {
    let wf = w as f32;
    let hf = h as f32;
    let k = 94.0 / hf;
    let ycen = 0.395 * hf;
    let yedge = 0.330 * hf;
    let sag = ycen - yedge;
    let rad = (wf * wf / 4.0 + sag * sag) / (2.0 * sag);
    let cyc = ycen - rad;
    let mut layers: Vec<Mask> = Vec::new();
    // glossy cap above a shallow arc
    layers.push(Mask::from_fn(w, h, |px, py| {
        let dx = px - wf / 2.0;
        let boundary = cyc + (rad * rad - dx * dx).max(0.0).sqrt();
        if py < boundary {
            (0.58 - 0.0115 * py * k).max(0.0).min(1.0)
        } else {
            0.0
        }
    }));
    // bottom glow: strongest right of the middle, falling off faster on the left
    layers.push(Mask::from_fn(w, h, |px, py| {
        let s_y = ((py - 0.75 * hf) / (0.15 * hf)).max(0.0).min(1.0);
        let xc = 0.55 * wf;
        let g_x = if px < xc { 1.0 - 0.6 * (xc - px) / xc } else { 1.0 - 0.25 * (px - xc) / (wf - xc) };
        0.236 * s_y * g_x
    }));
    // diagonal streak
    layers.push(Mask::from_fn(w, h, |px, py| {
        let xl = 49.0 - 0.44 * py * k;
        if px >= xl && px <= xl + 12.0 {
            0.11
        } else {
            0.0
        }
    }));
    // two short corner highlights
    layers.push(line_mask(w, h, 2.0, 14.0, 14.0, 2.0, 1.4, 0.55));
    layers.push(line_mask(w, h, wf - 15.0, hf - 3.0, wf - 3.0, hf - 15.0, 1.4, 0.55));
    layers
}

fn line_mask(w: usize, h: usize, x1: f32, y1: f32, x2: f32, y2: f32, wd: f32, a: f32) -> Mask {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let l2 = dx * dx + dy * dy;
    Mask::from_fn(w, h, |px, py| {
        let t = (((px - x1) * dx + (py - y1) * dy) / l2).max(0.0).min(1.0);
        let ex = px - (x1 + t * dx);
        let ey = py - (y1 + t * dy);
        if ex * ex + ey * ey <= (wd / 2.0) * (wd / 2.0) {
            a
        } else {
            0.0
        }
    })
}

/// White wash on the rim ring: brightest on the top rows, medium on the sides, weak on the second last row and strong on the last row.
pub fn rim_alpha(w: usize, h: usize) -> Mask {
    let mut m = Mask::new(w, h);
    for y in 0..h {
        let v = if y == 0 {
            0.78
        } else if y == 1 {
            0.66
        } else if y + 2 == h {
            0.36
        } else if y + 1 == h {
            0.64
        } else {
            0.45
        };
        for x in 0..w {
            m.a[y * w + x] = v;
        }
    }
    m
}

/// Glass overlay (inside the rim only, so nothing leaks outside the rounded corners) and then the rim.
pub fn tile_glass_and_rim(cv: &mut Canvas, r: Rect, sk: &SkinParams, glass: bool) {
    let w = r.width() as usize;
    let h = r.height() as usize;
    let outer = Mask::rounded_rect(w, h, RADIUS, 0.0);
    let inner = Mask::rounded_rect(w, h, RADIUS, RIM);
    let ring = outer.mul(&inner.one_minus());
    if glass {
        for layer in glass_layers(w, h).iter() {
            cv.blend_mask(r.x1, r.y1, &layer.mul(&inner), [255.0, 255.0, 255.0]);
        }
    }
    cv.blend_mask(r.x1, r.y1, &ring, sk.accent);
    if glass {
        cv.blend_mask(r.x1, r.y1, &rim_alpha(w, h).mul(&ring), [255.0, 255.0, 255.0]);
    }
}

/// A tile without content (used by the golden tests).
pub fn draw_empty_tile(cv: &mut Canvas, r: Rect, sk: &SkinParams, glass: bool) {
    tile_base(cv, r, sk);
    tile_glass_and_rim(cv, r, sk, glass);
}

/// Icon box inside a tile of w x h: (x, y, side). With a label the icon sits higher and a little smaller.
pub fn icon_box(w: i32, h: i32, has_label: bool) -> (i32, i32, i32) {
    let m = w.min(h) as f64;
    let s = round_half_up((if has_label { 0.60 } else { 0.68 }) * m);
    let cx = w as f64 / 2.0;
    let cy = if has_label { 0.40 * h as f64 } else { h as f64 / 2.0 };
    (round_half_up(cx - s as f64 / 2.0), round_half_up(cy - s as f64 / 2.0), s)
}

// ------------------------------------------------------------------ text
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor {
    Left,
    Middle,
}

/// Text as a coverage mask. Returns the mask and the row (inside the mask) that is the vertical middle of the capital letters.
pub fn text_mask(font: &Font, txt: &str, size: f32, fake_bold: bool) -> (Mask, i32) {
    let cap = font.metrics('H', size).height as f32;
    let mut total = 0.0f32;
    for c in txt.chars() {
        total += font.metrics(c, size).advance_width;
    }
    let w = (total.ceil() as usize) + 5;
    let h = (size * 1.6).ceil() as usize;
    let mid = (h / 2) as i32;
    let baseline = mid as f32 + cap / 2.0;
    let mut m = Mask::new(w, h);
    let mut pen = 2.0f32;
    for c in txt.chars() {
        let (mt, bmp) = font.rasterize(c, size);
        let gx = (pen + mt.xmin as f32).round() as i32;
        let gy = (baseline - mt.ymin as f32 - mt.height as f32).round() as i32;
        for by in 0..mt.height {
            for bx in 0..mt.width {
                let x = gx + bx as i32;
                let y = gy + by as i32;
                if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                    let cov = bmp[by * mt.width + bx] as f32 / 255.0;
                    let i = y as usize * w + x as usize;
                    if cov > m.a[i] {
                        m.a[i] = cov;
                    }
                }
            }
        }
        pen += mt.advance_width;
    }
    if fake_bold {
        for y in 0..h {
            for x in (1..w).rev() {
                let left = m.a[y * w + x - 1];
                if left > m.a[y * w + x] {
                    m.a[y * w + x] = left;
                }
            }
        }
    }
    (m, mid)
}

pub fn draw_text(cv: &mut Canvas, font: &Font, txt: &str, x: i32, y_mid: i32, size: f32, color: Rgb, anchor: Anchor, fake_bold: bool) {
    if txt.is_empty() {
        return;
    }
    let (m, mid) = text_mask(font, txt, size, fake_bold);
    let tw = m.w as i32;
    let ox = match anchor {
        Anchor::Left => x,
        Anchor::Middle => x - tw / 2,
    };
    cv.blend_mask(ox, y_mid - mid, &m, color);
}

// ------------------------------------------------------------------ header
/// The unified page header: accent bar, back label, title (with the accent shadow), code and its underline.
pub fn draw_header(cv: &mut Canvas, sk: &SkinParams, fonts: &Fonts, top: &str, title: &str, code: &str) {
    cv.fill_rect(12, 44, 3, 32, sk.accent);
    let f = &fonts.ui;
    if !top.is_empty() {
        draw_text(cv, f, top, 22, 52, 10.0, sk.secondary, Anchor::Left, false);
    }
    let t = title.to_uppercase();
    if !t.is_empty() {
        let size = if t.chars().count() > 10 { 17.0 } else { 22.0 };
        draw_text(cv, f, &t, 20, 70, size, sk.accent, Anchor::Left, true);
        draw_text(cv, f, &t, 22, 70, size, sk.text, Anchor::Left, true);
    }
    if !code.is_empty() {
        let size = if code.chars().count() <= 19 { 8.0 } else { 7.0 };
        draw_text(cv, f, code, 196, 72, size, sk.secondary, Anchor::Left, false);
        cv.fill_rect(196, 79, 113, 1, sk.secondary);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use l99_core::skin::night_circuit;

    fn page_bg(sk: &SkinParams) -> Canvas {
        Canvas::new(320, 480, sk.bg)
    }

    #[test]
    fn icon_box_values() {
        assert_eq!(icon_box(74, 94, false), (12, 22, 50));
        assert_eq!(icon_box(74, 94, true), (15, 16, 44));
    }


    fn check_tile(glass: bool, expect: &[(usize, usize, [u8; 3])]) {
        let sk = night_circuit();
        let mut cv = page_bg(&sk);
        draw_empty_tile(&mut cv, Rect { x1: 3, y1: 83, x2: 77, y2: 177 }, &sk, glass);
        let mut worst = 0i32;
        for (x, y, e) in expect.iter() {
            let g = cv.get_u8(*x, *y);
            for k in 0..3 {
                worst = worst.max((g[k] as i32 - e[k] as i32).abs());
            }
        }
        assert!(worst <= 2, "largest channel difference {} (glass {})", worst, glass);
    }

    #[test]
    fn empty_tile_without_glass_matches_the_python_mirror() {
        check_tile(false, &[(3, 83, [5, 6, 12]), (4, 90, [45, 226, 230]), (10, 86, [13, 18, 32]), (20, 95, [13, 18, 32]), (40, 100, [13, 18, 32]), (36, 110, [13, 18, 32]), (60, 100, [13, 18, 32]), (45, 100, [13, 18, 32]), (40, 88, [13, 18, 32]), (70, 100, [13, 18, 32]), (5, 100, [13, 18, 32]), (3, 120, [45, 226, 230]), (5, 150, [13, 18, 32]), (10, 170, [13, 18, 32]), (40, 176, [45, 226, 230]), (40, 175, [45, 226, 230]), (35, 160, [13, 18, 32]), (37, 165, [13, 18, 32]), (60, 172, [13, 18, 32]), (20, 170, [13, 18, 32]), (12, 160, [13, 18, 32]), (50, 140, [13, 18, 32]), (30, 130, [13, 18, 32]), (8, 92, [13, 18, 32]), (74, 92, [13, 18, 32]), (75, 150, [45, 226, 230]), (76, 150, [45, 226, 230]), (2, 150, [5, 6, 12]), (77, 150, [5, 6, 12]), (40, 82, [5, 6, 12]), (40, 84, [45, 226, 230]), (15, 86, [13, 18, 32]), (66, 172, [13, 18, 32]), (70, 168, [13, 18, 32]), (30, 174, [13, 18, 32]), (40, 140, [13, 18, 32]), (60, 150, [13, 18, 32]), (8, 100, [13, 18, 32])]);
    }

    #[test]
    fn empty_tile_with_glass_matches_the_python_mirror() {
        check_tile(true, &[(3, 83, [5, 6, 12]), (4, 90, [140, 239, 241]), (10, 86, [144, 146, 152]), (20, 95, [119, 121, 129]), (40, 100, [105, 108, 116]), (36, 110, [77, 81, 91]), (60, 100, [105, 108, 116]), (45, 100, [121, 124, 132]), (40, 88, [138, 140, 147]), (70, 100, [105, 108, 116]), (5, 100, [105, 108, 116]), (3, 120, [140, 239, 241]), (5, 150, [13, 18, 32]), (10, 170, [42, 47, 59]), (40, 176, [179, 245, 246]), (40, 175, [121, 236, 239]), (35, 160, [38, 42, 55]), (37, 165, [57, 61, 73]), (60, 172, [63, 67, 78]), (20, 170, [73, 77, 87]), (12, 160, [28, 33, 46]), (50, 140, [13, 18, 32]), (30, 130, [13, 18, 32]), (8, 92, [127, 130, 137]), (74, 92, [127, 130, 137]), (75, 150, [140, 239, 241]), (76, 150, [140, 239, 241]), (2, 150, [5, 6, 12]), (77, 150, [5, 6, 12]), (40, 82, [5, 6, 12]), (40, 84, [184, 245, 247]), (15, 86, [205, 206, 209]), (66, 172, [60, 64, 76]), (70, 168, [59, 63, 74]), (30, 174, [59, 63, 74]), (40, 140, [13, 18, 32]), (60, 150, [13, 18, 32]), (8, 100, [105, 108, 116])]);
    }

    #[test]
    fn glass_never_changes_pixels_outside_the_tile() {
        let sk = night_circuit();
        let mut a = page_bg(&sk);
        let mut b = page_bg(&sk);
        let r = Rect { x1: 3, y1: 83, x2: 77, y2: 177 };
        draw_empty_tile(&mut a, r, &sk, false);
        draw_empty_tile(&mut b, r, &sk, true);
        for y in 0..480usize {
            for x in 0..320usize {
                let inside = x >= 3 && x < 77 && y >= 83 && y < 177;
                if !inside {
                    assert_eq!(a.get_u8(x, y), b.get_u8(x, y), "pixel {},{}", x, y);
                }
            }
        }
    }

    #[test]
    fn header_pixels_that_do_not_depend_on_the_font() {
        // needs a font only to build the header; skip quietly when no font folder is available
        let dir = match crate::fonts::test_font_dir() {
            Some(d) => d,
            None => return,
        };
        let fonts = match Fonts::load_dir(&dir) {
            Ok(f) => f,
            Err(_) => return,
        };
        let sk = night_circuit();
        let mut cv = Canvas::new(320, 480, sk.plate);
        draw_header(&mut cv, &sk, &fonts, "< HOME", "OPENDECK", "//SYS.22 OPENDECK");
        assert_eq!(cv.get_u8(13, 60), [45, 226, 230]);
        assert_eq!(cv.get_u8(200, 79), [255, 60, 139]);
        assert_eq!(cv.get_u8(5, 5), [0, 4, 8]);
        assert_eq!(cv.get_u8(310, 79), [0, 4, 8]);
    }
}
