//! Lanczos resize (separable, 8-bit rounding between the two passes) and the extended-box Gaussian blur,
//! both written to give the same numbers as the current renderer's image library.

use std::f64::consts::PI;

fn lanczos(x: f64) -> f64 {
    if x == 0.0 {
        return 1.0;
    }
    if x.abs() >= 3.0 {
        return 0.0;
    }
    let px = PI * x;
    px.sin() / px * (px / 3.0).sin() / (px / 3.0)
}

/// For every output position: first input index and the normalised weights.
fn coeffs(n: usize, out_n: usize) -> Vec<(usize, Vec<f64>)> {
    let scale = n as f64 / out_n as f64;
    let fs = if scale > 1.0 { scale } else { 1.0 };
    let support = 3.0 * fs;
    let mut res: Vec<(usize, Vec<f64>)> = Vec::with_capacity(out_n);
    for i in 0..out_n {
        let center = (i as f64 + 0.5) * scale;
        let lo_f = (center - support + 0.5).floor();
        let lo = if lo_f < 0.0 { 0usize } else { lo_f as usize };
        let hi_f = (center + support + 0.5).floor();
        let mut hi = if hi_f < 0.0 { 0usize } else { hi_f as usize };
        if hi > n {
            hi = n;
        }
        let mut ws: Vec<f64> = Vec::new();
        let mut t = 0.0;
        let mut x = lo;
        while x < hi {
            let w = lanczos((x as f64 - center + 0.5) / fs);
            ws.push(w);
            t += w;
            x += 1;
        }
        if t != 0.0 {
            for w in ws.iter_mut() {
                *w /= t;
            }
        }
        res.push((lo, ws));
    }
    res
}

fn rnd8(v: f64) -> f64 {
    let r = (v + 0.5).floor();
    if r < 0.0 {
        0.0
    } else if r > 255.0 {
        255.0
    } else {
        r
    }
}

/// Resize one 0..255 plane from sw x sh to dw x dh.
pub fn resize_plane(src: &[f64], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f64> {
    let cx = coeffs(sw, dw);
    let mut tmp = vec![0.0f64; dw * sh];
    for y in 0..sh {
        for x in 0..dw {
            let (lo, ws) = &cx[x];
            let lo = *lo;
            let mut acc = 0.0;
            for k in 0..ws.len() {
                acc += src[y * sw + lo + k] * ws[k];
            }
            tmp[y * dw + x] = rnd8(acc);
        }
    }
    let cy = coeffs(sh, dh);
    let mut out = vec![0.0f64; dw * dh];
    for y in 0..dh {
        let (lo, ws) = &cy[y];
        let lo = *lo;
        for x in 0..dw {
            let mut acc = 0.0;
            for k in 0..ws.len() {
                acc += tmp[(lo + k) * dw + x] * ws[k];
            }
            out[y * dw + x] = rnd8(acc);
        }
    }
    out
}

/// Fractional box radius that three passes need to approximate a Gaussian of the given radius.
fn gauss_box_radius(radius: f64) -> f64 {
    let passes = 3.0;
    let sigma2 = radius * radius / passes;
    let l_big = (12.0 * sigma2 + 1.0).sqrt();
    let l = ((l_big - 1.0) / 2.0).floor();
    let mut a = (2.0 * l + 1.0) * (l * (l + 1.0) - 3.0 * sigma2);
    a /= 6.0 * (sigma2 - (l + 1.0) * (l + 1.0));
    l + a
}

/// One extended box blur along a line (edge pixels are repeated).
fn box_line(inp: &[f64], out: &mut [f64], fr: f64) {
    let n = inp.len();
    let r = fr.floor() as usize;
    let f = fr - r as f64;
    let ww = 1.0 / (2.0 * r as f64 + 1.0 + 2.0 * f);
    let pad = r + 1;
    let total = n + 2 * pad;
    let mut prefix = vec![0.0f64; total + 1];
    for p in 0..total {
        let src = if p < pad {
            0
        } else if p >= pad + n {
            n - 1
        } else {
            p - pad
        };
        prefix[p + 1] = prefix[p] + inp[src];
    }
    for i in 0..n {
        let c = i + pad;
        let lo = c - r;
        let hi = c + r;
        let s = prefix[hi + 1] - prefix[lo];
        let e1 = prefix[c - r] - prefix[c - r - 1];
        let e2 = prefix[c + r + 2] - prefix[c + r + 1];
        out[i] = (s + (e1 + e2) * f) * ww;
    }
}

/// Gaussian blur of a w x h plane (three extended box passes in both directions).
pub fn gaussian_blur(src: &[f64], w: usize, h: usize, radius: f64) -> Vec<f64> {
    let fr = gauss_box_radius(radius);
    let mut cur = src.to_vec();
    let mut line_in = vec![0.0f64; w.max(h)];
    let mut line_out = vec![0.0f64; w.max(h)];
    for _ in 0..3 {
        for y in 0..h {
            for x in 0..w {
                line_in[x] = cur[y * w + x];
            }
            box_line(&line_in[..w], &mut line_out[..w], fr);
            for x in 0..w {
                cur[y * w + x] = line_out[x];
            }
        }
        for x in 0..w {
            for y in 0..h {
                line_in[y] = cur[y * w + x];
            }
            box_line(&line_in[..h], &mut line_out[..h], fr);
            for y in 0..h {
                cur[y * w + x] = line_out[y];
            }
        }
    }
    cur
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaussian_blur_matches_the_image_library() {
        let (w, h) = (20usize, 16usize);
        let mut src = vec![0.0f64; w * h];
        for y in 0..h {
            for x in 0..w {
                src[y * w + x] = if x >= 4 && x < 14 && y >= 3 && y < 10 { 200.0 } else { 0.0 };
            }
        }
        for x in 0..w {
            src[x] = 255.0;
        }
        let out = gaussian_blur(&src, w, h, 2.0);
        // (x, y, value) from the image library's GaussianBlur(2.0)
        let expect: [(usize, usize, i32); 12] = [(0, 0, 112), (5, 0, 131), (10, 2, 133), (4, 3, 97), (8, 5, 177), (13, 9, 71), (14, 10, 33), (16, 12, 2), (19, 15, 0), (2, 8, 36), (9, 12, 21), (12, 4, 127)];
        for (x, y, e) in expect.iter() {
            let got = (out[y * w + x] + 0.5).floor() as i32;
            assert!((got - e).abs() <= 1, "blur at {},{}: got {} expected {}", x, y, got, e);
        }
    }

    fn pattern(w: usize, h: usize) -> Vec<f64> {
        let mut v = vec![0.0f64; w * h];
        for y in 0..h {
            for x in 0..w {
                v[y * w + x] = ((x * 17 + y * 29) % 256) as f64;
            }
        }
        v
    }

    #[test]
    fn lanczos_matches_the_image_library_four_to_one() {
        let out = resize_plane(&pattern(16, 16), 16, 16, 4, 4);
        let expect: [i32; 16] = [70, 158, 168, 100, 182, 129, 77, 130, 84, 106, 178, 146, 158, 176, 83, 91];
        for i in 0..16 {
            assert!((out[i] as i32 - expect[i]).abs() <= 1, "pixel {}: got {} expected {}", i, out[i], expect[i]);
        }
    }

    #[test]
    fn lanczos_matches_the_image_library_uneven() {
        let out = resize_plane(&pattern(20, 12), 20, 12, 5, 7);
        let expect: [i32; 35] = [37, 98, 190, 179, 52, 83, 158, 193, 53, 93, 133, 220, 85, 66, 155, 206, 128, 48, 137, 208, 189, 48, 108, 198, 166, 49, 88, 182, 180, 38, 73, 147, 215, 84, 80];
        for i in 0..35 {
            assert!((out[i] as i32 - expect[i]).abs() <= 1, "pixel {}: got {} expected {}", i, out[i], expect[i]);
        }
    }

    #[test]
    fn blur_of_a_flat_plane_stays_flat() {
        let src = vec![100.0f64; 30 * 20];
        let out = gaussian_blur(&src, 30, 20, 3.0);
        assert!((out[5 * 30 + 7] - 100.0).abs() < 1e-6);
        assert!((out[0] - 100.0).abs() < 1e-6);
    }
}
