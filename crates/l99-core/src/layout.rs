//! 12-unit layout geometry and a tolerant reader for the Designer layout JSON.
//!
//! Geometry (measured from the working renderer and its known results):
//! * a brick is placed on a grid of 12 horizontal units and `rows` rows;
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
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// `static_icon` as saved: a skin icon name, `asset:<file>` for a custom image, or empty
    pub icon: String,
    pub label: String,
    pub label_enabled: bool,
    pub label_position: String,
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

fn legacy_span(kind: &str) -> (u32, u32) {
    let k = kind.to_lowercase();
    if k.contains("big") || k.contains("2x2") {
        (2, 2)
    } else if k.contains("wide") || k.starts_with("h_") || k.contains("h2") || k.contains("2x1") {
        (2, 1)
    } else if k.contains("tall") || k.starts_with("v_") || k.contains("v2") || k.contains("1x2") {
        (1, 2)
    } else {
        (1, 1)
    }
}

/// Read the layout JSON saved by the Designer. Accepts the 12-unit format (`unit_x`, `unit_w`) and the legacy
/// format (`grid_x`, `grid_y`, `brick_type`). Unknown fields are ignored and reported in the diagnostics.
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
        let btn = get_i(o, &["btn_id", "btn", "open_deck_position", "position", "brick_id", "id"]).unwrap_or(i as i64) as i32;
        let x: u32;
        let y: u32;
        let w: u32;
        let h: u32;
        if o.contains_key("unit_x") {
            units += 1;
            x = get_i(o, &["unit_x"]).unwrap_or(0).max(0) as u32;
            w = get_i(o, &["unit_w", "units_w", "w_units"]).unwrap_or(3).max(1) as u32;
            y = get_i(o, &["row", "grid_y", "y"]).unwrap_or(0).max(0) as u32;
            h = get_i(o, &["row_span", "unit_h", "rows", "h"]).unwrap_or(1).max(1) as u32;
        } else {
            legacy += 1;
            let gx = get_i(o, &["grid_x", "x", "col", "column"]).unwrap_or(0).max(0) as u32;
            let gy = get_i(o, &["grid_y", "y", "row"]).unwrap_or(0).max(0) as u32;
            let kind = get_s(o, &["brick_type", "type", "size"]).unwrap_or_default();
            let (sw, sh) = legacy_span(&kind);
            let gw = get_i(o, &["grid_w", "w", "col_span"]).map(|v| v.max(1) as u32).unwrap_or(sw);
            let gh = get_i(o, &["grid_h", "h", "row_span"]).map(|v| v.max(1) as u32).unwrap_or(sh);
            x = gx * 3;
            w = gw * 3;
            y = gy;
            h = gh;
        }
        let icon = get_s(o, &["static_icon", "icon"]).unwrap_or_default();
        let label = get_s(o, &["static_label", "label"]).unwrap_or_default();
        let label_enabled = get_b(o, &["label_enabled", "labelOn"]).unwrap_or(!label.trim().is_empty());
        let label_position = get_s(o, &["label_position", "labelPos"]).unwrap_or_else(|| "bottom".to_string());
        max_row = max_row.max(y + h);
        spec.bricks.push(Brick { btn, x, y, w, h, icon, label, label_enabled, label_position });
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
    fn three_third_row_bricks_match_the_validated_rectangles() {
        let r: Vec<Rect> = (0..3).map(|i| unit_rect(4 * i, 0, 4, 1, 3)).collect();
        assert_eq!(r[0], Rect { x1: 3, y1: 83, x2: 104, y2: 210 });
        assert_eq!(r[1], Rect { x1: 110, y1: 83, x2: 210, y2: 210 });
        assert_eq!(r[2], Rect { x1: 216, y1: 83, x2: 317, y2: 210 });
    }

    #[test]
    fn four_by_four_tiles() {
        assert_eq!(unit_rect(0, 0, 3, 1, 4), Rect { x1: 3, y1: 83, x2: 77, y2: 177 });
        assert_eq!(unit_rect(9, 3, 3, 1, 4), Rect { x1: 243, y1: 383, x2: 317, y2: 477 });
    }

    #[test]
    fn legacy_layout_is_read() {
        let j: Value = serde_json::from_str(
            r#"{"layout":{"headers":{"22":{"title":"OPENDECK","code":"//SYS.22 OPENDECK"}},
                "bricks":[{"btn_id":0,"brick_type":"standard","grid_x":0,"grid_y":0,"static_icon":"asset:a.png","static_label":"Open URL"},
                          {"btn_id":5,"brick_type":"standard","grid_x":1,"grid_y":1,"static_icon":"icon_05"}]}}"#,
        )
        .unwrap();
        let (s, _d) = parse_layout(&j).unwrap();
        assert_eq!(s.bricks.len(), 2);
        assert_eq!(s.rows, 2);
        assert_eq!((s.bricks[1].x, s.bricks[1].y, s.bricks[1].w, s.bricks[1].h), (3, 1, 3, 1));
        assert_eq!(s.bricks[0].label, "Open URL");
        assert!(s.bricks[0].label_enabled);
    }

    #[test]
    fn unit_layout_is_read() {
        let j: Value = serde_json::from_str(
            r#"{"layout":{"grid":{"rows":3,"units":12},"bricks":[{"btn":0,"unit_x":4,"unit_w":4,"row":0},{"btn":1,"unit_x":0,"unit_w":12,"row":2}]}}"#,
        )
        .unwrap();
        let (s, _d) = parse_layout(&j).unwrap();
        assert_eq!(s.rows, 3);
        assert_eq!((s.bricks[0].x, s.bricks[0].w), (4, 4));
        assert_eq!((s.bricks[1].y, s.bricks[1].w), (2, 12));
    }

    #[test]
    fn missing_bricks_is_an_error() {
        let j: Value = serde_json::from_str(r#"{"layout":{"foo":1}}"#).unwrap();
        assert!(parse_layout(&j).is_err());
    }
}
