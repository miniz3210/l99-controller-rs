//! Skin Pack v2, round 8: drawn gauge pictures. A skin may carry `gauge.cpu_art` and `gauge.gpu_art`, a list of simple shapes (rings, arcs, dots, tick marks, soft
//! glows, lines, rectangles, polygons). This module draws such a list into the square CPU or GPU panel of the Real-Time Data page, behind the number that the keyboard
//! writes. The picture is still: nothing in it follows a value. Nothing is drawn inside a radius of 28 pixels around the gauge centre (the number lives there) or outside
//! the 120 x 120 pixels inside the tile outline. A skin without a drawn picture goes through `tilestyle::static_gauge_frame` exactly as before.

use crate::canvas::{Canvas, Rgb};
use l99_core::skin::{ArtColour, GaugeShape, GaugeStyle, SkinParams};

/// Vertical centre of the CPU and GPU gauges on the 320 x 480 screen.
const CENTRE_Y: f64 = 354.0;
/// Nothing is drawn closer than this to the centre: the firmware writes the number there.
const FREE_RADIUS: f64 = 28.0;

/// The picture style of one gauge: a drawn picture counts as `Hud` (a style that is not the value ring), so the pages draw the frame instead of the ring.
pub fn gauge_style(sk: &SkinParams, cx: i32) -> GaugeStyle {
    let (style, art) = if cx < 160 { (sk.gauge.cpu, sk.gauge.cpu_art) } else { (sk.gauge.gpu, sk.gauge.gpu_art) };
    if art.is_some() {
        GaugeStyle::Hud
    } else {
        style
    }
}

/// Draws the frame of one gauge: the drawn picture of the skin if it has one, otherwise the fixed style.
pub fn draw_gauge_frame(cv: &mut Canvas, cx: i32, style: GaugeStyle, sk: &SkinParams) {
    let art = if cx < 160 { sk.gauge.cpu_art } else { sk.gauge.gpu_art };
    match art {
        Some(list) => draw_art(cv, cx, list, sk),
        None => crate::tilestyle::static_gauge_frame(cv, cx, style, sk),
    }
}

fn mixc(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn resolve(c: ArtColour, sk: &SkinParams) -> Rgb {
    match c {
        ArtColour::Accent => sk.accent,
        ArtColour::Secondary => sk.secondary,
        ArtColour::Rim => sk.rim,
        ArtColour::Text => sk.text,
        ArtColour::Sub => sk.sub,
        ArtColour::Panel => sk.panel,
        ArtColour::Bg => sk.bg,
        ArtColour::Dim => mixc(sk.panel, sk.accent, 0.40),
        ArtColour::Mid => mixc(sk.panel, sk.accent, 0.70),
        ArtColour::Bright => mixc(sk.accent, sk.text, 0.50),
        ArtColour::Hex(r, g, b) => [r as f32, g as f32, b as f32],
    }
}

fn shape_colour(s: &GaugeShape) -> ArtColour {
    match *s {
        GaugeShape::Ring { c, .. } => c,
        GaugeShape::Dots { c, .. } => c,
        GaugeShape::Dot { c, .. } => c,
        GaugeShape::Ticks { c, .. } => c,
        GaugeShape::Glow { c, .. } => c,
        GaugeShape::Line { c, .. } => c,
        GaugeShape::Rect { c, .. } => c,
        GaugeShape::Polygon { c, .. } => c,
    }
}

/// tenths to pixels or degrees
fn t(v: i32) -> f64 {
    v as f64 / 10.0
}

fn norm(a: f64) -> f64 {
    let m = a % 360.0;
    if m < 0.0 {
        m + 360.0
    } else {
        m
    }
}

/// True when the direction (dx, dy) lies on the arc that starts at `from` and runs clockwise to `to` (degrees).
fn in_span(dx: f64, dy: f64, from: f64, to: f64) -> bool {
    if (to - from).abs() >= 360.0 {
        return true;
    }
    let a = norm(dy.atan2(dx).to_degrees());
    norm(a - norm(from)) <= norm(to - from)
}

/// Distance from the point (px, py) to the segment (x1, y1) - (x2, y2).
fn seg_dist(px: f64, py: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let vx = x2 - x1;
    let vy = y2 - y1;
    let l2 = vx * vx + vy * vy;
    let k = if l2 <= 0.0 { 0.0 } else { (((px - x1) * vx + (py - y1) * vy) / l2).max(0.0).min(1.0) };
    let qx = x1 + k * vx;
    let qy = y1 + k * vy;
    ((px - qx) * (px - qx) + (py - qy) * (py - qy)).sqrt()
}

/// How much of the pixel centre (dx, dy) (pixels from the gauge centre) the shape covers: 0 or 1, or a soft value for a glow.
fn coverage(s: &GaugeShape, dx: f64, dy: f64) -> f32 {
    let dist = (dx * dx + dy * dy).sqrt();
    match *s {
        GaugeShape::Ring { r, w, from, to, full, .. } => {
            if (dist - t(r)).abs() * 2.0 > t(w) {
                return 0.0;
            }
            if !full && !in_span(dx, dy, t(from), t(to)) {
                return 0.0;
            }
            1.0
        }
        GaugeShape::Dots { r, count, size, start, .. } => {
            let step = 360.0 / count as f64;
            let a = norm(dy.atan2(dx).to_degrees() - t(start));
            let k = (a / step).round();
            let ang = (t(start) + k * step).to_radians();
            let ex = t(r) * ang.cos() - dx;
            let ey = t(r) * ang.sin() - dy;
            if ex * ex + ey * ey <= t(size) * t(size) {
                1.0
            } else {
                0.0
            }
        }
        GaugeShape::Dot { r, angle, size, .. } => {
            let ang = t(angle).to_radians();
            let ex = t(r) * ang.cos() - dx;
            let ey = t(r) * ang.sin() - dy;
            if ex * ex + ey * ey <= t(size) * t(size) {
                1.0
            } else {
                0.0
            }
        }
        GaugeShape::Ticks { r0, r1, count, w, from, to, full, .. } => {
            let whole = full || (t(to) - t(from)).abs() >= 360.0;
            let n = count;
            let (first, len) = if whole { (0.0, 360.0) } else { (t(from), norm(t(to) - t(from))) };
            let step = if whole { 360.0 / n as f64 } else { len / (n - 1) as f64 };
            let rel = norm(dy.atan2(dx).to_degrees() - norm(first));
            let mut k = if step > 0.0 { (rel / step).round() } else { 0.0 };
            if whole {
                if k >= (n as f64) {
                    k = 0.0;
                }
            } else if k > ((n - 1) as f64) {
                k = (n - 1) as f64;
            }
            let ang = (first + k * step).to_radians();
            let (c, s2) = (ang.cos(), ang.sin());
            let d = seg_dist(dx, dy, t(r0) * c, t(r0) * s2, t(r1) * c, t(r1) * s2);
            if d * 2.0 <= t(w) {
                1.0
            } else {
                0.0
            }
        }
        GaugeShape::Glow { r, w, spread, strength, .. } => {
            let d = ((dist - t(r)).abs() - t(w) / 2.0).max(0.0);
            if d >= t(spread) {
                return 0.0;
            }
            let k = 1.0 - d / t(spread);
            (k * k * t(strength) / 100.0) as f32
        }
        GaugeShape::Line { x1, y1, x2, y2, w, .. } => {
            if seg_dist(dx, dy, t(x1), t(y1), t(x2), t(y2)) * 2.0 <= t(w) {
                1.0
            } else {
                0.0
            }
        }
        GaugeShape::Rect { x, y, w, h, radius, fill, line, .. } => {
            let hx = t(w) / 2.0;
            let hy = t(h) / 2.0;
            let rad = t(radius).min(hx).min(hy);
            let qx = (dx - (t(x) + hx)).abs() - (hx - rad);
            let qy = (dy - (t(y) + hy)).abs() - (hy - rad);
            let d = (qx.max(0.0) * qx.max(0.0) + qy.max(0.0) * qy.max(0.0)).sqrt() + qx.max(qy).min(0.0) - rad;
            if d > 0.0 {
                return 0.0;
            }
            if fill || d >= -t(line) {
                1.0
            } else {
                0.0
            }
        }
        GaugeShape::Polygon { pts, n, fill, line, .. } => {
            if fill {
                let mut inside = false;
                let mut j = n - 1;
                for i in 0..n {
                    let (xi, yi) = (t(pts[i].0), t(pts[i].1));
                    let (xj, yj) = (t(pts[j].0), t(pts[j].1));
                    if (yi > dy) != (yj > dy) && dx < (xj - xi) * (dy - yi) / (yj - yi) + xi {
                        inside = !inside;
                    }
                    j = i;
                }
                if inside {
                    return 1.0;
                }
            }
            let mut best = f64::MAX;
            for i in 0..n {
                let k = (i + 1) % n;
                let d = seg_dist(dx, dy, t(pts[i].0), t(pts[i].1), t(pts[k].0), t(pts[k].1));
                if d < best {
                    best = d;
                }
            }
            if !fill && best * 2.0 <= t(line) {
                1.0
            } else {
                0.0
            }
        }
    }
}

fn put(cv: &mut Canvas, x: i32, y: i32, col: Rgb, a: f32) {
    if a >= 0.999 {
        cv.fill_rect_incl(x, y, x, y, col);
        return;
    }
    let b = cv.get_u8(x as usize, y as usize);
    let base: Rgb = [b[0] as f32, b[1] as f32, b[2] as f32];
    cv.fill_rect_incl(x, y, x, y, mixc(base, col, a));
}

/// Draws a list of shapes into the 120 x 120 pixels inside the panel of the gauge with the centre (cx, 354).
pub fn draw_art(cv: &mut Canvas, cx: i32, list: &[GaugeShape], sk: &SkinParams) {
    let x0 = (cx - 57).max(0);
    let x1 = (cx + 57).min(cv.w as i32);
    let y0 = 297i32.max(0);
    let y1 = 411i32.min(cv.h as i32);
    for shape in list.iter() {
        let col = resolve(shape_colour(shape), sk);
        for y in y0..y1 {
            for x in x0..x1 {
                let dx = x as f64 + 0.5 - cx as f64;
                let dy = y as f64 + 0.5 - CENTRE_Y;
                if dx * dx + dy * dy < FREE_RADIUS * FREE_RADIUS {
                    continue;
                }
                let a = coverage(shape, dx, dy);
                if a > 0.0 {
                    put(cv, x, y, col, a);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use l99_core::skin::by_name;

    fn canvas() -> Canvas {
        Canvas::new(320, 480, [0.0, 0.0, 0.0])
    }

    fn skin_with(list: Vec<GaugeShape>) -> SkinParams {
        let mut sk = by_name("Preset 3").unwrap();
        let leaked: &'static [GaugeShape] = Box::leak(list.into_boxed_slice());
        sk.gauge.cpu_art = Some(leaked);
        sk
    }

    const RED: ArtColour = ArtColour::Hex(255, 0, 0);

    fn draw(sk: &SkinParams) -> Canvas {
        let mut cv = canvas();
        draw_gauge_frame(&mut cv, 84, gauge_style(sk, 84), sk);
        cv
    }

    #[test]
    fn a_ring_is_drawn_on_its_radius_and_not_in_the_middle_or_beyond() {
        let sk = skin_with(vec![GaugeShape::Ring { r: 400, w: 40, from: 0, to: 0, full: true, c: RED }]);
        let cv = draw(&sk);
        assert_eq!(cv.get_u8(124, 354), [255u8, 0, 0]);
        assert_eq!(cv.get_u8(44, 354), [255u8, 0, 0]);
        assert_eq!(cv.get_u8(84, 394), [255u8, 0, 0]);
        assert_eq!(cv.get_u8(84, 354), [0u8, 0, 0]);
        assert_eq!(cv.get_u8(134, 354), [0u8, 0, 0]);
        assert_eq!(cv.get_u8(104, 354), [0u8, 0, 0]);
    }

    #[test]
    fn an_arc_covers_only_its_angles_clockwise_from_the_start() {
        let sk = skin_with(vec![GaugeShape::Ring { r: 400, w: 40, from: 0, to: 900, full: false, c: RED }]);
        let cv = draw(&sk);
        assert_eq!(cv.get_u8(112, 382), [255u8, 0, 0], "45 degrees is inside 0 to 90");
        assert_eq!(cv.get_u8(56, 326), [0u8, 0, 0], "225 degrees is outside");
        let wrap = skin_with(vec![GaugeShape::Ring { r: 400, w: 40, from: 3400, to: 200, full: false, c: RED }]);
        let cw = draw(&wrap);
        assert_eq!(cw.get_u8(124, 354), [255u8, 0, 0], "an arc from 340 to 20 degrees crosses 0");
        assert_eq!(cw.get_u8(44, 354), [0u8, 0, 0]);
    }

    #[test]
    fn dots_and_a_single_dot_sit_where_their_angles_say() {
        let sk = skin_with(vec![GaugeShape::Dots { r: 400, count: 4, size: 30, start: 0, c: RED }]);
        let cv = draw(&sk);
        for (x, y) in [(124u32, 354u32), (84, 394), (44, 354), (84, 314)].iter() {
            assert_eq!(cv.get_u8(*x as usize, *y as usize), [255u8, 0, 0], "dot at {},{}", x, y);
        }
        assert_eq!(cv.get_u8(112, 382), [0u8, 0, 0]);
        let one = skin_with(vec![GaugeShape::Dot { r: 500, angle: 900, size: 30, c: RED }]);
        let c1 = draw(&one);
        assert_eq!(c1.get_u8(84, 404), [255u8, 0, 0]);
        assert_eq!(c1.get_u8(124, 354), [0u8, 0, 0]);
    }

    #[test]
    fn tick_marks_are_short_radial_lines() {
        let sk = skin_with(vec![GaugeShape::Ticks { r0: 400, r1: 500, count: 4, w: 20, from: 0, to: 0, full: true, c: RED }]);
        let cv = draw(&sk);
        assert_eq!(cv.get_u8(129, 354), [255u8, 0, 0]);
        assert_eq!(cv.get_u8(84, 399), [255u8, 0, 0]);
        assert_eq!(cv.get_u8(112, 382), [0u8, 0, 0]);
        assert_eq!(cv.get_u8(119, 354), [0u8, 0, 0], "inside r0");
    }

    #[test]
    fn nothing_is_drawn_in_the_free_middle_or_outside_the_panel_and_a_box_fills_up_to_its_edge() {
        let sk = skin_with(vec![GaugeShape::Rect { x: -600, y: -600, w: 1200, h: 1200, radius: 0, fill: true, line: 15, c: RED }]);
        let cv = draw(&sk);
        assert_eq!(cv.get_u8(84, 354), [0u8, 0, 0]);
        assert_eq!(cv.get_u8(104, 354), [0u8, 0, 0], "20 pixels from the centre is still free");
        assert_eq!(cv.get_u8(114, 354), [255u8, 0, 0], "30 pixels from the centre");
        assert_eq!(cv.get_u8(140, 354), [255u8, 0, 0]);
        assert_eq!(cv.get_u8(141, 354), [0u8, 0, 0], "outside the picture area (57 pixels from the centre)");
        assert_eq!(cv.get_u8(114, 297), [255u8, 0, 0]);
        assert_eq!(cv.get_u8(114, 296), [0u8, 0, 0]);
    }

    #[test]
    fn a_polygon_can_be_filled_or_an_outline_and_a_line_has_its_width() {
        let mut pts = [(0i32, 0i32); 12];
        pts[0] = (0, -500);
        pts[1] = (500, 400);
        pts[2] = (-500, 400);
        let fill = skin_with(vec![GaugeShape::Polygon { pts, n: 3, fill: true, line: 15, c: RED }]);
        let cf = draw(&fill);
        assert_eq!(cf.get_u8(84, 389), [255u8, 0, 0], "inside the triangle");
        assert_eq!(cf.get_u8(129, 324), [0u8, 0, 0], "outside the triangle");
        let outline = skin_with(vec![GaugeShape::Polygon { pts, n: 3, fill: false, line: 40, c: RED }]);
        let co = draw(&outline);
        assert_eq!(co.get_u8(84, 394), [255u8, 0, 0], "on the base line");
        assert_eq!(co.get_u8(84, 389), [0u8, 0, 0], "inside an outline stays empty");
        let line = skin_with(vec![GaugeShape::Line { x1: -500, y1: 400, x2: 500, y2: 400, w: 40, c: RED }]);
        let cl = draw(&line);
        assert_eq!(cl.get_u8(84, 394), [255u8, 0, 0]);
        assert_eq!(cl.get_u8(84, 399), [0u8, 0, 0]);
    }

    #[test]
    fn a_rectangle_has_rounded_corners_and_an_outline_or_a_fill() {
        let outline = skin_with(vec![GaugeShape::Rect { x: -500, y: -500, w: 1000, h: 1000, radius: 150, fill: false, line: 30, c: RED }]);
        let co = draw(&outline);
        assert_eq!(co.get_u8(133, 354), [255u8, 0, 0], "the right edge");
        assert_eq!(co.get_u8(129, 354), [0u8, 0, 0], "inside the outline");
        assert_eq!(co.get_u8(133, 305), [0u8, 0, 0], "the rounded corner is cut");
    }

    #[test]
    fn a_glow_blends_softly_and_fades_out() {
        let sk = skin_with(vec![GaugeShape::Glow { r: 400, w: 40, spread: 80, strength: 600, c: ArtColour::Hex(255, 255, 255) }]);
        let cv = draw(&sk);
        let on = cv.get_u8(124, 354)[0];
        let near = cv.get_u8(130, 354)[0];
        let far = cv.get_u8(139, 354)[0];
        assert!(on >= 140 && on <= 165, "on the ring {}", on);
        assert!(near > 0 && near < on, "near the ring {}", near);
        assert_eq!(far, 0, "far from the ring");
    }

    #[test]
    fn colour_names_and_hex_colours_resolve_to_the_skin_colours() {
        let sk = by_name("Preset 3").unwrap();
        assert_eq!(resolve(ArtColour::Accent, &sk), sk.accent);
        assert_eq!(resolve(ArtColour::Text, &sk), sk.text);
        assert_eq!(resolve(ArtColour::Hex(1, 2, 3), &sk), [1.0, 2.0, 3.0]);
        let dim = resolve(ArtColour::Dim, &sk);
        for k in 0..3 {
            let lo = sk.panel[k].min(sk.accent[k]);
            let hi = sk.panel[k].max(sk.accent[k]);
            assert!(dim[k] >= lo - 0.01 && dim[k] <= hi + 0.01, "channel {}", k);
        }
    }

    #[test]
    fn a_skin_without_a_drawn_picture_is_drawn_exactly_as_before() {
        let mut sk = by_name("Preset 3").unwrap();
        sk.gauge.cpu = GaugeStyle::Hud;
        assert_eq!(gauge_style(&sk, 84), GaugeStyle::Hud);
        let mut a = canvas();
        draw_gauge_frame(&mut a, 84, GaugeStyle::Hud, &sk);
        let mut b = canvas();
        crate::tilestyle::static_gauge_frame(&mut b, 84, GaugeStyle::Hud, &sk);
        for y in 280..430usize {
            for x in 0..320usize {
                assert_eq!(a.get_u8(x, y), b.get_u8(x, y), "pixel {},{}", x, y);
            }
        }
        sk.gauge.cpu = GaugeStyle::Ring;
        assert_eq!(gauge_style(&sk, 84), GaugeStyle::Ring);
        let drawn = skin_with(vec![GaugeShape::Dot { r: 400, angle: 0, size: 20, c: RED }]);
        assert_eq!(gauge_style(&drawn, 84), GaugeStyle::Hud, "a drawn picture counts as a frame style");
        assert_eq!(gauge_style(&drawn, 236), GaugeStyle::Ring, "the GPU side has no drawn picture");
    }
}
