//! The top (status) bar of the Designer preview, built the way the maintainer's own screen firmware draws it.
//!
//! Source of every number below: the read-only survey of the trusted original screen image (sbsurvey, 2026-12-14, image SHA-256 4CB3FA5C...82B4,
//! which the project's own builder names "the Chinese 1.0.1.4 stock screen image"). The firmware does not take one picture of the bar. Every part
//! is a small sprite (an icon of the icon table, format ARGB4444) placed by a display record of the page:
//!
//! | record | position | icons | meaning |
//! |---|---|---|---|
//! | type 6/9 (format byte 5) | 12, 10 | 30..43, 11 x 17 | the clock "HH:MM": digits 30..39, separator 40 (41..43 look the same) |
//! | indicator 1 | 84, 10 | 7..8, 21 x 20 | WIN, MAC |
//! | indicator 2 | 109, 10 | 9..13, 21 x 20 | USB cable, 2.4G receiver, BT1, BT2, BT3 |
//! | indicator 3 | 135, 10 | 5..6, 21 x 20 | padlock closed, padlock open |
//! | indicator 4 | 160, 10 | 3..4, 25 x 22 | "A" and "A" with a lock badge (Caps) |
//! | indicator 5 | 186, 10 | 1..2, 25 x 22 | "1" and "1" with a lock badge (Num) |
//! | type 4/14 (id 6) | right edge 253, y 12 | 30..39, 11 x 17 | the battery percentage digits (same digit sprites as the clock) |
//! | indicator 7 | 256, 14 | 21, 13 x 13 | the percent sign |
//! | indicator 8 | 277, 11 | 14..20, 36 x 18 | battery: empty, low, 2, 3, 4, 5 bars, charging |
//!
//! The same 8 records and the same icons are used by 21 pages, so one set of sprites serves all of them.
//! The shapes drawn here follow the skin (Flat, Neon, Gaming 3D); what the states MEAN is the firmware's. The meaning of the second icon of
//! Caps, Num and padlock (on or off) and the mapping from the battery percentage to the seven battery sprites are assumptions, see docs/STATUSBAR.md.
//!
//! Decision A1 (2026-12-14): this module is the reference for the top bar; the Designer's older Python preview is replaced when the Rust renderer takes over.
//! Step B (writing the sprites into the screen image) is REQUIRED and not done: see docs/STATUSBAR.md.

use crate::canvas::{clip255, rnd, Canvas, Layer, Rgb};
use crate::fonts::{Fonts, BASELINE_K};
use crate::raster::p_wide_line;
use crate::resample::gaussian_blur;
use l99_core::skin::{SkinMode, SkinParams};
use std::f32::consts::PI;

// ---------------------------------------------------------------------------------------------------- the firmware's layout
/// Icon numbers of the sprites (the first icon of each record).
pub const ICON_NUM: u16 = 1;
pub const ICON_CAPS: u16 = 3;
pub const ICON_PADLOCK: u16 = 5;
pub const ICON_OS: u16 = 7;
pub const ICON_CONN: u16 = 9;
pub const ICON_BATTERY: u16 = 14;
pub const ICON_PERCENT: u16 = 21;
pub const ICON_DIGIT0: u16 = 30;
pub const ICON_COLON: u16 = 40;

/// Top-left positions of the sprites on the screen.
pub const CLOCK: (i32, i32) = (12, 10);
pub const GLYPH_W: i32 = 11;
pub const OS_POS: (i32, i32) = (84, 10);
pub const CONN_POS: (i32, i32) = (109, 10);
pub const PADLOCK_POS: (i32, i32) = (135, 10);
pub const CAPS_POS: (i32, i32) = (160, 10);
pub const NUM_POS: (i32, i32) = (186, 10);
/// The battery percentage is right aligned: its last digit ends at x 253, the digits' top is y 12, at most 3 digits.
pub const PCT_RIGHT: i32 = 253;
pub const PCT_Y: i32 = 12;
pub const PCT_SIGN_POS: (i32, i32) = (256, 14);
pub const BATTERY_POS: (i32, i32) = (277, 11);

/// Width and height of an icon of the status bar (from the icon table of the trusted image); None for other icons.
pub fn icon_size(id: u16) -> Option<(usize, usize)> {
    match id {
        1..=4 => Some((25, 22)),
        5..=13 => Some((21, 20)),
        14..=20 => Some((36, 18)),
        21 => Some((13, 13)),
        30..=43 => Some((11, 17)),
        _ => None,
    }
}

/// All 35 icons of the status bar: 1..=21 and 30..=43.
pub fn icon_ids() -> Vec<u16> {
    let mut v: Vec<u16> = (1u16..=21u16).collect();
    v.extend(30u16..=43u16);
    v
}

/// Where the screen places an icon (a digit also appears at the percentage position).
pub fn slot_of(id: u16) -> (i32, i32) {
    match id {
        1..=2 => NUM_POS,
        3..=4 => CAPS_POS,
        5..=6 => PADLOCK_POS,
        7..=8 => OS_POS,
        9..=13 => CONN_POS,
        14..=20 => BATTERY_POS,
        21 => PCT_SIGN_POS,
        _ => CLOCK,
    }
}

/// Battery percentage that each of the seven battery states stands for in the preview (ASSUMED mapping, see docs/STATUSBAR.md).
pub const BATTERY_LEVELS: [i32; 7] = [0, 12, 35, 55, 78, 100, 60];

/// The signal arcs of the receiver icon: centre height and radii. Their top edge must stay inside the 20 px high sprite.
pub const RECV_ARC_CY: f32 = 9.0;
pub const RECV_ARC_R: [f32; 2] = [2.6, 4.6];
pub const ARC_HW: f32 = 0.7;

/// How the keyboard is connected, in the order of the screen's connection indicator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Conn {
    /// USB cable
    Cable,
    /// 2.4G receiver
    Receiver,
    /// Bluetooth channel 1, 2 or 3
    Bt(u8),
}

impl Conn {
    /// Index of the indicator state: 0 cable, 1 receiver, 2 to 4 the Bluetooth channels.
    pub fn mode(self) -> usize {
        match self {
            Conn::Cable => 0,
            Conn::Receiver => 1,
            Conn::Bt(n) => 1 + n.max(1).min(3) as usize,
        }
    }

    pub fn from_mode(mode: usize) -> Conn {
        match mode {
            0 => Conn::Cable,
            1 => Conn::Receiver,
            m => Conn::Bt((m - 1).min(3) as u8),
        }
    }

    pub fn label(self) -> String {
        match self {
            Conn::Cable => "USB".to_string(),
            Conn::Receiver => "2.4G".to_string(),
            Conn::Bt(_) => format!("BT{}", self.mode() - 1),
        }
    }

    /// The icon of this state.
    pub fn icon(self) -> u16 {
        ICON_CONN + self.mode() as u16
    }
}

/// What the bar shows.
#[derive(Clone, Debug, PartialEq)]
pub struct TbState {
    pub hour: u32,
    pub minute: u32,
    /// Num lock on (the second Num icon, with the lock badge). ASSUMED to be the "on" icon.
    pub num: bool,
    /// Caps lock on (the second Caps icon). ASSUMED to be the "on" icon.
    pub caps: bool,
    /// padlock shown closed (icon 5) or open (icon 6)
    pub padlock: bool,
    /// MAC (icon 8) or WIN (icon 7)
    pub mac: bool,
    pub conn: Conn,
    pub pct: i32,
    pub charging: bool,
}

impl Default for TbState {
    fn default() -> TbState {
        TbState { hour: 12, minute: 45, num: false, caps: false, padlock: false, mac: false, conn: Conn::Receiver, pct: 82, charging: false }
    }
}

/// Which of the seven battery sprites a percentage uses (ASSUMED thresholds; the firmware chooses by itself on the device).
pub fn battery_state(pct: i32, charging: bool) -> usize {
    if charging {
        6
    } else if pct < 8 {
        0
    } else if pct <= 20 {
        1
    } else if pct < 45 {
        2
    } else if pct < 65 {
        3
    } else if pct < 90 {
        4
    } else {
        5
    }
}

/// Where the characters of the clock and of the battery percentage go (pure arithmetic, no drawing).
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// the characters of the clock and the x of each (":" is the separator sprite); every sprite is 11 px wide
    pub clock: Vec<(char, i32)>,
    pub pct_digits: Vec<(char, i32)>,
}

pub fn layout(st: &TbState) -> Layout {
    let text = format!("{:02}:{:02}", st.hour.min(99), st.minute.min(99));
    let mut clock: Vec<(char, i32)> = Vec::new();
    let mut x = CLOCK.0;
    for ch in text.chars() {
        clock.push((ch, x));
        x += GLYPH_W;
    }
    let pct_text = st.pct.max(0).min(100).to_string();
    let mut pct_digits: Vec<(char, i32)> = Vec::new();
    let mut px = PCT_RIGHT - GLYPH_W * pct_text.chars().count() as i32;
    for ch in pct_text.chars() {
        pct_digits.push((ch, px));
        px += GLYPH_W;
    }
    Layout { clock, pct_digits }
}

// ---------------------------------------------------------------------------------------------------- look
/// The shape family of the sprites. It is a property of the skin (`SkinParams::bar`); a skin that does not say gets the default of its mode.
pub use l99_core::skin::BarShape as BarKind;

pub fn bar_kind(mode: SkinMode) -> BarKind {
    BarKind::default_for(mode)
}

#[derive(Clone, Copy)]
struct Col {
    c: Rgb,
    a: f32,
}

struct Look {
    kind: BarKind,
    ink: Col,
    accent: Rgb,
    on_fill: Rgb,
    on_ink: Rgb,
}

impl Look {
    fn of(sk: &SkinParams) -> Look {
        let kind = sk.bar;
        let on_fill = if kind == BarKind::Soft { sk.text } else { sk.accent };
        Look { kind, ink: Col { c: sk.text, a: 0.95 }, accent: sk.accent, on_fill, on_ink: sk.bg }
    }
}

const RED: Rgb = l99_core::skin::STATUS_RED;
const AMBER: Rgb = l99_core::skin::STATUS_AMBER;
const GREEN: Rgb = l99_core::skin::STATUS_GREEN;

// ---------------------------------------------------------------------------------------------------- shapes (anti-aliased, 4 x 4 samples)
const SS: usize = 4;

fn coverage<F: Fn(f32, f32) -> bool>(w: usize, h: usize, f: F) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    let n = (SS * SS) as f32;
    for y in 0..h {
        for x in 0..w {
            let mut c = 0u32;
            for sy in 0..SS {
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) / SS as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SS as f32;
                    if f(px, py) {
                        c += 1;
                    }
                }
            }
            out[y * w + x] = c as f32 / n;
        }
    }
    out
}

fn paint(l: &mut Layer, cov: &[f32], c: Rgb, a: f32) {
    for i in 0..l.w * l.h {
        let v = cov[i] * a;
        if v > 0.0 {
            l.over_px(i % l.w, i / l.w, c, v * 255.0);
        }
    }
}

fn in_rr(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    if w <= 0.0 || h <= 0.0 {
        return false;
    }
    let r = r.max(0.0).min(w / 2.0).min(h / 2.0);
    if px < x || px > x + w || py < y || py > y + h {
        return false;
    }
    let cx = px.max(x + r).min(x + w - r);
    let cy = py.max(y + r).min(y + h - r);
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy <= r * r + 1e-6
}

fn in_poly(px: f32, py: f32, pts: &[(f32, f32)]) -> bool {
    let n = pts.len();
    let mut inside = false;
    for i in 0..n {
        let (x1, y1) = pts[i];
        let (x2, y2) = pts[(i + 1) % n];
        if (y1 > py) != (y2 > py) {
            let xi = (x2 - x1) * (py - y1) / (y2 - y1) + x1;
            if px < xi {
                inside = !inside;
            }
        }
    }
    inside
}

fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((px - ax) * dx + (py - ay) * dy) / l2).max(0.0).min(1.0) } else { 0.0 };
    let ex = px - (ax + t * dx);
    let ey = py - (ay + t * dy);
    (ex * ex + ey * ey).sqrt()
}

fn fill_rr(l: &mut Layer, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, a: f32) {
    let cov = coverage(l.w, l.h, |px, py| in_rr(px, py, x, y, w, h, r));
    paint(l, &cov, c, a);
}

fn stroke_rr(l: &mut Layer, x: f32, y: f32, w: f32, h: f32, r: f32, sw: f32, c: Rgb, a: f32) {
    let cov = coverage(l.w, l.h, |px, py| in_rr(px, py, x, y, w, h, r) && !in_rr(px, py, x + sw, y + sw, w - 2.0 * sw, h - 2.0 * sw, (r - sw).max(0.0)));
    paint(l, &cov, c, a);
}

fn chamfer_pts(x: f32, y: f32, w: f32, h: f32, c: f32) -> Vec<(f32, f32)> {
    vec![(x + c, y), (x + w, y), (x + w, y + h - c), (x + w - c, y + h), (x, y + h), (x, y + c)]
}

fn fill_poly(l: &mut Layer, pts: &[(f32, f32)], c: Rgb, a: f32) {
    let cov = coverage(l.w, l.h, |px, py| in_poly(px, py, pts));
    paint(l, &cov, c, a);
}

fn stroke_chamfer(l: &mut Layer, x: f32, y: f32, w: f32, h: f32, cc: f32, sw: f32, c: Rgb, a: f32) {
    let outer = chamfer_pts(x, y, w, h, cc);
    let inner = chamfer_pts(x + sw, y + sw, w - 2.0 * sw, h - 2.0 * sw, (cc - sw * 0.4).max(0.5));
    let cov = coverage(l.w, l.h, |px, py| in_poly(px, py, &outer) && !in_poly(px, py, &inner));
    paint(l, &cov, c, a);
}

fn stroke_line(l: &mut Layer, pts: &[(f32, f32)], wd: f32, c: Rgb, a: f32) {
    let cov = coverage(l.w, l.h, |px, py| pts.windows(2).any(|s| seg_dist(px, py, s[0].0, s[0].1, s[1].0, s[1].1) <= wd / 2.0));
    paint(l, &cov, c, a);
}

/// A ring segment: points whose distance from (cx, cy) is within `hw` of `r` and whose angle (y pointing down) lies in a0..a1.
fn stroke_arc(l: &mut Layer, cx: f32, cy: f32, r: f32, hw: f32, a0: f32, a1: f32, c: Rgb, a: f32) {
    let cov = coverage(l.w, l.h, |px, py| {
        let dx = px - cx;
        let dy = py - cy;
        let d = (dx * dx + dy * dy).sqrt();
        if (d - r).abs() > hw {
            return false;
        }
        let ang = dy.atan2(dx);
        ang >= a0 && ang <= a1
    });
    paint(l, &cov, c, a);
}

fn cubic_pts(p0: (f32, f32), c1: (f32, f32), c2: (f32, f32), p3: (f32, f32), n: usize) -> Vec<(f32, f32)> {
    let mut v = Vec::new();
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let mt = 1.0 - t;
        v.push((
            mt * mt * mt * p0.0 + 3.0 * mt * mt * t * c1.0 + 3.0 * mt * t * t * c2.0 + t * t * t * p3.0,
            mt * mt * mt * p0.1 + 3.0 * mt * mt * t * c1.1 + 3.0 * mt * t * t * c2.1 + t * t * t * p3.1,
        ));
    }
    v
}

/// Text into a transparent sprite: the ink keeps its colour and the coverage becomes the alpha.
fn put_text(l: &mut Layer, fonts: &Fonts, txt: &str, x: f32, y_mid: f32, size: f32, c: Rgb, a: f32, centre: bool) {
    if txt.is_empty() {
        return;
    }
    let w = fonts.width(txt, size, true);
    let start = if centre { x - w / 2.0 } else { x };
    let (m, x0, y0) = fonts.run_at(txt, start, y_mid + BASELINE_K * size, size, true);
    for my in 0..m.h {
        for mx in 0..m.w {
            let cov = m.a[my * m.w + mx];
            if cov <= 0.0 {
                continue;
            }
            let gx = x0 + mx as i32;
            let gy = y0 + my as i32;
            if gx < 0 || gy < 0 || gx as usize >= l.w || gy as usize >= l.h {
                continue;
            }
            l.over_px(gx as usize, gy as usize, c, cov * a * 255.0);
        }
    }
}

// ---------------------------------------------------------------------------------------------------- sprites
/// The box around a state sprite: outlined, or filled for an "on" state.
fn frame(l: &mut Layer, look: &Look, filled: bool) {
    let w = l.w as f32;
    let h = l.h as f32;
    if look.kind == BarKind::Chamfer {
        if filled {
            fill_poly(l, &chamfer_pts(0.5, 0.5, w - 1.0, h - 1.0, 4.0), look.on_fill, 1.0);
        } else {
            stroke_chamfer(l, 0.5, 0.5, w - 1.0, h - 1.0, 4.0, 1.5, look.ink.c, look.ink.a * 0.9);
        }
    } else if filled {
        fill_rr(l, 0.5, 0.5, w - 1.0, h - 1.0, 5.0, look.on_fill, 1.0);
    } else {
        stroke_rr(l, 0.5, 0.5, w - 1.0, h - 1.0, 5.0, 1.5, look.ink.c, look.ink.a * 0.9);
    }
}

fn label_box(fonts: &Fonts, look: &Look, w: usize, h: usize, text: &str, size: f32) -> Layer {
    let mut l = Layer::new(w, h);
    frame(&mut l, look, false);
    put_text(&mut l, fonts, text, w as f32 / 2.0, h as f32 / 2.0, size, look.ink.c, look.ink.a, true);
    l
}

/// Caps and Num: a letter or digit in a box; the "on" state is filled and has a small lock badge in the corner.
fn key_sprite(fonts: &Fonts, look: &Look, glyph: &str, on: bool) -> Layer {
    let mut l = Layer::new(25, 22);
    frame(&mut l, look, on);
    let (ink, ia) = if on { (look.on_ink, 1.0) } else { (look.ink.c, look.ink.a) };
    let (cx, cy) = if on { (11.5, 9.5) } else { (12.5, 11.0) };
    put_text(&mut l, fonts, glyph, cx, cy, 12.0, ink, ia, true);
    if on {
        fill_rr(&mut l, 16.5, 15.0, 6.0, 4.5, 0.8, ink, ia);
        stroke_arc(&mut l, 19.5, 15.0, 1.7, 0.6, -PI, 0.0, ink, ia);
    }
    l
}

fn padlock_sprite(look: &Look, closed: bool) -> Layer {
    let mut l = Layer::new(21, 20);
    frame(&mut l, look, false);
    let (ink, a) = (look.ink.c, look.ink.a);
    fill_rr(&mut l, 6.5, 9.5, 8.0, 6.5, 1.2, ink, a);
    if closed {
        stroke_arc(&mut l, 10.5, 9.5, 2.7, 0.75, -PI, 0.0, ink, a);
    } else {
        stroke_arc(&mut l, 10.5, 7.0, 2.7, 0.75, -PI, -0.4 * PI, ink, a);
        stroke_line(&mut l, &[(7.8, 7.0), (7.8, 9.5)], 1.5, ink, a);
    }
    l
}

fn conn_sprite(fonts: &Fonts, look: &Look, conn: Conn) -> Layer {
    match conn {
        Conn::Cable => {
            let mut l = Layer::new(21, 20);
            frame(&mut l, look, false);
            let (ink, a) = (look.ink.c, look.ink.a);
            stroke_rr(&mut l, 4.5, 4.5, 6.0, 4.5, 1.0, 1.3, ink, a);
            let pts = cubic_pts((10.5, 6.8), (16.5, 6.8), (16.5, 15.0), (10.5, 15.0), 16);
            stroke_line(&mut l, &pts, 1.4, ink, a);
            fill_rr(&mut l, 4.5, 13.2, 6.0, 3.6, 0.8, ink, a);
            l
        }
        Conn::Receiver => {
            let mut l = Layer::new(21, 20);
            frame(&mut l, look, false);
            let (ink, a) = (look.ink.c, look.ink.a);
            stroke_rr(&mut l, 4.5, 11.0, 11.0, 5.5, 1.5, 1.3, ink, a);
            fill_rr(&mut l, 15.5, 12.5, 2.5, 2.5, 0.0, ink, a);
            for (i, r) in RECV_ARC_R.iter().enumerate() {
                stroke_arc(&mut l, 10.0, RECV_ARC_CY, *r, ARC_HW, -0.8 * PI, -0.2 * PI, ink, if i == 0 { a } else { a * 0.6 });
            }
            l
        }
        Conn::Bt(_) => label_box(fonts, look, 21, 20, &conn.label(), 7.5),
    }
}

fn digit_size(look: &Look) -> f32 {
    if look.kind == BarKind::Chamfer {
        13.0
    } else {
        14.0
    }
}

fn glyph_sprite(fonts: &Fonts, look: &Look, w: usize, h: usize, txt: &str, size: f32) -> Layer {
    let mut l = Layer::new(w, h);
    put_text(&mut l, fonts, txt, w as f32 / 2.0, h as f32 / 2.0, size, look.ink.c, look.ink.a, true);
    l
}

fn battery_sprite(look: &Look, state: usize) -> Layer {
    let st = state.min(6);
    let mut l = Layer::new(36, 18);
    let chamfer = look.kind == BarKind::Chamfer;
    let seg = if look.kind == BarKind::Soft { look.ink.c } else { look.accent };
    let (segments, edge, fill): (usize, Rgb, Rgb) = match st {
        0 => (0, RED, RED),
        1 => (1, RED, RED),
        2 => (2, look.ink.c, AMBER),
        3 => (3, look.ink.c, seg),
        4 => (4, look.ink.c, seg),
        5 => (5, look.ink.c, seg),
        _ => (0, GREEN, GREEN),
    };
    let ea = if st <= 1 || st == 6 { 1.0 } else { look.ink.a };
    if chamfer {
        stroke_chamfer(&mut l, 0.5, 0.5, 32.0, 17.0, 4.0, 1.5, edge, ea);
    } else {
        stroke_rr(&mut l, 0.5, 0.5, 32.0, 17.0, 4.5, 1.5, edge, ea);
    }
    fill_rr(&mut l, 33.5, 5.5, 2.5, 7.0, 0.8, edge, ea);
    for i in 0..segments {
        let x = 3.2 + i as f32 * 5.6;
        fill_rr(&mut l, x, 3.5, 4.2, 11.0, if chamfer { 0.0 } else { 1.0 }, fill, 1.0);
    }
    if st == 6 {
        let (bx, by) = (16.5f32, 9.0f32);
        let bolt = [(bx + 3.0, by - 6.0), (bx - 4.5, by + 1.0), (bx, by + 1.0), (bx - 3.0, by + 6.0), (bx + 4.5, by - 1.0), (bx, by - 1.0)];
        fill_poly(&mut l, &bolt, GREEN, 1.0);
    }
    l
}

fn sprite_name(id: u16) -> String {
    let n = match id {
        1 => "num_off".to_string(),
        2 => "num_on".to_string(),
        3 => "caps_off".to_string(),
        4 => "caps_on".to_string(),
        5 => "padlock_closed".to_string(),
        6 => "padlock_open".to_string(),
        7 => "os_win".to_string(),
        8 => "os_mac".to_string(),
        9 => "conn_usb".to_string(),
        10 => "conn_2g4".to_string(),
        11..=13 => format!("conn_bt{}", id - 10),
        14..=20 => format!("battery_{}", id - 14),
        21 => "percent".to_string(),
        30..=39 => format!("digit_{}", id - 30),
        _ => format!("separator_{}", id.saturating_sub(40)),
    };
    format!("icon_{:02}_{}", id, n)
}

/// The sprite of an icon in the given look; None for an icon that is not part of the status bar.
fn sprite_for_icon(fonts: &Fonts, look: &Look, id: u16) -> Option<Layer> {
    let l = match id {
        1 => key_sprite(fonts, look, "1", false),
        2 => key_sprite(fonts, look, "1", true),
        3 => key_sprite(fonts, look, "A", false),
        4 => key_sprite(fonts, look, "A", true),
        5 => padlock_sprite(look, true),
        6 => padlock_sprite(look, false),
        7 => label_box(fonts, look, 21, 20, "WIN", 7.5),
        8 => label_box(fonts, look, 21, 20, "MAC", 7.5),
        9..=13 => conn_sprite(fonts, look, Conn::from_mode((id - ICON_CONN) as usize)),
        14..=20 => battery_sprite(look, (id - ICON_BATTERY) as usize),
        21 => glyph_sprite(fonts, look, 13, 13, "%", 11.0),
        30..=39 => glyph_sprite(fonts, look, 11, 17, &((id - ICON_DIGIT0) as u32).to_string(), digit_size(look)),
        40..=43 => glyph_sprite(fonts, look, 11, 17, ":", digit_size(look)),
        _ => return None,
    };
    Some(l)
}

// ---------------------------------------------------------------------------------------------------- ARGB4444 (the icon format of the screen)
fn nibble(v: f32) -> u16 {
    let n = (v / 17.0).round();
    if n < 0.0 {
        0
    } else if n > 15.0 {
        15
    } else {
        n as u16
    }
}

/// The 16-bit words of an ARGB4444 icon: alpha in bits 12..15, red 8..11, green 4..7, blue 0..3 (the decoder of the builder: value x 17).
pub fn argb4444_words(l: &Layer) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::with_capacity(l.w * l.h);
    for i in 0..l.w * l.h {
        let a = nibble(l.a[i]);
        if a == 0 {
            out.push(0);
            continue;
        }
        let r = nibble(l.rgb[i * 3]);
        let g = nibble(l.rgb[i * 3 + 1]);
        let b = nibble(l.rgb[i * 3 + 2]);
        out.push((a << 12) | (r << 8) | (g << 4) | b);
    }
    out
}

/// The bytes of an ARGB4444 icon (each word little endian, as the builder's place_icon writes them).
pub fn encode_argb4444(l: &Layer) -> Vec<u8> {
    let mut v: Vec<u8> = Vec::with_capacity(l.w * l.h * 2);
    for w in argb4444_words(l).iter() {
        v.extend_from_slice(&w.to_le_bytes());
    }
    v
}

/// Decode ARGB4444 bytes (the same arithmetic as the builder's icon_image: every nibble times 17).
pub fn decode_argb4444(w: usize, h: usize, data: &[u8]) -> Layer {
    let mut l = Layer::new(w, h);
    if data.len() < w * h * 2 {
        return l;
    }
    for i in 0..w * h {
        let v = u16::from_le_bytes([data[i * 2], data[i * 2 + 1]]);
        let a = ((v >> 12) & 15) as f32 * 17.0;
        let r = ((v >> 8) & 15) as f32 * 17.0;
        let g = ((v >> 4) & 15) as f32 * 17.0;
        let b = (v & 15) as f32 * 17.0;
        l.set_px(i % w, i / w, [r, g, b], a);
    }
    l
}

/// Round every channel to what the screen can show.
pub fn quantise_argb4444(l: &mut Layer) {
    let q = decode_argb4444(l.w, l.h, &encode_argb4444(l));
    *l = q;
}

// ---------------------------------------------------------------------------------------------------- placement
pub struct Placed {
    /// the icon number in the screen's icon table
    pub icon: u16,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub layer: Layer,
}

fn make(fonts: &Fonts, look: &Look, id: u16, x: i32, y: i32) -> Option<Placed> {
    let layer = sprite_for_icon(fonts, look, id)?;
    Some(Placed { icon: id, name: sprite_name(id), x, y, layer })
}

/// Every sprite of the bar for a state, with its position (not yet rounded to the screen's colour depth).
pub fn placed(fonts: &Fonts, sk: &SkinParams, st: &TbState) -> Vec<Placed> {
    let look = Look::of(sk);
    let lay = layout(st);
    let mut out: Vec<Placed> = Vec::new();
    let mut push = |p: Option<Placed>| {
        if let Some(p) = p {
            out.push(p);
        }
    };
    for (ch, x) in lay.clock.iter() {
        let id = if *ch == ':' { ICON_COLON } else { ICON_DIGIT0 + ch.to_digit(10).unwrap_or(0) as u16 };
        push(make(fonts, &look, id, *x, CLOCK.1));
    }
    push(make(fonts, &look, ICON_OS + if st.mac { 1 } else { 0 }, OS_POS.0, OS_POS.1));
    push(make(fonts, &look, st.conn.icon(), CONN_POS.0, CONN_POS.1));
    push(make(fonts, &look, ICON_PADLOCK + if st.padlock { 0 } else { 1 }, PADLOCK_POS.0, PADLOCK_POS.1));
    push(make(fonts, &look, ICON_CAPS + if st.caps { 1 } else { 0 }, CAPS_POS.0, CAPS_POS.1));
    push(make(fonts, &look, ICON_NUM + if st.num { 1 } else { 0 }, NUM_POS.0, NUM_POS.1));
    for (ch, x) in lay.pct_digits.iter() {
        push(make(fonts, &look, ICON_DIGIT0 + ch.to_digit(10).unwrap_or(0) as u16, *x, PCT_Y));
    }
    push(make(fonts, &look, ICON_PERCENT, PCT_SIGN_POS.0, PCT_SIGN_POS.1));
    push(make(fonts, &look, ICON_BATTERY + battery_state(st.pct, st.charging) as u16, BATTERY_POS.0, BATTERY_POS.1));
    out
}

/// Draw the bar's sprites onto a page as the screen shows them (every sprite rounded to ARGB4444 first).
pub fn draw_sprites(cv: &mut Canvas, fonts: &Fonts, sk: &SkinParams, st: &TbState) {
    for p in placed(fonts, sk, st).iter() {
        let mut layer = p.layer.clone();
        quantise_argb4444(&mut layer);
        cv.over_layer(p.x, p.y, &layer);
    }
}

/// Status Bar B (R7): how far the whole bar moves up so that no ink of any sprite (every state, after the ARGB4444 rounding) reaches
/// below row 23, two rows above the plate edge at row 25. One value per skin; the firmware build moves the records by the same amount.
pub fn status_lift(fonts: &Fonts, sk: &SkinParams) -> i32 {
    // The sprites depend on the drawing mode and the bar shape, not on the colours: one measurement per pair.
    static CACHE: std::sync::Mutex<Vec<(String, i32)>> = std::sync::Mutex::new(Vec::new());
    let key = format!("{:?}/{:?}", sk.mode, sk.bar);
    if let Some((_, v)) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(k, _)| *k == key) {
        return *v;
    }
    let v = status_lift_measure(fonts, sk);
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).push((key, v));
    v
}

fn status_lift_measure(fonts: &Fonts, sk: &SkinParams) -> i32 {
    let mut top = i32::MAX;
    let mut bottom = i32::MIN;
    for p in catalogue(fonts, sk).iter() {
        let mut layer = p.layer.clone();
        quantise_argb4444(&mut layer);
        let rows: Vec<i32> = if (ICON_DIGIT0..ICON_DIGIT0 + 10).contains(&p.icon) { vec![p.y, PCT_Y] } else { vec![p.y] };
        for (i, &a) in layer.a.iter().enumerate() {
            if a > 0.0 {
                let r = (i / layer.w) as i32;
                for y0 in rows.iter() {
                    top = top.min(y0 + r);
                    bottom = bottom.max(y0 + r);
                }
            }
        }
    }
    if bottom == i32::MIN {
        return 0;
    }
    (bottom - 23).max(0).min(top - 1).max(0)
}

/// The sprites as the screen shows them after the Status Bar B lift.
pub fn draw_sprites_lifted(cv: &mut Canvas, fonts: &Fonts, sk: &SkinParams, st: &TbState) {
    let lift = status_lift(fonts, sk);
    for p in placed(fonts, sk, st).iter() {
        let mut layer = p.layer.clone();
        quantise_argb4444(&mut layer);
        cv.over_layer(p.x, p.y - lift, &layer);
    }
}

/// The same without the rounding (to see what the rounding changes).
pub fn draw_sprites_raw(cv: &mut Canvas, fonts: &Fonts, sk: &SkinParams, st: &TbState) {
    for p in placed(fonts, sk, st).iter() {
        cv.over_layer(p.x, p.y, &p.layer);
    }
}

/// Every sprite of the status bar (35 icons: 1..=21 and 30..=43), each at the slot where the screen places it.
/// This is the set that step B installs: the icon numbers are those of the screen's icon table.
pub fn catalogue(fonts: &Fonts, sk: &SkinParams) -> Vec<Placed> {
    let look = Look::of(sk);
    let mut out: Vec<Placed> = Vec::new();
    for id in icon_ids().iter() {
        let (x, y) = slot_of(*id);
        if let Some(p) = make(fonts, &look, *id, x, y) {
            out.push(p);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------- plate (the bar's background)
/// The bar's background and line, exactly as the Page 22 preview draws it: a plate with a line (Flat), a glowing line (Neon)
/// or a gradient with angled lines (Gaming 3D). Draws into rows 0..26 of any canvas.
pub fn draw_plate(cv: &mut Canvas, sk: &SkinParams) {
    let w = cv.w as i32;
    match sk.mode {
        SkinMode::Gaming3D => {
            for y in 0..26usize {
                let v = clip255(rnd((y as f64 + 0.5) * 256.0 / 26.0 - 0.5));
                let mut c = [0.0f32; 3];
                for k in 0..3 {
                    let a = sk.panel[k] as f64;
                    let b = sk.bg[k] as f64;
                    c[k] = (a + (b - a) * v / 255.0).floor() as f32;
                }
                cv.fill_rect_incl(0, y as i32, w, y as i32, c);
            }
            let lines: [(&[(f64, f64)], Rgb); 2] = [
                (&[(0.0, 25.0), (112.0, 25.0), (120.0, 21.0), (200.0, 21.0), (208.0, 25.0), (319.0, 25.0)], sk.accent),
                (&[(124.0, 2.0), (196.0, 2.0)], sk.secondary),
            ];
            for (pts, col) in lines.iter() {
                let mut i = 0;
                while i + 1 < pts.len() {
                    let pl = p_wide_line(cv.w, 40, pts[i].0, pts[i].1, pts[i + 1].0, pts[i + 1].1, 2);
                    for j in 0..pl.len() {
                        if pl[j] {
                            let x = (j % cv.w) as i32;
                            let y = (j / cv.w) as i32;
                            cv.fill_rect_incl(x, y, x, y, *col);
                        }
                    }
                    i += 1;
                }
            }
        }
        SkinMode::Neon => {
            cv.fill_rect_incl(0, 0, w, 26, sk.bg);
            let (gw, gh) = (cv.w, 40usize);
            let line = p_wide_line(gw, gh, 0.0, 25.0, cv.w as f64, 25.0, 3);
            let mut planes: Vec<Vec<f64>> = Vec::new();
            for k in 0..4 {
                let v = if k < 3 { sk.accent[k] as f64 } else { 220.0 };
                let p: Vec<f64> = line.iter().map(|&b| if b { v } else { 0.0 }).collect();
                let blurred = gaussian_blur(&p, gw, gh, 2.0);
                planes.push(blurred.iter().map(|&x| clip255(rnd(x))).collect());
            }
            let mut glow = Layer::new(gw, gh);
            for i in 0..gw * gh {
                glow.rgb[i * 3] = planes[0][i] as f32;
                glow.rgb[i * 3 + 1] = planes[1][i] as f32;
                glow.rgb[i * 3 + 2] = planes[2][i] as f32;
                glow.a[i] = planes[3][i] as f32;
            }
            cv.over_layer(0, 0, &glow);
            cv.fill_rect_incl(0, 25, w, 25, sk.accent);
        }
        SkinMode::Flat => {
            cv.fill_rect_incl(0, 0, w, 25, sk.panel);
            cv.fill_rect_incl(0, 25, w, 25, sk.rim);
        }
    }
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

    fn at(l: &Layer, x: usize, y: usize) -> ([f32; 3], f32) {
        let i = y * l.w + x;
        ([l.rgb[i * 3], l.rgb[i * 3 + 1], l.rgb[i * 3 + 2]], l.a[i])
    }

    #[test]
    fn positions_are_those_of_the_records_in_the_trusted_image() {
        assert_eq!(CLOCK, (12, 10));
        assert_eq!(OS_POS, (84, 10));
        assert_eq!(CONN_POS, (109, 10));
        assert_eq!(PADLOCK_POS, (135, 10));
        assert_eq!(CAPS_POS, (160, 10));
        assert_eq!(NUM_POS, (186, 10));
        assert_eq!((PCT_RIGHT, PCT_Y), (253, 12));
        assert_eq!(PCT_SIGN_POS, (256, 14));
        assert_eq!(BATTERY_POS, (277, 11));
        // the sprites do not overlap each other in a row: 25 wide Num ends at 211, the digits start at 231
        assert!(NUM_POS.0 + 25 < PCT_RIGHT - 2 * GLYPH_W);
        assert!(OS_POS.0 + 21 < CONN_POS.0 && CONN_POS.0 + 21 < PADLOCK_POS.0 && PADLOCK_POS.0 + 21 < CAPS_POS.0 && CAPS_POS.0 + 25 < NUM_POS.0);
    }

    #[test]
    fn icon_table_sizes_equal_the_survey() {
        let expect: [(u16, usize, usize); 35] = [
            (1, 25, 22), (2, 25, 22), (3, 25, 22), (4, 25, 22), (5, 21, 20), (6, 21, 20), (7, 21, 20), (8, 21, 20), (9, 21, 20), (10, 21, 20),
            (11, 21, 20), (12, 21, 20), (13, 21, 20), (14, 36, 18), (15, 36, 18), (16, 36, 18), (17, 36, 18), (18, 36, 18), (19, 36, 18),
            (20, 36, 18), (21, 13, 13), (30, 11, 17), (31, 11, 17), (32, 11, 17), (33, 11, 17), (34, 11, 17), (35, 11, 17), (36, 11, 17),
            (37, 11, 17), (38, 11, 17), (39, 11, 17), (40, 11, 17), (41, 11, 17), (42, 11, 17), (43, 11, 17),
        ];
        let ids = icon_ids();
        assert_eq!(ids.len(), 35);
        for (i, (id, w, h)) in expect.iter().enumerate() {
            assert_eq!(ids[i], *id);
            assert_eq!(icon_size(*id), Some((*w, *h)), "icon {}", id);
        }
        assert_eq!(icon_size(22), None);
        assert_eq!(icon_size(118), None);
        // the new data to install: 26,606 bytes of ARGB4444
        let total: usize = ids.iter().map(|i| icon_size(*i).map(|(w, h)| w * h * 2).unwrap_or(0)).sum();
        assert_eq!(total, 26_606);
    }

    #[test]
    fn battery_states_follow_the_thresholds() {
        let expect: [(i32, bool, usize); 12] =
            [(0, false, 0), (7, false, 0), (8, false, 1), (20, false, 1), (21, false, 2), (44, false, 2), (45, false, 3), (64, false, 3), (65, false, 4), (89, false, 4), (90, false, 5), (30, true, 6)];
        for (p, c, s) in expect.iter() {
            assert_eq!(battery_state(*p, *c), *s, "pct {} charging {}", p, c);
        }
    }

    #[test]
    fn layout_puts_every_character_where_the_screen_does() {
        let lay = layout(&TbState::default());
        assert_eq!(lay.clock, vec![('1', 12), ('2', 23), (':', 34), ('4', 45), ('5', 56)]);
        assert_eq!(lay.pct_digits, vec![('8', 231), ('2', 242)]);
        let full = layout(&TbState { pct: 100, ..TbState::default() });
        assert_eq!(full.pct_digits, vec![('1', 220), ('0', 231), ('0', 242)]);
        let one = layout(&TbState { pct: 5, hour: 7, minute: 5, ..TbState::default() });
        assert_eq!(one.clock[0], ('0', 12));
        assert_eq!(one.pct_digits, vec![('5', 242)]);
    }

    #[test]
    fn connection_modes_follow_the_screen_order() {
        assert_eq!(Conn::Cable.mode(), 0);
        assert_eq!(Conn::Receiver.mode(), 1);
        assert_eq!(Conn::Bt(1).mode(), 2);
        assert_eq!(Conn::Bt(2).mode(), 3);
        assert_eq!(Conn::Bt(3).mode(), 4);
        assert_eq!(Conn::Bt(0).mode(), 2);
        assert_eq!(Conn::Bt(9).mode(), 4);
        for m in 0..5usize {
            assert_eq!(Conn::from_mode(m).mode(), m);
            assert_eq!(Conn::from_mode(m).icon(), 9 + m as u16);
        }
        let labels: Vec<String> = (0..5usize).map(|m| Conn::from_mode(m).label()).collect();
        assert_eq!(labels, vec!["USB", "2.4G", "BT1", "BT2", "BT3"]);
        assert_eq!(TbState::default().conn, Conn::Receiver);
    }

    #[test]
    fn the_receiver_arcs_stay_inside_the_sprite() {
        let top = RECV_ARC_CY - RECV_ARC_R[1] - ARC_HW;
        assert!(top >= 2.0, "the top of the signal arcs is at {} and would touch the box", top);
        assert!(RECV_ARC_CY + ARC_HW <= 20.0);
    }

    #[test]
    fn rounded_rectangle_and_polygon_membership() {
        assert!(in_rr(5.0, 5.0, 0.0, 0.0, 10.0, 10.0, 3.0));
        assert!(!in_rr(0.1, 0.1, 0.0, 0.0, 10.0, 10.0, 3.0));
        assert!(!in_rr(11.0, 5.0, 0.0, 0.0, 10.0, 10.0, 3.0));
        let tri = [(0.0f32, 0.0f32), (10.0, 0.0), (0.0, 10.0)];
        assert!(in_poly(2.0, 2.0, &tri));
        assert!(!in_poly(8.0, 8.0, &tri));
    }

    #[test]
    fn coverage_of_a_half_pixel_square_is_a_quarter_to_a_half() {
        let c = coverage(2, 1, |px, py| px >= 0.5 && px < 1.5 && py >= 0.0 && py < 1.0);
        assert!((c[0] - 0.5).abs() < 1e-6);
        assert!((c[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn argb4444_words_and_bytes_follow_the_builder_decoder() {
        let mut l = Layer::new(3, 1);
        l.set_px(0, 0, [255.0, 255.0, 255.0], 255.0);
        l.set_px(1, 0, [17.0, 34.0, 51.0], 68.0);
        // a fully transparent pixel is stored as zero whatever its colour
        l.set_px(2, 0, [200.0, 100.0, 50.0], 0.0);
        let w = argb4444_words(&l);
        assert_eq!(w, vec![0xFFFF, 0x4123, 0x0000]);
        let b = encode_argb4444(&l);
        assert_eq!(b, vec![0xFF, 0xFF, 0x23, 0x41, 0x00, 0x00]);
        let d = decode_argb4444(3, 1, &b);
        assert_eq!(at(&d, 0, 0), ([255.0, 255.0, 255.0], 255.0));
        assert_eq!(at(&d, 1, 0), ([17.0, 34.0, 51.0], 68.0));
        assert_eq!(at(&d, 2, 0).1, 0.0);
        // too little data gives an empty icon, never a panic
        assert_eq!(decode_argb4444(3, 1, &[1, 2]).a[0], 0.0);
    }

    #[test]
    fn quantising_leaves_only_multiples_of_17() {
        let mut l = Layer::new(4, 4);
        for i in 0..16usize {
            l.set_px(i % 4, i / 4, [i as f32 * 16.0, 255.0 - i as f32 * 9.0, 100.0], 40.0 + i as f32 * 13.0);
        }
        quantise_argb4444(&mut l);
        for i in 0..16usize {
            assert_eq!(l.a[i] % 17.0, 0.0);
            if l.a[i] > 0.0 {
                for k in 0..3 {
                    assert_eq!(l.rgb[i * 3 + k] % 17.0, 0.0);
                }
            }
        }
    }

    #[test]
    fn plate_has_the_accent_line_in_every_mode() {
        for (name, row_colour) in [("Preset 3", [57u8, 255, 136]), ("Factory", [89u8, 168, 255])].iter() {
            let sk = by_name(name).unwrap();
            let mut cv = Canvas::new(320, 34, sk.bg);
            draw_plate(&mut cv, &sk);
            assert_eq!(cv.get_u8(300, 25), *row_colour, "{}", name);
        }
    }

    #[test]
    fn every_sprite_has_the_size_of_its_icon_and_some_ink() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        for name in ["Factory", "Night Circuit", "Gaming 3D"].iter() {
            let sk = by_name(name).unwrap();
            let cat = catalogue(&f, &sk);
            assert_eq!(cat.len(), 35);
            for p in cat.iter() {
                assert_eq!(icon_size(p.icon), Some((p.layer.w, p.layer.h)), "{} {}", name, p.name);
                let ink: f32 = p.layer.a.iter().sum();
                assert!(ink > 300.0, "sprite {} of {} is nearly empty ({})", p.name, name, ink);
                assert_eq!(encode_argb4444(&p.layer).len(), p.layer.w * p.layer.h * 2);
            }
        }
    }

    #[test]
    fn default_state_places_fourteen_sprites_with_the_screens_icon_numbers() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Preset 3").unwrap();
        let p = placed(&f, &sk, &TbState::default());
        let icons: Vec<u16> = p.iter().map(|s| s.icon).collect();
        // clock 1 2 : 4 5, OS WIN, receiver, open padlock, Caps off, Num off, battery digits 8 2, percent, battery state 4
        assert_eq!(icons, vec![31, 32, 40, 34, 35, 7, 10, 6, 3, 1, 38, 32, 21, 18]);
        assert_eq!((p[0].x, p[0].y), (12, 10));
        assert_eq!((p[11].x, p[11].y), (242, 12));
        assert_eq!((p[13].x, p[13].y), (277, 11));
    }

    #[test]
    fn a_bluetooth_state_places_the_bt_sprite() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Preset 3").unwrap();
        for (n, id) in [(1u8, 11u16), (2u8, 12u16), (3u8, 13u16)].iter() {
            let p = placed(&f, &sk, &TbState { conn: Conn::Bt(*n), ..TbState::default() });
            assert!(p.iter().any(|s| s.icon == *id && s.x == 109 && s.y == 10), "missing icon {}", id);
        }
    }

    #[test]
    fn the_five_connection_sprites_differ_from_each_other() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Preset 3").unwrap();
        let look = Look::of(&sk);
        let s: Vec<Layer> = (0..5usize).map(|m| conn_sprite(&f, &look, Conn::from_mode(m))).collect();
        let diff = |x: &Layer, y: &Layer| -> f32 { x.a.iter().zip(y.a.iter()).map(|(p, q)| (p - q).abs()).sum() };
        for i in 0..5usize {
            for j in (i + 1)..5usize {
                assert!(diff(&s[i], &s[j]) > 500.0, "connection sprites {} and {} are too alike ({})", i, j, diff(&s[i], &s[j]));
            }
        }
    }

    #[test]
    fn an_on_state_is_filled_and_an_off_state_is_an_outline() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Preset 3").unwrap();
        let look = Look::of(&sk);
        let off = key_sprite(&f, &look, "A", false);
        let on = key_sprite(&f, &look, "A", true);
        let a_off: f32 = off.a.iter().sum();
        let a_on: f32 = on.a.iter().sum();
        assert!(a_on > a_off * 2.0, "on {} off {}", a_on, a_off);
        // a pixel inside the filled box, away from the letter and the badge, has the accent colour
        let (c, a) = at(&on, 3, 11);
        assert_eq!(c, sk.accent);
        assert_eq!(a, 255.0);
    }

    #[test]
    fn battery_bars_and_semantic_colours() {
        let sk = by_name("Preset 3").unwrap();
        let look = Look::of(&sk);
        let ink = |l: &Layer| -> f32 { l.a.iter().sum() };
        let b0 = battery_sprite(&look, 0);
        let b1 = battery_sprite(&look, 1);
        let b2 = battery_sprite(&look, 2);
        let b3 = battery_sprite(&look, 3);
        let b5 = battery_sprite(&look, 5);
        assert!(ink(&b1) > ink(&b0) && ink(&b2) > ink(&b1) && ink(&b3) > ink(&b2) && ink(&b5) > ink(&b3));
        // the outline of an empty or low battery is red, the first bar of a low battery is red, two bars are amber
        assert_eq!(at(&b0, 1, 9), (RED, 255.0));
        assert_eq!(at(&b1, 5, 9), (RED, 255.0));
        assert_eq!(at(&b2, 5, 9), (AMBER, 255.0));
        // bars of a neon skin use the accent colour
        assert_eq!(at(&b5, 5, 9), (sk.accent, 255.0));
        assert_eq!(at(&b5, 28, 9), (sk.accent, 255.0));
        // the soft skin uses its text colour
        let f = by_name("Factory").unwrap();
        let fl = Look::of(&f);
        assert_eq!(at(&battery_sprite(&fl, 5), 5, 9), (f.text, 255.0));
    }

    #[test]
    fn charging_battery_is_green_with_a_bolt() {
        let sk = by_name("Preset 3").unwrap();
        let look = Look::of(&sk);
        let ch = battery_sprite(&look, 6);
        assert_eq!(at(&ch, 1, 9), (GREEN, 255.0));
        let mut bolt_px = 0;
        for y in 4..14usize {
            for x in 12..22usize {
                let (c, a) = at(&ch, x, y);
                if a > 100.0 && c == GREEN {
                    bolt_px += 1;
                }
            }
        }
        assert!(bolt_px >= 8, "only {} bolt pixels", bolt_px);
        // no bars while charging
        assert_eq!(at(&ch, 5, 4).1, 0.0);
    }

    #[test]
    fn bar_kinds_follow_the_skin_mode() {
        assert_eq!(bar_kind(SkinMode::Flat), BarKind::Soft);
        assert_eq!(bar_kind(SkinMode::Neon), BarKind::Neon);
        assert_eq!(bar_kind(SkinMode::Gaming3D), BarKind::Chamfer);
    }

    #[test]
    fn the_bar_changes_with_the_state() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Night Circuit").unwrap();
        let mut a = Canvas::new(320, 34, sk.bg);
        let mut b = Canvas::new(320, 34, sk.bg);
        draw_sprites(&mut a, &f, &sk, &TbState::default());
        draw_sprites(&mut b, &f, &sk, &TbState { caps: true, num: true, pct: 12, conn: Conn::Bt(2), ..TbState::default() });
        let mut diff = 0;
        for y in 0..34usize {
            for x in 0..320usize {
                if a.get_u8(x, y) != b.get_u8(x, y) {
                    diff += 1;
                }
            }
        }
        assert!(diff > 400, "only {} pixels differ", diff);
    }

    #[test]
    fn the_device_look_differs_from_the_raw_look_only_a_little() {
        let f = match fonts() {
            Some(f) => f,
            None => return,
        };
        let sk = by_name("Preset 3").unwrap();
        let mut a = Canvas::new(320, 34, sk.bg);
        let mut b = Canvas::new(320, 34, sk.bg);
        draw_sprites(&mut a, &f, &sk, &TbState::default());
        draw_sprites_raw(&mut b, &f, &sk, &TbState::default());
        let mut worst = 0i32;
        for y in 0..34usize {
            for x in 0..320usize {
                let (p, q) = (a.get_u8(x, y), b.get_u8(x, y));
                for k in 0..3 {
                    worst = worst.max((p[k] as i32 - q[k] as i32).abs());
                }
            }
        }
        assert!(worst <= 40, "rounding to 4 bits changes a pixel by {}", worst);
    }
}
