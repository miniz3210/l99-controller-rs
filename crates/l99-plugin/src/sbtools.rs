//! Helpers shared by the firmware tools: a report that prints and keeps its lines, picture helpers, and the placement of the status bar icons.

use l99_render::canvas::{Canvas, Layer};
use l99_render::statusbar::{
    battery_state, decode_argb4444, layout, Conn, TbState, BATTERY_POS, CAPS_POS, CLOCK, CONN_POS, ICON_BATTERY, ICON_CAPS, ICON_COLON, ICON_DIGIT0, ICON_NUM, ICON_OS,
    ICON_PADLOCK, ICON_PERCENT, NUM_POS, OS_POS, PADLOCK_POS, PCT_SIGN_POS, PCT_Y,
};
use std::path::Path;

/// Lines that are printed at once and kept, so that the whole report can be saved.
pub struct Report {
    lines: Vec<String>,
}

impl Report {
    pub fn new() -> Report {
        Report { lines: Vec::new() }
    }

    pub fn line<S: Into<String>>(&mut self, s: S) {
        let text: String = s.into();
        println!("{}", text);
        self.lines.push(text);
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        std::fs::write(path, self.lines.join("\n")).map_err(|e| format!("{}: {}", path.display(), e))
    }
}

/// The icon and the top-left position of every sprite of the bar for a state (the arithmetic of the status bar preview, without fonts).
pub fn placement(st: &TbState) -> Vec<(u16, i32, i32)> {
    let lay = layout(st);
    let mut v: Vec<(u16, i32, i32)> = Vec::new();
    for (ch, x) in lay.clock.iter() {
        let id = if *ch == ':' { ICON_COLON } else { ICON_DIGIT0 + ch.to_digit(10).unwrap_or(0) as u16 };
        v.push((id, *x, CLOCK.1));
    }
    v.push((ICON_OS + if st.mac { 1 } else { 0 }, OS_POS.0, OS_POS.1));
    v.push((st.conn.icon(), CONN_POS.0, CONN_POS.1));
    v.push((ICON_PADLOCK + if st.padlock { 0 } else { 1 }, PADLOCK_POS.0, PADLOCK_POS.1));
    v.push((ICON_CAPS + if st.caps { 1 } else { 0 }, CAPS_POS.0, CAPS_POS.1));
    v.push((ICON_NUM + if st.num { 1 } else { 0 }, NUM_POS.0, NUM_POS.1));
    for (ch, x) in lay.pct_digits.iter() {
        v.push((ICON_DIGIT0 + ch.to_digit(10).unwrap_or(0) as u16, *x, PCT_Y));
    }
    v.push((ICON_PERCENT, PCT_SIGN_POS.0, PCT_SIGN_POS.1));
    v.push((ICON_BATTERY + battery_state(st.pct, st.charging) as u16, BATTERY_POS.0, BATTERY_POS.1));
    v
}

/// Six states that show every kind of sprite.
pub fn demo_states() -> Vec<(&'static str, TbState)> {
    let d = TbState::default();
    vec![
        ("default: receiver 2.4G", d.clone()),
        ("cable, Caps and Num on, Mac, padlock closed, full", TbState { conn: Conn::Cable, caps: true, num: true, mac: true, padlock: true, pct: 100, ..d.clone() }),
        ("BT1, Caps on", TbState { conn: Conn::Bt(1), caps: true, hour: 9, minute: 30, ..d.clone() }),
        ("BT2, low battery", TbState { conn: Conn::Bt(2), hour: 7, minute: 5, pct: 12, ..d.clone() }),
        ("BT3, charging", TbState { conn: Conn::Bt(3), hour: 23, minute: 59, pct: 60, charging: true, ..d.clone() }),
        ("empty battery", TbState { hour: 0, minute: 0, pct: 5, ..d.clone() }),
    ]
}

/// ARGB4444 words of an icon to a layer, through the same arithmetic the screen tools use.
pub fn layer_from_words(w: usize, h: usize, words: &[u16]) -> Layer {
    let mut bytes: Vec<u8> = Vec::with_capacity(words.len() * 2);
    for v in words.iter() {
        bytes.push((*v & 0xFF) as u8);
        bytes.push((*v >> 8) as u8);
    }
    decode_argb4444(w, h, &bytes)
}

pub fn scale(src: &Canvas, k: usize) -> Canvas {
    let mut out = Canvas::new(src.w * k, src.h * k, [0.0, 0.0, 0.0]);
    for y in 0..out.h {
        for x in 0..out.w {
            let s = ((y / k) * src.w + x / k) * 3;
            let o = (y * out.w + x) * 3;
            out.px[o] = src.px[s];
            out.px[o + 1] = src.px[s + 1];
            out.px[o + 2] = src.px[s + 2];
        }
    }
    out
}

pub fn blit(dst: &mut Canvas, src: &Canvas, x0: usize, y0: usize) {
    for y in 0..src.h {
        for x in 0..src.w {
            if x0 + x < dst.w && y0 + y < dst.h {
                let s = (y * src.w + x) * 3;
                let o = ((y0 + y) * dst.w + x0 + x) * 3;
                dst.px[o] = src.px[s];
                dst.px[o + 1] = src.px[s + 1];
                dst.px[o + 2] = src.px[s + 2];
            }
        }
    }
}

/// Canvases one under the other with a grey gap.
pub fn stack(rows: &[Canvas], gap: usize) -> Canvas {
    let w = rows.iter().map(|r| r.w).max().unwrap_or(1);
    let h: usize = rows.iter().map(|r| r.h).sum::<usize>() + gap * rows.len().saturating_sub(1);
    let mut out = Canvas::new(w, h.max(1), [30.0, 30.0, 30.0]);
    let mut y = 0;
    for r in rows.iter() {
        blit(&mut out, r, 0, y);
        y += r.h + gap;
    }
    out
}

/// All layers as tiles at 4x on a dark sheet, left to right, top to bottom.
pub fn sprite_sheet(layers: &[Layer], bg: [f32; 3]) -> Canvas {
    let width = 1240usize;
    let mut tiles: Vec<Canvas> = Vec::new();
    for l in layers.iter() {
        let mut t = Canvas::new(l.w + 6, l.h + 6, bg);
        t.over_layer(3, 3, l);
        tiles.push(scale(&t, 4));
    }
    let mut positions: Vec<(usize, usize)> = Vec::new();
    let (mut x, mut y, mut row_h) = (8usize, 8usize, 0usize);
    for t in tiles.iter() {
        if x + t.w + 8 > width {
            x = 8;
            y += row_h + 8;
            row_h = 0;
        }
        positions.push((x, y));
        x += t.w + 8;
        row_h = row_h.max(t.h);
    }
    let mut sheet = Canvas::new(width, y + row_h + 8, [30.0, 30.0, 30.0]);
    for (i, t) in tiles.iter().enumerate() {
        blit(&mut sheet, t, positions[i].0, positions[i].1);
    }
    sheet
}

/// A canvas from RGB565 pixels (rows from the top).
pub fn canvas_from_rgb565(w: usize, h: usize, px: &[u16]) -> Canvas {
    let mut cv = Canvas::new(w, h, [0.0, 0.0, 0.0]);
    for i in 0..(w * h).min(px.len()) {
        let c = l99_fw::lt::rgb565_to_888(px[i]);
        cv.px[i * 3] = c[0] as f32;
        cv.px[i * 3 + 1] = c[1] as f32;
        cv.px[i * 3 + 2] = c[2] as f32;
    }
    cv
}

/// A small hash of pixels (to group pictures that are identical).
pub fn fnv(px: &[u16]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in px.iter() {
        h ^= *v as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use l99_core::skin::by_name;
    use l99_render::fonts::{test_font_dir, Fonts};
    use l99_render::statusbar::placed;

    #[test]
    fn the_default_state_is_placed_as_the_records_say() {
        let p = placement(&TbState::default());
        let ids: Vec<u16> = p.iter().map(|t| t.0).collect();
        assert_eq!(ids, vec![31, 32, 40, 34, 35, 7, 10, 6, 3, 1, 38, 32, 21, 18]);
        assert_eq!((p[0].1, p[0].2), (12, 10));
        assert_eq!((p[4].1, p[4].2), (56, 10));
        assert_eq!((p[5].1, p[5].2), (84, 10));
        assert_eq!((p[6].1, p[6].2), (109, 10));
        assert_eq!((p[7].1, p[7].2), (135, 10));
        assert_eq!((p[8].1, p[8].2), (160, 10));
        assert_eq!((p[9].1, p[9].2), (186, 10));
        assert_eq!((p[10].1, p[10].2), (231, 12));
        assert_eq!((p[11].1, p[11].2), (242, 12));
        assert_eq!((p[12].1, p[12].2), (256, 14));
        assert_eq!((p[13].1, p[13].2), (277, 11));
    }

    #[test]
    fn bluetooth_cable_and_charging_pick_their_icons() {
        let st = TbState { conn: Conn::Bt(3), charging: true, mac: true, padlock: true, caps: true, num: true, ..TbState::default() };
        let ids: Vec<u16> = placement(&st).iter().map(|t| t.0).collect();
        assert!(ids.contains(&13));
        assert!(ids.contains(&20));
        assert!(ids.contains(&8));
        assert!(ids.contains(&5));
        assert!(ids.contains(&4));
        assert!(ids.contains(&2));
        let cable: Vec<u16> = placement(&TbState { conn: Conn::Cable, ..TbState::default() }).iter().map(|t| t.0).collect();
        assert!(cable.contains(&9));
    }

    #[test]
    fn every_demo_state_uses_only_status_bar_icons() {
        let allowed = l99_fw::statusbar::STATUS_ICON_IDS;
        for (_label, st) in demo_states().iter() {
            for (id, _x, _y) in placement(st).iter() {
                assert!(allowed.contains(&(*id as usize)), "icon {} is not a status bar icon", id);
            }
        }
    }

    #[test]
    fn the_placement_equals_the_preview_of_the_renderer() {
        let dir = match test_font_dir() {
            Some(d) => d,
            None => return,
        };
        let fonts = match Fonts::load_dir(&dir) {
            Ok(f) => f,
            Err(_) => return,
        };
        let sk = by_name("Preset 3").unwrap();
        for (label, st) in demo_states().iter() {
            let want = placement(st);
            let got: Vec<(u16, i32, i32)> = placed(&fonts, &sk, st).iter().map(|p| (p.icon, p.x, p.y)).collect();
            assert_eq!(want, got, "state {}", label);
        }
    }

    #[test]
    fn picture_helpers_have_the_expected_sizes() {
        let a = Canvas::new(4, 3, [10.0, 20.0, 30.0]);
        let s = scale(&a, 3);
        assert_eq!((s.w, s.h), (12, 9));
        assert_eq!(s.get_u8(11, 8), [10, 20, 30]);
        let st = stack(&[a.clone(), a.clone()], 2);
        assert_eq!((st.w, st.h), (4, 8));
        let sheet = sprite_sheet(&[Layer::new(11, 17), Layer::new(36, 18)], [0.0, 0.0, 0.0]);
        assert_eq!(sheet.w, 1240);
        assert!(sheet.h > 70);
        let rgb = canvas_from_rgb565(2, 1, &[0xF800, 0x07E0]);
        assert_eq!(rgb.get_u8(0, 0), [255, 0, 0]);
        assert_eq!(rgb.get_u8(1, 0), [0, 255, 0]);
    }

    #[test]
    fn the_hash_tells_pictures_apart() {
        assert_ne!(fnv(&[1, 2, 3]), fnv(&[1, 2, 4]));
        assert_eq!(fnv(&[7, 7]), fnv(&[7, 7]));
    }

    #[test]
    fn a_report_keeps_its_lines() {
        let mut r = Report::new();
        r.line("one");
        r.line(String::from("two"));
        assert_eq!(r.len(), 2);
    }
}
