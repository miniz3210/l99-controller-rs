//! Panels of the current renderer (`_panel`): a rounded rectangle with a rim and, in the neon skins, a soft glow around it.
//! The rim and the corners come from tables read from the image library's own output; the glow is a 4 px wide outline that is
//! blurred (each colour channel and the alpha on its own, like the library does) and composited under the panel.

use crate::canvas::{clip255, rnd, Canvas, Layer, Rgb};
use crate::resample::gaussian_blur;
use l99_core::skin::{SkinMode, SkinParams};

const T_8_2: [[u8; 9]; 9] = [
    [0, 0, 0, 0, 0, 0, 1, 1, 1],
    [0, 0, 0, 0, 1, 1, 1, 1, 1],
    [0, 0, 0, 1, 1, 1, 2, 2, 2],
    [0, 0, 1, 1, 2, 2, 2, 2, 2],
    [0, 1, 1, 2, 2, 2, 2, 2, 2],
    [0, 1, 1, 2, 2, 2, 2, 2, 2],
    [1, 1, 2, 2, 2, 2, 2, 2, 2],
    [1, 1, 2, 2, 2, 2, 2, 2, 2],
    [1, 1, 2, 2, 2, 2, 2, 2, 2]
];
const T_3_2: [[u8; 4]; 4] = [
    [0, 0, 1, 1],
    [0, 1, 1, 1],
    [1, 1, 2, 2],
    [1, 1, 2, 2]
];
const T_8_4: [[u8; 9]; 9] = [
    [0, 0, 0, 0, 0, 0, 1, 1, 1],
    [0, 0, 0, 0, 1, 1, 1, 1, 1],
    [0, 0, 0, 1, 1, 1, 1, 1, 1],
    [0, 0, 1, 1, 1, 1, 1, 1, 1],
    [0, 1, 1, 1, 1, 1, 0, 0, 0],
    [0, 1, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0]
];

/// Inclusive rectangle (x1, y1, x2, y2).
pub type RectI = (i32, i32, i32, i32);

fn corner(r: usize, wd: usize, row: usize, col: usize) -> u8 {
    match (r, wd) {
        (8, 2) => T_8_2[row][col],
        (3, 2) => T_3_2[row][col],
        (8, 4) => T_8_4[row][col],
        _ => {
            if row < wd || col < wd {
                1
            } else {
                2
            }
        }
    }
}

/// Class of the pixel (x, y) of a w x h rounded rectangle: 0 outside, 1 outline, 2 fill.
pub fn class_at(x: usize, y: usize, w: usize, h: usize, r: usize, wd: usize) -> u8 {
    let xp = x.min(w - 1 - x);
    let yp = y.min(h - 1 - y);
    if xp <= r && yp <= r {
        return corner(r, wd, yp, xp);
    }
    if xp < wd || yp < wd {
        1
    } else {
        2
    }
}

/// The panel style of Gaming 3D is its own (gaming3d::render_tile); for corner radius, outline width and glass clipping it counts as Neon.
pub fn eff_mode(m: SkinMode) -> SkinMode {
    if m == SkinMode::Gaming3D {
        SkinMode::Neon
    } else {
        m
    }
}

/// Corner radius and outline width of a panel.
pub fn panel_style(mode: SkinMode) -> (usize, usize) {
    match eff_mode(mode) {
        SkinMode::Flat => (3, 2),
        _ => (8, 2),
    }
}

/// The glow: a layer (and its top-left position in the target) for a panel whose inclusive rectangle is `rect`
/// inside a target of tw x th pixels. Only a margin of 16 px around the panel is computed.
pub fn glow_layer(tw: usize, th: usize, rect: RectI, rim: Rgb) -> (Layer, i32, i32) {
    let (x1, y1, x2, y2) = rect;
    let pw = (x2 - x1 + 1).max(1) as usize;
    let ph = (y2 - y1 + 1).max(1) as usize;
    let m = 16;
    let rx0 = (x1 - m).max(0);
    let ry0 = (y1 - m).max(0);
    let rx1 = (x2 + m).min(tw as i32 - 1);
    let ry1 = (y2 + m).min(th as i32 - 1);
    if rx1 < rx0 || ry1 < ry0 {
        return (Layer::new(1, 1), 0, 0);
    }
    let sw = (rx1 - rx0 + 1) as usize;
    let sh = (ry1 - ry0 + 1) as usize;
    let mut planes: Vec<Vec<f64>> = vec![vec![0.0; sw * sh]; 4];
    for y in 0..ph {
        for x in 0..pw {
            if class_at(x, y, pw, ph, 8, 4) != 1 {
                continue;
            }
            let gx = x1 + x as i32 - rx0;
            let gy = y1 + y as i32 - ry0;
            if gx < 0 || gy < 0 || gx >= sw as i32 || gy >= sh as i32 {
                continue;
            }
            let i = gy as usize * sw + gx as usize;
            planes[0][i] = rim[0] as f64;
            planes[1][i] = rim[1] as f64;
            planes[2][i] = rim[2] as f64;
            planes[3][i] = 200.0;
        }
    }
    let mut layer = Layer::new(sw, sh);
    for k in 0..4 {
        let b = gaussian_blur(&planes[k], sw, sh, 4.0);
        for i in 0..sw * sh {
            let v = clip255(rnd(b[i])) as f32;
            if k < 3 {
                layer.rgb[i * 3 + k] = v;
            } else {
                layer.a[i] = v;
            }
        }
    }
    (layer, rx0, ry0)
}

/// Pixels of the panel body as (x, y, rim?) for the inclusive rectangle.
fn body_pixels(rect: RectI, mode: SkinMode) -> Vec<(i32, i32, bool)> {
    let (x1, y1, x2, y2) = rect;
    let pw = (x2 - x1 + 1) as usize;
    let ph = (y2 - y1 + 1) as usize;
    let (r, wd) = panel_style(mode);
    let mut out = Vec::with_capacity(pw * ph);
    for y in 0..ph {
        for x in 0..pw {
            let c = class_at(x, y, pw, ph, r, wd);
            if c == 1 {
                out.push((x1 + x as i32, y1 + y as i32, true));
            } else if c == 2 {
                out.push((x1 + x as i32, y1 + y as i32, false));
            }
        }
    }
    out
}

/// Draw a panel into an RGBA layer (a tile). Panels smaller than 7 px are skipped like the current code.
pub fn draw_panel_layer(l: &mut Layer, rect: RectI, sk: &SkinParams, glow: bool, fill: Option<Rgb>) {
    if let Some(st) = sk.tile.as_ref() {
        crate::tilestyle::styled_panel_layer(l, rect, sk, st, glow, fill);
        return;
    }
    let (x1, y1, x2, y2) = rect;
    if x2 - x1 < 6 || y2 - y1 < 6 {
        return;
    }
    if sk.mode == SkinMode::Gaming3D {
        let t = crate::gaming3d::render_tile((x2 - x1) as usize, (y2 - y1) as usize, sk.accent, sk.secondary, sk.panel);
        l.over(x1, y1, &t);
        return;
    }
    let mode = eff_mode(sk.mode);
    if mode == SkinMode::Neon && glow {
        let (g, ox, oy) = glow_layer(l.w, l.h, rect, sk.rim);
        l.over(ox, oy, &g);
    }
    let body = fill.unwrap_or(sk.panel);
    for (x, y, rim) in body_pixels(rect, mode) {
        if x >= 0 && y >= 0 && (x as usize) < l.w && (y as usize) < l.h {
            l.set_px(x as usize, y as usize, if rim { sk.rim } else { body }, 255.0);
        }
    }
}

/// Draw a panel on the opaque page.
pub fn draw_panel_canvas(cv: &mut Canvas, rect: RectI, sk: &SkinParams, glow: bool, fill: Option<Rgb>) {
    if let Some(st) = sk.tile.as_ref() {
        crate::tilestyle::styled_panel_canvas(cv, rect, sk, st, glow, fill);
        return;
    }
    let (x1, y1, x2, y2) = rect;
    if x2 - x1 < 6 || y2 - y1 < 6 {
        return;
    }
    if sk.mode == SkinMode::Gaming3D {
        let t = crate::gaming3d::render_tile((x2 - x1) as usize, (y2 - y1) as usize, sk.accent, sk.secondary, sk.panel);
        cv.over_layer(x1, y1, &t);
        return;
    }
    let mode = eff_mode(sk.mode);
    if mode == SkinMode::Neon && glow {
        let (g, ox, oy) = glow_layer(cv.w, cv.h, rect, sk.rim);
        cv.over_layer(ox, oy, &g);
    }
    let body = fill.unwrap_or(sk.panel);
    for (x, y, rim) in body_pixels(rect, mode) {
        cv.fill_rect_incl(x, y, x, y, if rim { sk.rim } else { body });
    }
}

/// Keep a glass layer (placed with its corner at gx, gy) only where the panel `rect` has ink, so nothing shows outside the rounded corners.
pub fn clip_to_panel(g: &Layer, gx: i32, gy: i32, rect: RectI, mode: SkinMode) -> Layer {
    let mut c = g.clone();
    let (x1, y1, x2, y2) = rect;
    let pw = (x2 - x1 + 1) as usize;
    let ph = (y2 - y1 + 1) as usize;
    let (r, wd) = panel_style(mode);
    for y in 0..g.h {
        for x in 0..g.w {
            let px = gx + x as i32 - x1;
            let py = gy + y as i32 - y1;
            let inside = px >= 0 && py >= 0 && (px as usize) < pw && (py as usize) < ph && class_at(px as usize, py as usize, pw, ph, r, wd) != 0;
            if !inside {
                c.a[y * g.w + x] = 0.0;
            }
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use l99_core::skin::by_name;

    fn check_layer(l: &Layer, expect: &[(usize, usize, [i32; 4])]) {
        let mut bad: Vec<String> = Vec::new();
        for (x, y, e) in expect.iter() {
            let i = y * l.w + x;
            let got = [l.rgb[i * 3] as i32, l.rgb[i * 3 + 1] as i32, l.rgb[i * 3 + 2] as i32, l.a[i] as i32];
            // colours of nearly transparent pixels do not matter
            let cols = if e[3] > 8 { 3 } else { 0 };
            let mut worst = (got[3] - e[3]).abs();
            for k in 0..cols {
                worst = worst.max((got[k] - e[k]).abs());
            }
            if worst > 3 {
                bad.push(format!("({}, {}): got {:?} expected {:?}", x, y, got, e));
            }
        }
        assert!(bad.len() <= 1, "{} of {} sample points differ: {:?}", bad.len(), expect.len(), bad);
    }

    fn check_canvas(cv: &Canvas, expect: &[(usize, usize, [i32; 3])]) {
        let mut bad: Vec<String> = Vec::new();
        for (x, y, e) in expect.iter() {
            let g = cv.get_u8(*x, *y);
            let mut worst = 0;
            for k in 0..3 {
                worst = worst.max((g[k] as i32 - e[k]).abs());
            }
            if worst > 3 {
                bad.push(format!("({}, {}): got {:?} expected {:?}", x, y, g, e));
            }
        }
        assert!(bad.len() <= 1, "{} of {} sample points differ: {:?}", bad.len(), expect.len(), bad);
    }

    #[test]
    fn tile_p3_matches_the_image_library() {
        let sk = by_name("Preset 3").unwrap();
        let mut l = Layer::new(74, 89);
        draw_panel_layer(&mut l, (0, 0, 73, 88), &sk, true, None);
        let expect: [(usize, usize, [i32; 4]); 36] = [(0, 0, [20, 86, 47, 68]), (1, 1, [22, 100, 53, 78]), (2, 2, [25, 112, 60, 88]), (4, 4, [12, 33, 23, 255]), (7, 0, [57, 255, 136, 255]), (8, 0, [57, 255, 136, 255]), (0, 8, [57, 255, 136, 255]), (10, 10, [12, 33, 23, 255]), (37, 0, [57, 255, 136, 255]), (37, 1, [57, 255, 136, 255]), (37, 2, [12, 33, 23, 255]), (37, 3, [12, 33, 23, 255]), (37, 4, [12, 33, 23, 255]), (37, 6, [12, 33, 23, 255]), (37, 44, [12, 33, 23, 255]), (0, 44, [57, 255, 136, 255]), (1, 44, [57, 255, 136, 255]), (2, 44, [12, 33, 23, 255]), (3, 44, [12, 33, 23, 255]), (5, 44, [12, 33, 23, 255]), (73, 44, [57, 255, 136, 255]), (72, 44, [57, 255, 136, 255]), (71, 44, [12, 33, 23, 255]), (70, 44, [12, 33, 23, 255]), (37, 88, [57, 255, 136, 255]), (37, 87, [57, 255, 136, 255]), (37, 86, [12, 33, 23, 255]), (37, 85, [12, 33, 23, 255]), (37, 83, [12, 33, 23, 255]), (73, 88, [20, 86, 47, 68]), (72, 87, [22, 100, 53, 78]), (65, 88, [57, 255, 136, 255]), (73, 3, [25, 113, 60, 89]), (3, 88, [25, 112, 60, 88]), (1, 0, [21, 94, 50, 73]), (72, 0, [21, 94, 50, 73])];
        check_layer(&l, &expect);
    }

    #[test]
    fn tile_p3_wide_matches_the_image_library() {
        let sk = by_name("Preset 3").unwrap();
        let mut l = Layer::new(144, 89);
        draw_panel_layer(&mut l, (0, 0, 143, 88), &sk, true, None);
        let expect: [(usize, usize, [i32; 4]); 36] = [(0, 0, [20, 86, 47, 68]), (1, 1, [22, 100, 53, 78]), (2, 2, [25, 112, 60, 88]), (4, 4, [12, 33, 23, 255]), (7, 0, [57, 255, 136, 255]), (8, 0, [57, 255, 136, 255]), (0, 8, [57, 255, 136, 255]), (10, 10, [12, 33, 23, 255]), (72, 0, [57, 255, 136, 255]), (72, 1, [57, 255, 136, 255]), (72, 2, [12, 33, 23, 255]), (72, 3, [12, 33, 23, 255]), (72, 4, [12, 33, 23, 255]), (72, 6, [12, 33, 23, 255]), (72, 44, [12, 33, 23, 255]), (0, 44, [57, 255, 136, 255]), (1, 44, [57, 255, 136, 255]), (2, 44, [12, 33, 23, 255]), (3, 44, [12, 33, 23, 255]), (5, 44, [12, 33, 23, 255]), (143, 44, [57, 255, 136, 255]), (142, 44, [57, 255, 136, 255]), (141, 44, [12, 33, 23, 255]), (140, 44, [12, 33, 23, 255]), (72, 88, [57, 255, 136, 255]), (72, 87, [57, 255, 136, 255]), (72, 86, [12, 33, 23, 255]), (72, 85, [12, 33, 23, 255]), (72, 83, [12, 33, 23, 255]), (143, 88, [20, 86, 47, 68]), (142, 87, [22, 100, 53, 78]), (135, 88, [57, 255, 136, 255]), (143, 3, [25, 113, 60, 89]), (3, 88, [25, 112, 60, 88]), (1, 0, [21, 94, 50, 73]), (142, 0, [21, 94, 50, 73])];
        check_layer(&l, &expect);
    }

    #[test]
    fn tile_nc_matches_the_image_library() {
        let sk = by_name("Night Circuit").unwrap();
        let mut l = Layer::new(68, 68);
        draw_panel_layer(&mut l, (0, 0, 67, 67), &sk, true, None);
        let expect: [(usize, usize, [i32; 4]); 36] = [(0, 0, [16, 77, 78, 68]), (1, 1, [18, 88, 89, 78]), (2, 2, [20, 99, 101, 88]), (4, 4, [13, 18, 32, 255]), (7, 0, [45, 226, 230, 255]), (8, 0, [45, 226, 230, 255]), (0, 8, [45, 226, 230, 255]), (10, 10, [13, 18, 32, 255]), (34, 0, [45, 226, 230, 255]), (34, 1, [45, 226, 230, 255]), (34, 2, [13, 18, 32, 255]), (34, 3, [13, 18, 32, 255]), (34, 4, [13, 18, 32, 255]), (34, 6, [13, 18, 32, 255]), (34, 34, [13, 18, 32, 255]), (0, 34, [45, 226, 230, 255]), (1, 34, [45, 226, 230, 255]), (2, 34, [13, 18, 32, 255]), (3, 34, [13, 18, 32, 255]), (5, 34, [13, 18, 32, 255]), (67, 34, [45, 226, 230, 255]), (66, 34, [45, 226, 230, 255]), (65, 34, [13, 18, 32, 255]), (64, 34, [13, 18, 32, 255]), (34, 67, [45, 226, 230, 255]), (34, 66, [45, 226, 230, 255]), (34, 65, [13, 18, 32, 255]), (34, 64, [13, 18, 32, 255]), (34, 62, [13, 18, 32, 255]), (67, 67, [16, 77, 78, 68]), (66, 66, [18, 88, 89, 78]), (59, 67, [45, 226, 230, 255]), (67, 3, [20, 100, 101, 89]), (3, 67, [20, 100, 102, 88]), (1, 0, [17, 83, 84, 73]), (66, 0, [17, 83, 84, 73])];
        check_layer(&l, &expect);
    }

    #[test]
    fn tile_flat_matches_the_image_library() {
        let sk = by_name("Factory").unwrap();
        let mut l = Layer::new(74, 89);
        draw_panel_layer(&mut l, (0, 0, 73, 88), &sk, true, None);
        let expect: [(usize, usize, [i32; 4]); 36] = [(0, 0, [0, 0, 0, 0]), (1, 1, [89, 168, 255, 255]), (2, 2, [19, 35, 58, 255]), (4, 4, [19, 35, 58, 255]), (7, 0, [89, 168, 255, 255]), (8, 0, [89, 168, 255, 255]), (0, 8, [89, 168, 255, 255]), (10, 10, [19, 35, 58, 255]), (37, 0, [89, 168, 255, 255]), (37, 1, [89, 168, 255, 255]), (37, 2, [19, 35, 58, 255]), (37, 3, [19, 35, 58, 255]), (37, 4, [19, 35, 58, 255]), (37, 6, [19, 35, 58, 255]), (37, 44, [19, 35, 58, 255]), (0, 44, [89, 168, 255, 255]), (1, 44, [89, 168, 255, 255]), (2, 44, [19, 35, 58, 255]), (3, 44, [19, 35, 58, 255]), (5, 44, [19, 35, 58, 255]), (73, 44, [89, 168, 255, 255]), (72, 44, [89, 168, 255, 255]), (71, 44, [19, 35, 58, 255]), (70, 44, [19, 35, 58, 255]), (37, 88, [89, 168, 255, 255]), (37, 87, [89, 168, 255, 255]), (37, 86, [19, 35, 58, 255]), (37, 85, [19, 35, 58, 255]), (37, 83, [19, 35, 58, 255]), (73, 88, [0, 0, 0, 0]), (72, 87, [89, 168, 255, 255]), (65, 88, [89, 168, 255, 255]), (73, 3, [89, 168, 255, 255]), (3, 88, [89, 168, 255, 255]), (1, 0, [0, 0, 0, 0]), (72, 0, [0, 0, 0, 0])];
        check_layer(&l, &expect);
    }

    #[test]
    fn bar_p3_matches_the_image_library() {
        let sk = by_name("Preset 3").unwrap();
        let mut cv = Canvas::new(320, 480, sk.bg);
        draw_panel_canvas(&mut cv, (12, 380, 307, 457), &sk, true, None);
        let expect: [(usize, usize, [i32; 3]); 29] = [(12, 380, [6, 20, 13]), (15, 380, [8, 26, 16]), (22, 380, [57, 255, 136]), (112, 380, [57, 255, 136]), (17, 382, [57, 255, 136]), (112, 383, [12, 33, 23]), (112, 384, [12, 33, 23]), (12, 392, [57, 255, 136]), (14, 410, [12, 33, 23]), (52, 400, [12, 33, 23]), (307, 400, [57, 255, 136]), (112, 457, [57, 255, 136]), (112, 456, [57, 255, 136]), (301, 457, [57, 255, 136]), (307, 457, [6, 20, 13]), (11, 400, [9, 34, 20]), (10, 400, [8, 29, 17]), (9, 400, [7, 25, 15]), (8, 400, [7, 21, 13]), (6, 400, [6, 18, 12]), (72, 379, [9, 34, 20]), (72, 378, [8, 29, 17]), (72, 376, [7, 21, 13]), (72, 374, [6, 18, 12]), (72, 458, [9, 34, 20]), (72, 460, [7, 25, 15]), (72, 463, [6, 18, 12]), (11, 379, [6, 18, 12]), (9, 377, [6, 18, 12])];
        check_canvas(&cv, &expect);
    }

    #[test]
    fn vol_nc_matches_the_image_library() {
        let sk = by_name("Night Circuit").unwrap();
        let mut cv = Canvas::new(320, 480, sk.bg);
        draw_panel_canvas(&mut cv, (12, 192, 307, 249), &sk, true, None);
        let expect: [(usize, usize, [i32; 3]); 29] = [(12, 192, [5, 9, 15]), (15, 192, [6, 15, 20]), (22, 192, [45, 226, 230]), (112, 192, [45, 226, 230]), (17, 194, [45, 226, 230]), (112, 195, [13, 18, 32]), (112, 196, [13, 18, 32]), (12, 204, [45, 226, 230]), (14, 222, [13, 18, 32]), (52, 212, [13, 18, 32]), (307, 212, [45, 226, 230]), (112, 249, [45, 226, 230]), (112, 248, [45, 226, 230]), (301, 249, [45, 226, 230]), (307, 249, [5, 9, 15]), (11, 212, [7, 23, 27]), (10, 212, [7, 18, 23]), (9, 212, [6, 14, 19]), (8, 212, [5, 10, 16]), (6, 212, [5, 7, 12]), (72, 191, [7, 23, 27]), (72, 190, [7, 18, 23]), (72, 188, [5, 10, 16]), (72, 186, [5, 7, 12]), (72, 250, [7, 23, 27]), (72, 252, [6, 14, 19]), (72, 255, [5, 7, 12]), (11, 191, [5, 7, 13]), (9, 189, [5, 6, 12])];
        check_canvas(&cv, &expect);
    }

    #[test]
    fn hero_p3_matches_the_image_library() {
        let sk = by_name("Preset 3").unwrap();
        let mut cv = Canvas::new(320, 480, sk.bg);
        draw_panel_canvas(&mut cv, (14, 88, 305, 199), &sk, true, None);
        let expect: [(usize, usize, [i32; 3]); 29] = [(14, 88, [6, 20, 13]), (17, 88, [8, 26, 16]), (24, 88, [57, 255, 136]), (114, 88, [57, 255, 136]), (19, 90, [57, 255, 136]), (114, 91, [12, 33, 23]), (114, 92, [12, 33, 23]), (14, 100, [57, 255, 136]), (16, 118, [12, 33, 23]), (54, 108, [12, 33, 23]), (305, 108, [57, 255, 136]), (114, 199, [57, 255, 136]), (114, 198, [57, 255, 136]), (299, 199, [57, 255, 136]), (305, 199, [6, 20, 13]), (13, 108, [9, 34, 20]), (12, 108, [8, 29, 17]), (11, 108, [7, 25, 15]), (10, 108, [7, 21, 13]), (8, 108, [6, 18, 12]), (74, 87, [9, 34, 20]), (74, 86, [8, 29, 17]), (74, 84, [7, 21, 13]), (74, 82, [6, 18, 12]), (74, 200, [9, 34, 20]), (74, 202, [7, 25, 15]), (74, 205, [6, 18, 12]), (13, 87, [6, 18, 12]), (11, 85, [6, 18, 12])];
        check_canvas(&cv, &expect);
    }

    #[test]
    fn edge_nc_matches_the_image_library() {
        let sk = by_name("Night Circuit").unwrap();
        let mut cv = Canvas::new(320, 480, sk.bg);
        draw_panel_canvas(&mut cv, (300, 300, 319, 479), &sk, true, None);
        let expect: [(usize, usize, [i32; 3]); 16] = [(300, 300, [5, 9, 15]), (303, 300, [6, 15, 20]), (310, 300, [45, 226, 230]), (305, 302, [45, 226, 230]), (300, 312, [45, 226, 230]), (302, 330, [13, 18, 32]), (319, 320, [45, 226, 230]), (313, 479, [45, 226, 230]), (319, 479, [8, 25, 30]), (299, 320, [7, 23, 27]), (298, 320, [7, 18, 23]), (297, 320, [6, 14, 19]), (296, 320, [5, 10, 16]), (294, 320, [5, 7, 12]), (299, 299, [5, 7, 13]), (297, 297, [5, 6, 12])];
        check_canvas(&cv, &expect);
    }

    #[test]
    fn glow_stays_inside_its_margin() {
        let sk = by_name("Preset 3").unwrap();
        let (g, ox, oy) = glow_layer(320, 480, (50, 50, 150, 120), sk.rim);
        assert_eq!((ox, oy), (34, 34));
        assert_eq!((g.w, g.h), (133, 103));
    }

    #[test]
    fn flat_skin_has_no_glow() {
        let sk = by_name("Factory").unwrap();
        let mut cv = Canvas::new(100, 100, sk.bg);
        draw_panel_canvas(&mut cv, (20, 20, 80, 80), &sk, true, None);
        assert_eq!(cv.get_u8(15, 50), [sk.bg[0] as u8, sk.bg[1] as u8, sk.bg[2] as u8]);
    }

    #[test]
    fn clipping_removes_the_corner_pixels() {
        let sk = by_name("Preset 3").unwrap();
        let mut g = Layer::new(40, 40);
        for i in 0..40 * 40 {
            g.a[i] = 100.0;
        }
        let c = clip_to_panel(&g, 0, 0, (0, 0, 39, 39), sk.mode);
        assert_eq!(c.a[0], 0.0);
        assert_eq!(c.a[20 * 40 + 20], 100.0);
    }
}
