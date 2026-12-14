//! Numbers and pictures for comparing two renders of the same page.

use crate::canvas::Canvas;
use l99_core::layout::{unit_rect, PageSpec};

#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    /// mean absolute channel difference over the whole page
    pub whole: f32,
    /// rows 80 and below
    pub body: f32,
    /// the tile frames without their content area (rim, corners, glass near the edges): independent of fonts and icons
    pub frame: f32,
    /// rows 0..80 (status bar and header: text differs between fonts)
    pub header: f32,
    /// rows 0..27, the status bar
    pub status: f32,
}

fn mad(a: &Canvas, b: &Canvas, x: usize, y: usize) -> f32 {
    let ca = a.get_u8(x, y);
    let cb = b.get_u8(x, y);
    ((ca[0] as i32 - cb[0] as i32).abs() + (ca[1] as i32 - cb[1] as i32).abs() + (ca[2] as i32 - cb[2] as i32).abs()) as f32 / 3.0
}

pub fn metrics(a: &Canvas, b: &Canvas, spec: &PageSpec) -> Metrics {
    let w = a.w.min(b.w);
    let h = a.h.min(b.h);
    let mut frame = vec![false; w * h];
    let rows = if spec.rows == 0 { 4 } else { spec.rows };
    for br in spec.bricks.iter() {
        let r = unit_rect(br.x, br.y, br.w, br.h, rows);
        let mut y = r.y1.max(0);
        while y < r.y2.min(h as i32) {
            let mut x = r.x1.max(0);
            while x < r.x2.min(w as i32) {
                let inner = x >= r.x1 + 8 && x < r.x2 - 8 && y >= r.y1 + 6 && y < r.y2 - 6;
                frame[y as usize * w + x as usize] = !inner;
                x += 1;
            }
            y += 1;
        }
    }
    let (mut s_all, mut s_body, mut s_frame, mut s_head, mut s_stat) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut n_body, mut n_frame, mut n_head, mut n_stat) = (0u64, 0u64, 0u64, 0u64);
    for y in 0..h {
        for x in 0..w {
            let d = mad(a, b, x, y) as f64;
            s_all += d;
            if y < 80 {
                s_head += d;
                n_head += 1;
            } else {
                s_body += d;
                n_body += 1;
            }
            if y < 27 {
                s_stat += d;
                n_stat += 1;
            }
            if frame[y * w + x] {
                s_frame += d;
                n_frame += 1;
            }
        }
    }
    Metrics {
        whole: (s_all / (w * h) as f64) as f32,
        body: (s_body / n_body.max(1) as f64) as f32,
        frame: (s_frame / n_frame.max(1) as f64) as f32,
        header: (s_head / n_head.max(1) as f64) as f32,
        status: (s_stat / n_stat.max(1) as f64) as f32,
    }
}

/// reference | candidate | difference (x3), 10 px grey gaps.
pub fn side_by_side(a: &Canvas, b: &Canvas) -> Canvas {
    let w = a.w.min(b.w);
    let h = a.h.min(b.h);
    let mut out = Canvas::new(w * 3 + 20, h, [60.0, 60.0, 60.0]);
    for y in 0..h {
        for x in 0..w {
            let ca = a.get(x, y);
            let cb = b.get(x, y);
            let o1 = (y * out.w + x) * 3;
            let o2 = (y * out.w + w + 10 + x) * 3;
            let o3 = (y * out.w + 2 * (w + 10) + x) * 3;
            for k in 0..3 {
                out.px[o1 + k] = ca[k];
                out.px[o2 + k] = cb[k];
                out.px[o3 + k] = ((ca[k] - cb[k]).abs() * 3.0).min(255.0);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page22::sample_page22_4x4;

    #[test]
    fn identical_canvases_have_zero_difference() {
        let a = Canvas::new(320, 480, [10.0, 20.0, 30.0]);
        let m = metrics(&a, &a.clone(), &sample_page22_4x4());
        assert_eq!(m.whole, 0.0);
        assert_eq!(m.frame, 0.0);
    }

    #[test]
    fn a_different_canvas_is_measured() {
        let a = Canvas::new(320, 480, [0.0, 0.0, 0.0]);
        let b = Canvas::new(320, 480, [30.0, 30.0, 30.0]);
        let m = metrics(&a, &b, &sample_page22_4x4());
        assert!((m.whole - 30.0).abs() < 1e-3);
        assert!((m.status - 30.0).abs() < 1e-3);
    }
}
