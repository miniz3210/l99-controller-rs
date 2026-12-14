//! 12-unit layout geometry and a tolerant reader for the Designer layout JSON.
//!
//! Geometry (verified against the current renderer, l99_units.rect plus the 3 px inset used by render_page22):
//! * a brick sits on a grid of 12 horizontal units and `rows` rows;
//! * left margin 3 px, gap between bricks 6 px, body starts at y = 83 and is 400 px high;
//! * rectangles are `[x1, y1, x2, y2)` with x2 and y2 exclusive, rounded half up.

use serde_json::{Map, Value};

pub const SCREEN_W: i32 = 320;
pub const SCREEN_H: i32 = 480;
pub const GAP: i32 = 6;
pub const MARGIN_X: i32 = 3;
pub const BODY_TOP: i32 = 83;
pub const BODY_H: i32 = 400;

/// Pixel rectangle, x2 and y2 exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.x2 - self.x1
    }
    pub fn height(&self) -> i32 {
        self.y2 - self.y1
    }
}

pub fn round_half_up(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// Pixel rectangle of a brick at unit column `x`, row `y`, `w` units wide and `h` rows high on a page of `rows` rows.
pub fn unit_rect(x: u32, y: u32, w: u32, h: u32, rows: u32) -> Rect {
    let rows = if rows == 0 { 1 } else { rows };
    let unit = SCREEN_W as f64 / 12.0;
    let x1 = round_half_up(MARGIN_X as f64 + x as f64 * unit);
    let x2 = round_half_up(MARGIN_X as f64 + (x + w) as f64 * unit - GAP as f64);
    let pitch = BODY_H as f64 / rows as f64;
    let y1 = round_half_up(BODY_TOP as f64 + y as f64 * pitch);
    let y2 = round_half_up(BODY_TOP as f64 + (y + h) as f64 * pitch - GAP as f64);
    Rect { x1, y1, x2, y2 }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Brick {
    /// stable Btn id (follows the brick, not its position)
    pub btn: i32,
    /// open_deck_position: selects the default icon (position modulo 16)
    pub position: i32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// `static_icon` as saved: a skin icon name, `icon_NN`, `asset:<file>` for a custom image, or empty
    pub icon: String,
    pub label: String,
    pub label_enabled: bool,
    pub label_position: String,
    /// per-brick Glass flag as saved (the renderer uses the single global Glass switch instead)
    pub glass_saved: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageSpec {
    pub rows: u32,
    pub bricks: Vec<Brick>,
    pub header_top: String,
    pub header_title: String,
    pub header_code: String,
}

impl PageSpec {
    pub fn new(rows: u32) -> PageSpec {
        PageSpec {
            rows,
            bricks: Vec::new(),
            header_top: "< HOME".to_string(),
            header_title: "OPENDECK".to_string(),
            header_code: "//SYS.22 OPENDECK".to_string(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Diagnostics {
    pub notes: Vec<String>,
}

fn as_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => {
            let t: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '-').collect();
            if t.is_empty() {
                None
            } else {
                t.parse::<i64>().ok()
            }
        }
        _ => None,
    }
}

fn get_i(o: &Map<String, Value>, names: &[&str]) -> Option<i64> {
    for n in names {
        if let Some(v) = o.get(*n) {
            if let Some(i) = as_i64(v) {
                return Some(i);
            }
        }
    }
    None
}

fn get_s(o: &Map<String, Value>, names: &[&str]) -> Option<String> {
    for n in names {
        if let Some(Value::String(s)) = o.get(*n) {
            return Some(s.clone());
        }
    }
    None
}

fn get_b(o: &Map<String, Value>, names: &[&str]) -> Option<bool> {
    for n in names {
        if let Some(Value::Bool(b)) = o.get(*n) {
            return Some(*b);
        }
    }
    None
}

fn find_bricks(root: &Value) -> Option<&Vec<Value>> {
    if let Some(Value::Array(a)) = root.pointer("/layout/bricks") {
        return Some(a);
    }
    if let Some(Value::Array(a)) = root.pointer("/bricks") {
        return Some(a);
    }
    None
}

/// Span (columns, rows) of a legacy brick type when no explicit size is given.
fn legacy_span(kind: &str) -> (u32, u32) {
    let k = kind.to_lowercase();
    if k.contains("2x2") || k.contains("big") {
        (2, 2)
    } else if k.contains("2x1") || k.contains("wide") || k.starts_with("h_") {
        (2, 1)
    } else if k.contains("1x2") || k.contains("tall") || k.starts_with("v_") {
        (1, 2)
    } else {
        (1, 1)
    }
}

/// Read the layout JSON saved by the Designer. Accepts the 12-unit format (`unit_x`, `unit_w`, `grid_y`, `grid_height`)
/// and the legacy format (`grid_x`, `grid_y`, `grid_width`, `grid_height`, `brick_type`). Unknown fields are ignored
/// and listed in the diagnostics.
pub fn parse_layout(root: &Value) -> Result<(PageSpec, Diagnostics), String> {
    let mut d = Diagnostics::default();
    let arr = match find_bricks(root) {
        Some(a) => a,
        None => {
            let keys: Vec<String> = root.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
            return Err(format!("no bricks array found at /layout/bricks or /bricks; top-level keys: {:?}", keys));
        }
    };
    let rows_hint = root
        .pointer("/layout/grid/rows")
        .and_then(as_i64)
        .or_else(|| root.pointer("/layout/rows").and_then(as_i64))
        .or_else(|| root.pointer("/rows").and_then(as_i64));
    let mut spec = PageSpec::new(0);
    let mut max_row: u32 = 0;
    let mut legacy = 0usize;
    let mut units = 0usize;
    let mut keys_seen: Vec<String> = Vec::new();
    for (i, item) in arr.iter().enumerate() {
        let o = match item.as_object() {
            Some(o) => o,
            None => {
                d.notes.push(format!("brick #{} is not an object, skipped", i));
                continue;
            }
        };
        for k in o.keys() {
            if !keys_seen.contains(k) {
                keys_seen.push(k.clone());
            }
        }
        let btn = get_i(o, &["btn_id", "btn", "open_deck_position", "position", "id"]).unwrap_or(i as i64) as i32;
        let x: u32;
        let y: u32;
        let w: u32;
        let h: u32;
        let position: i32;
        if o.contains_key("unit_x") {
            units += 1;
            x = get_i(o, &["unit_x"]).unwrap_or(0).max(0) as u32;
            w = get_i(o, &["unit_w", "units_w"]).unwrap_or(3).max(1) as u32;
            y = get_i(o, &["grid_y", "row", "y"]).unwrap_or(0).max(0) as u32;
            h = get_i(o, &["grid_height", "row_span", "unit_h"]).unwrap_or(1).max(1) as u32;
            // the 12-unit reader of the current renderer derives the position from the geometry
            position = (y * 4 + x / 3) as i32;
        } else {
            legacy += 1;
            let gx = get_i(o, &["grid_x", "x", "col", "column"]).unwrap_or(0).max(0) as u32;
            let gy = get_i(o, &["grid_y", "y", "row"]).unwrap_or(0).max(0) as u32;
            let kind = get_s(o, &["brick_type", "type", "size"]).unwrap_or_default();
            let (sw, sh) = legacy_span(&kind);
            let gw = get_i(o, &["grid_width", "grid_w", "col_span"]).map(|v| v.max(1) as u32).unwrap_or(sw);
            let gh = get_i(o, &["grid_height", "grid_h", "row_span"]).map(|v| v.max(1) as u32).unwrap_or(sh);
            x = gx * 3;
            w = gw * 3;
            y = gy;
            h = gh;
            position = get_i(o, &["open_deck_position"]).unwrap_or((gy * 4 + gx) as i64) as i32;
        }
        let icon = get_s(o, &["static_icon", "icon"]).unwrap_or_default();
        let label = get_s(o, &["static_label", "label"]).unwrap_or_default();
        let label_enabled = get_b(o, &["label_enabled"]).unwrap_or(true);
        let label_position = get_s(o, &["label_position"]).unwrap_or_else(|| "bottom".to_string());
        let glass_saved = get_b(o, &["glass_enabled"]).unwrap_or(false);
        max_row = max_row.max(y + h);
        spec.bricks.push(Brick { btn, position, x, y, w, h, icon, label, label_enabled, label_position, glass_saved });
    }
    if spec.bricks.is_empty() {
        return Err("the bricks array is empty".to_string());
    }
    spec.rows = match rows_hint {
        Some(r) if r > 0 => r as u32,
        _ => max_row.max(1),
    };
    if spec.rows < max_row {
        d.notes.push(format!("rows hint {} is smaller than the bricks need ({}); using {}", spec.rows, max_row, max_row));
        spec.rows = max_row;
    }
    if let Some(Value::Object(hs)) = root.pointer("/layout/headers/22").or_else(|| root.pointer("/headers/22")) {
        if let Some(t) = get_s(hs, &["title"]) {
            spec.header_title = t;
        }
        if let Some(t) = get_s(hs, &["code"]) {
            spec.header_code = t;
        }
        if let Some(t) = get_s(hs, &["top"]) {
            spec.header_top = t;
        }
    }
    d.notes.push(format!("bricks: {} ({} in 12-unit format, {} in legacy format), rows: {}", spec.bricks.len(), units, legacy, spec.rows));
    d.notes.push(format!("brick keys seen: {}", keys_seen.join(", ")));
    Ok((spec, d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_equal_the_current_renderer() {
        // values from l99_units.rect (then +3 / -3 as render_page22 does)
        assert_eq!(unit_rect(0, 0, 3, 1, 4), Rect { x1: 3, y1: 83, x2: 77, y2: 177 });
        assert_eq!(unit_rect(3, 1, 3, 1, 4), Rect { x1: 83, y1: 183, x2: 157, y2: 277 });
        assert_eq!(unit_rect(9, 3, 3, 1, 4), Rect { x1: 243, y1: 383, x2: 317, y2: 477 });
        assert_eq!(unit_rect(0, 0, 12, 1, 3), Rect { x1: 3, y1: 83, x2: 317, y2: 210 });
        assert_eq!(unit_rect(4, 0, 4, 1, 3), Rect { x1: 110, y1: 83, x2: 210, y2: 210 });
        assert_eq!(unit_rect(8, 2, 4, 1, 3), Rect { x1: 216, y1: 350, x2: 317, y2: 477 });
        assert_eq!(unit_rect(0, 0, 6, 2, 4), Rect { x1: 3, y1: 83, x2: 157, y2: 277 });
        assert_eq!(unit_rect(6, 1, 6, 3, 4), Rect { x1: 163, y1: 183, x2: 317, y2: 477 });
        assert_eq!(unit_rect(0, 1, 9, 2, 3), Rect { x1: 3, y1: 216, x2: 237, y2: 477 });
        assert_eq!(unit_rect(3, 0, 3, 1, 3), Rect { x1: 83, y1: 83, x2: 157, y2: 210 });
        assert_eq!(unit_rect(0, 0, 3, 4, 4), Rect { x1: 3, y1: 83, x2: 77, y2: 477 });
    }

    #[test]
    fn four_by_four_tiles() {
        assert_eq!(unit_rect(0, 0, 3, 1, 4), Rect { x1: 3, y1: 83, x2: 77, y2: 177 });
        assert_eq!(unit_rect(9, 3, 3, 1, 4), Rect { x1: 243, y1: 383, x2: 317, y2: 477 });
    }

    #[test]
    fn real_legacy_layout_excerpt_is_read() {
        let j: Value = serde_json::from_str(
            r#"{"layout":{"bricks":[
                {"brick_id":"b00","brick_type":"1x1_button","btn_id":0,"glass_enabled":true,"grid_height":1,"grid_width":1,"grid_x":0,"grid_y":0,
                 "label_enabled":true,"label_position":"bottom","label_source":"opendeck","open_deck_position":0,
                 "static_icon":"asset:13f3cad1105d6db37d0bb85db94f63c0a3e81ddb9ae99f5469a8149440d04136.png","static_label":"Open URL"},
                {"brick_id":"b05","brick_type":"1x1_button","btn_id":5,"glass_enabled":true,"grid_height":1,"grid_width":1,"grid_x":1,"grid_y":1,
                 "label_enabled":true,"label_position":"bottom","label_source":"opendeck","open_deck_position":5,"static_icon":"icon_05","static_label":""}],
              "grid":{"columns":4,"positions":16,"profile":"4x4","rows":4}}}"#,
        )
        .unwrap();
        let (s, _d) = parse_layout(&j).unwrap();
        assert_eq!(s.bricks.len(), 2);
        assert_eq!(s.rows, 4);
        assert_eq!((s.bricks[1].x, s.bricks[1].y, s.bricks[1].w, s.bricks[1].h), (3, 1, 3, 1));
        assert_eq!(s.bricks[1].position, 5);
        assert_eq!(s.bricks[0].label, "Open URL");
        assert!(s.bricks[0].icon.starts_with("asset:"));
        assert!(s.bricks[0].glass_saved);
    }

    #[test]
    fn wide_legacy_brick_uses_grid_width() {
        let j: Value = serde_json::from_str(
            r#"{"layout":{"bricks":[{"btn_id":0,"grid_x":0,"grid_y":0,"grid_width":2,"grid_height":1,"static_icon":"icon_00"}],"grid":{"rows":3}}}"#,
        )
        .unwrap();
        let (s, _d) = parse_layout(&j).unwrap();
        assert_eq!((s.bricks[0].x, s.bricks[0].w), (0, 6));
        assert_eq!(s.rows, 3);
    }

    #[test]
    fn unit_layout_is_read_like_l99_units() {
        let j: Value = serde_json::from_str(
            r#"{"layout":{"grid":{"rows":3,"units":12},"bricks":[
                {"btn_id":0,"unit_x":4,"unit_w":4,"grid_y":0,"grid_height":1},
                {"btn_id":1,"unit_x":0,"unit_w":12,"grid_y":2,"grid_height":1}]}}"#,
        )
        .unwrap();
        let (s, _d) = parse_layout(&j).unwrap();
        assert_eq!(s.rows, 3);
        assert_eq!((s.bricks[0].x, s.bricks[0].w, s.bricks[0].position), (4, 4, 1));
        assert_eq!((s.bricks[1].y, s.bricks[1].w, s.bricks[1].position), (2, 12, 8));
    }

    #[test]
    fn missing_bricks_is_an_error() {
        let j: Value = serde_json::from_str(r#"{"layout":{"foo":1}}"#).unwrap();
        assert!(parse_layout(&j).is_err());
    }
}
