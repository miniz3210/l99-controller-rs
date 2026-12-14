//! Skins. A skin is a drawing mode, the shape family of the status bar sprites, and eight colours (docs/SKINS.md).
//!
//! The five built-in skins come from the STYLES table of the current renderer (lego_skin_page_preview.py). More skins are added as
//! Skin Pack files (JSON, schema `l99-skin-pack-v1`) that `parse_skin_pack` checks; reading the files is done by `l99-render::skins`.
//! This module does no file access.
//!
//! A name of a user skin is kept for the whole run (it is leaked once per loaded skin: a few bytes, so that `SkinParams` stays `Copy`-cheap to clone).

use serde_json::Value;

/// RGB colour, each channel 0..255 as f32.
pub type Rgb = [f32; 3];

pub const SCHEMA: &str = "l99-skin-pack-v1";

/// Colours that the status bar uses for its meanings, whatever the skin: empty or low battery, two bars, charging.
pub const STATUS_RED: Rgb = [255.0, 77.0, 94.0];
pub const STATUS_AMBER: Rgb = [255.0, 184.0, 40.0];
pub const STATUS_GREEN: Rgb = [65.0, 226.0, 160.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinMode {
    Flat,
    Neon,
    Gaming3D,
}

impl SkinMode {
    pub fn name(self) -> &'static str {
        match self {
            SkinMode::Flat => "flat",
            SkinMode::Neon => "neon",
            SkinMode::Gaming3D => "gaming3d",
        }
    }

    pub fn from_name(s: &str) -> Option<SkinMode> {
        match s.trim().to_lowercase().as_str() {
            "flat" => Some(SkinMode::Flat),
            "neon" => Some(SkinMode::Neon),
            "gaming3d" => Some(SkinMode::Gaming3D),
            _ => None,
        }
    }
}

/// The shape family of the status bar sprites: soft round boxes, neon (accent coloured fills) or chamfered boxes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarShape {
    Soft,
    Neon,
    Chamfer,
}

impl BarShape {
    pub fn default_for(mode: SkinMode) -> BarShape {
        match mode {
            SkinMode::Flat => BarShape::Soft,
            SkinMode::Neon => BarShape::Neon,
            SkinMode::Gaming3D => BarShape::Chamfer,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            BarShape::Soft => "soft",
            BarShape::Neon => "neon",
            BarShape::Chamfer => "chamfer",
        }
    }

    pub fn from_name(s: &str) -> Option<BarShape> {
        match s.trim().to_lowercase().as_str() {
            "soft" => Some(BarShape::Soft),
            "neon" => Some(BarShape::Neon),
            "chamfer" => Some(BarShape::Chamfer),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SkinParams {
    pub name: &'static str,
    pub mode: SkinMode,
    /// shape family of the status bar sprites
    pub bar: BarShape,
    /// page background
    pub bg: Rgb,
    /// tile body (and the Factory status bar)
    pub panel: Rgb,
    /// tile rim
    pub rim: Rgb,
    /// icons, header accent bar, status bar line
    pub accent: Rgb,
    /// header back label, header code, underline
    pub secondary: Rgb,
    /// labels, header title, clock
    pub text: Rgb,
    /// muted text
    pub sub: Rgb,
}

#[allow(clippy::too_many_arguments)]
fn builtin(name: &'static str, mode: SkinMode, bar: BarShape, bg: Rgb, panel: Rgb, rim: Rgb, accent: Rgb, secondary: Rgb, text: Rgb, sub: Rgb) -> SkinParams {
    SkinParams { name, mode, bar, bg, panel, rim, accent, secondary, text, sub }
}

/// The five built-in skins, in the order of the current Skins tab.
pub fn all() -> Vec<SkinParams> {
    vec![
        builtin("Factory", SkinMode::Flat, BarShape::Soft, [10.0, 20.0, 34.0], [19.0, 35.0, 58.0], [89.0, 168.0, 255.0], [89.0, 168.0, 255.0], [159.0, 208.0, 255.0], [255.0, 255.0, 255.0], [159.0, 179.0, 200.0]),
        builtin("Night Circuit", SkinMode::Neon, BarShape::Neon, [5.0, 6.0, 12.0], [13.0, 18.0, 32.0], [45.0, 226.0, 230.0], [45.0, 226.0, 230.0], [255.0, 60.0, 142.0], [233.0, 251.0, 255.0], [127.0, 155.0, 176.0]),
        builtin("Preset 2", SkinMode::Neon, BarShape::Neon, [18.0, 12.0, 6.0], [33.0, 23.0, 12.0], [255.0, 179.0, 71.0], [255.0, 179.0, 71.0], [255.0, 94.0, 58.0], [255.0, 246.0, 232.0], [184.0, 156.0, 122.0]),
        builtin("Preset 3", SkinMode::Neon, BarShape::Neon, [6.0, 18.0, 12.0], [12.0, 33.0, 23.0], [57.0, 255.0, 136.0], [57.0, 255.0, 136.0], [0.0, 179.0, 255.0], [234.0, 255.0, 242.0], [127.0, 179.0, 154.0]),
        builtin("Gaming 3D", SkinMode::Gaming3D, BarShape::Chamfer, [7.0, 11.0, 20.0], [20.0, 28.0, 43.0], [36.0, 231.0, 243.0], [36.0, 231.0, 243.0], [233.0, 72.0, 166.0], [245.0, 251.0, 255.0], [143.0, 166.0, 189.0]),
    ]
}

/// Lower case, with `_` and `-` read as a space: "preset_3", "Preset-3" and "PRESET 3" are the same name.
pub fn norm_name(s: &str) -> String {
    s.trim().to_lowercase().replace('_', " ").replace('-', " ")
}

/// Look a built-in skin up by name (case and separator insensitive).
pub fn by_name(name: &str) -> Option<SkinParams> {
    let want = norm_name(name);
    for s in all() {
        if norm_name(s.name) == want {
            return Some(s);
        }
    }
    None
}

pub fn night_circuit() -> SkinParams {
    by_name("Night Circuit").expect("built-in skin")
}

// ---------------------------------------------------------------------------------------------------- colours and contrast
/// `#RRGGBB` (exactly seven characters, hex digits only) to a colour.
pub fn parse_hex(s: &str) -> Option<Rgb> {
    if !s.is_ascii() || s.len() != 7 || !s.starts_with('#') {
        return None;
    }
    if !s[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut v = [0.0f32; 3];
    for k in 0..3usize {
        let h = u8::from_str_radix(&s[1 + 2 * k..3 + 2 * k], 16).ok()?;
        v[k] = h as f32;
    }
    Some(v)
}

fn lin(v: f32) -> f64 {
    let c = v as f64 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Relative luminance of an sRGB colour (WCAG).
pub fn luminance(c: Rgb) -> f64 {
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// WCAG contrast ratio, 1.0 (same colour) to 21.0 (black on white).
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// The readability rules every skin has to meet (the built-in ones do). Each problem is one sentence.
/// Design values of this project, not taken from the device: text on the panel 7:1, text, muted text and the accent on the page 4.5:1,
/// the accent on the panel, the rim and the secondary colour on the page 3:1, and the status bar's red, amber and green on the page and
/// on the panel 3:1 (a red skin could otherwise hide the low battery warning).
#[allow(clippy::too_many_arguments)]
pub fn rule_problems(bg: Rgb, panel: Rgb, rim: Rgb, accent: Rgb, secondary: Rgb, text: Rgb, sub: Rgb) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let rules: [(&str, f64, Rgb, Rgb); 7] = [
        ("text on panel", 7.0, text, panel),
        ("text on bg", 4.5, text, bg),
        ("sub on bg", 4.5, sub, bg),
        ("accent on bg", 4.5, accent, bg),
        ("accent on panel", 3.0, accent, panel),
        ("rim on bg", 3.0, rim, bg),
        ("secondary on bg", 3.0, secondary, bg),
    ];
    for (label, min, a, b) in rules.iter() {
        let r = contrast(*a, *b);
        if r < *min {
            v.push(format!("{}: contrast {:.2}:1 is below {:.1}:1", label, r, min));
        }
    }
    let meanings: [(&str, Rgb); 3] = [("red", STATUS_RED), ("amber", STATUS_AMBER), ("green", STATUS_GREEN)];
    let bases: [(&str, Rgb); 2] = [("bg", bg), ("panel", panel)];
    for (label, col) in meanings.iter() {
        for (bn, base) in bases.iter() {
            let r = contrast(*col, *base);
            if r < 3.0 {
                v.push(format!("the status bar's {} (battery) on {}: contrast {:.2}:1 is below 3.0:1, it would be hard to see", label, bn, r));
            }
        }
    }
    v
}

// ---------------------------------------------------------------------------------------------------- Skin Pack
const FIELDS: [&str; 11] = ["schema", "name", "mode", "bar", "bg", "panel", "rim", "accent", "secondary", "text", "sub"];
const COLOUR_FIELDS: [&str; 7] = ["bg", "panel", "rim", "accent", "secondary", "text", "sub"];

fn name_problems(n: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let len = n.chars().count();
    if len == 0 || len > 16 {
        v.push(format!("name must have 1 to 16 characters, it has {}", len));
    }
    if !n.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '.' || c == '(' || c == ')') {
        v.push("name may only use letters, digits, space and - _ . ( )".to_string());
    }
    if n.starts_with(' ') || n.ends_with(' ') {
        v.push("name must not start or end with a space".to_string());
    }
    let k = norm_name(n);
    if k == "all" || all().iter().any(|s| norm_name(s.name) == k) {
        v.push(format!("'{}' is the name of a built-in skin (or a reserved word); choose another name", n));
    }
    v
}

/// Read and check one Skin Pack (the text of a `.json` file). All problems are reported at once.
/// `bar` is optional; without it the shape family follows the mode (flat: soft, neon: neon, gaming3d: chamfer).
pub fn parse_skin_pack(text: &str) -> Result<SkinParams, Vec<String>> {
    let v: Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(v) => v,
        Err(e) => return Err(vec![format!("not valid JSON: {}", e)]),
    };
    let o = match v.as_object() {
        Some(o) => o,
        None => return Err(vec!["the file must hold one JSON object".to_string()]),
    };
    let mut problems: Vec<String> = Vec::new();
    for k in o.keys() {
        if !FIELDS.contains(&k.as_str()) {
            problems.push(format!("unknown field '{}' (known fields: {})", k, FIELDS.join(", ")));
        }
    }
    match o.get("schema").and_then(|x| x.as_str()) {
        Some(s) if s == SCHEMA => {}
        Some(s) => problems.push(format!("schema is '{}', expected '{}'", s, SCHEMA)),
        None => problems.push(format!("schema is missing, expected '{}'", SCHEMA)),
    }
    let mut name = String::new();
    match o.get("name").and_then(|x| x.as_str()) {
        Some(n) => {
            name = n.to_string();
            problems.extend(name_problems(n));
        }
        None => problems.push("name is missing or not text".to_string()),
    }
    let mut mode: Option<SkinMode> = None;
    match o.get("mode").and_then(|x| x.as_str()) {
        Some(m) => match SkinMode::from_name(m) {
            Some(x) => mode = Some(x),
            None => problems.push(format!("mode '{}' is not flat, neon or gaming3d", m)),
        },
        None => problems.push("mode is missing (flat, neon or gaming3d)".to_string()),
    }
    let mut bar: Option<BarShape> = None;
    if let Some(b) = o.get("bar") {
        match b.as_str().and_then(BarShape::from_name) {
            Some(x) => bar = Some(x),
            None => problems.push("bar must be soft, neon or chamfer".to_string()),
        }
    }
    let mut cols: Vec<Rgb> = Vec::new();
    for key in COLOUR_FIELDS.iter() {
        match o.get(*key).and_then(|x| x.as_str()) {
            Some(s) => match parse_hex(s) {
                Some(c) => cols.push(c),
                None => problems.push(format!("{} '{}' is not a colour like #1a2b3c", key, s)),
            },
            None => problems.push(format!("{} is missing (a colour like #1a2b3c)", key)),
        }
    }
    if cols.len() == COLOUR_FIELDS.len() {
        problems.extend(rule_problems(cols[0], cols[1], cols[2], cols[3], cols[4], cols[5], cols[6]));
    }
    if !problems.is_empty() || mode.is_none() || cols.len() != COLOUR_FIELDS.len() {
        if problems.is_empty() {
            problems.push("the file is incomplete".to_string());
        }
        return Err(problems);
    }
    let mode = mode.unwrap_or(SkinMode::Neon);
    let leaked: &'static str = Box::leak(name.into_boxed_str());
    Ok(SkinParams {
        name: leaked,
        mode,
        bar: bar.unwrap_or_else(|| BarShape::default_for(mode)),
        bg: cols[0],
        panel: cols[1],
        rim: cols[2],
        accent: cols[3],
        secondary: cols[4],
        text: cols[5],
        sub: cols[6],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(name: &str, extra: &str) -> String {
        format!(
            r##"{{"schema":"l99-skin-pack-v1","name":"{}","mode":"neon","bg":"#140a14","panel":"#26142a","rim":"#ff7ac8","accent":"#ff7ac8","secondary":"#ffb86b","text":"#fff2fa","sub":"#c79bb8"{}}}"##,
            name, extra
        )
    }

    fn problems_of(text: &str) -> Vec<String> {
        parse_skin_pack(text).expect_err("must be refused")
    }

    #[test]
    fn five_skins_in_order() {
        let names: Vec<&str> = all().iter().map(|s| s.name).collect();
        assert_eq!(names, vec!["Factory", "Night Circuit", "Preset 2", "Preset 3", "Gaming 3D"]);
    }

    #[test]
    fn preset_three_colours_match_the_style_table() {
        let s = by_name("preset_3").expect("known skin");
        assert_eq!(s.mode, SkinMode::Neon);
        assert_eq!(s.bar, BarShape::Neon);
        assert_eq!(s.bg, [6.0, 18.0, 12.0]);
        assert_eq!(s.panel, [12.0, 33.0, 23.0]);
        assert_eq!(s.accent, [57.0, 255.0, 136.0]);
        assert_eq!(s.secondary, [0.0, 179.0, 255.0]);
        assert_eq!(s.text, [234.0, 255.0, 242.0]);
    }

    #[test]
    fn night_circuit_matches_the_earlier_estimate() {
        let s = night_circuit();
        assert_eq!(s.panel, [13.0, 18.0, 32.0]);
        assert_eq!(s.accent, [45.0, 226.0, 230.0]);
        assert_eq!(s.secondary, [255.0, 60.0, 142.0]);
        assert!(by_name("nope").is_none());
    }

    #[test]
    fn the_bar_shape_of_the_built_in_skins_follows_their_mode() {
        for s in all().iter() {
            assert_eq!(s.bar, BarShape::default_for(s.mode), "{}", s.name);
        }
        assert_eq!(by_name("Factory").unwrap().bar, BarShape::Soft);
        assert_eq!(by_name("Gaming 3D").unwrap().bar, BarShape::Chamfer);
    }

    #[test]
    fn contrast_known_values() {
        assert!((contrast([0.0, 0.0, 0.0], [255.0, 255.0, 255.0]) - 21.0).abs() < 1e-6);
        assert!((contrast([255.0, 255.0, 255.0], [255.0, 255.0, 255.0]) - 1.0).abs() < 1e-9);
        assert!((contrast([119.0, 119.0, 119.0], [255.0, 255.0, 255.0]) - 4.478).abs() < 0.01);
        // symmetric
        let a = [10.0, 200.0, 30.0];
        let b = [250.0, 20.0, 90.0];
        assert!((contrast(a, b) - contrast(b, a)).abs() < 1e-12);
    }

    #[test]
    fn hex_colours_are_strict() {
        assert_eq!(parse_hex("#39ff88"), Some([57.0, 255.0, 136.0]));
        assert_eq!(parse_hex("#000000"), Some([0.0, 0.0, 0.0]));
        assert_eq!(parse_hex("#FFFFFF"), Some([255.0, 255.0, 255.0]));
        for bad in ["39ff88", "#39ff8", "#39ff88a", "#39ff8g", "#+9ff88", "# 9ff88", "", "#", "#\u{e9}9ff88"].iter() {
            assert_eq!(parse_hex(bad), None, "{:?}", bad);
        }
    }

    #[test]
    fn every_built_in_skin_meets_the_readability_rules() {
        for s in all().iter() {
            let p = rule_problems(s.bg, s.panel, s.rim, s.accent, s.secondary, s.text, s.sub);
            assert!(p.is_empty(), "{}: {:?}", s.name, p);
        }
    }

    #[test]
    fn a_complete_pack_is_read() {
        let s = parse_skin_pack(&pack("Sunset", "")).expect("valid");
        assert_eq!(s.name, "Sunset");
        assert_eq!(s.mode, SkinMode::Neon);
        assert_eq!(s.bar, BarShape::Neon);
        assert_eq!(s.accent, [255.0, 122.0, 200.0]);
        assert_eq!(s.bg, [20.0, 10.0, 20.0]);
        assert_eq!(s.sub, [199.0, 155.0, 184.0]);
        // an explicit bar shape wins over the mode
        let c = parse_skin_pack(&pack("Sunset", r#","bar":"chamfer""#)).expect("valid");
        assert_eq!(c.bar, BarShape::Chamfer);
        assert_eq!(c.mode, SkinMode::Neon);
        // a byte order mark in front of the text is ignored
        let bom = format!("\u{feff}{}", pack("Sunset 2", ""));
        assert!(parse_skin_pack(&bom).is_ok());
        // gaming3d is accepted (drawn like neon until its 3D art is ported) and defaults to the chamfer bar
        let g = parse_skin_pack(&pack("Grid", "").replace("\"neon\"", "\"gaming3d\"")).expect("valid");
        assert_eq!((g.mode, g.bar), (SkinMode::Gaming3D, BarShape::Chamfer));
    }

    #[test]
    fn broken_text_is_refused_with_a_reason() {
        assert!(problems_of("{ not json")[0].starts_with("not valid JSON"));
        assert_eq!(problems_of("[1,2]"), vec!["the file must hold one JSON object".to_string()]);
        assert_eq!(problems_of("{}").len(), 10, "schema, name, mode and seven colours are missing");
    }

    #[test]
    fn schema_fields_names_and_modes_are_checked() {
        let wrong_schema = pack("Sunset", "").replace("l99-skin-pack-v1", "l99-skin-pack-v9");
        assert!(problems_of(&wrong_schema).iter().any(|p| p.contains("expected 'l99-skin-pack-v1'")));
        let typo = pack("Sunset", r##","acent":"#ffffff""##);
        assert!(problems_of(&typo).iter().any(|p| p.contains("unknown field 'acent'")));
        let bad_mode = pack("Sunset", "").replace("\"neon\"", "\"glass\"");
        assert!(problems_of(&bad_mode).iter().any(|p| p.contains("mode 'glass'")));
        assert!(problems_of(&pack("Sunset", r#","bar":"round""#)).iter().any(|p| p.contains("bar must be")));
        for (name, part) in [
            ("Preset 3", "built-in"),
            ("preset_3", "built-in"),
            ("ALL", "built-in"),
            ("A name that is too long", "1 to 16"),
            ("Caf\u{e9}", "may only use"),
            (" Sunset", "start or end with a space"),
            ("", "1 to 16"),
            ("Sun/set", "may only use"),
        ]
        .iter()
        {
            let p = problems_of(&pack(name, ""));
            assert!(p.iter().any(|x| x.contains(part)), "name {:?}: {:?}", name, p);
        }
    }

    #[test]
    fn colours_that_are_missing_or_malformed_are_named() {
        let bad = pack("Sunset", "").replace("#ff7ac8\",\"accent\"", "#ff7ac\",\"accent\"");
        let p = problems_of(&bad);
        assert!(p.iter().any(|x| x.contains("rim '#ff7ac' is not a colour")), "{:?}", p);
        let missing = pack("Sunset", "").replace(",\"sub\":\"#c79bb8\"", "");
        assert!(problems_of(&missing).iter().any(|x| x.starts_with("sub is missing")));
    }

    #[test]
    fn low_contrast_skins_are_refused_with_every_failing_rule() {
        let dim = pack("Dim", "").replace("#fff2fa", "#6b7d8a").replace("#c79bb8", "#3a4650");
        let p = problems_of(&dim);
        assert!(p.iter().any(|x| x.starts_with("text on panel")), "{:?}", p);
        assert!(p.iter().any(|x| x.starts_with("sub on bg")), "{:?}", p);
        // a skin whose page colour is the status bar's red hides the low battery warning
        let clash = pack("Clash", "").replace("#140a14", "#ff4d5e").replace("#26142a", "#d13a49");
        let c = problems_of(&clash);
        assert!(c.iter().any(|x| x.contains("the status bar's red") && x.contains("on bg")), "{:?}", c);
        assert!(c.iter().any(|x| x.contains("the status bar's green")), "{:?}", c);
    }

    #[test]
    fn the_status_colours_are_the_ones_the_sprites_use() {
        assert_eq!(STATUS_RED, [255.0, 77.0, 94.0]);
        assert_eq!(STATUS_AMBER, [255.0, 184.0, 40.0]);
        assert_eq!(STATUS_GREEN, [65.0, 226.0, 160.0]);
    }

    #[test]
    fn mode_and_shape_names_round_trip() {
        for m in [SkinMode::Flat, SkinMode::Neon, SkinMode::Gaming3D].iter() {
            assert_eq!(SkinMode::from_name(m.name()), Some(*m));
        }
        for b in [BarShape::Soft, BarShape::Neon, BarShape::Chamfer].iter() {
            assert_eq!(BarShape::from_name(b.name()), Some(*b));
        }
        assert_eq!(SkinMode::from_name(" NEON "), Some(SkinMode::Neon));
        assert_eq!(BarShape::from_name("round"), None);
    }
}
