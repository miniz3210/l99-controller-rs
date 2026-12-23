//! Skin Pack v2: tile shapes (square, rounded, chamfer, pill), border, gradient fill, glow, glass clipping and the static gauge
//! frames of the Real-Time Data page. Skins without a `tile` (the five built-in skins and every v1 file) never come here, so their
//! pictures stay exactly as before.

use crate::canvas::{clip255, rnd, Canvas, Layer, Rgb};
use crate::panel::{clip_to_panel, RectI};
use crate::raster::p_wide_line;
use crate::resample::gaussian_blur;
use l99_core::skin::{GaugeStyle, SkinParams, TileFill, TileShadow, TileShape, TileStyle};

/// Class of the pixel (x, y) of a w x h tile: 0 outside the shape, 1 outline, 2 fill. Pixel centres are used, shapes are not anti-aliased
/// (like the tiles of the other skins).
pub fn shape_class(x: usize, y: usize, w: usize, h: usize, st: &TileStyle) -> u8 {
    let (wf, hf) = (w as f64, h as f64);
    let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
    let bd = st.border.max(1) as f64;
    let xp = px.min(wf - px);
    let yp = py.min(hf - py);
    if st.shape == TileShape::Chamfer {
        let c = (st.corner as f64).min(wf.min(hf) / 2.0);
        if xp < c && yp < c {
            let t = xp + yp;
            if t < c {
                return 0;
            }
            if t < c + bd * 1.4142 {
                return 1;
            }
        }
        return if xp < bd || yp < bd { 1 } else { 2 };
    }
    let r = match st.shape {
        TileShape::Square => 0.0,
        TileShape::Pill => wf.min(hf) / 2.0,
        _ => (st.corner as f64).min(wf.min(hf) / 2.0),
    };
    if r > 0.0 && xp < r && yp < r {
        let d = ((r - xp) * (r - xp) + (r - yp) * (r - yp)).sqrt();
        if d > r {
            return 0;
        }
        if d > r - bd {
            return 1;
        }
        return 2;
    }
    if xp < bd || yp < bd {
        1
    } else {
        2
    }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let f = |x: f32, y: f32| (x + (y - x) * t).round();
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

/// Body colour of row y of h: flat, or a vertical gradient that is a little lighter (towards the rim colour) at the top.
fn body_colour(st: &TileStyle, base: Rgb, rim: Rgb, y: usize, h: usize) -> Rgb {
    if st.fill == TileFill::Gradient && h > 1 {
        let t = 0.28 * (1.0 - y as f32 / (h - 1) as f32);
        mix(base, rim, t)
    } else {
        base
    }
}

/// The alpha (0 to 255) of the body of a tile with `opacity` percent. 100 gives 255, so a solid tile is drawn exactly as before.
pub fn body_alpha(st: &TileStyle) -> f32 {
    let o = st.opacity.max(10).min(100) as f32;
    (o * 255.0 / 100.0).round()
}

/// The opacity as a factor from 0.1 to 1.0 (for the glass overlay and for mixing on the page).
pub fn opacity_factor(st: &TileStyle) -> f32 {
    st.opacity.max(10).min(100) as f32 / 100.0
}

/// A tile as an RGBA layer: transparent outside the shape, rim outline, body.
pub fn styled_tile_layer(w: usize, h: usize, st: &TileStyle, panel: Rgb, rim: Rgb) -> Layer {
    let mut l = Layer::new(w, h);
    for y in 0..h {
        for x in 0..w {
            match shape_class(x, y, w, h, st) {
                1 => l.set_px(x, y, rim, 255.0),
                2 => l.set_px(x, y, body_colour(st, panel, rim, y, h), body_alpha(st)),
                _ => {}
            }
        }
    }
    l
}

/// The glow of a styled panel: a 4 px outline of the shape, blurred, like `panel::glow_layer` but for any shape.
pub fn styled_glow_layer(tw: usize, th: usize, rect: RectI, rim: Rgb, st: &TileStyle) -> (Layer, i32, i32) {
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
    let mut gs = *st;
    gs.border = 4;
    for y in 0..ph {
        for x in 0..pw {
            if shape_class(x, y, pw, ph, &gs) != 1 {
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

/// Draw a styled panel into an RGBA layer (a tile). Panels smaller than 7 px are skipped like the other skins.
pub fn styled_panel_layer(l: &mut Layer, rect: RectI, sk: &SkinParams, st: &TileStyle, glow: bool, fill: Option<Rgb>) {
    let (x1, y1, x2, y2) = rect;
    if x2 - x1 < 6 || y2 - y1 < 6 {
        return;
    }
    let pw = (x2 - x1 + 1) as usize;
    let ph = (y2 - y1 + 1) as usize;
    if st.shadow == TileShadow::Glow && glow {
        let (g, ox, oy) = styled_glow_layer(l.w, l.h, rect, sk.rim, st);
        l.over(ox, oy, &g);
    }
    let base = fill.unwrap_or(sk.panel);
    for y in 0..ph {
        for x in 0..pw {
            let c = shape_class(x, y, pw, ph, st);
            if c == 0 {
                continue;
            }
            let px = x1 + x as i32;
            let py = y1 + y as i32;
            if px < 0 || py < 0 || (px as usize) >= l.w || (py as usize) >= l.h {
                continue;
            }
            let col = if c == 1 { sk.rim } else { body_colour(st, base, sk.rim, y, ph) };
            l.set_px(px as usize, py as usize, col, if c == 1 { 255.0 } else { body_alpha(st) });
        }
    }
}

/// Draw a styled panel on the opaque page.
pub fn styled_panel_canvas(cv: &mut Canvas, rect: RectI, sk: &SkinParams, st: &TileStyle, glow: bool, fill: Option<Rgb>) {
    let (x1, y1, x2, y2) = rect;
    if x2 - x1 < 6 || y2 - y1 < 6 {
        return;
    }
    let pw = (x2 - x1 + 1) as usize;
    let ph = (y2 - y1 + 1) as usize;
    if st.shadow == TileShadow::Glow && glow {
        let (g, ox, oy) = styled_glow_layer(cv.w, cv.h, rect, sk.rim, st);
        cv.over_layer(ox, oy, &g);
    }
    let base = fill.unwrap_or(sk.panel);
    for y in 0..ph {
        for x in 0..pw {
            let c = shape_class(x, y, pw, ph, st);
            if c == 0 {
                continue;
            }
            let px = x1 + x as i32;
            let py = y1 + y as i32;
            if px < 0 || py < 0 || (px as usize) >= cv.w || (py as usize) >= cv.h {
                continue;
            }
            let col = if c == 1 { sk.rim } else { body_colour(st, base, sk.rim, y, ph) };
            if c == 2 && st.opacity < 100 {
                // a see-through body: mix with what is on the page now (a picture, or the plain colour)
                let k = opacity_factor(st);
                let below = cv.get(px as usize, py as usize);
                let mixed = [rnd((col[0] * k + below[0] * (1.0 - k)) as f64) as f32, rnd((col[1] * k + below[1] * (1.0 - k)) as f64) as f32, rnd((col[2] * k + below[2] * (1.0 - k)) as f64) as f32];
                cv.fill_rect_incl(px, py, px, py, mixed);
            } else {
                cv.fill_rect_incl(px, py, px, py, col);
            }
        }
    }
}

/// Keep a glass layer (placed with its corner at gx, gy) only where the panel `rect` has ink. A skin with a v2 tile is clipped to its own
/// shape; every other skin is clipped exactly as before (`panel::clip_to_panel`).
pub fn clip_to_panel_sk(g: &Layer, gx: i32, gy: i32, rect: RectI, sk: &SkinParams) -> Layer {
    let st = match sk.tile.as_ref() {
        Some(s) => s,
        None => return clip_to_panel(g, gx, gy, rect, sk.mode),
    };
    let mut c = g.clone();
    let (x1, y1, x2, y2) = rect;
    let pw = (x2 - x1 + 1) as usize;
    let ph = (y2 - y1 + 1) as usize;
    for y in 0..g.h {
        for x in 0..g.w {
            let px = gx + x as i32 - x1;
            let py = gy + y as i32 - y1;
            let inside = px >= 0 && py >= 0 && (px as usize) < pw && (py as usize) < ph && shape_class(px as usize, py as usize, pw, ph, st) != 0;
            if !inside {
                c.a[y * g.w + x] = 0.0;
            }
        }
    }
    c
}

/// The static frame of a Real-Time Data gauge for the styles other than `ring`: a rounded square, or 31 tick marks over 270 degrees.
/// The firmware's own widgets draw the number on top; nothing here follows a value.
pub fn static_gauge_frame(cv: &mut Canvas, cx: i32, style: GaugeStyle, sk: &SkinParams) {
    let (w, h) = (cv.w, cv.h);
    match style {
        GaugeStyle::Ring => {}
        GaugeStyle::Square => {
            // a rounded square frame of 96 x 96 pixels, centred on the number (centre y 354)
            let st = TileStyle { shape: TileShape::Rounded, corner: 12, border: 2, ..TileStyle::default() };
            let (x0, y0) = (cx - 48, 306);
            for y in 0..96usize {
                for x in 0..96usize {
                    if shape_class(x, y, 96, 96, &st) == 1 {
                        let (px, py) = (x0 + x as i32, y0 + y as i32);
                        cv.fill_rect_incl(px, py, px, py, sk.accent);
                    }
                }
            }
        }
        GaugeStyle::Ticks => {
            // a full circle of 40 tick marks (every 9 degrees, every fifth one long and bright) around the number
            let dim = mix(sk.panel, sk.accent, 0.55);
            let (fx, fy) = (cx as f64, 354.0f64);
            for i in 0..40 {
                let a = (i as f64 * 9.0).to_radians();
                let (c, s) = (a.cos(), a.sin());
                let long = i % 5 == 0;
                let r0 = if long { 42.0 } else { 46.0 };
                let line = p_wide_line(w, h, fx + r0 * c, fy + r0 * s, fx + 52.0 * c, fy + 52.0 * s, 2);
                let col = if long { sk.accent } else { dim };
                for (j, v) in line.iter().enumerate() {
                    if *v {
                        let (px, py) = ((j % w) as i32, (j / w) as i32);
                        cv.fill_rect_incl(px, py, px, py, col);
                    }
                }
            }
        }
        GaugeStyle::Hud => {
            // an instrument circle like a cockpit display: a band of 24 segments, a ring of fine tick marks, a thin inner ring and four
            // marks at the compass points; the middle (radius below 35) stays free for the number
            let band = mix(sk.panel, sk.accent, 0.70);
            let dim = mix(sk.panel, sk.accent, 0.40);
            let (fx, fy) = (cx as f64, 354.0f64);
            for y in 292..416i32 {
                for x in (cx - 62)..(cx + 62) {
                    if x < 0 || y < 0 || (x as usize) >= w || (y as usize) >= h {
                        continue;
                    }
                    let dx = x as f64 + 0.5 - fx;
                    let dy = y as f64 + 0.5 - fy;
                    let r = (dx * dx + dy * dy).sqrt();
                    if r < 35.0 || r >= 59.0 {
                        continue;
                    }
                    let mut a = dy.atan2(dx).to_degrees();
                    if a < 0.0 {
                        a += 360.0;
                    }
                    if let Some(c) = hud_pixel(r, a, sk.accent, band, dim) {
                        cv.fill_rect_incl(x, y, x, y, c);
                    }
                }
            }
        }
    }
}

/// The colour of the pixel at radius r and angle a (degrees, 0 to 360) of a Hud gauge, or None for no ink.
pub fn hud_pixel(r: f64, a: f64, accent: Rgb, band: Rgb, dim: Rgb) -> Option<Rgb> {
    if r >= 49.0 && r < 54.0 {
        let off = a % 15.0;
        if off >= 2.0 && off < 13.0 {
            return Some(band);
        }
        return None;
    }
    if r >= 55.0 && r < 58.0 {
        let q = a % 90.0;
        if q < 2.5 || q >= 87.5 {
            return Some(accent);
        }
        return None;
    }
    if r >= 40.0 && r < 46.0 {
        let off = a % 6.0;
        if off < 1.5 {
            if (a / 6.0).floor() as i64 % 5 == 0 {
                return Some(accent);
            }
            if r >= 42.0 {
                return Some(dim);
            }
        }
        return None;
    }
    if r >= 35.5 && r < 36.5 {
        return Some(dim);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use l99_core::skin::by_name;

    fn st(shape: TileShape, corner: u8, border: u8) -> TileStyle {
        TileStyle { shape, corner, border, ..TileStyle::default() }
    }

    #[test]
    fn a_square_tile_has_no_transparent_pixel_and_a_two_pixel_outline() {
        let s = st(TileShape::Square, 0, 2);
        let mut outline = 0;
        for y in 0..20usize {
            for x in 0..20usize {
                let c = shape_class(x, y, 20, 20, &s);
                assert_ne!(c, 0, "pixel {},{}", x, y);
                if c == 1 {
                    outline += 1;
                }
            }
        }
        assert_eq!(outline, 144);
    }

    #[test]
    fn a_rounded_tile_cuts_its_corners_and_keeps_the_edges() {
        let s = st(TileShape::Rounded, 8, 2);
        assert_eq!(shape_class(0, 0, 40, 40, &s), 0);
        assert_eq!(shape_class(20, 0, 40, 40, &s), 1);
        assert_eq!(shape_class(3, 3, 40, 40, &s), 1);
        assert_eq!(shape_class(8, 8, 40, 40, &s), 2);
        assert_eq!(shape_class(20, 20, 40, 40, &s), 2);
    }

    #[test]
    fn a_pill_has_round_ends_and_a_chamfer_a_straight_cut() {
        let p = st(TileShape::Pill, 0, 2);
        assert_eq!(shape_class(0, 0, 40, 20, &p), 0);
        assert_eq!(shape_class(0, 10, 40, 20, &p), 1);
        assert_eq!(shape_class(20, 10, 40, 20, &p), 2);
        let c = st(TileShape::Chamfer, 8, 2);
        assert_eq!(shape_class(0, 0, 40, 40, &c), 0);
        assert_eq!(shape_class(3, 3, 40, 40, &c), 0);
        assert_eq!(shape_class(4, 4, 40, 40, &c), 1);
        assert_eq!(shape_class(20, 20, 40, 40, &c), 2);
    }

    #[test]
    fn the_gradient_is_lighter_at_the_top() {
        let mut s = st(TileShape::Rounded, 8, 2);
        s.fill = TileFill::Gradient;
        let l = styled_tile_layer(40, 40, &s, [10.0, 10.0, 10.0], [250.0, 250.0, 250.0]);
        let top = l.rgb[(5 * 40 + 20) * 3];
        let bottom = l.rgb[(35 * 40 + 20) * 3];
        assert!(top > bottom + 20.0, "top {} bottom {}", top, bottom);
        let flat = styled_tile_layer(40, 40, &st(TileShape::Rounded, 8, 2), [10.0, 10.0, 10.0], [250.0, 250.0, 250.0]);
        assert_eq!(flat.rgb[(5 * 40 + 20) * 3], flat.rgb[(35 * 40 + 20) * 3]);
    }

    #[test]
    fn glass_is_clipped_to_the_styled_shape_and_the_old_skins_are_clipped_as_before() {
        let mut sk = by_name("Preset 3").unwrap();
        let mut g = Layer::new(40, 40);
        for i in 0..40 * 40 {
            g.a[i] = 100.0;
        }
        let old = clip_to_panel_sk(&g, 0, 0, (0, 0, 39, 39), &sk);
        assert_eq!(old.a[0], 0.0);
        assert_eq!(old.a[20 * 40 + 20], 100.0);
        sk.tile = Some(st(TileShape::Chamfer, 12, 2));
        let c = clip_to_panel_sk(&g, 0, 0, (0, 0, 39, 39), &sk);
        assert_eq!(c.a[2 * 40 + 2], 0.0, "inside the cut corner");
        assert_eq!(c.a[20 * 40 + 20], 100.0);
    }

    #[test]
    fn a_styled_panel_on_a_layer_leaves_the_corner_transparent_and_draws_the_rim() {
        let mut sk = by_name("Factory").unwrap();
        sk.tile = Some(st(TileShape::Rounded, 10, 2));
        let mut l = Layer::new(60, 60);
        styled_panel_layer(&mut l, (0, 0, 59, 59), &sk, &sk.tile.unwrap(), true, None);
        assert_eq!(l.a[0], 0.0);
        assert_eq!(l.a[30 * 60 + 30], 255.0);
        let i = (30 * 60) * 3;
        assert_eq!([l.rgb[i], l.rgb[i + 1], l.rgb[i + 2]], sk.rim);
    }

    fn changed_box(cv: &Canvas, x0: usize, x1: usize, y0: usize, y1: usize) -> Option<(usize, usize, usize, usize, usize)> {
        let (mut minx, mut maxx, mut miny, mut maxy, mut n) = (usize::MAX, 0usize, usize::MAX, 0usize, 0usize);
        for y in y0..y1 {
            for x in x0..x1 {
                if cv.get_u8(x, y) != [0u8, 0, 0] {
                    n += 1;
                    minx = minx.min(x);
                    maxx = maxx.max(x);
                    miny = miny.min(y);
                    maxy = maxy.max(y);
                }
            }
        }
        if n == 0 {
            None
        } else {
            Some((minx, maxx, miny, maxy, n))
        }
    }

    #[test]
    fn the_hud_gauge_draws_rings_around_the_centre_and_leaves_the_middle_free() {
        let sk = by_name("Preset 3").unwrap();
        let mut cv = Canvas::new(320, 480, [0.0, 0.0, 0.0]);
        static_gauge_frame(&mut cv, 84, GaugeStyle::Hud, &sk);
        // nothing inside radius 35 of the centre (84, 354)
        for y in 300..410usize {
            for x in 30..140usize {
                let dx = x as f64 + 0.5 - 84.0;
                let dy = y as f64 + 0.5 - 354.0;
                if (dx * dx + dy * dy).sqrt() < 35.0 {
                    assert_eq!(cv.get_u8(x, y), [0u8, 0, 0], "pixel {},{}", x, y);
                }
            }
        }
        let (minx, maxx, miny, maxy, n) = changed_box(&cv, 0, 320, 0, 480).expect("ink");
        assert!(n > 1500, "only {} pixels", n);
        // the ink is a circle around the number: its box is centred on (84, 354) within one pixel
        assert!((minx + maxx + 1) as i32 - 168 >= -2 && (minx + maxx + 1) as i32 - 168 <= 2, "x box {}..{}", minx, maxx);
        assert!((miny + maxy + 1) as i32 - 708 >= -2 && (miny + maxy + 1) as i32 - 708 <= 2, "y box {}..{}", miny, maxy);
    }

    #[test]
    fn the_square_and_tick_frames_are_centred_on_the_number() {
        let sk = by_name("Preset 3").unwrap();
        for (style, cx) in [(GaugeStyle::Square, 84i32), (GaugeStyle::Square, 236), (GaugeStyle::Ticks, 84), (GaugeStyle::Ticks, 236)].iter() {
            let mut cv = Canvas::new(320, 480, [0.0, 0.0, 0.0]);
            static_gauge_frame(&mut cv, *cx, *style, &sk);
            let (minx, maxx, miny, maxy, _) = changed_box(&cv, 0, 320, 0, 480).expect("ink");
            let dx = (minx + maxx + 1) as i32 - 2 * *cx;
            let dy = (miny + maxy + 1) as i32 - 708;
            assert!(dx.abs() <= 2 && dy.abs() <= 2, "{:?} cx {}: box x {}..{} y {}..{}", style, cx, minx, maxx, miny, maxy);
        }
    }
}


#[cfg(test)]
mod opacity_tests {
    use super::*;

    fn st(opacity: u8) -> TileStyle {
        TileStyle { shape: TileShape::Square, corner: 0, border: 2, opacity, ..TileStyle::default() }
    }

    fn sk_with(op: u8) -> SkinParams {
        let mut sk = l99_core::skin::by_name("Preset 3").unwrap();
        sk.tile = Some(st(op));
        sk
    }

    #[test]
    fn the_body_alpha_follows_the_opacity_and_a_solid_tile_is_fully_opaque() {
        assert_eq!(body_alpha(&st(100)), 255.0);
        assert_eq!(body_alpha(&st(55)), 140.0);
        assert_eq!(body_alpha(&st(10)), 26.0);
        assert_eq!(body_alpha(&st(3)), 26.0, "a value below 10 is read as 10");
        assert!((opacity_factor(&st(55)) - 0.55).abs() < 1e-6);
    }

    #[test]
    fn a_tile_layer_has_a_see_through_body_and_a_solid_outline() {
        let t = styled_tile_layer(20, 20, &st(55), [34.0, 36.0, 54.0], [90.0, 170.0, 220.0]);
        let body = 10 * 20 + 10;
        let rim = 10 * 20;
        assert_eq!(t.a[body], 140.0);
        assert_eq!(t.a[rim], 255.0);
        assert_eq!([t.rgb[body * 3], t.rgb[body * 3 + 1], t.rgb[body * 3 + 2]], [34.0, 36.0, 54.0]);
        let solid = styled_tile_layer(20, 20, &st(100), [34.0, 36.0, 54.0], [90.0, 170.0, 220.0]);
        assert_eq!(solid.a[body], 255.0);
    }

    #[test]
    fn a_panel_on_the_page_mixes_its_body_with_the_picture_behind_it_and_keeps_the_outline() {
        let sk = sk_with(55);
        let mut cv = Canvas::new(40, 40, [200.0, 180.0, 160.0]);
        styled_panel_canvas(&mut cv, (5, 5, 34, 34), &sk, sk.tile.as_ref().unwrap(), false, Some([34.0, 36.0, 54.0]));
        assert_eq!(cv.get_u8(20, 20), [109u8, 101, 102], "the body is 55 percent panel colour over the picture");
        assert_eq!(cv.get_u8(5, 20), [sk.rim[0] as u8, sk.rim[1] as u8, sk.rim[2] as u8], "the outline is solid");
        assert_eq!(cv.get_u8(2, 2), [200u8, 180, 160], "outside the tile nothing changed");
        let solid = sk_with(100);
        let mut cv2 = Canvas::new(40, 40, [200.0, 180.0, 160.0]);
        styled_panel_canvas(&mut cv2, (5, 5, 34, 34), &solid, solid.tile.as_ref().unwrap(), false, Some([34.0, 36.0, 54.0]));
        assert_eq!(cv2.get_u8(20, 20), [34u8, 36, 54], "a solid tile covers the picture completely");
    }

    #[test]
    fn a_panel_layer_over_the_page_gives_the_same_picture_as_the_panel_drawn_on_the_page() {
        let sk = sk_with(55);
        let stl = sk.tile.as_ref().unwrap();
        let mut cv = Canvas::new(40, 40, [200.0, 180.0, 160.0]);
        let mut l = Layer::new(30, 30);
        styled_panel_layer(&mut l, (0, 0, 29, 29), &sk, stl, false, Some([34.0, 36.0, 54.0]));
        cv.over_layer(5, 5, &l);
        let mut cv2 = Canvas::new(40, 40, [200.0, 180.0, 160.0]);
        styled_panel_canvas(&mut cv2, (5, 5, 34, 34), &sk, stl, false, Some([34.0, 36.0, 54.0]));
        let mut worst = 0i32;
        for y in 0..40 {
            for x in 0..40 {
                let (a, b) = (cv.get_u8(x, y), cv2.get_u8(x, y));
                for k in 0..3 {
                    worst = worst.max((a[k] as i32 - b[k] as i32).abs());
                }
            }
        }
        assert!(worst <= 1, "the two ways of drawing differ by {} levels", worst);
    }
}

// ---- round R6: a see-through top status bar (skin field `status_opacity`) -----------------------------------------------------------------------------
/// The status bar opacity as a factor from 0.1 to 1.0.
pub fn status_factor(sk: &SkinParams) -> f32 {
    sk.status_opacity.max(10).min(100) as f32 / 100.0
}

/// The 26 rows of the status bar as they are before the plate is drawn (the picture of the skin, or the plain page colour); None when the bar is solid.
pub fn status_snapshot(cv: &Canvas, sk: &SkinParams) -> Option<Vec<f32>> {
    if sk.status_opacity >= 100 {
        return None;
    }
    let rows = 26usize.min(cv.h);
    Some(cv.px[0..cv.w * rows * 3].to_vec())
}

/// After the plate is drawn: mixes its rows with the snapshot, so that the picture shows through the bar by 1 - status_opacity. Nothing happens for a solid bar.
pub fn status_mix(cv: &mut Canvas, snap: &Option<Vec<f32>>, sk: &SkinParams) {
    if let Some(s) = snap {
        let k = status_factor(sk);
        let n = s.len().min(cv.px.len());
        for i in 0..n {
            cv.px[i] = rnd((cv.px[i] * k + s[i] * (1.0 - k)) as f64) as f32;
        }
    }
}

#[cfg(test)]
mod status_tests {
    use super::*;

    fn sk_with(op: u8) -> SkinParams {
        let mut sk = l99_core::skin::by_name("Preset 3").unwrap();
        sk.status_opacity = op;
        sk
    }

    #[test]
    fn a_solid_bar_takes_no_snapshot_and_leaves_the_plate_alone() {
        let sk = sk_with(100);
        let mut cv = Canvas::new(40, 40, [200.0, 180.0, 160.0]);
        let snap = status_snapshot(&cv, &sk);
        assert!(snap.is_none());
        cv.fill_rect_incl(0, 0, 39, 25, [34.0, 36.0, 54.0]);
        status_mix(&mut cv, &snap, &sk);
        assert_eq!(cv.get_u8(10, 10), [34u8, 36, 54]);
    }

    #[test]
    fn a_see_through_bar_mixes_the_plate_with_what_was_there_and_leaves_the_rest_of_the_page() {
        let sk = sk_with(55);
        let mut cv = Canvas::new(40, 40, [200.0, 180.0, 160.0]);
        let snap = status_snapshot(&cv, &sk);
        assert_eq!(snap.as_ref().map(|s| s.len()), Some(40 * 26 * 3));
        cv.fill_rect_incl(0, 0, 39, 25, [34.0, 36.0, 54.0]);
        cv.fill_rect_incl(0, 26, 39, 39, [1.0, 2.0, 3.0]);
        status_mix(&mut cv, &snap, &sk);
        assert_eq!(cv.get_u8(10, 10), [109u8, 101, 102], "55 percent plate over the picture");
        assert_eq!(cv.get_u8(39, 25), [109u8, 101, 102], "the last row of the bar");
        assert_eq!(cv.get_u8(10, 26), [1u8, 2, 3], "the page below the bar is not touched");
    }

    #[test]
    fn the_factor_is_read_from_ten_percent() {
        assert!((status_factor(&sk_with(55)) - 0.55).abs() < 1e-6);
        assert!((status_factor(&sk_with(100)) - 1.0).abs() < 1e-6);
        assert!((status_factor(&sk_with(3)) - 0.10).abs() < 1e-6, "a value below 10 is read as 10");
    }
}
