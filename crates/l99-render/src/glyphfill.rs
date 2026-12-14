//! Filling glyph outlines: non-zero winding, 8 sub-scanlines per pixel row, exact horizontal coverage.
//! Pure geometry (no font code), so it is tested in every build.

const SUB: usize = 8;

/// Coverage 0..1 for a w x h pixel area from closed contours given in pixel coordinates (y down).
pub fn fill_contours(contours: &[Vec<(f64, f64)>], w: usize, h: usize) -> Vec<f32> {
    // edges stored as (x0, y0, x1, y1, direction) with y0 < y1
    let mut edges: Vec<(f64, f64, f64, f64, i32)> = Vec::new();
    for c in contours.iter() {
        let n = c.len();
        if n < 2 {
            continue;
        }
        for i in 0..n {
            let (x0, y0) = c[i];
            let (x1, y1) = c[(i + 1) % n];
            if y0 == y1 {
                continue;
            }
            if y0 < y1 {
                edges.push((x0, y0, x1, y1, 1));
            } else {
                edges.push((x1, y1, x0, y0, -1));
            }
        }
    }
    let mut cov = vec![0.0f32; w * h];
    for row in 0..h {
        for sy in 0..SUB {
            let y = row as f64 + (sy as f64 + 0.5) / SUB as f64;
            let mut xs: Vec<(f64, i32)> = Vec::new();
            for e in edges.iter() {
                if y >= e.1 && y < e.3 {
                    xs.push((e.0 + (y - e.1) * (e.2 - e.0) / (e.3 - e.1), e.4));
                }
            }
            if xs.is_empty() {
                continue;
            }
            xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut wind = 0;
            let mut prev = 0.0f64;
            for (x, d) in xs.iter() {
                if wind != 0 {
                    let a = prev.max(0.0);
                    let b = x.min(w as f64);
                    if b > a {
                        let i0 = a.floor() as usize;
                        let i1 = b.ceil() as usize;
                        let mut px = i0;
                        while px < i1.min(w) {
                            let l = a.max(px as f64);
                            let r = b.min(px as f64 + 1.0);
                            if r > l {
                                cov[row * w + px] += ((r - l) / SUB as f64) as f32;
                            }
                            px += 1;
                        }
                    }
                }
                wind += *d;
                prev = *x;
            }
        }
    }
    for v in cov.iter_mut() {
        if *v > 1.0 {
            *v = 1.0;
        }
    }
    cov
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pixel_aligned_square_is_fully_covered() {
        let sq = vec![vec![(2.0, 2.0), (6.0, 2.0), (6.0, 5.0), (2.0, 5.0)]];
        let c = fill_contours(&sq, 8, 8);
        for y in 2..5 {
            for x in 2..6 {
                assert!((c[y * 8 + x] - 1.0).abs() < 1e-5, "pixel {},{}", x, y);
            }
        }
        assert_eq!(c[1 * 8 + 2], 0.0);
        assert_eq!(c[2 * 8 + 6], 0.0);
        let total: f32 = c.iter().sum();
        assert!((total - 12.0).abs() < 1e-4);
    }

    #[test]
    fn half_pixel_edges_give_half_coverage() {
        let sq = vec![vec![(1.5, 1.0), (3.5, 1.0), (3.5, 3.0), (1.5, 3.0)]];
        let c = fill_contours(&sq, 6, 6);
        assert!((c[1 * 6 + 1] - 0.5).abs() < 1e-5);
        assert!((c[1 * 6 + 2] - 1.0).abs() < 1e-5);
        assert!((c[1 * 6 + 3] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn opposite_winding_makes_a_hole() {
        let outer = vec![(0.0, 0.0), (8.0, 0.0), (8.0, 8.0), (0.0, 8.0)];
        let hole = vec![(2.0, 2.0), (2.0, 6.0), (6.0, 6.0), (6.0, 2.0)];
        let c = fill_contours(&[outer, hole], 8, 8);
        assert!((c[1 * 8 + 1] - 1.0).abs() < 1e-5);
        assert!(c[4 * 8 + 4].abs() < 1e-5);
    }

    #[test]
    fn a_triangle_covers_about_its_area() {
        let t = vec![vec![(1.0, 1.0), (9.0, 1.0), (1.0, 9.0)]];
        let c = fill_contours(&t, 10, 10);
        let total: f32 = c.iter().sum();
        assert!((total - 32.0).abs() < 0.7, "area {}", total);
    }
}
