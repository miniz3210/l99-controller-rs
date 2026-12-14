//! Tile bodies. The rounded rectangle of the current renderer is reproduced from corner tables that were read from
//! the image library's own output (0 = outside, 1 = outline, 2 = fill), so every pixel agrees for any tile size.

use crate::canvas::{Canvas, Layer, Rgb};
use l99_core::skin::SkinMode;

const T_8_2: [[u8; 9]; 9] = [
    [0, 0, 0, 0, 0, 0, 1, 1, 1],
    [0, 0, 0, 0, 1, 1, 1, 1, 1],
    [0, 0, 0, 1, 1, 1, 2, 2, 2],
    [0, 0, 1, 1, 2, 2, 2, 2, 2],
    [0, 1, 1, 2, 2, 2, 2, 2, 2],
    [0, 1, 1, 2, 2, 2, 2, 2, 2],
    [1, 1, 2, 2, 2, 2, 2, 2, 2],
    [1, 1, 2, 2, 2, 2, 2, 2, 2],
    [1, 1, 2, 2, 2, 2, 2, 2, 2],
];

const T_3_2: [[u8; 4]; 4] = [
    [0, 0, 1, 1],
    [0, 1, 1, 1],
    [1, 1, 2, 2],
    [1, 1, 2, 2],
];

const T_3_1: [[u8; 4]; 4] = [
    [0, 0, 1, 1],
    [0, 1, 2, 2],
    [1, 2, 2, 2],
    [1, 2, 2, 2],
];

const T_2_1: [[u8; 3]; 3] = [
    [0, 1, 1],
    [1, 2, 2],
    [1, 2, 2],
];

/// Class of the pixel (x, y) of a w x h rounded rectangle with corner radius `r` and outline width `wd`.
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

fn corner(r: usize, wd: usize, row: usize, col: usize) -> u8 {
    match (r, wd) {
        (8, 2) => T_8_2[row][col],
        (3, 2) => T_3_2[row][col],
        (3, 1) => T_3_1[row][col],
        (2, 1) => T_2_1[row][col],
        _ => {
            // unknown pair: plain square corner
            if row < wd || col < wd {
                1
            } else {
                2
            }
        }
    }
}

/// Corner radius and outline width of a tile in the given skin mode (flat tiles are squarer).
pub fn tile_style(mode: SkinMode) -> (usize, usize) {
    match mode {
        SkinMode::Flat => (3, 2),
        _ => (8, 2),
    }
}

/// A tile as an RGBA layer: panel fill, rim outline, transparent outside the rounded corners.
pub fn tile_layer(w: usize, h: usize, mode: SkinMode, panel: Rgb, rim: Rgb) -> Layer {
    let (r, wd) = tile_style(mode);
    let mut l = Layer::new(w, h);
    if w < 2 * r + 2 || h < 2 * r + 2 {
        for y in 0..h {
            for x in 0..w {
                l.set_px(x, y, panel, 255.0);
            }
        }
        return l;
    }
    for y in 0..h {
        for x in 0..w {
            let c = class_at(x, y, w, h, r, wd);
            if c == 1 {
                l.set_px(x, y, rim, 255.0);
            } else if c == 2 {
                l.set_px(x, y, panel, 255.0);
            }
        }
    }
    l
}

/// Rounded outline only (no fill) on the canvas: inclusive rectangle x0..=x1, y0..=y1.
pub fn outline_rrect(cv: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, r: usize, wd: usize, color: Rgb) {
    let w = (x1 - x0 + 1) as usize;
    let h = (y1 - y0 + 1) as usize;
    if w < 2 * r + 2 || h < 2 * r + 2 {
        return;
    }
    for y in 0..h {
        for x in 0..w {
            if class_at(x, y, w, h, r, wd) == 1 {
                let px = x0 + x as i32;
                let py = y0 + y as i32;
                cv.fill_rect_incl(px, py, px, py, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neon_tile_matches_the_current_renderer() {
        let (w, h) = (74usize, 94usize);
        let skin = l99_core::skin::by_name("Night Circuit").unwrap();
        let l = tile_layer(w, h, skin.mode, skin.panel, skin.rim);
        let mut rim = 0;
        let mut pan = 0;
        let mut transparent = 0;
        for i in 0..w * h {
            let c = [l.rgb[i * 3], l.rgb[i * 3 + 1], l.rgb[i * 3 + 2]];
            if l.a[i] == 0.0 {
                transparent += 1;
            } else if c == skin.rim {
                rim += 1;
            } else if c == skin.panel {
                pan += 1;
            }
        }
        assert_eq!((rim, pan, transparent), (620, 6268, 68));
        // (x, y, alpha) read from the current renderer's own tile
        let alpha: [(usize, usize, i32); 37] = [(0, 0, 0), (1, 1, 0), (3, 0, 0), (5, 0, 0), (6, 0, 255), (7, 0, 255), (8, 0, 255), (0, 5, 0), (0, 8, 255), (1, 3, 0), (2, 2, 0), (2, 4, 255), (3, 3, 255), (4, 4, 255), (8, 8, 255), (9, 9, 255), (37, 0, 255), (37, 1, 255), (37, 2, 255), (37, 3, 255), (0, 47, 255), (1, 47, 255), (2, 47, 255), (3, 47, 255), (73, 93, 0), (72, 93, 0), (70, 93, 0), (66, 93, 255), (73, 86, 255), (72, 90, 0), (0, 93, 0), (1, 93, 0), (73, 0, 0), (72, 0, 0), (71, 1, 0), (40, 40, 255), (10, 60, 255)];
        for (x, y, a) in alpha.iter() {
            assert_eq!(l.a[y * w + x] as i32, *a, "alpha at {},{}", x, y);
        }
        let colours: [(usize, usize, [i32; 3]); 5] = [(6, 0, [45, 226, 230]), (7, 0, [45, 226, 230]), (8, 0, [45, 226, 230]), (0, 8, [45, 226, 230]), (2, 4, [45, 226, 230])];
        for (x, y, c) in colours.iter() {
            let i = y * w + x;
            assert_eq!([l.rgb[i * 3] as i32, l.rgb[i * 3 + 1] as i32, l.rgb[i * 3 + 2] as i32], *c, "colour at {},{}", x, y);
        }
    }

    #[test]
    fn flat_tile_matches_the_current_renderer() {
        let (w, h) = (74usize, 94usize);
        let skin = l99_core::skin::by_name("Factory").unwrap();
        let l = tile_layer(w, h, skin.mode, skin.panel, skin.rim);
        let mut rim = 0;
        let mut pan = 0;
        let mut transparent = 0;
        for i in 0..w * h {
            let c = [l.rgb[i * 3], l.rgb[i * 3 + 1], l.rgb[i * 3 + 2]];
            if l.a[i] == 0.0 {
                transparent += 1;
            } else if c == skin.rim {
                rim += 1;
            } else if c == skin.panel {
                pan += 1;
            }
        }
        assert_eq!((rim, pan, transparent), (644, 6300, 12));
        // (x, y, alpha) read from the current renderer's own tile
        let alpha: [(usize, usize, i32); 37] = [(0, 0, 0), (1, 1, 255), (3, 0, 255), (5, 0, 255), (6, 0, 255), (7, 0, 255), (8, 0, 255), (0, 5, 255), (0, 8, 255), (1, 3, 255), (2, 2, 255), (2, 4, 255), (3, 3, 255), (4, 4, 255), (8, 8, 255), (9, 9, 255), (37, 0, 255), (37, 1, 255), (37, 2, 255), (37, 3, 255), (0, 47, 255), (1, 47, 255), (2, 47, 255), (3, 47, 255), (73, 93, 0), (72, 93, 0), (70, 93, 255), (66, 93, 255), (73, 86, 255), (72, 90, 255), (0, 93, 0), (1, 93, 0), (73, 0, 0), (72, 0, 0), (71, 1, 255), (40, 40, 255), (10, 60, 255)];
        for (x, y, a) in alpha.iter() {
            assert_eq!(l.a[y * w + x] as i32, *a, "alpha at {},{}", x, y);
        }
        let colours: [(usize, usize, [i32; 3]); 11] = [(1, 1, [89, 168, 255]), (3, 0, [89, 168, 255]), (5, 0, [89, 168, 255]), (6, 0, [89, 168, 255]), (7, 0, [89, 168, 255]), (8, 0, [89, 168, 255]), (0, 5, [89, 168, 255]), (0, 8, [89, 168, 255]), (1, 3, [89, 168, 255]), (2, 2, [19, 35, 58]), (2, 4, [19, 35, 58])];
        for (x, y, c) in colours.iter() {
            let i = y * w + x;
            assert_eq!([l.rgb[i * 3] as i32, l.rgb[i * 3 + 1] as i32, l.rgb[i * 3 + 2] as i32], *c, "colour at {},{}", x, y);
        }
    }

    #[test]
    fn neon_big_tile_matches_the_current_renderer() {
        let (w, h) = (101usize, 127usize);
        let skin = l99_core::skin::by_name("Preset 3").unwrap();
        let l = tile_layer(w, h, skin.mode, skin.panel, skin.rim);
        let mut rim = 0;
        let mut pan = 0;
        let mut transparent = 0;
        for i in 0..w * h {
            let c = [l.rgb[i * 3], l.rgb[i * 3 + 1], l.rgb[i * 3 + 2]];
            if l.a[i] == 0.0 {
                transparent += 1;
            } else if c == skin.rim {
                rim += 1;
            } else if c == skin.panel {
                pan += 1;
            }
        }
        assert_eq!((rim, pan, transparent), (860, 11899, 68));
        // (x, y, alpha) read from the current renderer's own tile
        let alpha: [(usize, usize, i32); 37] = [(0, 0, 0), (1, 1, 0), (3, 0, 0), (5, 0, 0), (6, 0, 255), (7, 0, 255), (8, 0, 255), (0, 5, 0), (0, 8, 255), (1, 3, 0), (2, 2, 0), (2, 4, 255), (3, 3, 255), (4, 4, 255), (8, 8, 255), (9, 9, 255), (37, 0, 255), (37, 1, 255), (37, 2, 255), (37, 3, 255), (0, 47, 255), (1, 47, 255), (2, 47, 255), (3, 47, 255), (73, 93, 255), (72, 93, 255), (70, 93, 255), (66, 93, 255), (73, 86, 255), (72, 90, 255), (0, 93, 255), (1, 93, 255), (73, 0, 255), (72, 0, 255), (71, 1, 255), (40, 40, 255), (10, 60, 255)];
        for (x, y, a) in alpha.iter() {
            assert_eq!(l.a[y * w + x] as i32, *a, "alpha at {},{}", x, y);
        }
        let colours: [(usize, usize, [i32; 3]); 5] = [(6, 0, [57, 255, 136]), (7, 0, [57, 255, 136]), (8, 0, [57, 255, 136]), (0, 8, [57, 255, 136]), (2, 4, [57, 255, 136])];
        for (x, y, c) in colours.iter() {
            let i = y * w + x;
            assert_eq!([l.rgb[i * 3] as i32, l.rgb[i * 3 + 1] as i32, l.rgb[i * 3 + 2] as i32], *c, "colour at {},{}", x, y);
        }
    }
}
