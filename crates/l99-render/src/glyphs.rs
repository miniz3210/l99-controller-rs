//! Vector glyphs for the default Page 22 icons.
//!
//! ORIGINAL designs on a 50 x 50 grid, drawn with simple shapes (add or cut). They only approximate the icons of the current
//! renderer, whose icon source has not been read yet; the shapes are meant to be replaced by the real icon set.
//! The data is generated from the Python mirror used for calibration so that both implementations agree.

use crate::canvas::Mask;
use fontdue::Font;

const SS: usize = 4;

#[derive(Clone, Debug)]
pub enum Op {
    R { x: f32, y: f32, w: f32, h: f32, r: f32, add: bool },
    C { cx: f32, cy: f32, r: f32, add: bool },
    E { cx: f32, cy: f32, rx: f32, ry: f32, add: bool },
    P { pts: Vec<(f32, f32)>, add: bool },
    L { x1: f32, y1: f32, x2: f32, y2: f32, wd: f32, add: bool },
    Ch { ch: char, cx: f32, cy: f32, size: f32, add: bool },
}

/// Names of all glyphs.
pub const NAMES: [&str; 15] = ["edge", "people", "calendar", "word", "excel", "powerpoint", "cloud", "folder", "calculator", "document", "screen", "windows", "clipboard", "lock", "gear"];

/// Default glyph for a brick without a usable icon name: by Btn position (order seen in the reference render; position 0 is a guess).
pub const DEFAULT_BY_POSITION: [&str; 16] = ["edge", "edge", "people", "calendar", "word", "excel", "powerpoint", "cloud", "folder", "calculator", "document", "screen", "windows", "clipboard", "lock", "gear"];

pub fn is_glyph(name: &str) -> bool {
    NAMES.contains(&name)
}

pub fn default_for(btn: i32) -> &'static str {
    DEFAULT_BY_POSITION[(btn.rem_euclid(16)) as usize]
}

pub fn glyph_ops(name: &str) -> Option<Vec<Op>> {
    let ops = match name {
        "edge" => vec![
            Op::C { cx: 25.0000, cy: 25.0000, r: 24.5000, add: true },
            Op::C { cx: 25.0000, cy: 25.0000, r: 13.0000, add: false },
            Op::C { cx: 25.0000, cy: 25.0000, r: 8.5000, add: true },
            Op::L { x1: 25.0000, y1: 25.0000, x2: 53.1908, y2: 14.7394, wd: 3.2000, add: false },
            Op::L { x1: 25.0000, y1: 25.0000, x2: 19.7906, y2: 54.5442, wd: 3.2000, add: false },
            Op::L { x1: 25.0000, y1: 25.0000, x2: 2.0187, y2: 5.7164, wd: 3.2000, add: false },
            Op::C { cx: 25.0000, cy: 25.0000, r: 12.0000, add: false },
            Op::C { cx: 25.0000, cy: 25.0000, r: 8.5000, add: true },
        ],
        "people" => vec![
            Op::C { cx: 17.0000, cy: 9.0000, r: 8.0000, add: true },
            Op::C { cx: 35.0000, cy: 10.0000, r: 6.5000, add: true },
            Op::E { cx: 17.0000, cy: 36.0000, rx: 16.0000, ry: 17.0000, add: true },
            Op::E { cx: 37.0000, cy: 37.0000, rx: 13.0000, ry: 12.0000, add: true },
            Op::R { x: 0.0000, y: 36.0000, w: 50.0000, h: 20.0000, r: 0.0000, add: false },
        ],
        "calendar" => vec![
            Op::R { x: 3.0000, y: 4.0000, w: 43.0000, h: 42.0000, r: 5.0000, add: true },
            Op::R { x: 7.0000, y: 16.0000, w: 35.0000, h: 26.0000, r: 2.0000, add: false },
            Op::R { x: 11.0000, y: 21.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: true },
            Op::R { x: 20.0000, y: 21.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: true },
            Op::R { x: 29.0000, y: 21.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: true },
            Op::R { x: 11.0000, y: 31.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: true },
            Op::R { x: 20.0000, y: 31.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: true },
            Op::R { x: 29.0000, y: 31.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: true },
            Op::R { x: 11.0000, y: 0.0000, w: 5.0000, h: 10.0000, r: 2.0000, add: true },
            Op::R { x: 33.0000, y: 0.0000, w: 5.0000, h: 10.0000, r: 2.0000, add: true },
        ],
        "word" => vec![
            Op::P { pts: vec![(8.0000, 0.0000), (34.0000, 0.0000), (43.0000, 9.0000), (43.0000, 49.0000), (8.0000, 49.0000)], add: true },
            Op::Ch { ch: 'W', cx: 25.5000, cy: 33.0000, size: 26.0000, add: false },
        ],
        "excel" => vec![
            Op::P { pts: vec![(8.0000, 0.0000), (34.0000, 0.0000), (43.0000, 9.0000), (43.0000, 49.0000), (8.0000, 49.0000)], add: true },
            Op::Ch { ch: 'X', cx: 25.5000, cy: 33.0000, size: 26.0000, add: false },
        ],
        "powerpoint" => vec![
            Op::P { pts: vec![(8.0000, 0.0000), (34.0000, 0.0000), (43.0000, 9.0000), (43.0000, 49.0000), (8.0000, 49.0000)], add: true },
            Op::Ch { ch: 'P', cx: 25.5000, cy: 33.0000, size: 26.0000, add: false },
        ],
        "cloud" => vec![
            Op::C { cx: 11.0000, cy: 31.0000, r: 9.0000, add: true },
            Op::C { cx: 24.0000, cy: 22.0000, r: 13.0000, add: true },
            Op::C { cx: 37.0000, cy: 28.0000, r: 10.5000, add: true },
            Op::R { x: 3.0000, y: 27.0000, w: 45.0000, h: 14.0000, r: 7.0000, add: true },
        ],
        "folder" => vec![
            Op::P { pts: vec![(0.0000, 9.0000), (18.0000, 9.0000), (23.0000, 15.0000), (49.0000, 15.0000), (49.0000, 18.0000), (0.0000, 18.0000)], add: true },
            Op::R { x: 0.0000, y: 20.0000, w: 50.0000, h: 24.0000, r: 3.0000, add: true },
        ],
        "calculator" => vec![
            Op::R { x: 8.0000, y: 0.0000, w: 34.0000, h: 50.0000, r: 5.0000, add: true },
            Op::R { x: 13.0000, y: 5.0000, w: 24.0000, h: 11.0000, r: 1.0000, add: false },
            Op::R { x: 13.0000, y: 20.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
            Op::R { x: 13.0000, y: 28.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
            Op::R { x: 13.0000, y: 36.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
            Op::R { x: 13.0000, y: 44.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
            Op::R { x: 21.0000, y: 20.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
            Op::R { x: 21.0000, y: 28.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
            Op::R { x: 21.0000, y: 36.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
            Op::R { x: 21.0000, y: 44.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
            Op::R { x: 29.0000, y: 20.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
            Op::R { x: 29.0000, y: 28.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
            Op::R { x: 29.0000, y: 36.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
            Op::R { x: 29.0000, y: 44.0000, w: 6.0000, h: 6.0000, r: 1.0000, add: false },
        ],
        "document" => vec![
            Op::P { pts: vec![(8.0000, 0.0000), (34.0000, 0.0000), (43.0000, 9.0000), (43.0000, 49.0000), (8.0000, 49.0000)], add: true },
            Op::R { x: 13.0000, y: 20.0000, w: 25.0000, h: 3.0000, r: 0.0000, add: false },
            Op::R { x: 13.0000, y: 27.0000, w: 25.0000, h: 3.0000, r: 0.0000, add: false },
            Op::R { x: 13.0000, y: 34.0000, w: 25.0000, h: 3.0000, r: 0.0000, add: false },
            Op::R { x: 13.0000, y: 41.0000, w: 25.0000, h: 3.0000, r: 0.0000, add: false },
        ],
        "screen" => vec![
            Op::R { x: 1.0000, y: 1.0000, w: 14.0000, h: 5.0000, r: 0.0000, add: true },
            Op::R { x: 1.0000, y: 1.0000, w: 5.0000, h: 14.0000, r: 0.0000, add: true },
            Op::R { x: 34.0000, y: 1.0000, w: 15.0000, h: 5.0000, r: 0.0000, add: true },
            Op::R { x: 44.0000, y: 1.0000, w: 5.0000, h: 14.0000, r: 0.0000, add: true },
            Op::R { x: 1.0000, y: 43.0000, w: 14.0000, h: 5.0000, r: 0.0000, add: true },
            Op::R { x: 1.0000, y: 34.0000, w: 5.0000, h: 14.0000, r: 0.0000, add: true },
            Op::R { x: 34.0000, y: 43.0000, w: 15.0000, h: 5.0000, r: 0.0000, add: true },
            Op::R { x: 44.0000, y: 34.0000, w: 5.0000, h: 14.0000, r: 0.0000, add: true },
            Op::C { cx: 25.0000, cy: 25.0000, r: 8.5000, add: true },
            Op::C { cx: 25.0000, cy: 25.0000, r: 4.5000, add: false },
        ],
        "windows" => vec![
            Op::R { x: 14.0000, y: 0.0000, w: 33.0000, h: 33.0000, r: 4.0000, add: true },
            Op::R { x: 3.0000, y: 16.0000, w: 33.0000, h: 33.0000, r: 5.0000, add: true },
            Op::R { x: 7.0000, y: 20.0000, w: 25.0000, h: 25.0000, r: 2.0000, add: false },
        ],
        "clipboard" => vec![
            Op::R { x: 5.0000, y: 5.0000, w: 39.0000, h: 45.0000, r: 5.0000, add: true },
            Op::R { x: 14.0000, y: 0.0000, w: 21.0000, h: 10.0000, r: 2.0000, add: true },
            Op::R { x: 13.0000, y: 22.0000, w: 23.0000, h: 3.0000, r: 0.0000, add: false },
            Op::R { x: 13.0000, y: 29.0000, w: 23.0000, h: 3.0000, r: 0.0000, add: false },
            Op::R { x: 13.0000, y: 36.0000, w: 23.0000, h: 3.0000, r: 0.0000, add: false },
        ],
        "lock" => vec![
            Op::R { x: 8.0000, y: 22.0000, w: 33.0000, h: 27.0000, r: 5.0000, add: true },
            Op::R { x: 13.0000, y: 2.0000, w: 23.0000, h: 36.0000, r: 11.0000, add: true },
            Op::R { x: 19.0000, y: 8.0000, w: 11.0000, h: 30.0000, r: 5.0000, add: false },
            Op::R { x: 8.0000, y: 22.0000, w: 33.0000, h: 27.0000, r: 5.0000, add: true },
            Op::C { cx: 24.5000, cy: 33.0000, r: 3.2000, add: false },
            Op::R { x: 23.0000, y: 33.0000, w: 3.0000, h: 8.0000, r: 0.0000, add: false },
        ],
        "gear" => vec![
            Op::P { pts: vec![(25.0000, 0.5000), (31.8883, 8.3702), (42.3241, 7.6759), (41.6298, 18.1117), (49.5000, 25.0000), (41.6298, 31.8883), (42.3241, 42.3241), (31.8883, 41.6298), (25.0000, 49.5000), (18.1117, 41.6298), (7.6759, 42.3241), (8.3702, 31.8883), (0.5000, 25.0000), (8.3702, 18.1117), (7.6759, 7.6759), (18.1117, 8.3702)], add: true },
            Op::C { cx: 25.0000, cy: 25.0000, r: 17.0000, add: true },
            Op::C { cx: 25.0000, cy: 25.0000, r: 8.0000, add: false },
        ],
        _ => return None,
    };
    Some(ops)
}

fn inside_poly(pts: &[(f32, f32)], px: f32, py: f32) -> bool {
    let mut inside = false;
    let m = pts.len();
    for i in 0..m {
        let (x1, y1) = pts[i];
        let (x2, y2) = pts[(i + 1) % m];
        if (y1 > py) != (y2 > py) {
            let xint = (x2 - x1) * (py - y1) / (y2 - y1) + x1;
            if px < xint {
                inside = !inside;
            }
        }
    }
    inside
}

/// Coverage mask (size x size) of a glyph, drawn on the 50-unit grid with 4x supersampling.
/// `letter_font` is used for the letters inside the Word, Excel and PowerPoint glyphs; without it the letters are left out.
pub fn glyph_mask(name: &str, size: usize, letter_font: Option<&Font>) -> Option<Mask> {
    let ops = glyph_ops(name)?;
    let n = size * SS;
    let scale = n as f32 / 50.0;
    let mut m = vec![false; n * n];
    for op in ops.iter() {
        let mut shape = vec![false; n * n];
        let add: bool;
        match op {
            Op::R { x, y, w, h, r, add: a } => {
                add = *a;
                for iy in 0..n {
                    let py = (iy as f32 + 0.5) / scale;
                    for ix in 0..n {
                        let px = (ix as f32 + 0.5) / scale;
                        let cx = px.max(x + r).min(x + w - r);
                        let cy = py.max(y + r).min(y + h - r);
                        shape[iy * n + ix] = px >= *x && px <= x + w && py >= *y && py <= y + h
                            && (px - cx) * (px - cx) + (py - cy) * (py - cy) <= r * r + 1e-9;
                    }
                }
            }
            Op::C { cx, cy, r, add: a } => {
                add = *a;
                for iy in 0..n {
                    let py = (iy as f32 + 0.5) / scale;
                    for ix in 0..n {
                        let px = (ix as f32 + 0.5) / scale;
                        shape[iy * n + ix] = (px - cx) * (px - cx) + (py - cy) * (py - cy) <= r * r;
                    }
                }
            }
            Op::E { cx, cy, rx, ry, add: a } => {
                add = *a;
                for iy in 0..n {
                    let py = (iy as f32 + 0.5) / scale;
                    for ix in 0..n {
                        let px = (ix as f32 + 0.5) / scale;
                        let dx = (px - cx) / rx;
                        let dy = (py - cy) / ry;
                        shape[iy * n + ix] = dx * dx + dy * dy <= 1.0;
                    }
                }
            }
            Op::P { pts, add: a } => {
                add = *a;
                for iy in 0..n {
                    let py = (iy as f32 + 0.5) / scale;
                    for ix in 0..n {
                        let px = (ix as f32 + 0.5) / scale;
                        shape[iy * n + ix] = inside_poly(pts, px, py);
                    }
                }
            }
            Op::L { x1, y1, x2, y2, wd, add: a } => {
                add = *a;
                let dx = x2 - x1;
                let dy = y2 - y1;
                let l2 = dx * dx + dy * dy;
                for iy in 0..n {
                    let py = (iy as f32 + 0.5) / scale;
                    for ix in 0..n {
                        let px = (ix as f32 + 0.5) / scale;
                        let t = (((px - x1) * dx + (py - y1) * dy) / l2).max(0.0).min(1.0);
                        let ex = px - (x1 + t * dx);
                        let ey = py - (y1 + t * dy);
                        shape[iy * n + ix] = ex * ex + ey * ey <= (wd / 2.0) * (wd / 2.0);
                    }
                }
            }
            Op::Ch { ch, cx, cy, size: fs, add: a } => {
                add = *a;
                if let Some(font) = letter_font {
                    let px_size = fs * scale;
                    let (mt, bmp) = font.rasterize(*ch, px_size);
                    let x0 = (cx * scale - mt.width as f32 / 2.0).round() as i32;
                    let y0 = (cy * scale - mt.height as f32 / 2.0).round() as i32;
                    for by in 0..mt.height {
                        for bx in 0..mt.width {
                            let gx = x0 + bx as i32;
                            let gy = y0 + by as i32;
                            if gx >= 0 && gy >= 0 && (gx as usize) < n && (gy as usize) < n && bmp[by * mt.width + bx] > 127 {
                                shape[gy as usize * n + gx as usize] = true;
                            }
                        }
                    }
                }
            }
        }
        for i in 0..n * n {
            if shape[i] {
                m[i] = add;
            }
        }
    }
    let mut out = Mask::new(size, size);
    for oy in 0..size {
        for ox in 0..size {
            let mut cnt = 0u32;
            for sy in 0..SS {
                for sx in 0..SS {
                    if m[(oy * SS + sy) * n + ox * SS + sx] {
                        cnt += 1;
                    }
                }
            }
            out.a[oy * size + ox] = cnt as f32 / (SS * SS) as f32;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_glyph_exists_and_has_ink() {
        for name in NAMES.iter() {
            let m = glyph_mask(name, 50, None).expect("glyph exists");
            assert!(m.sum() > 100.0, "glyph {} is empty", name);
        }
    }

    #[test]
    fn defaults_are_glyphs() {
        for b in 0..40 {
            assert!(is_glyph(default_for(b)));
        }
    }

    #[test]
    fn glyph_coverage_matches_the_python_mirror() {
        let s = glyph_mask("gear", 50, None).unwrap().sum();
        assert!((s - 1149.000).abs() < 4.596, "glyph gear: {}", s);
        let s = glyph_mask("lock", 50, None).unwrap().sum();
        assert!((s - 1087.500).abs() < 4.350, "glyph lock: {}", s);
        let s = glyph_mask("cloud", 50, None).unwrap().sum();
        assert!((s - 1113.125).abs() < 4.452, "glyph cloud: {}", s);
        let s = glyph_mask("folder", 50, None).unwrap().sum();
        assert!((s - 1462.000).abs() < 5.848, "glyph folder: {}", s);
        let s = glyph_mask("windows", 50, None).unwrap().sum();
        assert!((s - 1156.312).abs() < 4.625, "glyph windows: {}", s);
        let s = glyph_mask("clipboard", 50, None).unwrap().sum();
        assert!((s - 1630.500).abs() < 6.522, "glyph clipboard: {}", s);
        let s = glyph_mask("calendar", 50, None).unwrap().sum();
        assert!((s - 1126.500).abs() < 4.506, "glyph calendar: {}", s);
        let s = glyph_mask("people", 50, None).unwrap().sum();
        assert!((s - 924.438).abs() < 3.698, "glyph people: {}", s);
        let s = glyph_mask("edge", 50, None).unwrap().sum();
        assert!((s - 1471.938).abs() < 5.888, "glyph edge: {}", s);
        let s = glyph_mask("screen", 50, None).unwrap().sum();
        assert!((s - 633.750).abs() < 2.535, "glyph screen: {}", s);
        let s = glyph_mask("calculator", 50, None).unwrap().sum();
        assert!((s - 992.750).abs() < 3.971, "glyph calculator: {}", s);
        let s = glyph_mask("document", 50, None).unwrap().sum();
        assert!((s - 1373.375).abs() < 5.494, "glyph document: {}", s);
    }

}
