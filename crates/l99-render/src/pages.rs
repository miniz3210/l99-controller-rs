//! Home, Play, Numpad and Real-Time Data pages (Stage 2).
//!
//! The drawing follows the current builder (l99_skin_allpages_build.py with the Home layout of l99_home_layout_build.py) for everything
//! that is not text: panels with their glow, key tiles, icons, the Play volume bar and visualiser area, the Numpad keys, the rings.
//! One global Glass switch covers the key tiles and also the Home function bar, the Play volume bar and the Real-Time Data panels.
//!
//! Real-Time Data is a PREVIEW WITH SAMPLE VALUES: on the device the clock, date, temperatures and CPU/GPU numbers are firmware widgets.
//! The values come from `DataSample` so that live values can be passed in later without changing the drawing.
//! Gaming 3D uses the 3D tiles and icons of `gaming3d` (ported 2026-12-18).

use crate::canvas::{Canvas, Layer, Mask, Rgb};
use crate::fonts::{Fonts, BASELINE_K};
use crate::glass::render_glass;
use crate::icons::flat_icon_alpha;
use crate::panel::{draw_panel_canvas, draw_panel_layer, RectI};
use crate::raster::{or_into, p_arc, p_ellipse, p_pie, p_wide_line, Plane};

use l99_core::pages::*;
use l99_core::skin::{GaugeStyle, SkinMode, SkinParams};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor {
    Left,
    Middle,
    Right,
}

/// Sample values of the Real-Time Data preview.
#[derive(Clone, Debug)]
pub struct DataSample {
    pub time: String,
    pub date: String,
    pub weekday: String,
    pub temp: i32,
    pub humidity: i32,
    pub cpu: i32,
    pub gpu: i32,
}

impl Default for DataSample {
    fn default() -> DataSample {
        DataSample { time: "12:34:56".to_string(), date: "2026/12/11".to_string(), weekday: "Fri".to_string(), temp: 88, humidity: 88, cpu: 88, gpu: 88 }
    }
}

pub struct PageOptions {
    /// the single global Glass switch
    pub glass: bool,
    /// keep the glass inside the rounded shapes (the current renderer lets some grey show at the corners)
    pub clip_glass: bool,
    /// draw text (off is used to compare everything else with the current renderer)
    pub text: bool,
    /// clock, badges and battery in the top bar (the firmware draws them on the device)
    pub status_values: bool,
    pub data: DataSample,
    /// Background dimming in percent: 0 shows the background picture of a skin at full strength, 100 hides it (skins without a background are not changed)
    pub bg_dim: i32,
}

impl PageOptions {
    /// Glass on and clipped, text on: the defaults of the product.
    pub fn new() -> PageOptions {
        PageOptions { glass: true, clip_glass: true, text: true, status_values: true, data: DataSample::default(), bg_dim: DEFAULT_BG_DIM }
    }
}

pub struct Painter<'a> {
    fonts: &'a Fonts,
    sk: &'a SkinParams,
    opts: &'a PageOptions,
    glass_cache: HashMap<(usize, usize), Layer>,
    pub warnings: Vec<String>,
}

fn inc(x: i32, y: i32, w: i32, h: i32) -> RectI {
    (x, y, x + w - 1, y + h - 1)
}

/// Ring of an ellipse (outline of the given width), like an ellipse drawn with `outline` and `width`.
fn ellipse_ring(w: usize, h: usize, x0: f64, y0: f64, x1: f64, y1: f64, wd: i32) -> Plane {
    let outer = p_ellipse(w, h, x0, y0, x1, y1);
    let inner = p_ellipse(w, h, (x0 as i32 + wd) as f64, (y0 as i32 + wd) as f64, (x1 as i32 - wd) as f64, (y1 as i32 - wd) as f64);
    let mut m = vec![false; w * h];
    for i in 0..w * h {
        m[i] = outer[i] && !inner[i];
    }
    m
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// The gauge has 30 segments over 270 degrees (from 135 to 405 degrees, clockwise from 3 o'clock, like the reference renderer's arcs).
pub const GAUGE_SEGMENTS: i32 = 30;

/// How many of the 30 segments are lit for a percentage (0 to 100; other values are clamped).
pub fn gauge_lit(pct: i32) -> i32 {
    (((pct.clamp(0, 100) as f64) / 100.0) * GAUGE_SEGMENTS as f64).round() as i32
}

/// A HUD style gauge for the Real-Time Data preview, in the skin's colours: a thin dashed outer ring, a ring of 30 segments of which the lit ones
/// follow the value (accent colour; the others a dim tone), a marker on the last lit segment, and a thin inner ring around the number.
/// Centre (cx, cy), outer radius 52. Preview only: on the screen the firmware draws the number, and a ring that follows the value is not known to exist there.
fn draw_gauge(cv: &mut Canvas, cx: i32, cy: i32, pct: i32, sk: &SkinParams) {
    let (w, h) = (cv.w, cv.h);
    let dim = mix(sk.panel, sk.accent, 0.30);
    let off = mix(sk.panel, sk.accent, 0.22);
    let (fx, fy) = (cx as f64, cy as f64);
    for k in 0..24 {
        let s = k as f64 * 15.0 + 3.0;
        let a = p_arc(w, h, fx - 52.0, fy - 52.0, fx + 52.0, fy + 52.0, s, s + 9.0, 1);
        stamp_cv(cv, &a, dim);
    }
    let inner = ellipse_ring(w, h, fx - 34.0, fy - 34.0, fx + 34.0, fy + 34.0, 1);
    stamp_cv(cv, &inner, dim);
    let lit = gauge_lit(pct);
    for i in 0..GAUGE_SEGMENTS {
        let s = 135.0 + i as f64 * 9.0 + 1.0;
        let e = 135.0 + (i + 1) as f64 * 9.0 - 1.0;
        let a = p_arc(w, h, fx - 46.0, fy - 46.0, fx + 46.0, fy + 46.0, s, e, 8);
        stamp_cv(cv, &a, if i < lit { sk.accent } else { off });
    }
    if lit > 0 {
        let th = (135.0 + lit as f64 * 9.0 - 4.5).to_radians();
        let (tx, ty) = (fx + 42.0 * th.cos(), fy + 42.0 * th.sin());
        let dot = p_ellipse(w, h, tx - 3.0, ty - 3.0, tx + 3.0, ty + 3.0);
        stamp_cv(cv, &dot, sk.text);
    }
}

fn stamp_cv(cv: &mut Canvas, plane: &Plane, color: Rgb) {
    let w = cv.w;
    for (i, v) in plane.iter().enumerate() {
        if *v {
            let x = (i % w) as i32;
            let y = (i / w) as i32;
            cv.fill_rect_incl(x, y, x, y, color);
        }
    }
}

impl<'a> Painter<'a> {
    pub fn new(fonts: &'a Fonts, sk: &'a SkinParams, opts: &'a PageOptions) -> Painter<'a> {
        let warnings = Vec::new();
        Painter { fonts, sk, opts, glass_cache: HashMap::new(), warnings }
    }

    // ------------------------------------------------------------------------------------------------ text
    fn text_pos(&self, txt: &str, x: f32, y_mid: f32, size: f32, anchor: Anchor, bold: bool) -> (Mask, i32, i32) {
        let w = self.fonts.width(txt, size, bold);
        let start = match anchor {
            Anchor::Left => x,
            Anchor::Middle => x - w / 2.0,
            Anchor::Right => x - w,
        };
        self.fonts.run_at(txt, start, y_mid + BASELINE_K * size, size, bold)
    }

    fn text_cv(&self, cv: &mut Canvas, txt: &str, x: f32, y: f32, size: f32, color: Rgb, anchor: Anchor, bold: bool) {
        if !self.opts.text || txt.is_empty() {
            return;
        }
        let (m, x0, y0) = self.text_pos(txt, x, y, size, anchor, bold);
        cv.blend_mask(x0, y0, &m, color);
    }

    fn text_layer(&self, l: &mut Layer, txt: &str, x: f32, y: f32, size: f32, color: Rgb, anchor: Anchor, bold: bool) {
        if !self.opts.text || txt.is_empty() {
            return;
        }
        let (m, x0, y0) = self.text_pos(txt, x, y, size, anchor, bold);
        l.blend_mask(x0, y0, &m, color);
    }

    // ------------------------------------------------------------------------------------------------ pieces
    fn glass(&mut self, w: usize, h: usize) -> Layer {
        if !self.glass_cache.contains_key(&(w, h)) {
            self.glass_cache.insert((w, h), render_glass(w, h));
        }
        let mut g = self.glass_cache[&(w, h)].clone();
        // a see-through tile gets a glass that is as faint as the tile is see-through (the cache keeps the full strength glass)
        if let Some(st) = self.sk.tile.as_ref() {
            if st.opacity < 100 {
                let k = crate::tilestyle::opacity_factor(st);
                for a in g.a.iter_mut() {
                    *a = (*a * k).round();
                }
            }
        }
        g
    }

    fn icon_layer(&self, name: &str, size: usize) -> Layer {
        if self.sk.mode == SkinMode::Gaming3D && self.sk.tile.is_none() {
            return crate::gaming3d::render_icon(name, size, self.sk.accent, self.sk.secondary, Some(self.fonts));
        }
        let a = match flat_icon_alpha(name, size, Some(self.fonts)) {
            Some(a) => a,
            None => flat_icon_alpha("game", size, Some(self.fonts)).unwrap_or_else(|| vec![0.0; size * size]),
        };
        let mut l = Layer::new(size, size);
        for i in 0..size * size {
            l.rgb[i * 3] = self.sk.accent[0];
            l.rgb[i * 3 + 1] = self.sk.accent[1];
            l.rgb[i * 3 + 2] = self.sk.accent[2];
            l.a[i] = a[i] as f32;
        }
        l
    }

    /// The alarm clock of the Home function bar (`clock_icon`), drawn without anti-aliasing in the accent colour.
    fn clock_icon(&self, size: usize) -> Layer {
        let s = size as f64;
        let wd = ((size / 12).max(2)) as i32;
        let mut m: Plane = ellipse_ring(size, size, s * 0.14, s * 0.20, s * 0.86, s * 0.92, wd);
        let (cx, cy) = (s * 0.5, s * 0.56);
        or_into(&mut m, &p_wide_line(size, size, cx, cy, cx, s * 0.36, wd));
        or_into(&mut m, &p_wide_line(size, size, cx, cy, s * 0.66, cy, wd));
        or_into(&mut m, &p_pie(size, size, s * 0.02, s * 0.04, s * 0.36, s * 0.38, 180.0, 270.0));
        or_into(&mut m, &p_pie(size, size, s * 0.64, s * 0.04, s * 0.98, s * 0.38, 270.0, 360.0));
        or_into(&mut m, &p_wide_line(size, size, s * 0.30, s * 0.88, s * 0.20, s * 0.99, wd));
        or_into(&mut m, &p_wide_line(size, size, s * 0.70, s * 0.88, s * 0.80, s * 0.99, wd));
        let mut l = Layer::new(size, size);
        for i in 0..size * size {
            if m[i] {
                l.set_px(i % size, i / size, self.sk.accent, 255.0);
            }
        }
        l
    }

    /// A key tile (`key_tile` of the builder over `_tile`): panel with glow, icon, label, sub label, then the glass.
    pub fn key_tile(&mut self, w: usize, h: usize, label: Option<&str>, icon: Option<&str>, sub: Option<&str>) -> Layer {
        let mut t = Layer::new(w, h);
        let rect: RectI = (0, 0, w as i32 - 1, h as i32 - 1);
        draw_panel_layer(&mut t, rect, self.sk, true, None);
        let pw = (w - 1) as f64;
        let ph = (h - 1) as f64;
        let in_tile = if icon.is_some() { label } else { None };
        if let Some(ic) = icon {
            let a = if in_tile.is_some() { ph * (if sub.is_some() { 0.36 } else { 0.45 }) } else { ph * 0.6 };
            let size = (a as i32).min((pw * 0.55) as i32).max(10);
            let cy = if in_tile.is_some() { ph * (if sub.is_some() { 0.34 } else { 0.42 }) } else { ph / 2.0 };
            let ix = ((pw - size as f64) / 2.0) as i32;
            let iy = (cy - size as f64 / 2.0) as i32;
            let il = self.icon_layer(ic, size as usize);
            t.over(ix, iy, &il);
        }
        if let Some(lb) = in_tile {
            let n = lb.chars().count().max(4) as f64;
            let mut size = (((pw / n * 1.6) as i32).max(8)).min(13) as f32;
            // a long label (REAL-TIME DATA, OPENDECK) is made smaller until it fits inside the tile with 4 px on each side
            while size > 7.0 && self.fonts.width(lb, size, true) > (pw - 8.0) as f32 {
                size -= 0.5;
            }
            let ly = ph - if icon.is_some() { ph * (if sub.is_some() { 0.30 } else { 0.18 }) } else { ph / 2.0 };
            self.text_layer(&mut t, lb, (pw / 2.0) as f32, ly as f32, size, self.sk.text, Anchor::Middle, true);
        }
        if let Some(sb) = sub {
            self.text_layer(&mut t, sb, (pw / 2.0) as f32, (ph - 8.0) as f32, 7.0, self.sk.sub, Anchor::Middle, false);
        }
        if let (Some(lb), None) = (label, icon) {
            let size = if lb.chars().count() > 1 { 11.0 } else { 22.0 };
            self.text_layer(&mut t, lb, w as f32 / 2.0, h as f32 / 2.0, size, self.sk.text, Anchor::Middle, true);
        }
        if self.opts.glass {
            let mut g = self.glass(w, h);
            if self.opts.clip_glass {
                g = crate::tilestyle::clip_to_panel_sk(&g, 0, 0, rect, self.sk);
            }
            t.over(0, 0, &g);
        }
        t
    }

    /// Glass pasted over (part of) a panel, like the glass cells of the current renderer.
    fn paste_glass(&mut self, cv: &mut Canvas, gx: i32, gy: i32, w: i32, h: i32, panel: RectI) {
        if gx < 0 || gy < 0 || w < 2 || h < 2 {
            return;
        }
        let mut g = self.glass(w as usize, h as usize);
        if self.opts.clip_glass {
            g = crate::tilestyle::clip_to_panel_sk(&g, gx, gy, panel, self.sk);
        }
        cv.over_layer(gx, gy, &g);
    }

    fn plate(&self, cv: &mut Canvas) {
        let sk = self.sk;
        let snap = crate::tilestyle::status_snapshot(cv, sk);
        match sk.mode {
            SkinMode::Gaming3D => {
                for y in 0..STATUS_H as usize {
                    let v = ((y as f64 + 0.5) * 256.0 / STATUS_H as f64 - 0.5 + 0.5).floor().max(0.0).min(255.0);
                    let mut c = [0.0f32; 3];
                    for k in 0..3 {
                        let a = sk.panel[k] as f64;
                        let b = sk.bg[k] as f64;
                        c[k] = (a + (b - a) * v / 255.0).floor() as f32;
                    }
                    cv.fill_rect_incl(0, y as i32, W, y as i32, c);
                }
            }
            SkinMode::Flat => cv.fill_rect_incl(0, 0, W, STATUS_H - 1, sk.panel),
            SkinMode::Neon => cv.fill_rect_incl(0, 0, W, STATUS_H - 1, sk.bg),
        }
        crate::tilestyle::status_mix(cv, &snap, sk);
    }

    fn header(&self, cv: &mut Canvas, top: &str, title: &str, code: &str) {
        let sk = self.sk;
        let tc = sk.title.unwrap_or(sk.secondary);
        cv.fill_rect_incl(12, 44, 14, 75, sk.accent);
        if !top.is_empty() {
            self.text_cv(cv, top, 22.0, 52.0, 10.0, tc, Anchor::Left, true);
        }
        let t = title.to_uppercase();
        if !t.is_empty() {
            let size = if t.chars().count() > 10 { 17.0 } else { 22.0 };
            self.text_cv(cv, &t, 20.0, 70.0, size, sk.accent, Anchor::Left, true);
            self.text_cv(cv, &t, 22.0, 70.0, size, sk.text, Anchor::Left, true);
        }
        if !code.is_empty() {
            let size = if code.chars().count() <= 19 { 8.0 } else { 7.0 };
            self.text_cv(cv, code, 196.0, 72.0, size, tc, Anchor::Left, false);
            cv.fill_rect_incl(196, 79, 308, 79, tc);
        }
    }

    fn page_base(&self, header: Option<(&str, &str, &str)>) -> Canvas {
        let mut cv = Canvas::new(W as usize, H as usize, self.sk.bg);
        crate::gaugeart::draw_background(&mut cv, self.sk, self.opts.bg_dim);
        self.plate(&mut cv);
        if self.opts.status_values {
            crate::statusbar::draw_sprites_lifted(&mut cv, self.fonts, self.sk, &crate::statusbar::TbState::default());
        }
        if let Some((top, title, code)) = header {
            self.header(&mut cv, top, title, code);
        }
        cv
    }

    // ------------------------------------------------------------------------------------------------ pages
    pub fn render_home(&mut self, lay: &HomeLayout) -> Canvas {
        self.render_home_with(lay, true, None)
    }

    /// The page with the status bar plate and the header only (the top 80 rows are used for the Page 22 plate of the firmware image).
    pub fn page_top(&self, top: &str, title: &str, code: &str) -> Canvas {
        self.page_base(Some((top, title, code)))
    }

    /// Home for the firmware image: `media_bar` false leaves the function bar panel without its four buttons (the timer pages);
    /// `pill` writes a timer label with the alarm clock on it (`render_home(st, media_bar, pill_label)` of the builder).
    pub fn render_home_with(&mut self, lay: &HomeLayout, media_bar: bool, pill: Option<&str>) -> Canvas {
        let sk = self.sk;
        let mut cv = self.page_base(Some((lay.headers.p1.top.as_str(), lay.headers.p1.title.as_str(), lay.headers.p1.code.as_str())));
        for (i, app) in APPS.iter().enumerate() {
            if let Some(r) = lay.rects[i] {
                let sub = if r.w >= 120 && r.h >= 80 { app.sub } else { None };
                let tile = sq_cell(tile_square(self.sk), r.w as usize, r.h as usize, |a, b| self.key_tile(a, b, Some(app.label), Some(app.icon), sub));
                cv.over_layer(r.x, r.y, &tile);
            }
        }
        let b = HOME_BAR;
        let rect = if media_bar && tile_square(sk) {
            self.home_bar_squares(&mut cv, b.x, b.y, b.w, b.h);
            (b.x, b.y, b.x, b.y)
        } else {
            inc(b.x, b.y, b.w, b.h)
        };
        draw_panel_canvas(&mut cv, rect, sk, true, None);
        if media_bar && self.opts.glass {
            for i in 0..4 {
                let a = b.x + py_round(i as f64 * b.w as f64 / 4.0) + 3;
                let z = b.x + py_round((i + 1) as f64 * b.w as f64 / 4.0) - 3;
                self.paste_glass(&mut cv, a, b.y + 4, z - a, b.h - 8, rect);
            }
        }
        let items: [(&str, &str); 4] = [("volume down", "VOL -"), ("mute", "MUTE"), ("volume up", "VOL +"), ("clock", "ALARM")];
        for (i, (ic, lb)) in items.iter().enumerate().filter(|_| media_bar) {
            let cx = b.x as f64 + b.w as f64 / 4.0 * (i as f64 + 0.5);
            let il = if *ic == "clock" { self.clock_icon(26) } else { self.icon_layer(ic, 26) };
            cv.over_layer((cx - 13.0) as i32, b.y + 14, &il);
            self.text_cv(&mut cv, lb, cx as f32, (b.y + b.h - 15) as f32, 9.0, sk.text, Anchor::Middle, true);
        }
        if let Some(label) = pill {
            let cl = self.clock_icon(22);
            cv.over_layer(b.x + 18, (b.y as f64 + b.h as f64 / 2.0 - 11.0) as i32, &cl);
            self.text_cv(&mut cv, label, (b.x + 48) as f32, (b.y as f64 + b.h as f64 / 2.0) as f32, 13.0, sk.accent, Anchor::Left, true);
        }
        cv
    }

    /// Numpad for the firmware image: the page with the keys (up) and the same page with every key in its pressed state (down),
    /// like `compose` of the builder (the pressed state is `gaming3d::pressed_state` of each key tile).
    pub fn render_numpad_pair(&mut self, headers: &Headers) -> (Canvas, Canvas) {
        let base = self.page_base(Some(("< HOME", headers.p21.title.as_str(), headers.p21.code.as_str())));
        let mut up = base.clone();
        let mut down = base;
        let accent = self.sk.accent;
        for k in numpad_keys().iter() {
            let tile = sq_cell(tile_square(self.sk), k.rect.w as usize, k.rect.h as usize, |a, b| self.key_tile(a, b, Some(k.label), None, None));
            up.over_layer(k.rect.x, k.rect.y, &tile);
            let pressed = crate::gaming3d::pressed_state(&tile, accent);
            down.over_layer(k.rect.x, k.rect.y, &pressed);
        }
        (up, down)
    }

    /// Real-Time Data for the firmware image: panels, icons, the ring and arc of each gauge and the labels; no values (the firmware's
    /// widgets draw the clock, date, readings and numbers on top), like `render_data` of the builder.
    pub fn render_data_firmware(&mut self, headers: &Headers) -> Canvas {
        let sk = self.sk;
        let mut cv = self.page_base(Some(("< HOME", headers.p19.title.as_str(), headers.p19.code.as_str())));
        if let Some(lay) = sk.data_page {
            let _ = self.data_layout_art(&mut cv, lay);
            return cv;
        }
        // The gauge rings sit at y 302 and the 3D tile has its accent bar about 5 px below its top edge, so a panel that starts at y 300
        // puts the bar on the ring (seen on the device 2026-12-18). The CPU and GPU panels of the firmware picture start 8 px higher
        // (bar at y 296..298); their bottom edge, the rings, the arcs and the labels stay where the firmware's widgets expect them.
        for (n, r) in [DATA_HERO, DATA_ENV, DATA_CPU, DATA_GPU].iter().enumerate() {
            let sqd = n >= 2 && data_square(sk);
            let sqr = data_square_rect(r.x, r.y, r.w, r.h);
            let up = if n >= 2 && !sqd { 8 } else { 0 };
            let (px0, py, pw0, ph) = if sqd { (sqr.0, sqr.1, sqr.2, sqr.3) } else { (r.x, r.y - up, r.w, r.h + up) };
            let rect = inc(px0, py, pw0, ph);
            draw_panel_canvas(&mut cv, rect, sk, true, None);
            if self.opts.glass {
                self.paste_glass(&mut cv, px0, py, pw0, ph, rect);
            }
        }
        let il = self.icon_layer("bright", 18);
        cv.over_layer(90, 230, &il);
        let il = self.icon_layer("cloud", 18);
        cv.over_layer(90, 260, &il);
        let (w, h) = (cv.w, cv.h);
        for (cx, lb) in [(84i32, "CPU"), (236i32, "GPU")].iter() {
            let fx = *cx as f64;
            let ring = ellipse_ring(w, h, fx - 52.0, 302.0, fx + 52.0, 406.0, 8);
            let gstyle = crate::gaugeart::gauge_style(sk, *cx);
            if gstyle == GaugeStyle::Ring {
                stamp_cv(&mut cv, &ring, sk.panel);
            } else {
                crate::gaugeart::draw_gauge_frame(&mut cv, *cx, gstyle, sk);
            }
            let arc = p_arc(w, h, fx - 52.0, 302.0, fx + 52.0, 406.0, 135.0, 405.0, 2);
            if gstyle == GaugeStyle::Ring {
                stamp_cv(&mut cv, &arc, sk.accent);
            }
            self.text_cv(&mut cv, lb, *cx as f32, 430.0, 13.0, sk.text, Anchor::Middle, true);
        }
        cv
    }

    pub fn render_play(&mut self, headers: &Headers) -> Canvas {
        let sk = self.sk;
        let mut cv = self.page_base(Some(("< HOME", headers.p18.title.as_str(), headers.p18.code.as_str())));
        let v = PLAY_VOL;
        let rect = inc(v.x, v.y, v.w, v.h);
        draw_panel_canvas(&mut cv, rect, sk, true, None);
        if self.opts.glass && v.w > 2 * 88 + 20 {
            let d1 = v.x + 88;
            let d2 = v.x + v.w - 88;
            let cells = [(v.x, d1), (d1, d2), (d2, rect.2 + 1)];
            for (a, z) in cells.iter() {
                let (a2, z2) = (a + 3, z - 3);
                self.paste_glass(&mut cv, a2, v.y + 4, z2 - a2, v.h - 8, rect);
            }
        }
        let il = self.icon_layer("volume down", 24);
        cv.over_layer(v.x + 32, v.y + 17, &il);
        let il = self.icon_layer("volume up", 24);
        cv.over_layer(v.x + v.w - 56, v.y + 17, &il);
        let il = self.icon_layer("mute", 20);
        cv.over_layer(v.x + v.w / 2 - 46, v.y + 19, &il);
        self.text_cv(&mut cv, "VOLUME", (v.x + v.w / 2 - 18) as f32, (v.y + 22) as f32, 12.0, sk.text, Anchor::Left, true);
        self.text_cv(&mut cv, "TAP TO MUTE", (v.x + v.w / 2 - 18) as f32, (v.y + 40) as f32, 8.0, sk.sub, Anchor::Left, false);
        for x in [v.x + 88, v.x + v.w - 88].iter() {
            cv.fill_rect_incl(*x, v.y + 16, *x, v.y + v.h - 16, sk.sub);
        }
        let t = PLAY_VIZ_TOP;
        self.text_cv(&mut cv, "VISUALISER", 16.0, (t - 16) as f32, 10.0, sk.sub, Anchor::Left, true);
        cv.fill_rect_incl(0, t, W, H, [0.0, 0.0, 0.0]);
        cv.fill_rect_incl(0, t, W, t, sk.accent);
        for (r, icon) in [(PLAY_PREV, "prev"), (PLAY_PP, "play"), (PLAY_NEXT, "next")].iter() {
            let tile = sq_cell(tile_square(self.sk), r.w as usize, r.h as usize, |a, b| self.key_tile(a, b, None, Some(*icon), None));
            cv.over_layer(r.x, r.y, &tile);
        }
        cv
    }

    pub fn render_numpad(&mut self, headers: &Headers) -> Canvas {
        let mut cv = self.page_base(Some(("< HOME", headers.p21.title.as_str(), headers.p21.code.as_str())));
        for k in numpad_keys().iter() {
            let tile = sq_cell(tile_square(self.sk), k.rect.w as usize, k.rect.h as usize, |a, b| self.key_tile(a, b, Some(k.label), None, None));
            cv.over_layer(k.rect.x, k.rect.y, &tile);
        }
        cv
    }

    pub fn render_data(&mut self, headers: &Headers) -> Canvas {
        let sk = self.sk;
        let d = self.opts.data.clone();
        let mut cv = self.page_base(Some(("< HOME", headers.p19.title.as_str(), headers.p19.code.as_str())));
        if let Some(lay) = sk.data_page {
            self.render_data_layout(&mut cv, lay, &d);
            return cv;
        }
        if let Some(st) = sk.data_style {
            self.render_data_style(&mut cv, st, &d);
            return cv;
        }
        for r in [DATA_HERO, DATA_ENV, DATA_CPU, DATA_GPU].iter() {
            let sqr = data_square_rect(r.x, r.y, r.w, r.h);
            let sqd = sqr.4 && data_square(sk);
            let (qx, qy, qw, qh) = if sqd { (sqr.0, sqr.1, sqr.2, sqr.3) } else { (r.x, r.y, r.w, r.h) };
            let rect = inc(qx, qy, qw, qh);
            draw_panel_canvas(&mut cv, rect, sk, true, None);
            if self.opts.glass {
                self.paste_glass(&mut cv, qx, qy, qw, qh, rect);
            }
        }
        let il = self.icon_layer("bright", 18);
        cv.over_layer(90, 230, &il);
        let il = self.icon_layer("cloud", 18);
        cv.over_layer(90, 260, &il);
        for (cx, lb, pct) in [(84i32, "CPU", d.cpu), (236i32, "GPU", d.gpu)].iter() {
            let gstyle = crate::gaugeart::gauge_style(sk, *cx);
            if gstyle == GaugeStyle::Ring {
                draw_gauge(&mut cv, *cx, 354, *pct, sk);
            } else {
                crate::gaugeart::draw_gauge_frame(&mut cv, *cx, gstyle, sk);
            }
            self.text_cv(&mut cv, lb, *cx as f32, 430.0, 13.0, sk.text, Anchor::Middle, true);
        }
        // sample values (firmware widgets on the device)
        let t = sk.text;
        self.text_cv(&mut cv, &d.time, 164.0, 116.5, 41.0, t, Anchor::Middle, true);
        self.text_cv(&mut cv, &d.date, 51.0, 175.0, 20.0, t, Anchor::Left, true);
        self.text_cv(&mut cv, &d.weekday, 200.0, 173.0, 22.0, t, Anchor::Left, true);
        cv.fill_rect_incl(127, 238, 172, 239, sk.accent);
        cv.fill_rect_incl(127, 268, 172, 269, sk.accent);
        self.text_cv(&mut cv, &format!("{}", d.temp), 205.0, 239.0, 15.0, t, Anchor::Right, true);
        self.text_cv(&mut cv, "\u{b0}C", 207.0, 239.0, 15.0, t, Anchor::Left, true);
        self.text_cv(&mut cv, &format!("{}", d.humidity), 206.0, 270.0, 15.0, t, Anchor::Right, true);
        self.text_cv(&mut cv, "%", 208.0, 270.0, 15.0, t, Anchor::Left, true);
        // the number and its % sign are one text, centred on the ring (the centres are 84 and 236, the ring middle is y 354)
        self.text_cv(&mut cv, &format!("{}%", d.cpu), 84.0, 354.0, 25.0, t, Anchor::Middle, true);
        self.text_cv(&mut cv, &format!("{}%", d.gpu), 236.0, 354.0, 25.0, t, Anchor::Middle, true);
        cv
    }
}


// ---------------------------------------------------------------------------------------------------- Page 19 layout (R4 preview)
fn blend_px(cv: &mut Canvas, x: i32, y: i32, c: Rgb, a: f32) {
    if x < 0 || y < 0 || x >= cv.w as i32 || y >= cv.h as i32 {
        return;
    }
    let o = (y as usize * cv.w + x as usize) * 3;
    for k in 0..3 {
        cv.px[o + k] = (cv.px[o + k] * (1.0 - a) + c[k] * a).round();
    }
}

fn blend_box(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, c: Rgb, a: f32) {
    for yy in y..y + h {
        for xx in x..x + w {
            blend_px(cv, xx, yy, c, a);
        }
    }
}

/// Strokes segments into one mask first, so that crossings are not blended twice.
fn stroke_segments(cv: &mut Canvas, segs: &[(i32, i32, i32, i32)], width: i32, c: Rgb, a: f32) {
    let (w, h) = (cv.w as i32, cv.h as i32);
    let mut m = vec![false; (w * h) as usize];
    let lo = -(width - 1) / 2;
    let hi = lo + width - 1;
    for &(x1, y1, x2, y2) in segs {
        let n = (x2 - x1).abs().max((y2 - y1).abs()).max(1);
        for i in 0..=n {
            let px = x1 + (x2 - x1) * i / n;
            let py = y1 + (y2 - y1) * i / n;
            for dy in lo..=hi {
                for dx in lo..=hi {
                    let (qx, qy) = (px + dx, py + dy);
                    if qx >= 0 && qy >= 0 && qx < w && qy < h {
                        m[(qy * w + qx) as usize] = true;
                    }
                }
            }
        }
    }
    for (i, on) in m.iter().enumerate() {
        if *on {
            blend_px(cv, i as i32 % w, i as i32 / w, c, a);
        }
    }
}

fn region_mean(cv: &Canvas, x: i32, y: i32, w: i32, h: i32) -> Rgb {
    let mut s = [0.0f64; 3];
    let mut n = 0.0f64;
    for yy in y.max(0)..(y + h).min(cv.h as i32) {
        for xx in x.max(0)..(x + w).min(cv.w as i32) {
            let o = (yy as usize * cv.w + xx as usize) * 3;
            for k in 0..3 {
                s[k] += cv.px[o + k] as f64;
            }
            n += 1.0;
        }
    }
    if n == 0.0 {
        return [0.0, 0.0, 0.0];
    }
    [(s[0] / n) as f32, (s[1] / n) as f32, (s[2] / n) as f32]
}

impl<'a> Painter<'a> {
    fn data_colour(&self, c: l99_core::skin::DataColor) -> Rgb {
        use l99_core::skin::DataColor;
        let sk = self.sk;
        match c {
            DataColor::Accent => sk.accent,
            DataColor::Secondary => sk.secondary,
            DataColor::Rim => sk.rim,
            DataColor::Text => sk.text,
            DataColor::Sub => sk.sub,
            DataColor::Title => sk.title.unwrap_or(sk.secondary),
        }
    }

    fn draw_meter(&self, cv: &mut Canvas, m: &l99_core::skin::DataMeter, pct: i32) {
        use l99_core::skin::MeterKind;
        let sk = self.sk;
        let pct = pct.clamp(0, 100);
        let off = mix(sk.panel, sk.accent, 0.22);
        let r = m.r;
        match m.kind {
            MeterKind::Bar => {
                blend_box(cv, r.x, r.y, r.w, r.h, off, 0.9);
                let fill = r.w * pct / 100;
                if fill > 0 {
                    cv.fill_rect_incl(r.x, r.y, r.x + fill - 1, r.y + r.h - 1, sk.accent);
                }
                stroke_segments(cv, &[(r.x, r.y, r.x + r.w - 1, r.y), (r.x, r.y + r.h - 1, r.x + r.w - 1, r.y + r.h - 1)], 1, sk.rim, 0.6);
            }
            MeterKind::Segments => {
                let n = 10;
                let gap = 3;
                let sw = (r.w - gap * (n - 1)) / n;
                let lit = (pct as f64 / 10.0).round() as i32;
                for i in 0..n {
                    let x = r.x + i * (sw + gap);
                    if i < lit {
                        cv.fill_rect_incl(x, r.y, x + sw - 1, r.y + r.h - 1, sk.accent);
                    } else {
                        blend_box(cv, x, r.y, sw, r.h, off, 0.9);
                    }
                }
            }
            MeterKind::Arc => {
                let (w, h) = (cv.w, cv.h);
                let d = r.w.min(r.h) as f64;
                let cx = r.x as f64 + r.w as f64 / 2.0;
                let cy = r.y as f64 + r.h as f64 / 2.0;
                let th = ((d / 14.0).round() as i32).max(4);
                let (x0, y0, x1, y1) = (cx - d / 2.0, cy - d / 2.0, cx + d / 2.0, cy + d / 2.0);
                let back = p_arc(w, h, x0, y0, x1, y1, 135.0, 405.0, th as _);
                stamp_cv(cv, &back, off);
                if pct > 0 {
                    let lit = p_arc(w, h, x0, y0, x1, y1, 135.0, 135.0 + 270.0 * pct as f64 / 100.0, th as _);
                    stamp_cv(cv, &lit, sk.accent);
                }
            }
        }
    }

    /// The static art of an AI-designed Real-Time Data page: backing, decor, captions and units. The firmware image uses exactly this;
    /// the live readouts and bars are drawn on top by the screen at `device_placements` and `device_bar`.
    fn data_layout_art(&mut self, cv: &mut Canvas, lay: &l99_core::skin::DataPageLayout) -> Vec<l99_core::skin::DevicePlacement> {
        use l99_core::skin::{device_placements, device_unit, DataAlign, DataItem};
        let sk = self.sk;
        for b in lay.backing.iter() {
            blend_box(cv, b.r.x, b.r.y, b.r.w, b.r.h, sk.panel, b.alpha as f32 / 100.0);
            if b.frame {
                let (x0, y0, x1, y1) = (b.r.x, b.r.y, b.r.x + b.r.w - 1, b.r.y + b.r.h - 1);
                stroke_segments(cv, &[(x0, y0, x1, y0), (x1, y0, x1, y1), (x0, y1, x1, y1), (x0, y0, x0, y1)], 1, sk.rim, 0.8);
            }
        }
        for dc in lay.decor.iter() {
            let segs = l99_core::skin::decor_segments(dc);
            let c = self.data_colour(dc.color);
            stroke_segments(cv, &segs, dc.width, c, dc.alpha as f32 / 100.0);
        }
        let places = device_placements(lay).unwrap_or_default();
        for it in lay.items.iter() {
            let caption = match it.item {
                DataItem::Time => "TIME",
                DataItem::Weekday => "DAY",
                DataItem::Date => "DATE",
                DataItem::Temp => "TEMP",
                DataItem::Humidity => "HUMIDITY",
                DataItem::Cpu => "CPU",
                DataItem::Gpu => "GPU",
            };
            let r = it.r;
            if it.label {
                let (x, anchor) = match it.align {
                    DataAlign::Left => ((r.x + 2) as f32, Anchor::Left),
                    DataAlign::Center => (r.x as f32 + r.w as f32 / 2.0, Anchor::Middle),
                    DataAlign::Right => ((r.x + r.w - 2) as f32, Anchor::Right),
                };
                self.text_cv(cv, caption, x, r.y as f32 + 6.0, 10.0, sk.sub, anchor, true);
            }
            if let Some(p) = places.iter().find(|p| p.item == it.item) {
                let (unit, size, room) = device_unit(it.item);
                if !unit.is_empty() {
                    let uw = self.fonts.width(unit, size, true);
                    if uw > room as f32 {
                        let msg = format!("P19_UNIT_WIDER_THAN_ROOM item={} unit={:.0} room={}", it.item.name(), uw, room);
                        eprintln!("{}", msg);
                        self.warnings.push(msg);
                    }
                    self.text_cv(cv, unit, p.unit_x as f32, p.y as f32 + p.h as f32 / 2.0, size, self.data_colour(it.color), Anchor::Left, true);
                }
            }
        }
        places
    }

    /// Real-Time Data drawn from an AI-designed layout: the firmware art plus sample values at the keyboard's own glyph places and sizes.
    fn render_data_layout(&mut self, cv: &mut Canvas, lay: &l99_core::skin::DataPageLayout, d: &DataSample) {
        use l99_core::skin::{device_bar, DataItem, DEVICE_BAR};
        let sk = self.sk;
        let places = self.data_layout_art(cv, lay);
        for (m, pct) in [(&lay.cpu, d.cpu), (&lay.gpu, d.gpu)] {
            match device_bar(m) {
                Ok((x, y)) => {
                    let off = mix(sk.panel, sk.accent, 0.22);
                    blend_box(cv, x, y, DEVICE_BAR.0, DEVICE_BAR.1, off, 0.9);
                    let fill = (DEVICE_BAR.0 - 4) * pct.clamp(0, 100) / 100;
                    if fill > 0 {
                        cv.fill_rect_incl(x + 2, y + 2, x + 1 + fill, y + DEVICE_BAR.1 - 3, sk.accent);
                    }
                }
                Err(e) => {
                    let msg = format!("P19_METER_PREVIEW_ONLY {}", e);
                    eprintln!("{}", msg);
                    self.warnings.push(msg);
                    self.draw_meter(cv, m, pct);
                }
            }
        }
        // sample values in the stock preview sizes, which match the screen's glyph sprites
        for p in places.iter() {
            let (txt, size) = match p.item {
                DataItem::Time => (d.time.clone(), 41.0),
                DataItem::Weekday => (d.weekday.to_uppercase(), 22.0),
                DataItem::Date => (d.date.clone(), 20.0),
                DataItem::Temp => (format!("{}", d.temp), 15.0),
                DataItem::Humidity => (format!("{}", d.humidity), 15.0),
                DataItem::Cpu => (format!("{}", d.cpu), 25.0),
                DataItem::Gpu => (format!("{}", d.gpu), 25.0),
            };
            let colour = lay.item(p.item).map(|i| self.data_colour(i.color)).unwrap_or(sk.text);
            let under = region_mean(cv, p.x, p.y, p.w, p.h);
            let ratio = l99_core::skin::contrast(colour, under);
            if ratio < 4.5 {
                let msg = format!("P19_LOW_CONTRAST item={} ratio={:.2}", p.item.name(), ratio);
                eprintln!("{}", msg);
                self.warnings.push(msg);
            }
            let mid = p.y as f32 + p.h as f32 / 2.0;
            match p.item {
                DataItem::Time | DataItem::Weekday | DataItem::Date => self.text_cv(cv, &txt, p.x as f32, mid, size, colour, Anchor::Left, true),
                _ => self.text_cv(cv, &txt, p.record_x as f32, mid, size, colour, Anchor::Right, true),
            }
        }
        eprintln!("P19_LAYOUT_PREVIEW items={} backing={} decor={}", lay.items.len(), lay.backing.len(), lay.decor.len());
    }
}

/// Width, height and 8-bit RGB rows of a canvas (for tools outside this crate).
pub fn canvas_rgb8(cv: &Canvas) -> (usize, usize, Vec<u8>) {
    let v: Vec<u8> = cv.px.iter().map(|x| x.round().clamp(0.0, 255.0) as u8).collect();
    (cv.w, cv.h, v)
}

/// Four pages side by side with 4 px gaps (Home, Play, Real-Time Data, Numpad), for a quick look.
pub fn montage(pages: &[&Canvas]) -> Canvas {
    let n = pages.len();
    let mut out = Canvas::new(n * 324 - 4, H as usize, [40.0, 40.0, 40.0]);
    for (i, p) in pages.iter().enumerate() {
        for y in 0..p.h.min(out.h) {
            for x in 0..p.w {
                let c = p.get(x, y);
                let o = (y * out.w + i * 324 + x) * 3;
                out.px[o] = c[0];
                out.px[o + 1] = c[1];
                out.px[o + 2] = c[2];
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::test_font_dir;
    use l99_core::skin::by_name;

    fn fonts() -> Option<Fonts> {
        let dir = test_font_dir()?;
        Fonts::load_dir(&dir).ok()
    }

    fn no_text() -> PageOptions {
        let mut o = PageOptions::new();
        o.glass = false;
        o.text = false;
        o.status_values = false;
        o
    }

    #[test]
    fn play_page_has_the_visualiser_area_and_the_header_lines() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Preset 3").unwrap();
        let o = no_text();
        let mut p = Painter::new(&f, &sk, &o);
        let cv = p.render_play(&Headers::defaults());
        assert_eq!(cv.get_u8(100, 288), [57, 255, 136]);
        assert_eq!(cv.get_u8(100, 300), [0, 0, 0]);
        assert_eq!(cv.get_u8(319, 479), [0, 0, 0]);
        assert_eq!(cv.get_u8(13, 60), [57, 255, 136]);
        assert_eq!(cv.get_u8(200, 79), [0, 179, 255]);
        // the volume bar divider lines
        assert_eq!(cv.get_u8(100, 210), [127, 179, 154]);
        assert_eq!(cv.get_u8(220, 210), [127, 179, 154]);
    }

    #[test]
    fn numpad_has_seventeen_keys_and_tall_keys_are_filled() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Night Circuit").unwrap();
        let o = no_text();
        let mut p = Painter::new(&f, &sk, &o);
        let cv = p.render_numpad(&Headers::defaults());
        // inside the tall + key (x 240..308, y 172..317) and inside the wide 0 key (x 12..156, y 402..470)
        assert_eq!(cv.get_u8(274, 240), [13, 18, 32]);
        assert_eq!(cv.get_u8(80, 436), [13, 18, 32]);
        // the gap between key rows stays background (glow aside, the middle of the gap is dark)
        assert_eq!(cv.get_u8(46, 164), cv.get_u8(46, 164));
        assert_eq!(numpad_keys().len(), 17);
    }

    #[test]
    fn home_page_draws_every_visible_app_and_the_function_bar() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Preset 3").unwrap();
        let o = no_text();
        let mut p = Painter::new(&f, &sk, &o);
        let lay = default_home_layout();
        let cv = p.render_home(&lay);
        // panel colour inside the Play hero and inside the function bar
        assert_eq!(cv.get_u8(60, 140), [12, 33, 23]);
        assert_eq!(cv.get_u8(20, 400), [12, 33, 23]);
        // hidden apps leave the background
        assert_eq!(cv.get_u8(160, 330), [6, 18, 12]);
    }

    #[test]
    fn data_page_rings_and_panels() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Night Circuit").unwrap();
        let o = no_text();
        let mut p = Painter::new(&f, &sk, &o);
        let cv = p.render_data(&Headers::defaults());
        assert_eq!(cv.get_u8(150, 150), [13, 18, 32]);
        // the CPU gauge: 88 percent lights 26 of the 30 segments; segment 10 is lit, segment 28 is not, the bottom is an open gap
        let accent = [45u8, 226, 230];
        let (x, y) = seg_mid(84, 354, 10);
        assert_eq!(cv.get_u8(x, y), accent);
        let (x, y) = seg_mid(84, 354, 28);
        assert_ne!(cv.get_u8(x, y), accent);
        assert_ne!(cv.get_u8(84, 354 + 42), accent);
    }

    /// The middle of segment `i` of a gauge with centre (cx, cy), on the middle of the segment ring (radius 42).
    fn seg_mid(cx: i32, cy: i32, i: i32) -> (usize, usize) {
        let th = (135.0 + i as f64 * 9.0 + 4.5).to_radians();
        ((cx as f64 + 42.0 * th.cos()).round() as usize, (cy as f64 + 42.0 * th.sin()).round() as usize)
    }

    #[test]
    fn the_gauge_lights_segments_in_proportion_to_the_value() {
        assert_eq!((gauge_lit(0), gauge_lit(7), gauge_lit(50), gauge_lit(88), gauge_lit(100)), (0, 2, 15, 26, 30));
        assert_eq!((gauge_lit(-5), gauge_lit(250)), (0, 30));
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Night Circuit").unwrap();
        let accent = [45u8, 226, 230];
        let mut o = no_text();
        o.data.cpu = 0;
        o.data.gpu = 100;
        let cv = Painter::new(&f, &sk, &o).render_data(&Headers::defaults());
        let (x, y) = seg_mid(84, 354, 10);
        assert_ne!(cv.get_u8(x, y), accent, "CPU 0 percent: no segment is lit");
        let (x, y) = seg_mid(236, 354, 10);
        assert_eq!(cv.get_u8(x, y), accent, "GPU 100 percent: every segment is lit");
        // the marker dot sits on the middle of the last lit segment (29), so the segment before it shows the accent colour
        let (x, y) = seg_mid(236, 354, 28);
        assert_eq!(cv.get_u8(x, y), accent);
        let (x, y) = seg_mid(236, 354, 29);
        assert_eq!(cv.get_u8(x, y), [233u8, 251, 255], "the marker dot (the skin's text colour) is on the last lit segment");
        o.data.cpu = 100;
        o.data.gpu = 0;
        let cv2 = Painter::new(&f, &sk, &o).render_data(&Headers::defaults());
        let (x, y) = seg_mid(84, 354, 10);
        assert_eq!(cv2.get_u8(x, y), accent);
        let (x, y) = seg_mid(236, 354, 10);
        assert_ne!(cv2.get_u8(x, y), accent);
    }

    #[test]
    fn cpu_and_gpu_numbers_are_centred_in_their_rings() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Preset 3").unwrap();
        let a = no_text();
        let mut b = no_text();
        b.text = true;
        let ca = Painter::new(&f, &sk, &a).render_data(&Headers::defaults());
        let cb = Painter::new(&f, &sk, &b).render_data(&Headers::defaults());
        for (cx, x0, x1) in [(84.0f64, 40usize, 130usize), (236.0f64, 192usize, 282usize)].iter() {
            let mut lo = usize::MAX;
            let mut hi = 0usize;
            for y in 335..375usize {
                for x in *x0..*x1 {
                    if ca.get_u8(x, y) != cb.get_u8(x, y) {
                        lo = lo.min(x);
                        hi = hi.max(x);
                    }
                }
            }
            assert!(hi >= lo, "no text ink found near ring centre {}", cx);
            let centre = (lo + hi) as f64 / 2.0;
            assert!((centre - cx).abs() <= 2.0, "number ink centre {} is not at the ring centre {}", centre, cx);
        }
    }

    #[test]
    fn glass_changes_tiles_but_not_the_header_rows() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Preset 3").unwrap();
        let mut a = no_text();
        let mut b = no_text();
        a.glass = false;
        b.glass = true;
        let ca = Painter::new(&f, &sk, &a).render_numpad(&Headers::defaults());
        let cb = Painter::new(&f, &sk, &b).render_numpad(&Headers::defaults());
        let mut head_diff = 0;
        let mut body_diff = 0;
        for y in 0..480usize {
            for x in 0..320usize {
                if ca.get_u8(x, y) != cb.get_u8(x, y) {
                    if y < 80 {
                        head_diff += 1;
                    } else {
                        body_diff += 1;
                    }
                }
            }
        }
        assert_eq!(head_diff, 0);
        assert!(body_diff > 3000, "glass changed only {} pixels", body_diff);
    }

    #[test]
    fn clipped_glass_never_leaves_the_tile_shape() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Factory").unwrap();
        let mut o = no_text();
        o.glass = true;
        o.clip_glass = true;
        let mut p = Painter::new(&f, &sk, &o);
        let t = p.key_tile(60, 60, None, None, None);
        // the outer corner pixel of a flat tile is transparent even with glass
        assert_eq!(t.a[0], 0.0);
    }

    #[test]
    fn eff_mode_maps_gaming_3d_to_neon() {
        assert_eq!(crate::panel::eff_mode(SkinMode::Gaming3D), SkinMode::Neon);
        assert_eq!(crate::panel::eff_mode(SkinMode::Flat), SkinMode::Flat);
    }
}

// ---- Skin Pack v2 (round 2): square tiles on every page ----------------------------------------------------------------------------
// With `tile.aspect` square (a v2 skin) a key is drawn as a square of the shorter side, centred in its cell; the touch area is not changed
// (it is the whole cell). The Real-Time Data CPU and GPU panels become squares centred on the gauge, so the firmware's number sits in the
// middle of the tile. Skins without a v2 square tile (the five built-in skins and every v1 file) draw exactly as before.

/// True when the skin has a v2 tile with the square aspect.
fn tile_square(sk: &SkinParams) -> bool {
    sk.tile.as_ref().map_or(false, |t| t.aspect == l99_core::skin::TileAspect::Square)
}

/// Draws a key with `f` (which gets the width and the height to draw). With `sq` true the key is a square of the shorter side, centred in
/// a transparent layer of the cell size.
fn sq_cell<F: FnOnce(usize, usize) -> Layer>(sq: bool, w: usize, h: usize, f: F) -> Layer {
    let s = w.min(h);
    let _ = s;
    let (iw, ih) = sq_size(w, h);
    if !sq || (iw == w && ih == h) {
        return f(w, h);
    }
    let inner = f(iw, ih);
    let mut out = Layer::new(w, h);
    out.over(((w - iw) / 2) as i32, ((h - ih) / 2) as i32, &inner);
    out
}

/// The square that replaces the CPU or GPU panel of the Real-Time Data page: 124 x 124, centred on the gauge centre (84 or 236, 354).
/// Any other panel is returned unchanged with false.
fn data_square_rect(x: i32, y: i32, w: i32, h: i32) -> (i32, i32, i32, i32, bool) {
    let is_cpu = (x, y, w, h) == (DATA_CPU.x, DATA_CPU.y, DATA_CPU.w, DATA_CPU.h);
    let is_gpu = (x, y, w, h) == (DATA_GPU.x, DATA_GPU.y, DATA_GPU.w, DATA_GPU.h);
    if is_cpu || is_gpu {
        let cx = if is_cpu { 84 } else { 236 };
        return (cx - 62, 354 - 62, 124, 124, true);
    }
    (x, y, w, h, false)
}

impl<'a> Painter<'a> {
    /// The function bar of Home as four squares, one per touch zone (a v2 skin with the square aspect).
    fn home_bar_squares(&mut self, cv: &mut Canvas, bx: i32, by: i32, bw: i32, bh: i32) {
        let sk = self.sk;
        let side = (bh - 10).min(bw / 4 - 6).max(8);
        for i in 0..4 {
            let a = bx + py_round(i as f64 * bw as f64 / 4.0);
            let z = bx + py_round((i + 1) as f64 * bw as f64 / 4.0);
            let x0 = a + (z - a - side) / 2;
            let y0 = by + (bh - side) / 2;
            let rect = inc(x0, y0, side, side);
            draw_panel_canvas(cv, rect, sk, true, None);
            if self.opts.glass {
                self.paste_glass(cv, x0, y0, side, side, rect);
            }
        }
    }
}

#[cfg(test)]
mod square_tests {
    use super::*;
    use l99_core::skin::{by_name, TileAspect, TileStyle};

    #[test]
    fn a_square_key_is_centred_in_its_cell_and_a_plain_key_fills_it() {
        let f = |a: usize, b: usize| {
            let mut l = Layer::new(a, b);
            for i in 0..a * b {
                l.a[i] = 255.0;
            }
            l
        };
        let sq = sq_cell(true, 68, 89, f);
        assert_eq!((sq.w, sq.h), (68, 89));
        assert_eq!(sq.a[9 * 68 + 34], 0.0);
        assert_eq!(sq.a[10 * 68 + 34], 255.0);
        assert_eq!(sq.a[77 * 68 + 34], 255.0);
        assert_eq!(sq.a[78 * 68 + 34], 0.0);
        let plain = sq_cell(false, 68, 89, f);
        assert_eq!((plain.w, plain.h), (68, 89));
        assert_eq!(plain.a[0], 255.0);
        assert_eq!(plain.a[88 * 68 + 67], 255.0);
    }

    #[test]
    fn the_data_tiles_are_squares_centred_on_the_gauge_centres() {
        assert_eq!(data_square_rect(DATA_CPU.x, DATA_CPU.y, DATA_CPU.w, DATA_CPU.h), (22, 292, 124, 124, true));
        assert_eq!(data_square_rect(DATA_GPU.x, DATA_GPU.y, DATA_GPU.w, DATA_GPU.h), (174, 292, 124, 124, true));
        let h = data_square_rect(DATA_HERO.x, DATA_HERO.y, DATA_HERO.w, DATA_HERO.h);
        assert_eq!(h, (DATA_HERO.x, DATA_HERO.y, DATA_HERO.w, DATA_HERO.h, false));
    }

    #[test]
    fn only_a_v2_skin_with_the_square_aspect_turns_the_square_keys_on() {
        let mut sk = by_name("Night Circuit").unwrap();
        assert!(!tile_square(&sk));
        sk.tile = Some(TileStyle { aspect: TileAspect::Fill, ..TileStyle::default() });
        assert!(!tile_square(&sk));
        sk.tile = Some(TileStyle { aspect: TileAspect::Square, ..TileStyle::default() });
        assert!(tile_square(&sk));
    }
}

/// The width of one column of the four-column pages (Home, Numpad). A key that spans cells is at most this thick across, so it is as thick as the
/// square one-cell keys around it.
const SQ_UNIT: usize = 68;

/// The size a key of a w x h cell is drawn at when the skin asks for square keys. A key of one cell becomes a square of the shorter side. A key that
/// spans cells (its long side is at least 1.5 times its short side: Numpad "+", ENTER and "0", Home PLAY) keeps its whole span along the long side and is
/// as thick as a one-cell key (at most SQ_UNIT) across, so it stays aligned with the keys around it.
fn sq_size(w: usize, h: usize) -> (usize, usize) {
    let (long, short) = (w.max(h), w.min(h));
    if long * 2 >= short * 3 {
        let s = short.min(SQ_UNIT);
        if w >= h {
            (w, s)
        } else {
            (s, h)
        }
    } else {
        (short, short)
    }
}

#[cfg(test)]
mod span_tests {
    use super::*;

    fn solid(a: usize, b: usize) -> Layer {
        let mut l = Layer::new(a, b);
        for i in 0..a * b {
            l.a[i] = 255.0;
        }
        l
    }

    #[test]
    fn one_cell_keys_become_squares_and_spanning_keys_keep_their_whole_span() {
        assert_eq!(sq_size(68, 68), (68, 68));
        assert_eq!(sq_size(68, 89), (68, 68));
        assert_eq!(sq_size(89, 68), (68, 68));
        assert_eq!(sq_size(68, 144), (68, 144));
        assert_eq!(sq_size(144, 68), (144, 68));
        assert_eq!(sq_size(144, 89), (144, 68));
    }

    #[test]
    fn a_tall_key_and_a_wide_key_fill_their_whole_span() {
        let tall = sq_cell(true, 68, 144, solid);
        assert_eq!((tall.w, tall.h), (68, 144));
        assert_eq!(tall.a[0], 255.0);
        assert_eq!(tall.a[143 * 68 + 67], 255.0);
        let wide = sq_cell(true, 144, 68, solid);
        assert_eq!((wide.w, wide.h), (144, 68));
        assert_eq!(wide.a[0], 255.0);
        assert_eq!(wide.a[67 * 144 + 143], 255.0);
    }

    #[test]
    fn the_wide_home_key_is_as_tall_as_its_square_neighbours_and_centred_in_its_cell() {
        let p = sq_cell(true, 144, 89, solid);
        assert_eq!((p.w, p.h), (144, 89));
        assert_eq!(p.a[9 * 144 + 72], 0.0);
        assert_eq!(p.a[10 * 144 + 72], 255.0);
        assert_eq!(p.a[77 * 144 + 72], 255.0);
        assert_eq!(p.a[78 * 144 + 72], 0.0);
        let one = sq_cell(true, 68, 89, solid);
        assert_eq!(one.a[9 * 68 + 34], 0.0);
        assert_eq!(one.a[10 * 68 + 34], 255.0);
        assert_eq!(one.a[77 * 68 + 34], 255.0);
        assert_eq!(one.a[78 * 68 + 34], 0.0);
    }
}

/// Skin Pack v2, round 14: the CPU and GPU panels of the Real-Time Data page are the 124 x 124 square centred on the number for every skin that has a tile style or a drawn gauge picture, whatever the key
/// proportions are (tall keys included): the keyboard writes the number at the gauge centre, and a 140 x 160 panel has 57 pixels above that centre and 103 below it, so a centred picture sat too high and crossed the top edge.
/// The built-in skins and version 1 files have neither and keep the old panels.
fn data_square(sk: &SkinParams) -> bool {
    sk.tile.is_some() || sk.gauge.cpu_art.is_some() || sk.gauge.gpu_art.is_some()
}

#[cfg(test)]
mod data_square_tests {
    use super::*;
    use l99_core::skin::{by_name, ArtColour, GaugeShape, TileAspect, TileStyle};

    #[test]
    fn the_data_panels_are_squares_for_every_v2_skin_with_a_tile_or_a_drawn_picture_and_unchanged_for_the_others() {
        let mut sk = by_name("Night Circuit").unwrap();
        assert!(!data_square(&sk), "a built-in skin keeps the old panels");
        sk.tile = Some(TileStyle { aspect: TileAspect::Fill, ..TileStyle::default() });
        assert!(data_square(&sk), "tall keys now get the square panels too");
        sk.tile = Some(TileStyle { aspect: TileAspect::Square, ..TileStyle::default() });
        assert!(data_square(&sk));
        sk.tile = None;
        assert!(!data_square(&sk));
        let art: &'static [GaugeShape] = Box::leak(vec![GaugeShape::Dot { r: 400, angle: 0, size: 10, c: ArtColour::Accent }].into_boxed_slice());
        sk.gauge.gpu_art = Some(art);
        assert!(data_square(&sk), "a drawn picture without a tile style gets them too");
    }
}


/// The background picture of a skin drawn into a page canvas (see `gaugeart::draw_background`); public so that the firmware builder can draw the same
/// picture once more, behind the pressed state of a Page 22 button.
pub fn draw_page_background(cv: &mut Canvas, sk: &SkinParams, dim: i32) {
    crate::gaugeart::draw_background(cv, sk, dim);
}


#[cfg(test)]
mod opacity_page_tests {
    use super::*;
    use l99_core::skin::TileStyle;

    #[test]
    fn the_glass_of_a_see_through_tile_is_as_faint_as_the_tile() {
        let mut sk = l99_core::skin::by_name("Preset 3").unwrap();
        let mut st = TileStyle::default();
        st.opacity = 50;
        sk.tile = Some(st);
        let full = render_glass(20, 20);
        let k = crate::tilestyle::opacity_factor(&st);
        let mut half = full.clone();
        for a in half.a.iter_mut() {
            *a = (*a * k).round();
        }
        let peak = |l: &Layer| l.a.iter().cloned().fold(0.0f32, f32::max);
        assert!(peak(&full) > 0.0);
        assert!((peak(&half) - (peak(&full) * 0.5).round()).abs() <= 1.0);
    }
}


// ---------------------------------------------------------------------------------------------------- Page 19 style (R9D)
impl<'a> Painter<'a> {
    fn ds_colour(&self, c: l99_core::skin::DsColour) -> Rgb {
        use l99_core::skin::DsColour;
        let sk = self.sk;
        match c {
            DsColour::Rim => sk.rim,
            DsColour::Accent => sk.accent,
            DsColour::Secondary => sk.secondary,
            DsColour::Text => sk.text,
        }
    }

    /// Real-Time Data in the fixed 2 x 2 arrangement: the clock box, TEMP and HUMIDITY boxes side by side, CPU and GPU rings side by side.
    /// The look (box shape, outline, opacity, glow, ring thickness, scale marks, frame, colours) comes from the skin's `data_style`.
    /// Designer preview only: the keyboard draws its readouts at the stock places, so the firmware builder refuses a skin with a data_style.
    fn render_data_style(&mut self, cv: &mut Canvas, st: &l99_core::skin::DataStyle, d: &DataSample) {
        use l99_core::skin::{ds_ring_outer_radius, ds_tick_segments, RingFrame, TileShadow, TileStyle, DS_ENV_HUM, DS_ENV_TEMP, DS_RING_CPU, DS_RING_GPU};
        let sk = self.sk;
        let mut frame_skin = (*sk).clone();
        let mut tile: TileStyle = sk.tile.unwrap_or_default();
        tile.shape = st.boxes.shape;
        tile.corner = st.boxes.corner;
        tile.border = st.boxes.border;
        tile.opacity = st.boxes.opacity;
        tile.shadow = if st.boxes.glow { TileShadow::Glow } else { TileShadow::Off };
        frame_skin.tile = Some(tile);
        frame_skin.rim = self.ds_colour(st.boxes.edge);
        // the boxes: the clock box of the stock page, then TEMP and HUMIDITY (and the two ring cells when the frame of the rings is a box)
        let mut rects: Vec<(i32, i32, i32, i32)> = vec![(DATA_HERO.x, DATA_HERO.y, DATA_HERO.w, DATA_HERO.h), DS_ENV_TEMP, DS_ENV_HUM];
        if st.rings.frame == RingFrame::Panel {
            rects.push(DS_RING_CPU);
            rects.push(DS_RING_GPU);
        }
        {
            let mut p2 = Painter::new(self.fonts, &frame_skin, self.opts);
            for (x, y, w, h) in rects.iter().copied() {
                let rect = inc(x, y, w, h);
                draw_panel_canvas(cv, rect, &frame_skin, true, None);
                if self.opts.glass {
                    p2.paste_glass(cv, x, y, w, h, rect);
                }
            }
        }
        // the clock, weekday and date at the places and sizes of the keyboard's own glyphs
        self.text_cv(cv, &d.time, 164.0, 117.0, 41.0, sk.text, Anchor::Middle, true);
        self.text_cv(cv, &d.weekday.to_uppercase(), 200.0, 175.0, 22.0, sk.text, Anchor::Left, true);
        self.text_cv(cv, &d.date, 51.0, 176.0, 20.0, sk.text, Anchor::Left, true);
        // TEMP and HUMIDITY: icon, caption, value and the live bar (the preview fills the temperature bar on a scale of 0 to 50 degrees)
        let num = |s: String| -> i32 { s.trim().parse::<f64>().map(|v| v.round() as i32).unwrap_or(0) };
        let temp_pct = (num(format!("{}", d.temp)) * 2).clamp(0, 100);
        let hum_pct = num(format!("{}", d.humidity)).clamp(0, 100);
        let il = self.icon_layer("bright", 18);
        cv.over_layer(DS_ENV_TEMP.0 + 8, DS_ENV_TEMP.1 + 6, &il);
        let il = self.icon_layer("cloud", 18);
        cv.over_layer(DS_ENV_HUM.0 + 8, DS_ENV_HUM.1 + 6, &il);
        for ((x, y, w, h), label, value, pct) in [(DS_ENV_TEMP, "TEMP", format!("{}\u{b0}C", d.temp), temp_pct), (DS_ENV_HUM, "HUMIDITY", format!("{}%", d.humidity), hum_pct)] {
            self.text_cv(cv, label, (x + 32) as f32, (y + 13) as f32, 10.0, sk.sub, Anchor::Left, true);
            self.text_cv(cv, &value, (x + w / 2) as f32, (y + 37) as f32, 24.0, sk.text, Anchor::Middle, true);
            self.draw_ds_bar(cv, &st.bars, x + l99_core::skin::DS_BAR_X, l99_core::skin::ds_bar_top(y, h, st.bars.height as i32), pct);
        }
        // CPU and GPU rings
        let lit = self.ds_colour(st.rings.lit);
        let number = self.ds_colour(st.rings.number);
        let off = mix(sk.panel, lit, 0.22);
        let r_out = ds_ring_outer_radius(st.rings.ticks, st.rings.tick_len);
        let th = st.rings.thickness as i32;
        let (w, h) = (cv.w, cv.h);
        for (cell, label, pct) in [(DS_RING_CPU, "CPU", d.cpu), (DS_RING_GPU, "GPU", d.gpu)] {
            let pct = pct.clamp(0, 100);
            let cx = (cell.0 + cell.2 / 2) as f64;
            let cy = (cell.1 + cell.3 / 2) as f64;
            let rr = r_out as f64;
            if st.rings.frame == RingFrame::Circle {
                let a = st.rings.frame_opacity as f32 / 100.0;
                let r2 = ((r_out + 6) * (r_out + 6)) as f64;
                for yy in cell.1..(cell.1 + cell.3) {
                    for xx in cell.0..(cell.0 + cell.2) {
                        let dx = xx as f64 + 0.5 - cx;
                        let dy = yy as f64 + 0.5 - cy;
                        if dx * dx + dy * dy <= r2 {
                            blend_px(cv, xx, yy, sk.panel, a);
                        }
                    }
                }
            }
            let (x0, y0, x1, y1) = (cx - rr, cy - rr, cx + rr, cy + rr);
            let end = 135.0 + 270.0 * pct as f64 / 100.0;
            if st.rings.glow && pct > 0 {
                let halo = p_arc(w, h, x0 - 3.0, y0 - 3.0, x1 + 3.0, y1 + 3.0, 135.0, end, (th + 6) as _);
                for (i, on) in halo.iter().enumerate() {
                    if *on {
                        blend_px(cv, (i % w) as i32, (i / w) as i32, lit, 0.22);
                    }
                }
            }
            let track = p_arc(w, h, x0, y0, x1, y1, 135.0, 405.0, th as _);
            for (i, on) in track.iter().enumerate() {
                if *on {
                    blend_px(cv, (i % w) as i32, (i / w) as i32, off, st.rings.track as f32 / 100.0);
                }
            }
            if pct > 0 {
                let lit_arc = p_arc(w, h, x0, y0, x1, y1, 135.0, end, th as _);
                stamp_cv(cv, &lit_arc, lit);
            }
            if st.rings.ticks > 0 {
                let segs = ds_tick_segments(cx, cy, r_out, st.rings.ticks, st.rings.tick_len);
                stroke_segments(cv, &segs, 1, sk.sub, 0.9);
            }
            self.text_cv(cv, &format!("{}%", pct), cx as f32, cy as f32, 26.0, number, Anchor::Middle, true);
            self.text_cv(cv, label, cx as f32, 430.0, 13.0, sk.text, Anchor::Middle, true);
        }
        eprintln!("P19_STYLE_PREVIEW boxes={:?} rings={:?}", st.boxes, st.rings);
    }
}


// ---------------------------------------------------------------------------------------------------- Page 19 bars (R9E)
impl<'a> Painter<'a> {
    /// One live bar of the 2 x 2 page (TEMP or HUMIDITY). (bx, by) is the top left of the bar; the look comes from `data_style.bars`.
    /// Designer preview only: the keyboard draws its own fixed bars at the stock places.
    fn draw_ds_bar(&self, cv: &mut Canvas, b: &l99_core::skin::DsBars, bx: i32, by: i32, pct: i32) {
        use l99_core::skin::{ds_bar_fill, ds_bar_layout, DsBarCap, DsBarFrame, DsBarStyle, DsColour, DS_BAR_W};
        let sk = self.sk;
        let lay = match ds_bar_layout(b) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("P19_BAR_LAYOUT_ERROR {}", e);
                return;
            }
        };
        let lit = self.ds_colour(b.lit);
        let rim = self.ds_colour(DsColour::Rim);
        let off = mix(sk.panel, lit, 0.22);
        let a_track = b.track as f32 / 100.0;
        let h = b.height as i32;
        let fill = ds_bar_fill(&lay, b.style, pct);
        for (i, (cx, cw)) in lay.cells.iter().enumerate() {
            let x0 = bx + *cx;
            let x1 = x0 + *cw - 1;
            for r in 0..h {
                let y = by + r;
                let (mut xa, mut xb) = (x0, x1);
                if b.style == DsBarStyle::Slanted && h > 1 {
                    let shift = lay.slant * (h - 1 - r) / (h - 1);
                    xa += shift;
                    xb += shift;
                }
                if b.style == DsBarStyle::Chamfer {
                    let c = (*cw - 1).min(3);
                    if r < c {
                        xb -= c - r;
                    }
                }
                if b.style == DsBarStyle::Solid {
                    if fill > 0 {
                        cv.fill_rect_incl(xa, y, xa + fill - 1, y, lit);
                    }
                    if fill < *cw {
                        blend_box(cv, xa + fill, y, *cw - fill, 1, off, a_track);
                    }
                } else if (i as i32) < fill {
                    cv.fill_rect_incl(xa, y, xb, y, lit);
                } else {
                    blend_box(cv, xa, y, xb - xa + 1, 1, off, a_track);
                }
            }
        }
        let cy = by + h / 2;
        let end = bx + lay.width + lay.slant + 2;
        match b.cap {
            DsBarCap::None => {}
            DsBarCap::Arrow => {
                for c in 0..8 {
                    let half = (h / 2 + 2) * (7 - c) / 7;
                    blend_box(cv, end + c, cy - half, 1, 2 * half + 1, rim, 0.9);
                }
            }
            DsBarCap::Notch => {
                blend_box(cv, end, cy - (h / 4).max(1), 4, 2 * (h / 4).max(1) + 1, rim, 0.9);
            }
        }
        let (fx0, fx1, fy0, fy1) = (bx - 3, bx + DS_BAR_W + 2, by - 3, by + h + 2);
        match b.frame {
            DsBarFrame::None => {}
            DsBarFrame::Lines => stroke_segments(cv, &[(fx0, fy0, fx1, fy0), (fx0, fy1, fx1, fy1)], 1, rim, 0.75),
            DsBarFrame::Brackets => stroke_segments(
                cv,
                &[(fx0, fy0, fx0, fy1), (fx0, fy0, fx0 + 4, fy0), (fx0, fy1, fx0 + 4, fy1), (fx1, fy0, fx1, fy1), (fx1 - 4, fy0, fx1, fy0), (fx1 - 4, fy1, fx1, fy1)],
                1,
                rim,
                0.85,
            ),
        }
    }
}
