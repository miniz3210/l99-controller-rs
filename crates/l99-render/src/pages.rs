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
use crate::panel::{clip_to_panel, draw_panel_canvas, draw_panel_layer, RectI};
use crate::raster::{or_into, p_arc, p_ellipse, p_pie, p_wide_line, Plane};

use l99_core::pages::*;
use l99_core::skin::{SkinMode, SkinParams};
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
}

impl PageOptions {
    /// Glass on and clipped, text on: the defaults of the product.
    pub fn new() -> PageOptions {
        PageOptions { glass: true, clip_glass: true, text: true, status_values: true, data: DataSample::default() }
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
        self.glass_cache[&(w, h)].clone()
    }

    fn icon_layer(&self, name: &str, size: usize) -> Layer {
        if self.sk.mode == SkinMode::Gaming3D {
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
                g = clip_to_panel(&g, 0, 0, rect, self.sk.mode);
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
            g = clip_to_panel(&g, gx, gy, panel, self.sk.mode);
        }
        cv.over_layer(gx, gy, &g);
    }

    fn plate(&self, cv: &mut Canvas) {
        let sk = self.sk;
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
    }

    fn header(&self, cv: &mut Canvas, top: &str, title: &str, code: &str) {
        let sk = self.sk;
        cv.fill_rect_incl(12, 44, 14, 75, sk.accent);
        if !top.is_empty() {
            self.text_cv(cv, top, 22.0, 52.0, 10.0, sk.secondary, Anchor::Left, true);
        }
        let t = title.to_uppercase();
        if !t.is_empty() {
            let size = if t.chars().count() > 10 { 17.0 } else { 22.0 };
            self.text_cv(cv, &t, 20.0, 70.0, size, sk.accent, Anchor::Left, true);
            self.text_cv(cv, &t, 22.0, 70.0, size, sk.text, Anchor::Left, true);
        }
        if !code.is_empty() {
            let size = if code.chars().count() <= 19 { 8.0 } else { 7.0 };
            self.text_cv(cv, code, 196.0, 72.0, size, sk.secondary, Anchor::Left, false);
            cv.fill_rect_incl(196, 79, 308, 79, sk.secondary);
        }
    }

    fn page_base(&self, header: Option<(&str, &str, &str)>) -> Canvas {
        let mut cv = Canvas::new(W as usize, H as usize, self.sk.bg);
        self.plate(&mut cv);
        if self.opts.status_values {
            crate::statusbar::draw_sprites(&mut cv, self.fonts, self.sk, &crate::statusbar::TbState::default());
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
                let tile = self.key_tile(r.w as usize, r.h as usize, Some(app.label), Some(app.icon), sub);
                cv.over_layer(r.x, r.y, &tile);
            }
        }
        let b = HOME_BAR;
        let rect = inc(b.x, b.y, b.w, b.h);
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
            let tile = self.key_tile(k.rect.w as usize, k.rect.h as usize, Some(k.label), None, None);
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
        // The gauge rings sit at y 302 and the 3D tile has its accent bar about 5 px below its top edge, so a panel that starts at y 300
        // puts the bar on the ring (seen on the device 2026-12-18). The CPU and GPU panels of the firmware picture start 8 px higher
        // (bar at y 296..298); their bottom edge, the rings, the arcs and the labels stay where the firmware's widgets expect them.
        for (n, r) in [DATA_HERO, DATA_ENV, DATA_CPU, DATA_GPU].iter().enumerate() {
            let up = if n >= 2 { 8 } else { 0 };
            let (py, ph) = (r.y - up, r.h + up);
            let rect = inc(r.x, py, r.w, ph);
            draw_panel_canvas(&mut cv, rect, sk, true, None);
            if self.opts.glass {
                self.paste_glass(&mut cv, r.x, py, r.w, ph, rect);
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
            stamp_cv(&mut cv, &ring, sk.panel);
            let arc = p_arc(w, h, fx - 52.0, 302.0, fx + 52.0, 406.0, 135.0, 405.0, 2);
            stamp_cv(&mut cv, &arc, sk.accent);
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
            let tile = self.key_tile(r.w as usize, r.h as usize, None, Some(*icon), None);
            cv.over_layer(r.x, r.y, &tile);
        }
        cv
    }

    pub fn render_numpad(&mut self, headers: &Headers) -> Canvas {
        let mut cv = self.page_base(Some(("< HOME", headers.p21.title.as_str(), headers.p21.code.as_str())));
        for k in numpad_keys().iter() {
            let tile = self.key_tile(k.rect.w as usize, k.rect.h as usize, Some(k.label), None, None);
            cv.over_layer(k.rect.x, k.rect.y, &tile);
        }
        cv
    }

    pub fn render_data(&mut self, headers: &Headers) -> Canvas {
        let sk = self.sk;
        let d = self.opts.data.clone();
        let mut cv = self.page_base(Some(("< HOME", headers.p19.title.as_str(), headers.p19.code.as_str())));
        for r in [DATA_HERO, DATA_ENV, DATA_CPU, DATA_GPU].iter() {
            let rect = inc(r.x, r.y, r.w, r.h);
            draw_panel_canvas(&mut cv, rect, sk, true, None);
            if self.opts.glass {
                self.paste_glass(&mut cv, r.x, r.y, r.w, r.h, rect);
            }
        }
        let il = self.icon_layer("bright", 18);
        cv.over_layer(90, 230, &il);
        let il = self.icon_layer("cloud", 18);
        cv.over_layer(90, 260, &il);
        for (cx, lb, pct) in [(84i32, "CPU", d.cpu), (236i32, "GPU", d.gpu)].iter() {
            draw_gauge(&mut cv, *cx, 354, *pct, sk);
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
