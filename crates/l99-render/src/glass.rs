//! The glass overlay of the current renderer (`render_glass`): inner shadow, curved top gloss, diagonal streak,
//! rim light along the cut outline and a bottom bounce, drawn 4x supersampled and shrunk with the Lanczos filter.
//! Like the current renderer it is composited over the whole tile rectangle, so a little grey shows at the corners
//! that the rounded tile does not cover (see `RenderOptions::clip_glass`).

use crate::canvas::{clip255, rnd, Layer};
use crate::raster::{or_into, p_ellipse, p_poly, p_wide_line, Plane};
use crate::resample::gaussian_blur;

const SS: usize = 4;

fn mul255(a: f64, b: f64) -> f64 {
    (a * b / 255.0 + 0.5).floor()
}

/// alpha_composite a constant-colour layer given by its alpha plane onto a supersampled layer.
fn composite_alpha(out: &mut Layer, alpha: &[f64], color: [f32; 3]) {
    for i in 0..out.w * out.h {
        let a = alpha[i];
        if a > 0.0 {
            let x = i % out.w;
            let y = i / out.w;
            out.over_px(x, y, color, a as f32);
        }
    }
}

fn plane_values(p: &Plane, v: f64) -> Vec<f64> {
    p.iter().map(|&b| if b { v } else { 0.0 }).collect()
}

/// Glass overlay for a w x h tile.
pub fn render_glass(w: usize, h: usize) -> Layer {
    let ww = w * SS;
    let hh = h * SS;
    let n = ww * hh;
    let cut = ww.min(hh) / 6;
    let (wf, hf) = (ww as f64, hh as f64);
    let poly: [(f64, f64); 6] = [
        (cut as f64, 0.0),
        (wf - 1.0, 0.0),
        (wf - 1.0, hf - 1.0 - cut as f64),
        (wf - 1.0 - cut as f64, hf - 1.0),
        (0.0, hf - 1.0),
        (0.0, cut as f64),
    ];
    let shape = plane_values(&p_poly(ww, hh, &poly), 255.0);
    let mut out = Layer::new(ww, hh);

    // inner shadow: the shape shifted down (wrapping around) and blurred, subtracted from the shape
    let mut off = vec![0.0f64; n];
    for y in 0..hh {
        let ny = (y + SS * 3) % hh;
        for x in 0..ww {
            off[ny * ww + x] = shape[y * ww + x];
        }
    }
    let bl = gaussian_blur(&off, ww, hh, (SS * 3) as f64);
    let mut inner = vec![0.0f64; n];
    for i in 0..n {
        inner[i] = (clip255(shape[i] - clip255(rnd(bl[i]))) * 0.45).floor();
    }
    composite_alpha(&mut out, &inner, [0.0, 0.0, 0.0]);

    // top gloss: a big ellipse fading downwards, limited to the shape
    let g = p_ellipse(ww, hh, -wf * 0.35, -hf * 0.95, wf * 1.35, hf * 0.42);
    let mut gloss = vec![0.0f64; n];
    for y in 0..hh {
        let v = clip255(rnd((y as f64 + 0.5) * 256.0 / hf - 0.5));
        let gr = (150.0 - v * 1.1).max(0.0).floor();
        for x in 0..ww {
            let i = y * ww + x;
            let gv = if g[i] { 255.0 } else { 0.0 };
            gloss[i] = mul255(mul255(gv, gr), shape[i]);
        }
    }
    composite_alpha(&mut out, &gloss, [255.0, 255.0, 255.0]);

    // diagonal streak
    let st = p_poly(ww, hh, &[(wf * 0.62, 0.0), (wf * 0.78, 0.0), (wf * 0.30, hf), (wf * 0.14, hf)]);
    let mut streak = vec![0.0f64; n];
    for i in 0..n {
        streak[i] = mul255(if st[i] { 28.0 } else { 0.0 }, shape[i]);
    }
    composite_alpha(&mut out, &streak, [255.0, 255.0, 255.0]);

    // rim light along the outline (not limited to the shape), blurred
    let mut rim: Plane = vec![false; n];
    let mut closed: Vec<(f64, f64)> = poly.to_vec();
    closed.push(poly[0]);
    let mut i = 0;
    while i + 1 < closed.len() {
        or_into(&mut rim, &p_wide_line(ww, hh, closed[i].0, closed[i].1, closed[i + 1].0, closed[i + 1].1, (SS * 2) as i32));
        i += 1;
    }
    let rb = gaussian_blur(&plane_values(&rim, 150.0), ww, hh, SS as f64 * 0.6);
    let mut rim_a = vec![0.0f64; n];
    for i in 0..n {
        rim_a[i] = clip255(rnd(rb[i]));
    }
    composite_alpha(&mut out, &rim_a, [255.0, 255.0, 255.0]);

    // bottom bounce
    let bo = p_ellipse(ww, hh, wf * 0.1, hf * 0.82, wf * 0.9, hf * 1.12);
    let bb = gaussian_blur(&plane_values(&bo, 60.0), ww, hh, (SS * 4) as f64);
    let mut bounce = vec![0.0f64; n];
    for i in 0..n {
        bounce[i] = mul255(clip255(rnd(bb[i])), shape[i]);
    }
    composite_alpha(&mut out, &bounce, [255.0, 255.0, 255.0]);

    // shrink on premultiplied colours
    out.resized(w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_matches_the_current_renderer() {
        let (w, h) = (74usize, 94usize);
        let g = render_glass(w, h);
        assert_eq!((g.w, g.h), (w, h));
        // (x, y, alpha, red channel when composited over the panel colour 13,18,32) from the current renderer
        let golden: [(usize, usize, i32, i32); 192] = [(2, 2, 0, 13), (8, 2, 62, 72), (14, 2, 145, 148), (20, 2, 143, 149), (26, 2, 143, 149), (32, 2, 143, 149), (38, 2, 143, 149), (44, 2, 145, 151), (50, 2, 155, 160), (56, 2, 153, 158), (62, 2, 153, 148), (68, 2, 169, 147), (2, 8, 62, 72), (8, 8, 143, 130), (14, 8, 126, 131), (20, 8, 124, 131), (26, 8, 124, 131), (32, 8, 124, 131), (38, 8, 124, 131), (44, 8, 138, 144), (50, 8, 138, 144), (56, 8, 124, 131), (62, 8, 125, 132), (68, 8, 126, 131), (2, 14, 126, 112), (8, 14, 109, 114), (14, 14, 107, 115), (20, 14, 107, 115), (26, 14, 107, 115), (32, 14, 107, 115), (38, 14, 107, 115), (44, 14, 123, 130), (50, 14, 123, 130), (56, 14, 107, 115), (62, 14, 107, 115), (68, 14, 107, 115), (2, 20, 88, 97), (8, 20, 89, 97), (14, 20, 89, 97), (20, 20, 89, 97), (26, 20, 89, 97), (32, 20, 89, 97), (38, 20, 105, 113), (44, 20, 107, 115), (50, 20, 90, 98), (56, 20, 89, 97), (62, 20, 89, 97), (68, 20, 89, 97), (2, 26, 69, 78), (8, 26, 70, 79), (14, 26, 70, 79), (20, 26, 70, 79), (26, 26, 70, 79), (32, 26, 70, 79), (38, 26, 90, 98), (44, 26, 90, 98), (50, 26, 70, 79), (56, 26, 70, 79), (62, 26, 70, 79), (68, 26, 70, 79), (2, 32, 0, 13), (8, 32, 21, 33), (14, 32, 53, 63), (20, 32, 53, 63), (26, 32, 53, 63), (32, 32, 51, 61), (38, 32, 75, 84), (44, 32, 77, 86), (50, 32, 53, 63), (56, 32, 53, 63), (62, 32, 54, 64), (68, 32, 0, 13), (2, 38, 0, 13), (8, 38, 0, 13), (14, 38, 0, 13), (20, 38, 0, 13), (26, 38, 21, 33), (32, 38, 61, 71), (38, 38, 61, 71), (44, 38, 32, 43), (50, 38, 3, 16), (56, 38, 1, 14), (62, 38, 0, 13), (68, 38, 0, 13), (2, 44, 0, 13), (8, 44, 0, 13), (14, 44, 0, 13), (20, 44, 0, 13), (26, 44, 0, 13), (32, 44, 28, 40), (38, 44, 28, 40), (44, 44, 0, 13), (50, 44, 0, 13), (56, 44, 0, 13), (62, 44, 0, 13), (68, 44, 0, 13), (2, 50, 0, 13), (8, 50, 0, 13), (14, 50, 0, 13), (20, 50, 0, 13), (26, 50, 8, 21), (32, 50, 28, 40), (38, 50, 20, 32), (44, 50, 0, 13), (50, 50, 0, 13), (56, 50, 0, 13), (62, 50, 0, 13), (68, 50, 0, 13), (2, 56, 0, 13), (8, 56, 0, 13), (14, 56, 0, 13), (20, 56, 0, 13), (26, 56, 28, 40), (32, 56, 28, 40), (38, 56, 0, 13), (44, 56, 0, 13), (50, 56, 0, 13), (56, 56, 0, 13), (62, 56, 0, 13), (68, 56, 0, 13), (2, 62, 0, 13), (8, 62, 0, 13), (14, 62, 0, 13), (20, 62, 0, 13), (26, 62, 28, 40), (32, 62, 28, 40), (38, 62, 0, 13), (44, 62, 0, 13), (50, 62, 0, 13), (56, 62, 0, 13), (62, 62, 0, 13), (68, 62, 0, 13), (2, 68, 0, 13), (8, 68, 0, 13), (14, 68, 0, 13), (20, 68, 27, 39), (26, 68, 28, 40), (32, 68, 2, 15), (38, 68, 1, 14), (44, 68, 0, 13), (50, 68, 0, 13), (56, 68, 0, 13), (62, 68, 0, 13), (68, 68, 0, 13), (2, 74, 0, 13), (8, 74, 0, 13), (14, 74, 3, 16), (20, 74, 34, 45), (26, 74, 39, 50), (32, 74, 15, 27), (38, 74, 16, 28), (44, 74, 14, 26), (50, 74, 9, 22), (56, 74, 4, 17), (62, 74, 1, 14), (68, 74, 0, 13), (2, 80, 0, 13), (8, 80, 7, 20), (14, 80, 19, 31), (20, 80, 59, 69), (26, 80, 68, 78), (32, 80, 47, 58), (38, 80, 48, 59), (44, 80, 45, 56), (50, 80, 40, 51), (56, 80, 29, 41), (62, 80, 13, 25), (68, 80, 3, 16), (2, 86, 2, 15), (8, 86, 23, 35), (14, 86, 71, 80), (20, 86, 79, 88), (26, 86, 58, 68), (32, 86, 60, 70), (38, 86, 60, 70), (44, 86, 59, 69), (50, 86, 58, 68), (56, 86, 54, 64), (62, 86, 38, 48), (68, 86, 142, 137), (2, 92, 58, 68), (8, 92, 81, 90), (14, 92, 116, 123), (20, 92, 118, 125), (26, 92, 101, 109), (32, 92, 101, 109), (38, 92, 101, 109), (44, 92, 101, 109), (50, 92, 101, 109), (56, 92, 101, 109), (62, 92, 154, 154), (68, 92, 0, 13)];
        let panel = 13.0f64;
        let mut bad = 0;
        for (x, y, a, c) in golden.iter() {
            let i = y * w + x;
            let ga = g.a[i] as f64;
            let gc = ga / 255.0 * g.rgb[i * 3] as f64 + (1.0 - ga / 255.0) * panel;
            if (ga - *a as f64).abs() > 28.0 || (gc - *c as f64).abs() > 28.0 {
                bad += 1;
            }
        }
        assert!(bad <= 3, "{} sample points differ from the current renderer by more than the tolerance", bad);
        let total: f64 = g.a.iter().map(|v| *v as f64).sum();
        assert!((total - 364302.0).abs() <= 364302.0 * 0.01, "total alpha {} expected about {}", total, 364302);
    }
}
