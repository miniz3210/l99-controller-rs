//! Page geometry of the Home, Play, Numpad and Real-Time Data pages (pure data, no drawing).
//!
//! Everything here follows the current builder (l99_skin_allpages_build.py and l99_home_layout_build.py). Rounding is Python's `round`
//! (halves go to the even number), the layout checks and their messages are the same as in `layout_rects` and `headers_of`.

use serde_json::Value;

pub const W: i32 = 320;
pub const H: i32 = 480;
pub const STATUS_H: i32 = 26;
const GX: i32 = 12;
const GY: i32 = 90;
const GW: i32 = 296;
const GH: i32 = 282;
const GAP: i32 = 8;

/// x, y, width, height in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Xywh {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Python's round(): halves go to the even number.
pub fn py_round(v: f64) -> i32 {
    v.round_ties_even() as i32
}

pub struct App {
    pub key: &'static str,
    pub code: i32,
    pub goto: Option<i32>,
    pub label: &'static str,
    pub icon: &'static str,
    pub sub: Option<&'static str>,
}

/// The Home apps in the order of the current builder.
pub const APPS: [App; 10] = [
    App { key: "play", code: 32, goto: Some(18), label: "PLAY", icon: "play", sub: Some("MUSIC & VOLUME") },
    App { key: "data", code: 32, goto: Some(19), label: "REAL-TIME DATA", icon: "screen", sub: Some("WEATHER & SYSTEM") },
    App { key: "settings", code: 32, goto: Some(4), label: "SETTINGS", icon: "settings", sub: None },
    App { key: "screen", code: 32, goto: Some(16), label: "SCREEN", icon: "screenshot", sub: None },
    App { key: "colour", code: 32, goto: Some(17), label: "COLOUR", icon: "bright", sub: None },
    App { key: "gifs", code: 96, goto: None, label: "GIFS", icon: "camera", sub: None },
    App { key: "numpad", code: 32, goto: Some(21), label: "NUMPAD", icon: "calc", sub: None },
    App { key: "opendeck", code: 32, goto: Some(22), label: "OPENDECK", icon: "apps", sub: None },
    App { key: "photos", code: 32, goto: Some(20), label: "PHOTOS", icon: "screen", sub: None },
    App { key: "touchpad", code: 32, goto: Some(23), label: "TOUCHPAD", icon: "apps", sub: None },
];

#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub top: String,
    pub title: String,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Headers {
    pub p1: Header,
    pub p18: Header,
    pub p19: Header,
    pub p21: Header,
    pub p22: Header,
}

fn hd(top: &str, title: &str, code: &str) -> Header {
    Header { top: top.to_string(), title: title.to_string(), code: code.to_string() }
}

impl Headers {
    pub fn defaults() -> Headers {
        Headers {
            p1: hd("SYS//ONLINE", "L99", "//SYS.01 HOME"),
            p18: hd("< HOME", "PLAY", "//SYS.18 MEDIA_CTRL"),
            p19: hd("< HOME", "REAL-TIME DATA", "//SYS.19 TELEMETRY"),
            p21: hd("< HOME", "NUMPAD", "//SYS.21 NUMPAD"),
            p22: hd("< HOME", "OPENDECK", "//SYS.22 OPENDECK"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HomeLayout {
    pub rows: i32,
    pub cols: i32,
    /// the saved Glass switch, if the file has one
    pub glass: Option<bool>,
    /// the saved Background dimming in percent (0 to 100), if the file has one
    pub bg_dim: Option<i32>,
    /// one entry per app of `APPS`; None = hidden
    pub rects: Vec<Option<Xywh>>,
    pub headers: Headers,
}

fn clean(s: &str, n: usize) -> Result<String, String> {
    if s.chars().any(|c| (c as u32) < 32 || (c as u32) > 126) {
        return Err(format!("header text {} : only printable ASCII is supported", quote(s)));
    }
    if s.chars().count() > n {
        return Err(format!("header text {} longer than {}", quote(s), n));
    }
    Ok(s.to_string())
}

fn quote(s: &str) -> String {
    format!("'{}'", s)
}

fn as_int(v: Option<&Value>, default: i64) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(default),
        Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(default),
        _ => default,
    }
}

fn parse_headers(layout: &Value) -> Result<Headers, String> {
    let mut h = Headers::defaults();
    if let Some(Value::Object(m)) = layout.get("headers") {
        for (k, v) in m.iter() {
            let target = match k.as_str() {
                "1" => &mut h.p1,
                "18" => &mut h.p18,
                "19" => &mut h.p19,
                "21" => &mut h.p21,
                "22" => &mut h.p22,
                _ => return Err(format!("header for page {} not supported (1, 18, 21, 22)", k)),
            };
            if let Value::Object(f) = v {
                for (name, val) in f.iter() {
                    let limit = match name.as_str() {
                        "top" if k == "1" => 20,
                        "title" => 16,
                        "code" => 22,
                        _ => return Err(format!("page {}: unknown header field {}", k, name)),
                    };
                    let text = match val {
                        Value::String(s) => s.clone(),
                        Value::Null => String::new(),
                        other => other.to_string(),
                    };
                    let c = clean(&text, limit)?;
                    match name.as_str() {
                        "top" => target.top = c,
                        "title" => target.title = c,
                        _ => target.code = c,
                    }
                }
            }
        }
    }
    Ok(h)
}

/// Read a Home layout (`home_layout.json`): the same checks, in the same order and with the same messages as `layout_rects`.
pub fn parse_home_layout(layout: &Value) -> Result<HomeLayout, String> {
    let headers = parse_headers(layout)?;
    let rows = as_int(layout.get("rows"), 3) as i32;
    if rows != 3 && rows != 4 {
        return Err("rows must be 3 or 4".to_string());
    }
    let cols = as_int(layout.get("cols"), 6) as i32;
    if cols != 4 && cols != 6 && cols != 12 {
        return Err("cols must be 4, 6 or 12".to_string());
    }
    let wmin = match cols {
        4 => 1,
        6 => 2,
        _ => 3,
    };
    let cw = (GW - GAP * (cols - 1)) as f64 / cols as f64;
    let rh = (GH - GAP * (rows - 1)) as f64 / rows as f64;
    let mut occ: Vec<Option<usize>> = vec![None; (cols * rows) as usize];
    let mut out: Vec<Option<Xywh>> = vec![None; APPS.len()];
    let bricks: Vec<Value> = match layout.get("bricks") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    if bricks.is_empty() {
        return Err("no visible apps".to_string());
    }
    for b in bricks.iter() {
        let name = match b.get("app") {
            Some(Value::String(s)) => s.clone(),
            _ => String::new(),
        };
        let idx = match APPS.iter().position(|a| a.key == name) {
            Some(i) => i,
            None => return Err(format!("unknown app '{}'", name)),
        };
        if out[idx].is_some() {
            return Err(format!("app {} placed twice", name));
        }
        let x = as_int(b.get("x"), -1) as i32;
        let y = as_int(b.get("y"), -1) as i32;
        let w = as_int(b.get("w"), -1) as i32;
        let h = as_int(b.get("h"), -1) as i32;
        if !(wmin <= w && w <= cols && 1 <= h && h <= rows && 0 <= x && x + w <= cols && 0 <= y && y + h <= rows) {
            return Err(format!("app {}: {}x{} at ({},{}) does not fit {}x{} (min width {})", name, w, h, x, y, cols, rows, wmin));
        }
        for yy in y..y + h {
            for xx in x..x + w {
                let i = (yy * cols + xx) as usize;
                if let Some(o) = occ[i] {
                    return Err(format!("app {} overlaps {}", name, APPS[o].key));
                }
                occ[i] = Some(idx);
            }
        }
        out[idx] = Some(Xywh {
            x: py_round(GX as f64 + x as f64 * (cw + GAP as f64)),
            y: py_round(GY as f64 + y as f64 * (rh + GAP as f64)),
            w: py_round(w as f64 * cw + (w - 1) as f64 * GAP as f64),
            h: py_round(h as f64 * rh + (h - 1) as f64 * GAP as f64),
        });
    }
    let glass = match layout.get("glass") {
        None => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return Err("glass must be true or false".to_string()),
    };
    let bg_dim = match layout.get("bg_dim") {
        None => None,
        Some(Value::Number(n)) => match n.as_i64() {
            Some(d) if (0..=100).contains(&d) => Some(d as i32),
            _ => return Err("bg_dim must be a whole number from 0 to 100".to_string()),
        },
        Some(_) => return Err("bg_dim must be a whole number from 0 to 100".to_string()),
    };
    Ok(HomeLayout { rows, cols, glass, bg_dim, rects: out, headers })
}

/// The maintainer's saved layout (4 columns, 3 rows; Play 2 wide; 8 apps), used when no file is given.
pub fn default_home_layout() -> HomeLayout {
    let v: Value = serde_json::from_str(
        r#"{"cols":4,"rows":3,"bricks":[
        {"app":"play","x":0,"y":0,"w":2,"h":1},{"app":"data","x":2,"y":0,"w":1,"h":1},{"app":"settings","x":0,"y":1,"w":1,"h":1},
        {"app":"screen","x":1,"y":1,"w":1,"h":1},{"app":"colour","x":2,"y":1,"w":1,"h":1},{"app":"gifs","x":3,"y":1,"w":1,"h":1},
        {"app":"numpad","x":0,"y":2,"w":1,"h":1},{"app":"opendeck","x":1,"y":2,"w":1,"h":1}]}"#,
    )
    .expect("built-in layout");
    parse_home_layout(&v).expect("built-in layout is valid")
}

pub struct NumpadKey {
    pub label: &'static str,
    pub code: i32,
    pub rect: Xywh,
}

/// The 17 Numpad keys (`numpad_keys` of the current builder): tall + and ENTER, wide 0.
pub fn numpad_keys() -> Vec<NumpadKey> {
    let (top, bottom, m, g) = (96.0f64, 470.0f64, 12.0f64, 8.0f64);
    let cw = (W as f64 - 2.0 * m - 3.0 * g) / 4.0;
    let ch = (bottom - top - 4.0 * g) / 5.0;
    let cell = |c: f64, r: f64, cs: f64, rs: f64| Xywh {
        x: py_round(m + c * (cw + g)),
        y: py_round(top + r * (ch + g)),
        w: py_round(cs * cw + (cs - 1.0) * g),
        h: py_round(rs * ch + (rs - 1.0) * g),
    };
    let k = |label: &'static str, code: i32, rect: Xywh| NumpadKey { label, code, rect };
    vec![
        k("NUM", 48, cell(0.0, 0.0, 1.0, 1.0)),
        k("/", 49, cell(1.0, 0.0, 1.0, 1.0)),
        k("*", 50, cell(2.0, 0.0, 1.0, 1.0)),
        k("-", 51, cell(3.0, 0.0, 1.0, 1.0)),
        k("7", 52, cell(0.0, 1.0, 1.0, 1.0)),
        k("8", 53, cell(1.0, 1.0, 1.0, 1.0)),
        k("9", 54, cell(2.0, 1.0, 1.0, 1.0)),
        k("+", 55, cell(3.0, 1.0, 1.0, 2.0)),
        k("4", 56, cell(0.0, 2.0, 1.0, 1.0)),
        k("5", 57, cell(1.0, 2.0, 1.0, 1.0)),
        k("6", 58, cell(2.0, 2.0, 1.0, 1.0)),
        k("1", 59, cell(0.0, 3.0, 1.0, 1.0)),
        k("2", 60, cell(1.0, 3.0, 1.0, 1.0)),
        k("3", 61, cell(2.0, 3.0, 1.0, 1.0)),
        k("ENTER", 62, cell(3.0, 3.0, 1.0, 2.0)),
        k("0", 63, cell(0.0, 4.0, 2.0, 1.0)),
        k(".", 64, cell(2.0, 4.0, 1.0, 1.0)),
    ]
}

pub const PLAY_PREV: Xywh = Xywh { x: 38, y: 106, w: 60, h: 60 };
pub const PLAY_NEXT: Xywh = Xywh { x: 222, y: 106, w: 60, h: 60 };
pub const PLAY_PP: Xywh = Xywh { x: 114, y: 94, w: 92, h: 84 };
pub const PLAY_VOL: Xywh = Xywh { x: 12, y: 192, w: 296, h: 58 };
pub const PLAY_VIZ_TOP: i32 = 288;
pub const HOME_BAR: Xywh = Xywh { x: 12, y: 380, w: 296, h: 78 };
pub const DATA_HERO: Xywh = Xywh { x: 14, y: 88, w: 292, h: 112 };
pub const DATA_ENV: Xywh = Xywh { x: 80, y: 216, w: 160, h: 72 };
pub const DATA_CPU: Xywh = Xywh { x: 14, y: 300, w: 140, h: 160 };
pub const DATA_GPU: Xywh = Xywh { x: 166, y: 300, w: 140, h: 160 };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_cols12_rows4_matches_the_current_code() {
        let v: Value = serde_json::from_str("{\"cols\": 12, \"rows\": 4, \"bricks\": [{\"app\": \"play\", \"x\": 0, \"y\": 0, \"w\": 6, \"h\": 2}, {\"app\": \"data\", \"x\": 6, \"y\": 0, \"w\": 6, \"h\": 2}, {\"app\": \"settings\", \"x\": 0, \"y\": 2, \"w\": 3, \"h\": 1}, {\"app\": \"numpad\", \"x\": 3, \"y\": 2, \"w\": 3, \"h\": 2}, {\"app\": \"opendeck\", \"x\": 9, \"y\": 3, \"w\": 3, \"h\": 1}]}").unwrap();
        let h = parse_home_layout(&v).expect("valid layout");
        let expect: [Option<Xywh>; 10] = [Some(Xywh { x: 12, y: 90, w: 144, h: 137 }), Some(Xywh { x: 164, y: 90, w: 144, h: 137 }), Some(Xywh { x: 12, y: 235, w: 68, h: 64 }), None, None, None, Some(Xywh { x: 88, y: 235, w: 68, h: 137 }), Some(Xywh { x: 240, y: 308, w: 68, h: 64 }), None, None];
        assert_eq!(h.rects.len(), 10);
        for i in 0..10 {
            assert_eq!(h.rects[i], expect[i], "app {}", APPS[i].key);
        }
    }

    #[test]
    fn layout_cols6_rows3_matches_the_current_code() {
        let v: Value = serde_json::from_str("{\"cols\": 6, \"rows\": 3, \"bricks\": [{\"app\": \"play\", \"x\": 0, \"y\": 0, \"w\": 3, \"h\": 1}, {\"app\": \"data\", \"x\": 3, \"y\": 0, \"w\": 3, \"h\": 1}, {\"app\": \"gifs\", \"x\": 0, \"y\": 1, \"w\": 2, \"h\": 2}]}").unwrap();
        let h = parse_home_layout(&v).expect("valid layout");
        let expect: [Option<Xywh>; 10] = [Some(Xywh { x: 12, y: 90, w: 144, h: 89 }), Some(Xywh { x: 164, y: 90, w: 144, h: 89 }), None, None, None, Some(Xywh { x: 12, y: 187, w: 93, h: 185 }), None, None, None, None];
        assert_eq!(h.rects.len(), 10);
        for i in 0..10 {
            assert_eq!(h.rects[i], expect[i], "app {}", APPS[i].key);
        }
    }

    #[test]
    fn layout_default_cols6_matches_the_current_code() {
        let v: Value = serde_json::from_str("{\"bricks\": [{\"app\": \"play\", \"x\": 0, \"y\": 0, \"w\": 2, \"h\": 1}]}").unwrap();
        let h = parse_home_layout(&v).expect("valid layout");
        let expect: [Option<Xywh>; 10] = [Some(Xywh { x: 12, y: 90, w: 93, h: 89 }), None, None, None, None, None, None, None, None, None];
        assert_eq!(h.rects.len(), 10);
        for i in 0..10 {
            assert_eq!(h.rects[i], expect[i], "app {}", APPS[i].key);
        }
    }

    #[test]
    fn layout_overlap_is_refused_like_the_current_code() {
        let v: Value = serde_json::from_str("{\"cols\": 4, \"rows\": 3, \"bricks\": [{\"app\": \"play\", \"x\": 0, \"y\": 0, \"w\": 2, \"h\": 1}, {\"app\": \"data\", \"x\": 1, \"y\": 0, \"w\": 1, \"h\": 1}]}").unwrap();
        let e = parse_home_layout(&v).expect_err("must be refused");
        assert_eq!(e, "app data overlaps play");
    }

    #[test]
    fn layout_unknown_app_is_refused_like_the_current_code() {
        let v: Value = serde_json::from_str("{\"cols\": 4, \"bricks\": [{\"app\": \"nope\", \"x\": 0, \"y\": 0, \"w\": 1, \"h\": 1}]}").unwrap();
        let e = parse_home_layout(&v).expect_err("must be refused");
        assert_eq!(e, "unknown app 'nope'");
    }

    #[test]
    fn layout_twice_is_refused_like_the_current_code() {
        let v: Value = serde_json::from_str("{\"cols\": 4, \"bricks\": [{\"app\": \"play\", \"x\": 0, \"y\": 0, \"w\": 1, \"h\": 1}, {\"app\": \"play\", \"x\": 1, \"y\": 0, \"w\": 1, \"h\": 1}]}").unwrap();
        let e = parse_home_layout(&v).expect_err("must be refused");
        assert_eq!(e, "app play placed twice");
    }

    #[test]
    fn layout_bad_cols_is_refused_like_the_current_code() {
        let v: Value = serde_json::from_str("{\"cols\": 5, \"bricks\": [{\"app\": \"play\", \"x\": 0, \"y\": 0, \"w\": 1, \"h\": 1}]}").unwrap();
        let e = parse_home_layout(&v).expect_err("must be refused");
        assert_eq!(e, "cols must be 4, 6 or 12");
    }

    #[test]
    fn layout_too_narrow_is_refused_like_the_current_code() {
        let v: Value = serde_json::from_str("{\"cols\": 12, \"bricks\": [{\"app\": \"play\", \"x\": 0, \"y\": 0, \"w\": 2, \"h\": 1}]}").unwrap();
        let e = parse_home_layout(&v).expect_err("must be refused");
        assert_eq!(e, "app play: 2x1 at (0,0) does not fit 12x3 (min width 3)");
    }

    #[test]
    fn layout_empty_is_refused_like_the_current_code() {
        let v: Value = serde_json::from_str("{\"cols\": 4, \"bricks\": []}").unwrap();
        let e = parse_home_layout(&v).expect_err("must be refused");
        assert_eq!(e, "no visible apps");
    }

    #[test]
    fn layout_off_grid_is_refused_like_the_current_code() {
        let v: Value = serde_json::from_str("{\"cols\": 4, \"rows\": 3, \"bricks\": [{\"app\": \"play\", \"x\": 3, \"y\": 0, \"w\": 2, \"h\": 1}]}").unwrap();
        let e = parse_home_layout(&v).expect_err("must be refused");
        assert_eq!(e, "app play: 2x1 at (3,0) does not fit 4x3 (min width 1)");
    }


    #[test]
    fn numpad_keys_equal_the_current_builder() {
        let expect: [(&str, i32, Xywh); 17] = [("NUM", 48, Xywh { x: 12, y: 96, w: 68, h: 68 }), ("/", 49, Xywh { x: 88, y: 96, w: 68, h: 68 }), ("*", 50, Xywh { x: 164, y: 96, w: 68, h: 68 }), ("-", 51, Xywh { x: 240, y: 96, w: 68, h: 68 }), ("7", 52, Xywh { x: 12, y: 172, w: 68, h: 68 }), ("8", 53, Xywh { x: 88, y: 172, w: 68, h: 68 }), ("9", 54, Xywh { x: 164, y: 172, w: 68, h: 68 }), ("+", 55, Xywh { x: 240, y: 172, w: 68, h: 145 }), ("4", 56, Xywh { x: 12, y: 249, w: 68, h: 68 }), ("5", 57, Xywh { x: 88, y: 249, w: 68, h: 68 }), ("6", 58, Xywh { x: 164, y: 249, w: 68, h: 68 }), ("1", 59, Xywh { x: 12, y: 325, w: 68, h: 68 }), ("2", 60, Xywh { x: 88, y: 325, w: 68, h: 68 }), ("3", 61, Xywh { x: 164, y: 325, w: 68, h: 68 }), ("ENTER", 62, Xywh { x: 240, y: 325, w: 68, h: 145 }), ("0", 63, Xywh { x: 12, y: 402, w: 144, h: 68 }), (".", 64, Xywh { x: 164, y: 402, w: 68, h: 68 })];
        let got = numpad_keys();
        assert_eq!(got.len(), 17);
        for i in 0..17 {
            assert_eq!((got[i].label, got[i].code, got[i].rect), expect[i], "key {}", i);
        }
    }

    #[test]
    fn the_built_in_layout_is_the_maintainers_saved_layout() {
        let h = default_home_layout();
        assert_eq!(h.cols, 4);
        assert_eq!(h.rows, 3);
        assert_eq!(h.rects[0], Some(Xywh { x: 12, y: 90, w: 144, h: 89 }));
        assert_eq!(h.rects[1], Some(Xywh { x: 164, y: 90, w: 68, h: 89 }));
        assert_eq!(h.rects[7], Some(Xywh { x: 88, y: 283, w: 68, h: 89 }));
        assert_eq!(h.rects[8], None);
    }

    #[test]
    fn python_rounding_goes_to_even() {
        assert_eq!(py_round(0.5), 0);
        assert_eq!(py_round(1.5), 2);
        assert_eq!(py_round(2.5), 2);
        assert_eq!(py_round(172.4), 172);
        assert_eq!(py_round(-0.5), 0);
    }

    #[test]
    fn headers_follow_headers_of() {
        let v: Value = serde_json::from_str(r#"{"cols":4,"bricks":[{"app":"play","x":0,"y":0,"w":1,"h":1}],"headers":{"18":{"title":"MUSIC"}}}"#).unwrap();
        let h = parse_home_layout(&v).unwrap();
        assert_eq!(h.headers.p18.title, "MUSIC");
        assert_eq!(h.headers.p18.code, "//SYS.18 MEDIA_CTRL");
        assert_eq!(h.headers.p1.top, "SYS//ONLINE");
        for (j, e) in [
            (r#"{"headers":{"7":{"title":"x"}}}"#, "header for page 7 not supported (1, 18, 21, 22)"),
            (r#"{"headers":{"18":{"top":"x"}}}"#, "page 18: unknown header field top"),
            (r#"{"headers":{"1":{"title":"aaaaaaaaaaaaaaaaa"}}}"#, "header text 'aaaaaaaaaaaaaaaaa' longer than 16"),
        ]
        .iter()
        {
            let v: Value = serde_json::from_str(j).unwrap();
            assert_eq!(parse_home_layout(&v).expect_err("refused"), *e);
        }
    }

    #[test]
    fn glass_must_be_a_boolean() {
        let v: Value = serde_json::from_str(r#"{"cols":4,"glass":"yes","bricks":[{"app":"play","x":0,"y":0,"w":1,"h":1}]}"#).unwrap();
        assert_eq!(parse_home_layout(&v).expect_err("refused"), "glass must be true or false");
    }
}

// ---- round 19b: the Background dimming of the pages, saved with the Home layout (`bg_dim`, whole percent 0 to 100) ------------------------------------
/// Background dimming when nothing is saved: 30 percent. 0 shows the background picture of a skin at full strength, 100 hides it.
pub const DEFAULT_BG_DIM: i32 = 30;

#[cfg(test)]
mod bg_dim_tests {
    use super::*;

    fn layout(extra: &str) -> Value {
        serde_json::from_str(&format!("{{\"cols\":4,{}\"bricks\":[{{\"app\":\"play\",\"x\":0,\"y\":0,\"w\":1,\"h\":1}}]}}", extra)).unwrap()
    }

    #[test]
    fn the_dimming_is_read_and_a_layout_without_one_has_none() {
        assert_eq!(parse_home_layout(&layout("")).unwrap().bg_dim, None);
        assert_eq!(parse_home_layout(&layout("\"bg_dim\":40,")).unwrap().bg_dim, Some(40));
        assert_eq!(parse_home_layout(&layout("\"bg_dim\":0,")).unwrap().bg_dim, Some(0));
        assert_eq!(parse_home_layout(&layout("\"bg_dim\":100,")).unwrap().bg_dim, Some(100));
        assert_eq!(default_home_layout().bg_dim, None);
    }

    #[test]
    fn a_dimming_that_is_not_a_whole_number_from_0_to_100_is_refused() {
        for bad in ["\"bg_dim\":101,", "\"bg_dim\":-1,", "\"bg_dim\":\"30\",", "\"bg_dim\":30.5,", "\"bg_dim\":true,", "\"bg_dim\":null,"] {
            assert_eq!(parse_home_layout(&layout(bad)).expect_err("refused"), "bg_dim must be a whole number from 0 to 100", "{}", bad);
        }
    }

    #[test]
    fn the_default_is_thirty_percent() {
        assert_eq!(DEFAULT_BG_DIM, 30);
    }
}
