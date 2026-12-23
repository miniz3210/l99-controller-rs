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

// ---- Skin Pack v2, round 19b: the background picture of a skin, drawn under everything else on a page ------------------------------------------------
use l99_core::skin::{Background, BgGradientKind, BgShape};

/// What a skin with a picture but without a background object has for a background: nothing.
static NO_BG: Background = Background { gradient: None, shapes: Vec::new() };

/// Draws the background of the skin into a page canvas that is still filled with the plain page colour (`sk.bg`). `dim` is the owner's Background dimming in
/// percent: 0 shows the picture at full strength, 100 shows nothing of it, anything between mixes every pixel with the plain page colour. A skin without a
/// background, and a dimming of 100, leave the canvas exactly as it is. The first 26 rows (the status bar plate) are drawn over by the page afterwards.
pub fn draw_background(cv: &mut Canvas, sk: &SkinParams, dim: i32) {
    if sk.background.is_none() && sk.picture.is_none() {
        return;
    }
    let bg: &Background = match sk.background {
        Some(b) => b,
        None => &NO_BG,
    };
    let dim = dim.max(0).min(100);
    if dim >= 100 {
        return;
    }
    let w = cv.w;
    let h = cv.h;
    // the picture of the skin is the lowest layer: its pixels replace the plain page colour; a picture that cannot be read is skipped
    if let Some(p) = sk.picture {
        if let Ok((pw, ph, rgba)) = crate::canvas::decode_png(&p.png) {
            if pw == w && ph == h {
                for i in 0..w * h {
                    cv.px[i * 3] = rgba[i * 4] as f32;
                    cv.px[i * 3 + 1] = rgba[i * 4 + 1] as f32;
                    cv.px[i * 3 + 2] = rgba[i * 4 + 2] as f32;
                }
            }
        }
    }
    if let Some(g) = bg.gradient {
        let c0 = resolve(g.from, sk);
        let c1 = resolve(g.to, sk);
        let steps = g.steps.max(2).min(64);
        let rmax = ((w as f64 / 2.0) * (w as f64 / 2.0) + (h as f64 / 2.0) * (h as f64 / 2.0)).sqrt();
        for y in 0..h {
            for x in 0..w {
                let u = (x as f64 + 0.5) / w as f64;
                let v = (y as f64 + 0.5) / h as f64;
                let pos = match g.kind {
                    BgGradientKind::Vertical => v,
                    BgGradientKind::Horizontal => u,
                    BgGradientKind::Diagonal => (u + v) / 2.0,
                    BgGradientKind::Radial => {
                        let dx = x as f64 + 0.5 - w as f64 / 2.0;
                        let dy = y as f64 + 0.5 - h as f64 / 2.0;
                        ((dx * dx + dy * dy).sqrt() / rmax).min(1.0)
                    }
                };
                // the position is cut into `steps` equal bands: the first band has the first colour and the last band the second colour
                let band = (pos * steps as f64).floor().min((steps - 1) as f64);
                let tt = band / (steps - 1) as f64;
                let col = mixc(c0, c1, tt as f32);
                let i = (y * w + x) * 3;
                cv.px[i] = col[0];
                cv.px[i + 1] = col[1];
                cv.px[i + 2] = col[2];
            }
        }
    }
    for s in bg.shapes.iter() {
        draw_bg_shape(cv, s, sk);
    }
    let k = dim as f32 / 100.0;
    let base = sk.bg;
    for i in 0..w * h {
        for c in 0..3 {
            let p = cv.px[i * 3 + c];
            let m = if dim > 0 { p + (base[c] - p) * k } else { p };
            cv.px[i * 3 + c] = m.round().max(0.0).min(255.0);
        }
    }
}

/// The colour and the opacity (0 to 1) of a background shape.
fn bg_paint(s: &BgShape, sk: &SkinParams) -> (Rgb, f32) {
    let (c, a) = match *s {
        BgShape::Rect { c, alpha, .. } => (c, alpha),
        BgShape::Line { c, alpha, .. } => (c, alpha),
        BgShape::Circle { c, alpha, .. } => (c, alpha),
        BgShape::Dots { c, alpha, .. } => (c, alpha),
        BgShape::Hatch { c, alpha, .. } => (c, alpha),
        BgShape::Glow { c, alpha, .. } => (c, alpha),
        BgShape::Polygon { c, alpha, .. } => (c, alpha),
    };
    (resolve(c, sk), a as f32 / 100.0)
}

/// The box (left, top, right, bottom, in pixels) outside which a background shape covers nothing.
fn bg_bounds(s: &BgShape) -> (f64, f64, f64, f64) {
    match *s {
        BgShape::Rect { x, y, w, h, .. } => (t(x), t(y), t(x) + t(w), t(y) + t(h)),
        BgShape::Line { x1, y1, x2, y2, w, .. } => {
            let m = t(w) / 2.0 + 1.0;
            (t(x1).min(t(x2)) - m, t(y1).min(t(y2)) - m, t(x1).max(t(x2)) + m, t(y1).max(t(y2)) + m)
        }
        BgShape::Circle { x, y, r, fill, line, .. } => {
            let e = (if fill { t(r) } else { t(r) + t(line) / 2.0 }) + 1.0;
            (t(x) - e, t(y) - e, t(x) + e, t(y) + e)
        }
        BgShape::Dots { x, y, w, h, .. } => (t(x), t(y), t(x) + t(w), t(y) + t(h)),
        BgShape::Hatch { x, y, w, h, .. } => (t(x), t(y), t(x) + t(w), t(y) + t(h)),
        BgShape::Glow { x, y, r, spread, .. } => {
            let e = t(r) + t(spread) + 1.0;
            (t(x) - e, t(y) - e, t(x) + e, t(y) + e)
        }
        BgShape::Polygon { pts, n, line, .. } => {
            let mut x0 = f64::MAX;
            let mut y0 = f64::MAX;
            let mut x1 = f64::MIN;
            let mut y1 = f64::MIN;
            for i in 0..n {
                x0 = x0.min(t(pts[i].0));
                y0 = y0.min(t(pts[i].1));
                x1 = x1.max(t(pts[i].0));
                y1 = y1.max(t(pts[i].1));
            }
            let m = t(line) / 2.0 + 1.0;
            (x0 - m, y0 - m, x1 + m, y1 + m)
        }
    }
}

/// How much of the pixel centre (px, py), in pixels from the top left corner of the screen, a background shape covers: 0 or 1, or a soft value for a glow.
fn bg_cover(s: &BgShape, px: f64, py: f64) -> f32 {
    match *s {
        BgShape::Rect { x, y, w, h, radius, fill, line, .. } => {
            let hx = t(w) / 2.0;
            let hy = t(h) / 2.0;
            let rad = t(radius).min(hx).min(hy);
            let qx = (px - (t(x) + hx)).abs() - (hx - rad);
            let qy = (py - (t(y) + hy)).abs() - (hy - rad);
            let d = (qx.max(0.0) * qx.max(0.0) + qy.max(0.0) * qy.max(0.0)).sqrt() + qx.max(qy).min(0.0) - rad;
            if d > 0.0 {
                0.0
            } else if fill || d >= -t(line) {
                1.0
            } else {
                0.0
            }
        }
        BgShape::Line { x1, y1, x2, y2, w, .. } => {
            if seg_dist(px, py, t(x1), t(y1), t(x2), t(y2)) * 2.0 <= t(w) {
                1.0
            } else {
                0.0
            }
        }
        BgShape::Circle { x, y, r, fill, line, .. } => {
            let dx = px - t(x);
            let dy = py - t(y);
            let dist = (dx * dx + dy * dy).sqrt();
            if fill {
                if dist <= t(r) {
                    1.0
                } else {
                    0.0
                }
            } else if (dist - t(r)).abs() * 2.0 <= t(line) {
                1.0
            } else {
                0.0
            }
        }
        BgShape::Dots { x, y, w, h, step, size, .. } => {
            let fx = t(x);
            let fy = t(y);
            if px < fx || px >= fx + t(w) || py < fy || py >= fy + t(h) {
                return 0.0;
            }
            let st = t(step);
            let cx = fx + (((px - fx) / st).floor() + 0.5) * st;
            let cy = fy + (((py - fy) / st).floor() + 0.5) * st;
            let ex = px - cx;
            let ey = py - cy;
            if ex * ex + ey * ey <= t(size) * t(size) {
                1.0
            } else {
                0.0
            }
        }
        BgShape::Hatch { x, y, w, h, step, angle, line, .. } => {
            let fx = t(x);
            let fy = t(y);
            if px < fx || px >= fx + t(w) || py < fy || py >= fy + t(h) {
                return 0.0;
            }
            let a = t(angle).to_radians();
            let along = -px * a.sin() + py * a.cos();
            let st = t(step);
            if along.rem_euclid(st) < t(line).min(st) {
                1.0
            } else {
                0.0
            }
        }
        BgShape::Glow { x, y, r, spread, strength, .. } => {
            let dx = px - t(x);
            let dy = py - t(y);
            let d = ((dx * dx + dy * dy).sqrt() - t(r)).max(0.0);
            if d >= t(spread) {
                0.0
            } else {
                let k = 1.0 - d / t(spread);
                (k * k * t(strength) / 100.0) as f32
            }
        }
        BgShape::Polygon { pts, n, fill, line, .. } => {
            if fill {
                let mut inside = false;
                let mut j = n - 1;
                for i in 0..n {
                    let (xi, yi) = (t(pts[i].0), t(pts[i].1));
                    let (xj, yj) = (t(pts[j].0), t(pts[j].1));
                    if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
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
                let d = seg_dist(px, py, t(pts[i].0), t(pts[i].1), t(pts[k].0), t(pts[k].1));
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

fn draw_bg_shape(cv: &mut Canvas, s: &BgShape, sk: &SkinParams) {
    let (col, alpha) = bg_paint(s, sk);
    let (bx0, by0, bx1, by1) = bg_bounds(s);
    let x0 = (bx0.floor() as i32).max(0);
    let y0 = (by0.floor() as i32).max(0);
    let x1 = (bx1.ceil() as i32).min(cv.w as i32);
    let y1 = (by1.ceil() as i32).min(cv.h as i32);
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let cov = bg_cover(s, x as f64 + 0.5, y as f64 + 0.5);
            if cov > 0.0 {
                let a = (cov * alpha).min(1.0);
                let i = (y as usize * cv.w + x as usize) * 3;
                for k in 0..3 {
                    let p = cv.px[i + k];
                    cv.px[i + k] = p + (col[k] - p) * a;
                }
            }
            x += 1;
        }
        y += 1;
    }
}

#[cfg(test)]
mod bg_tests {
    use super::*;
    use l99_core::skin::{by_name, BgGradient};

    fn skin_with(b: Background) -> SkinParams {
        let mut sk = by_name("Preset 3").unwrap();
        let leaked: &'static Background = Box::leak(Box::new(b));
        sk.background = Some(leaked);
        sk
    }

    fn red_band() -> Background {
        Background {
            gradient: None,
            shapes: vec![BgShape::Rect { x: 0, y: 1000, w: 3200, h: 100, radius: 0, fill: true, line: 10, alpha: 100, c: ArtColour::Hex(255, 0, 0) }],
        }
    }

    #[test]
    fn a_skin_without_a_background_leaves_the_canvas_untouched() {
        let sk = by_name("Preset 3").unwrap();
        let mut cv = Canvas::new(320, 480, sk.bg);
        let before = cv.px.clone();
        draw_background(&mut cv, &sk, 0);
        assert_eq!(cv.px, before);
    }

    #[test]
    fn a_dimming_of_100_hides_the_whole_background() {
        let sk = skin_with(red_band());
        let mut cv = Canvas::new(320, 480, sk.bg);
        let before = cv.px.clone();
        draw_background(&mut cv, &sk, 100);
        assert_eq!(cv.px, before);
        draw_background(&mut cv, &sk, 250);
        assert_eq!(cv.px, before, "a value above 100 counts as 100");
    }

    #[test]
    fn a_shape_is_drawn_at_full_strength_and_mixed_with_the_page_colour_by_the_dimming() {
        let sk = skin_with(red_band());
        let mut full = Canvas::new(320, 480, sk.bg);
        draw_background(&mut full, &sk, 0);
        assert_eq!(full.get_u8(100, 105), [255u8, 0, 0], "inside the band");
        assert_eq!(full.get(100, 200), sk.bg, "outside the band");
        assert_eq!(full.get(100, 99), sk.bg, "the row above the band");
        let mut half = Canvas::new(320, 480, sk.bg);
        draw_background(&mut half, &sk, 50);
        assert_eq!(half.get_u8(100, 105), [131u8, 9, 6], "half way between red and the page colour 6, 18, 12");
        assert_eq!(half.get(100, 200), sk.bg);
    }

    #[test]
    fn a_gradient_runs_through_its_bands_and_a_shape_can_be_translucent() {
        let g = BgGradient { kind: BgGradientKind::Vertical, from: ArtColour::Hex(10, 20, 30), to: ArtColour::Hex(200, 100, 50), steps: 2 };
        let sk = skin_with(Background { gradient: Some(g), shapes: Vec::new() });
        let mut cv = Canvas::new(320, 480, sk.bg);
        draw_background(&mut cv, &sk, 0);
        assert_eq!(cv.get_u8(5, 10), [10u8, 20, 30], "top half: the first colour");
        assert_eq!(cv.get_u8(5, 470), [200u8, 100, 50], "bottom half: the second colour");
        let half = Background { gradient: None, shapes: vec![BgShape::Rect { x: 0, y: 1000, w: 3200, h: 100, radius: 0, fill: true, line: 10, alpha: 50, c: ArtColour::Hex(200, 0, 0) }] };
        let sk2 = skin_with(half);
        let mut cv2 = Canvas::new(320, 480, [0.0, 0.0, 0.0]);
        let mut plain = sk2.clone();
        plain.bg = [0.0, 0.0, 0.0];
        draw_background(&mut cv2, &plain, 0);
        assert_eq!(cv2.get_u8(10, 105), [100u8, 0, 0], "an alpha of 50 percent mixes the shape with what is below it");
    }

    #[test]
    fn the_other_shapes_cover_what_they_should() {
        let c = ArtColour::Hex(0, 255, 0);
        let bg = Background {
            gradient: None,
            shapes: vec![
                BgShape::Circle { x: 1600, y: 2400, r: 500, fill: true, line: 10, alpha: 100, c },
                BgShape::Dots { x: 0, y: 0, w: 1000, h: 1000, step: 200, size: 30, alpha: 100, c },
                BgShape::Hatch { x: 0, y: 3000, w: 3200, h: 1000, step: 200, angle: 0, line: 40, alpha: 100, c },
                BgShape::Line { x1: 0, y1: 4500, x2: 3200, y2: 4500, w: 40, alpha: 100, c },
            ],
        };
        let sk = skin_with(bg);
        let mut cv = Canvas::new(320, 480, sk.bg);
        draw_background(&mut cv, &sk, 0);
        let green = [0u8, 255, 0];
        assert_eq!(cv.get_u8(160, 240), green, "the middle of the disc");
        assert_eq!(cv.get_u8(160, 296), sk.bg.map(|v| v as u8), "outside the disc of radius 50");
        assert_eq!(cv.get_u8(10, 10), green, "the first dot of the grid (centre 10, 10)");
        assert_eq!(cv.get_u8(20, 20), sk.bg.map(|v| v as u8), "between the dots");
        assert_eq!(cv.get_u8(5, 301), green, "the first stripe of the hatch (rows 300 to 303)");
        assert_eq!(cv.get_u8(5, 310), sk.bg.map(|v| v as u8), "between the stripes (row 310 is half way to the next stripe)");
        assert_eq!(cv.get_u8(5, 321), green, "the next stripe (rows 320 to 323)");
        assert_eq!(cv.get_u8(100, 450), green, "the line at y 450");
    }
}


#[cfg(test)]
mod pic_tests {
    use super::*;
    use l99_core::skin::{parse_skin_pack, Picture};

    const HEAD: &str = r##"{"schema":"l99-skin-pack-v2","name":"Pic","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8""##;
    const PIC: &str = "iVBORw0KGgoAAAANSUhEUgAAAUAAAAHgCAMAAADjUkR2AAAADFBMVEXIHh4eyB4eHsjw8PAVNgmMAAAB8UlEQVR42u3QMQEAIAwDsAH+PfP37c5EQmYAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHWoCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECEShQoEAEChQoEIECBQoUiECBAgUiUKBAgQgUKFAgAgUKFIhAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECycBLRaBAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUCACBQoUiECBAgUiUKBAgQgUKFCgQAQKFCgQgQIFCkSgQIECEShQoEAEChQoEIECBQpEoECBAhEoUKBABAoUKBCBAgUKRKBAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUCACBQoUSAY+KgIFChQoEIECBQpEoECBAhEoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECBSJQoECBCBQoUCACBQoUiECBAgUiUKBAgQgUKFAgAgUKFIhAgQIFIlCgQIEIFChQIAIFChQoEIECBQpEoECBAhEoUKBABAoUKBCBAgUKRKBAgQIRKFCgQMIHtXKELqIRWCQAAAAASUVORK5CYII=";
    const PIC_CUT: &str = "iVBORw0KGgoAAAANSUhEUgAAAUAAAAHgCAMAAADjUkR2AAAADFBMVEXIHh4eyB4eHsjw8PAVNgmMAAAB8UlEQVR42u3QMQEAIAwDsAH+PfP37c5EQmYAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHWoCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECEShQoEAEChQoEIECBQoUiECBAgUiUKBAgQgUKFAgAgUKFIhAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECycBLRaBAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUCACBQoUiECBAg==";

    fn skin(extra: &str) -> SkinParams {
        let text = format!("{},\"picture\":{{\"png\":\"{}\"}}{}}}", HEAD, PIC, extra);
        parse_skin_pack(&text).expect("accepted")
    }

    #[test]
    fn the_picture_is_drawn_at_full_strength_pixel_for_pixel() {
        let sk = skin("");
        let mut cv = Canvas::new(320, 480, sk.bg);
        draw_background(&mut cv, &sk, 0);
        assert_eq!(cv.get_u8(10, 10), [200u8, 30, 30], "first band");
        assert_eq!(cv.get_u8(319, 119), [200u8, 30, 30], "last pixel of the first band");
        assert_eq!(cv.get_u8(10, 120), [30u8, 200, 30], "second band");
        assert_eq!(cv.get_u8(10, 250), [30u8, 30, 200], "third band");
        assert_eq!(cv.get_u8(160, 479), [240u8, 240, 240], "last row");
    }

    #[test]
    fn a_dimming_mixes_the_picture_with_the_page_colour_and_100_hides_it() {
        let sk = skin("");
        let mut half = Canvas::new(320, 480, sk.bg);
        draw_background(&mut half, &sk, 50);
        assert_eq!(half.get_u8(10, 10), [106u8, 23, 25], "half way between the first band and the page colour 11, 15, 20");
        let mut none = Canvas::new(320, 480, sk.bg);
        let before = none.px.clone();
        draw_background(&mut none, &sk, 100);
        assert_eq!(none.px, before);
        draw_background(&mut none, &sk, 400);
        assert_eq!(none.px, before, "a value above 100 counts as 100");
    }

    #[test]
    fn shapes_of_the_background_are_drawn_over_the_picture() {
        let sk = skin(r##","background":{"shapes":[{"shape":"rect","x":0,"y":0,"w":50,"h":50,"color":"#ff00aa"}]}"##);
        let mut cv = Canvas::new(320, 480, sk.bg);
        draw_background(&mut cv, &sk, 0);
        assert_eq!(cv.get_u8(10, 10), [255u8, 0, 170], "inside the rectangle");
        assert_eq!(cv.get_u8(100, 10), [200u8, 30, 30], "outside it the picture shows");
    }

    #[test]
    fn a_picture_that_the_decoder_cannot_read_is_skipped_and_the_page_stays_plain() {
        let sk = skin("");
        let mut bad = sk.clone();
        let leaked: &'static Picture = Box::leak(Box::new(Picture { png: l99_core::skin::base64_decode(PIC_CUT).unwrap() }));
        bad.picture = Some(leaked);
        let mut cv = Canvas::new(320, 480, sk.bg);
        let before = cv.px.clone();
        draw_background(&mut cv, &bad, 0);
        assert_eq!(cv.px, before);
        let junk: &'static Picture = Box::leak(Box::new(Picture { png: vec![1, 2, 3] }));
        bad.picture = Some(junk);
        draw_background(&mut cv, &bad, 0);
        assert_eq!(cv.px, before);
    }

    #[test]
    fn the_picture_decodes_to_the_size_of_the_screen() {
        let sk = skin("");
        let p = sk.picture.expect("a picture");
        let (w, h, rgba) = crate::canvas::decode_png(&p.png).expect("decoded");
        assert_eq!((w, h), (320, 480));
        assert_eq!(rgba.len(), 320 * 480 * 4);
    }
}
