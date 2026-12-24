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
    /// Skin Pack v2 tile style; None for the five built-in skins and for version 1 files (their tiles follow the mode).
    pub tile: Option<TileStyle>,
    /// Skin Pack v2 static gauge frames of the Real-Time Data page.
    pub gauge: GaugeStyles,
    /// Skin Pack v2 background picture under every page (a gradient and shapes); None for the five built-in skins, for version 1 files and for packs without one.
    pub background: Option<&'static Background>,
    /// Skin Pack v2 picture under every page (a 320 x 480 PNG, drawn first); None for the built-in skins, for version 1 files and for packs without one.
    pub picture: Option<&'static Picture>,
    /// Skin Pack v2 colour of the small header lines (the line above the page title, the code at the top right and its underline); None means `secondary`.
    pub title: Option<Rgb>,
    /// Skin Pack v2: how much the top status bar covers the picture behind it, in percent (10 to 100); 100 is solid (the default).
    pub status_opacity: u8,
    /// Skin Pack v2 (R4 preview): an AI-designed Real-Time Data layout. Preview only; the firmware image keeps the stock widget positions.
    pub data_page: Option<&'static DataPageLayout>,
    /// Skin Pack v2 (R9D): the look of the Real-Time Data boxes and rings in a fixed 2 x 2 arrangement; Designer preview only.
    pub data_style: Option<&'static DataStyle>,
}

#[allow(clippy::too_many_arguments)]
fn builtin(name: &'static str, mode: SkinMode, bar: BarShape, bg: Rgb, panel: Rgb, rim: Rgb, accent: Rgb, secondary: Rgb, text: Rgb, sub: Rgb) -> SkinParams {
    SkinParams { name, mode, bar, bg, panel, rim, accent, secondary, text, sub, tile: None, gauge: GaugeStyles::default(), background: None, picture: None, title: None, status_opacity: 100, data_page: None, data_style: None }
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
// ---------------------------------------------------------------------------------------------------- Skin Pack v2
/// The schema that adds `tile` and `gauge` to a Skin Pack. Version 1 files stay valid and unchanged.
pub const SCHEMA_V2: &str = "l99-skin-pack-v2";
const V2_EXTRA: [&str; 8] = ["tile", "gauge", "background", "picture", "title", "status_opacity", "data_page", "data_style"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileShape {
    Square,
    Rounded,
    Chamfer,
    Pill,
}

impl TileShape {
    pub fn name(self) -> &'static str {
        match self {
            TileShape::Square => "square",
            TileShape::Rounded => "rounded",
            TileShape::Chamfer => "chamfer",
            TileShape::Pill => "pill",
        }
    }

    pub fn from_name(s: &str) -> Option<TileShape> {
        match s.trim().to_lowercase().as_str() {
            "square" => Some(TileShape::Square),
            "rounded" => Some(TileShape::Rounded),
            "chamfer" => Some(TileShape::Chamfer),
            "pill" => Some(TileShape::Pill),
            _ => None,
        }
    }
}

/// `fill`: the tile uses its whole cell. `square`: on Page 22 the tile is a square of the shorter side, centred in its cell (the touch area stays the whole cell).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileAspect {
    Fill,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileFill {
    Flat,
    Gradient,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileShadow {
    Off,
    Glow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileStyle {
    pub shape: TileShape,
    /// corner radius (rounded) or cut size (chamfer), 0 to 16 pixels
    pub corner: u8,
    /// outline width, 1 to 4 pixels
    pub border: u8,
    pub aspect: TileAspect,
    pub fill: TileFill,
    pub shadow: TileShadow,
    /// space kept free around the tile inside its cell on Page 22, 0 to 8 pixels
    pub inset: u8,
    /// strength of the Page 22 icon colour in percent (50 to 100): the icons are drawn in a mix of the tile colour and the accent colour; 100 is the accent colour
    pub icon_tone: u8,
    /// how much of a tile's body covers what is behind it, in percent (10 to 100): 100 is solid (the default), less lets the background picture of the skin show through.
    /// The outline, the glow, the icons and the text keep their full strength.
    pub opacity: u8,
}

impl Default for TileStyle {
    fn default() -> TileStyle {
        TileStyle { shape: TileShape::Rounded, corner: 8, border: 2, aspect: TileAspect::Fill, fill: TileFill::Flat, shadow: TileShadow::Off, inset: 0, icon_tone: 100, opacity: 100 }
    }
}

/// The static frame drawn for a Real-Time Data gauge. The firmware's widgets draw the number on top; nothing here follows a value on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GaugeStyle {
    Ring,
    Square,
    Ticks,
    Hud,
}

impl GaugeStyle {
    pub fn from_name(s: &str) -> Option<GaugeStyle> {
        match s.trim().to_lowercase().as_str() {
            "ring" => Some(GaugeStyle::Ring),
            "square" => Some(GaugeStyle::Square),
            "ticks" => Some(GaugeStyle::Ticks),
            "hud" => Some(GaugeStyle::Hud),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GaugeStyles {
    pub cpu: GaugeStyle,
    pub gpu: GaugeStyle,
    /// Skin Pack v2 round 8: a drawn picture (a list of shapes) for the CPU gauge; None when the skin names a picture style.
    pub cpu_art: Option<&'static [GaugeShape]>,
    /// Skin Pack v2 round 8: a drawn picture for the GPU gauge.
    pub gpu_art: Option<&'static [GaugeShape]>,
}

impl Default for GaugeStyles {
    fn default() -> GaugeStyles {
        GaugeStyles { cpu: GaugeStyle::Ring, gpu: GaugeStyle::Ring, cpu_art: None, gpu_art: None }
    }
}

fn is_v2_schema(o: &serde_json::Map<String, Value>) -> bool {
    o.get("schema").and_then(|x| x.as_str()) == Some(SCHEMA_V2)
}

fn int_in(v: &Value, lo: i64, hi: i64) -> Option<u8> {
    let n = v.as_i64()?;
    if n >= lo && n <= hi {
        Some(n as u8)
    } else {
        None
    }
}

/// The `tile` and `gauge` objects of a v2 pack. Every problem is added to `problems`.
fn parse_v2_extras(o: &serde_json::Map<String, Value>, problems: &mut Vec<String>) -> (Option<TileStyle>, GaugeStyles) {
    let mut tile: Option<TileStyle> = None;
    let mut gauge = GaugeStyles::default();
    if let Some(t) = o.get("tile") {
        match t.as_object() {
            None => problems.push("tile must be an object".to_string()),
            Some(m) => {
                let mut st = TileStyle::default();
                for (k, v) in m.iter() {
                    match k.as_str() {
                        "shape" => match v.as_str().and_then(TileShape::from_name) {
                            Some(x) => st.shape = x,
                            None => problems.push("tile.shape must be square, rounded, chamfer or pill".to_string()),
                        },
                        "corner" => match int_in(v, 0, 16) {
                            Some(n) => st.corner = n,
                            None => problems.push("tile.corner must be a whole number from 0 to 16".to_string()),
                        },
                        "border" => match int_in(v, 1, 4) {
                            Some(n) => st.border = n,
                            None => problems.push("tile.border must be a whole number from 1 to 4".to_string()),
                        },
                        "inset" => match int_in(v, 0, 8) {
                            Some(n) => st.inset = n,
                            None => problems.push("tile.inset must be a whole number from 0 to 8".to_string()),
                        },
                        "opacity" => match int_in(v, 10, 100) {
                            Some(n) => st.opacity = n,
                            None => problems.push("tile.opacity must be a whole number from 10 to 100".to_string()),
                        },
                        "icon_tone" => match int_in(v, 50, 100) {
                            Some(n) => st.icon_tone = n,
                            None => problems.push("tile.icon_tone must be a whole number from 50 to 100".to_string()),
                        },
                        "aspect" => match v.as_str().map(|s| s.trim().to_lowercase()).as_deref() {
                            Some("fill") => st.aspect = TileAspect::Fill,
                            Some("square") => st.aspect = TileAspect::Square,
                            _ => problems.push("tile.aspect must be fill or square".to_string()),
                        },
                        "fill" => match v.as_str().map(|s| s.trim().to_lowercase()).as_deref() {
                            Some("flat") => st.fill = TileFill::Flat,
                            Some("gradient") => st.fill = TileFill::Gradient,
                            _ => problems.push("tile.fill must be flat or gradient".to_string()),
                        },
                        "shadow" => match v.as_str().map(|s| s.trim().to_lowercase()).as_deref() {
                            Some("none") => st.shadow = TileShadow::Off,
                            Some("glow") => st.shadow = TileShadow::Glow,
                            _ => problems.push("tile.shadow must be none or glow".to_string()),
                        },
                        other => problems.push(format!("unknown tile field '{}' (known fields: shape, corner, border, inset, aspect, fill, shadow, icon_tone, opacity)", other)),
                    }
                }
                tile = Some(st);
            }
        }
    }
    if let Some(g) = o.get("gauge") {
        match g.as_object() {
            None => problems.push("gauge must be an object".to_string()),
            Some(m) => {
                for (k, v) in m.iter() {
                    match k.as_str() {
                        "cpu" | "gpu" => match v.as_str().and_then(GaugeStyle::from_name) {
                            Some(x) => {
                                if k == "cpu" {
                                    gauge.cpu = x;
                                } else {
                                    gauge.gpu = x;
                                }
                            }
                            None => problems.push(format!("gauge.{} must be ring, square, ticks or hud", k)),
                        },
                        "cpu_art" | "gpu_art" => match parse_gauge_art(v) {
                            Ok(list) => {
                                let art = art_intern(list);
                                if k == "cpu_art" {
                                    gauge.cpu_art = Some(art);
                                    gauge.cpu = GaugeStyle::Hud;
                                } else {
                                    gauge.gpu_art = Some(art);
                                    gauge.gpu = GaugeStyle::Hud;
                                }
                            }
                            Err(list) => {
                                for e in list {
                                    problems.push(format!("gauge.{} {}", k, e));
                                }
                            }
                        },
                        other => problems.push(format!("unknown gauge field '{}' (known fields: cpu, gpu, cpu_art, gpu_art)", other)),
                    }
                }
            }
        }
    }
    (tile, gauge)
}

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
        if !FIELDS.contains(&k.as_str()) && !(is_v2_schema(o) && V2_EXTRA.contains(&k.as_str())) {
            problems.push(format!("unknown field '{}' (known fields: {})", k, FIELDS.join(", ")));
        }
    }
    match o.get("schema").and_then(|x| x.as_str()) {
        Some(s) if s == SCHEMA || s == SCHEMA_V2 => {}
        Some(s) => problems.push(format!("schema is '{}', expected '{}' or '{}'", s, SCHEMA, SCHEMA_V2)),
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
    let (tile, gauge) = if is_v2_schema(o) { parse_v2_extras(o, &mut problems) } else { (None, GaugeStyles::default()) };
    let background = if is_v2_schema(o) { parse_background_field(o, &mut problems) } else { None };
    let picture = if is_v2_schema(o) { parse_picture_field(o, &mut problems) } else { None };
    if picture.is_some() {
        if let Some(b) = background {
            if b.gradient.is_some() {
                problems.push("background.gradient cannot be combined with a picture (the gradient would cover it); use shapes with an alpha instead".to_string());
            }
        }
    }
    let title: Option<Rgb> = if is_v2_schema(o) {
        match o.get("title") {
            None => None,
            Some(v) => match v.as_str().and_then(parse_hex) {
                Some(c) => Some(c),
                None => {
                    problems.push("title must be a colour like #1a2b3c".to_string());
                    None
                }
            },
        }
    } else {
        None
    };
    let status_opacity: u8 = if is_v2_schema(o) {
        match o.get("status_opacity") {
            None => 100,
            Some(v) => match int_in(v, 10, 100) {
                Some(n) => n,
                None => {
                    problems.push("status_opacity must be a whole number from 10 to 100".to_string());
                    100
                }
            },
        }
    } else {
        100
    };
    let data_style: Option<&'static DataStyle> = if is_v2_schema(o) {
        match o.get("data_style") {
            None => None,
            Some(v) => {
                if o.contains_key("data_page") {
                    problems.push("data_style and data_page cannot be used together (data_style is the 2 x 2 design of the Real-Time Data page, data_page the older free layout): keep data_style and remove data_page".to_string());
                }
                match parse_data_style(v) {
                    Ok(s) => Some(ds_intern(s)),
                    Err(e) => {
                        problems.extend(e);
                        None
                    }
                }
            }
        }
    } else {
        None
    };
    let data_page: Option<&'static DataPageLayout> = if is_v2_schema(o) {
        match o.get("data_page") {
            None => None,
            Some(v) => match parse_data_page(v) {
                Ok(l) => Some(dp_intern(l)),
                Err(e) => {
                    problems.extend(e);
                    None
                }
            },
        }
    } else {
        None
    };
    if cols.len() == COLOUR_FIELDS.len() {
        if let Some(l) = data_page {
            for it in l.items.iter() {
                let c = match it.color {
                    DataColor::Accent => cols[3],
                    DataColor::Secondary => cols[4],
                    DataColor::Rim => cols[2],
                    DataColor::Text => cols[5],
                    DataColor::Sub => cols[6],
                    DataColor::Title => title.unwrap_or(cols[4]),
                };
                let r = contrast(c, cols[0]);
                if r < 4.5 {
                    problems.push(format!("data_page.items {}: colour contrast {:.2}:1 against bg is below 4.5:1", it.item.name(), r));
                }
            }
        }
        problems.extend(rule_problems(cols[0], cols[1], cols[2], cols[3], cols[4], cols[5], cols[6]));
        if let Some(t) = title {
            let r = contrast(t, cols[0]);
            if r < 3.0 {
                problems.push(format!("title: contrast {:.2}:1 against bg is below 3.0:1", r));
            }
        }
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
        tile,
        gauge,
        background,
        picture,
        title,
        status_opacity,
        data_page,
        data_style,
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
#[cfg(test)]
mod v2_tests {
    use super::*;

    const V2: &str = r##"{"schema":"l99-skin-pack-v2","name":"Deck","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8","tile":{"shape":"rounded","corner":12,"border":2,"aspect":"square","fill":"gradient","shadow":"none","inset":2},"gauge":{"cpu":"ring","gpu":"square"}}"##;

    fn problems_of(text: &str) -> Vec<String> {
        parse_skin_pack(text).expect_err("must be refused")
    }

    #[test]
    fn a_v2_pack_is_read_with_its_tile_and_gauge() {
        let s = parse_skin_pack(V2).expect("valid");
        assert_eq!(s.name, "Deck");
        let t = s.tile.expect("a tile style");
        assert_eq!((t.shape, t.corner, t.border, t.inset), (TileShape::Rounded, 12, 2, 2));
        assert_eq!((t.aspect, t.fill, t.shadow), (TileAspect::Square, TileFill::Gradient, TileShadow::Off));
        assert_eq!((s.gauge.cpu, s.gauge.gpu), (GaugeStyle::Ring, GaugeStyle::Square));
    }

    #[test]
    fn a_v2_pack_without_tile_and_gauge_keeps_the_defaults_and_the_built_in_skins_have_none() {
        let plain = V2.replace(",\"tile\":{\"shape\":\"rounded\",\"corner\":12,\"border\":2,\"aspect\":\"square\",\"fill\":\"gradient\",\"shadow\":\"none\",\"inset\":2},\"gauge\":{\"cpu\":\"ring\",\"gpu\":\"square\"}", "");
        let s = parse_skin_pack(&plain).expect("valid");
        assert!(s.tile.is_none());
        assert_eq!(s.gauge, GaugeStyles::default());
        for b in all().iter() {
            assert!(b.tile.is_none(), "{}", b.name);
            assert_eq!(b.gauge, GaugeStyles::default());
        }
    }

    #[test]
    fn a_v1_pack_may_not_use_the_v2_fields() {
        let v1 = V2.replace("l99-skin-pack-v2", "l99-skin-pack-v1");
        let p = problems_of(&v1);
        assert!(p.iter().any(|x| x.contains("unknown field 'tile'")), "{:?}", p);
        assert!(p.iter().any(|x| x.contains("unknown field 'gauge'")), "{:?}", p);
    }

    #[test]
    fn the_schema_message_names_both_versions() {
        let wrong = V2.replace("l99-skin-pack-v2", "l99-skin-pack-v9");
        let p = problems_of(&wrong);
        assert!(p.iter().any(|x| x.contains("expected 'l99-skin-pack-v1' or 'l99-skin-pack-v2'")), "{:?}", p);
    }

    #[test]
    fn every_bad_tile_and_gauge_value_is_named() {
        let bad = V2.replace("\"corner\":12", "\"corner\":99").replace("\"shape\":\"rounded\"", "\"shape\":\"blob\"").replace("\"border\":2", "\"border\":0").replace("\"gpu\":\"square\"", "\"gpu\":\"round\"");
        let p = problems_of(&bad);
        for part in ["tile.corner", "tile.shape", "tile.border", "gauge.gpu"].iter() {
            assert!(p.iter().any(|x| x.contains(part)), "{}: {:?}", part, p);
        }
        let extra = V2.replace("\"inset\":2", "\"inset\":2,\"radius\":3");
        assert!(problems_of(&extra).iter().any(|x| x.contains("unknown tile field 'radius'")));
        let not_obj = V2.replace("\"tile\":{\"shape\":\"rounded\",\"corner\":12,\"border\":2,\"aspect\":\"square\",\"fill\":\"gradient\",\"shadow\":\"none\",\"inset\":2}", "\"tile\":5");
        assert!(problems_of(&not_obj).iter().any(|x| x.contains("tile must be an object")));
    }

    #[test]
    fn the_readability_rules_still_apply_to_a_v2_pack() {
        let dim = V2.replace("#f2f5f9", "#6b7d8a");
        assert!(problems_of(&dim).iter().any(|x| x.starts_with("text on panel")));
    }
}

#[cfg(test)]
mod v2_tests_r2 {
    use super::*;

    #[test]
    fn the_hud_gauge_style_is_accepted_and_the_message_names_all_four_styles() {
        let ok = r##"{"schema":"l99-skin-pack-v2","name":"Hud","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8","gauge":{"cpu":"hud","gpu":"ticks"}}"##;
        let s = parse_skin_pack(ok).expect("valid");
        assert_eq!((s.gauge.cpu, s.gauge.gpu), (GaugeStyle::Hud, GaugeStyle::Ticks));
        let bad = ok.replace("\"hud\"", "\"orbit\"");
        let p = parse_skin_pack(&bad).expect_err("must be refused");
        assert!(p.iter().any(|x| x.contains("gauge.cpu must be ring, square, ticks or hud")), "{:?}", p);
    }
}

#[cfg(test)]
mod v2_tests_r5 {
    use super::*;

    const BASE: &str = r##"{"schema":"l99-skin-pack-v2","name":"Tone","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8","tile":{"shape":"rounded","icon_tone":60}}"##;

    #[test]
    fn icon_tone_is_read_checked_and_defaults_to_full_strength() {
        let s = parse_skin_pack(BASE).expect("valid");
        assert_eq!(s.tile.expect("a tile style").icon_tone, 60);
        let none = BASE.replace(",\"icon_tone\":60", "");
        assert_eq!(parse_skin_pack(&none).expect("valid").tile.expect("a tile style").icon_tone, 100);
        assert_eq!(TileStyle::default().icon_tone, 100);
        for bad in ["49", "101", "0", "\"half\"", "60.5"].iter() {
            let text = BASE.replace("\"icon_tone\":60", &format!("\"icon_tone\":{}", bad));
            let p = parse_skin_pack(&text).expect_err("must be refused");
            assert!(p.iter().any(|x| x.contains("tile.icon_tone")), "{}: {:?}", bad, p);
        }
    }
}

// ---- Skin Pack v2, round 8: drawn gauge pictures (gauge.cpu_art and gauge.gpu_art) -----------------------------------------------------------------
/// Most shapes in one gauge picture.
pub const ART_MAX_SHAPES: usize = 150;

/// The colour of a shape: a role of the skin, a mix of two roles, or a fixed colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtColour {
    Accent,
    Secondary,
    Rim,
    Text,
    Sub,
    Panel,
    Bg,
    Dim,
    Mid,
    Bright,
    Hex(u8, u8, u8),
}

/// One shape of a gauge picture. Lengths and angles are stored in tenths (523 is 52.3 pixels or degrees); the middle of the panel is (0, 0), x goes right
/// and y goes down, angles run clockwise from 3 o'clock. `count` is a whole number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GaugeShape {
    Ring { r: i32, w: i32, from: i32, to: i32, full: bool, c: ArtColour },
    Dots { r: i32, count: i32, size: i32, start: i32, c: ArtColour },
    Dot { r: i32, angle: i32, size: i32, c: ArtColour },
    Ticks { r0: i32, r1: i32, count: i32, w: i32, from: i32, to: i32, full: bool, c: ArtColour },
    Glow { r: i32, w: i32, spread: i32, strength: i32, c: ArtColour },
    Line { x1: i32, y1: i32, x2: i32, y2: i32, w: i32, c: ArtColour },
    Rect { x: i32, y: i32, w: i32, h: i32, radius: i32, fill: bool, line: i32, c: ArtColour },
    Polygon { pts: [(i32, i32); 12], n: usize, fill: bool, line: i32, c: ArtColour },
}

static ART_STORE: std::sync::Mutex<Vec<&'static [GaugeShape]>> = std::sync::Mutex::new(Vec::new());

/// A parsed picture is kept for the life of the program (a few kilobytes at most) so that a skin stays `Copy`; the same picture is stored once.
fn art_intern(list: Vec<GaugeShape>) -> &'static [GaugeShape] {
    let mut store = ART_STORE.lock().unwrap_or_else(|e| e.into_inner());
    for s in store.iter() {
        if *s == list.as_slice() {
            return *s;
        }
    }
    let leaked: &'static [GaugeShape] = Box::leak(list.into_boxed_slice());
    store.push(leaked);
    leaked
}

type ArtObject = serde_json::Map<String, serde_json::Value>;

fn art_value(v: &serde_json::Value, key: &str, lo: f64, hi: f64, errs: &mut Vec<String>, at: &str) -> Option<i32> {
    match v.as_f64() {
        Some(x) if x.is_finite() && x >= lo && x <= hi => Some((x * 10.0).round() as i32),
        _ => {
            errs.push(format!("{}: '{}' must be a number from {} to {}", at, key, lo, hi));
            None
        }
    }
}

fn art_num(o: &ArtObject, key: &str, lo: f64, hi: f64, errs: &mut Vec<String>, at: &str) -> Option<i32> {
    match o.get(key) {
        None => {
            errs.push(format!("{}: '{}' is missing", at, key));
            None
        }
        Some(v) => art_value(v, key, lo, hi, errs, at),
    }
}

fn art_opt(o: &ArtObject, key: &str, lo: f64, hi: f64, default: i32, errs: &mut Vec<String>, at: &str) -> i32 {
    match o.get(key) {
        None => default,
        Some(v) => art_value(v, key, lo, hi, errs, at).unwrap_or(default),
    }
}

fn art_int(o: &ArtObject, key: &str, lo: i64, hi: i64, errs: &mut Vec<String>, at: &str) -> Option<i32> {
    match o.get(key) {
        None => {
            errs.push(format!("{}: '{}' is missing", at, key));
            None
        }
        Some(v) => match v.as_f64() {
            Some(x) if x.is_finite() && x.fract() == 0.0 && x >= lo as f64 && x <= hi as f64 => Some(x as i32),
            _ => {
                errs.push(format!("{}: '{}' must be a whole number from {} to {}", at, key, lo, hi));
                None
            }
        },
    }
}

fn art_bool(o: &ArtObject, key: &str, default: bool, errs: &mut Vec<String>, at: &str) -> bool {
    match o.get(key) {
        None => default,
        Some(v) => match v.as_bool() {
            Some(b) => b,
            None => {
                errs.push(format!("{}: '{}' must be true or false", at, key));
                default
            }
        },
    }
}

fn art_keys(o: &ArtObject, allowed: &[&str], errs: &mut Vec<String>, at: &str) {
    for k in o.keys() {
        if !allowed.contains(&k.as_str()) {
            errs.push(format!("{}: unknown field '{}' (known fields: {})", at, k, allowed.join(", ")));
        }
    }
}

fn art_colour(o: &ArtObject, errs: &mut Vec<String>, at: &str) -> ArtColour {
    let s = match o.get("color").and_then(|v| v.as_str()) {
        Some(s) => s.trim().to_lowercase(),
        None => {
            errs.push(format!("{}: 'color' is missing (a colour name or a hex colour)", at));
            return ArtColour::Accent;
        }
    };
    match s.as_str() {
        "accent" => ArtColour::Accent,
        "secondary" => ArtColour::Secondary,
        "rim" => ArtColour::Rim,
        "text" => ArtColour::Text,
        "sub" => ArtColour::Sub,
        "panel" => ArtColour::Panel,
        "bg" => ArtColour::Bg,
        "dim" => ArtColour::Dim,
        "mid" => ArtColour::Mid,
        "bright" => ArtColour::Bright,
        _ => {
            if s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit()) {
                let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0);
                ArtColour::Hex(p(1), p(3), p(5))
            } else {
                errs.push(format!("{}: unknown colour '{}' (use accent, secondary, rim, text, sub, panel, bg, dim, mid, bright or a hex colour like #2ea8ff)", at, s));
                ArtColour::Accent
            }
        }
    }
}

/// from and to of a ring or of ticks: both or neither (neither is a full circle).
fn art_span(o: &ArtObject, errs: &mut Vec<String>, at: &str) -> (i32, i32, bool) {
    let has_from = o.contains_key("from");
    let has_to = o.contains_key("to");
    if !has_from && !has_to {
        return (0, 0, true);
    }
    if has_from != has_to {
        errs.push(format!("{}: give both 'from' and 'to', or neither for a full circle", at));
        return (0, 0, true);
    }
    let f = art_opt(o, "from", -720.0, 720.0, 0, errs, at);
    let t = art_opt(o, "to", -720.0, 720.0, 0, errs, at);
    (f, t, false)
}

fn art_shape(v: &serde_json::Value, idx: usize, errs: &mut Vec<String>) -> Option<GaugeShape> {
    let at = format!("shape {}", idx + 1);
    let o = match v.as_object() {
        Some(o) => o,
        None => {
            errs.push(format!("{}: must be an object like {{\"shape\":\"ring\",\"r\":50,\"w\":4,\"color\":\"accent\"}}", at));
            return None;
        }
    };
    let kind = match o.get("shape").and_then(|x| x.as_str()) {
        Some(k) => k.trim().to_lowercase(),
        None => {
            errs.push(format!("{}: 'shape' is missing (ring, dots, dot, ticks, glow, line, rect or polygon)", at));
            return None;
        }
    };
    let before = errs.len();
    let shape = match kind.as_str() {
        "ring" => {
            art_keys(o, &["shape", "r", "w", "color", "from", "to"], errs, &at);
            let r = art_num(o, "r", 1.0, 62.0, errs, &at);
            let w = art_num(o, "w", 0.5, 30.0, errs, &at);
            let c = art_colour(o, errs, &at);
            let (from, to, full) = art_span(o, errs, &at);
            match (r, w) {
                (Some(r), Some(w)) => Some(GaugeShape::Ring { r, w, from, to, full, c }),
                _ => None,
            }
        }
        "dots" => {
            art_keys(o, &["shape", "r", "count", "size", "color", "start"], errs, &at);
            let r = art_num(o, "r", 1.0, 62.0, errs, &at);
            let count = art_int(o, "count", 1, 120, errs, &at);
            let size = art_num(o, "size", 0.5, 8.0, errs, &at);
            let c = art_colour(o, errs, &at);
            let start = art_opt(o, "start", -720.0, 720.0, 0, errs, &at);
            match (r, count, size) {
                (Some(r), Some(count), Some(size)) => Some(GaugeShape::Dots { r, count, size, start, c }),
                _ => None,
            }
        }
        "dot" => {
            art_keys(o, &["shape", "r", "angle", "size", "color"], errs, &at);
            let r = art_num(o, "r", 0.0, 62.0, errs, &at);
            let angle = art_num(o, "angle", -720.0, 720.0, errs, &at);
            let size = art_num(o, "size", 0.5, 8.0, errs, &at);
            let c = art_colour(o, errs, &at);
            match (r, angle, size) {
                (Some(r), Some(angle), Some(size)) => Some(GaugeShape::Dot { r, angle, size, c }),
                _ => None,
            }
        }
        "ticks" => {
            art_keys(o, &["shape", "r0", "r1", "count", "w", "color", "from", "to"], errs, &at);
            let r0 = art_num(o, "r0", 0.0, 62.0, errs, &at);
            let r1 = art_num(o, "r1", 0.0, 62.0, errs, &at);
            let count = art_int(o, "count", 2, 180, errs, &at);
            let w = art_num(o, "w", 0.5, 30.0, errs, &at);
            let c = art_colour(o, errs, &at);
            let (from, to, full) = art_span(o, errs, &at);
            match (r0, r1, count, w) {
                (Some(r0), Some(r1), Some(count), Some(w)) => Some(GaugeShape::Ticks { r0, r1, count, w, from, to, full, c }),
                _ => None,
            }
        }
        "glow" => {
            art_keys(o, &["shape", "r", "w", "color", "spread", "strength"], errs, &at);
            let r = art_num(o, "r", 1.0, 62.0, errs, &at);
            let w = art_num(o, "w", 0.5, 30.0, errs, &at);
            let spread = art_num(o, "spread", 1.0, 20.0, errs, &at);
            let c = art_colour(o, errs, &at);
            let strength = art_opt(o, "strength", 5.0, 100.0, 600, errs, &at);
            match (r, w, spread) {
                (Some(r), Some(w), Some(spread)) => Some(GaugeShape::Glow { r, w, spread, strength, c }),
                _ => None,
            }
        }
        "line" => {
            art_keys(o, &["shape", "x1", "y1", "x2", "y2", "w", "color"], errs, &at);
            let x1 = art_num(o, "x1", -62.0, 62.0, errs, &at);
            let y1 = art_num(o, "y1", -62.0, 62.0, errs, &at);
            let x2 = art_num(o, "x2", -62.0, 62.0, errs, &at);
            let y2 = art_num(o, "y2", -62.0, 62.0, errs, &at);
            let w = art_num(o, "w", 0.5, 30.0, errs, &at);
            let c = art_colour(o, errs, &at);
            match (x1, y1, x2, y2, w) {
                (Some(x1), Some(y1), Some(x2), Some(y2), Some(w)) => Some(GaugeShape::Line { x1, y1, x2, y2, w, c }),
                _ => None,
            }
        }
        "rect" => {
            art_keys(o, &["shape", "x", "y", "w", "h", "color", "radius", "fill", "line"], errs, &at);
            let x = art_num(o, "x", -62.0, 62.0, errs, &at);
            let y = art_num(o, "y", -62.0, 62.0, errs, &at);
            let w = art_num(o, "w", 1.0, 124.0, errs, &at);
            let h = art_num(o, "h", 1.0, 124.0, errs, &at);
            let c = art_colour(o, errs, &at);
            let radius = art_opt(o, "radius", 0.0, 62.0, 0, errs, &at);
            let fill = art_bool(o, "fill", false, errs, &at);
            let line = art_opt(o, "line", 0.5, 30.0, 15, errs, &at);
            match (x, y, w, h) {
                (Some(x), Some(y), Some(w), Some(h)) => Some(GaugeShape::Rect { x, y, w, h, radius, fill, line, c }),
                _ => None,
            }
        }
        "polygon" => {
            art_keys(o, &["shape", "points", "color", "fill", "line"], errs, &at);
            let c = art_colour(o, errs, &at);
            let fill = art_bool(o, "fill", false, errs, &at);
            let line = art_opt(o, "line", 0.5, 30.0, 15, errs, &at);
            let mut pts = [(0i32, 0i32); 12];
            let mut n = 0usize;
            let mut ok = false;
            if let Some(list) = o.get("points").and_then(|p| p.as_array()) {
                if list.len() >= 3 && list.len() <= 12 {
                    ok = true;
                    for p in list.iter() {
                        let xy = p.as_array().filter(|a| a.len() == 2);
                        match xy {
                            Some(a) => {
                                let x = art_value(&a[0], "points", -62.0, 62.0, errs, &at);
                                let y = art_value(&a[1], "points", -62.0, 62.0, errs, &at);
                                match (x, y) {
                                    (Some(x), Some(y)) => {
                                        pts[n] = (x, y);
                                        n += 1;
                                    }
                                    _ => ok = false,
                                }
                            }
                            None => {
                                ok = false;
                                break;
                            }
                        }
                    }
                }
            }
            if !ok {
                errs.push(format!("{}: 'points' must be a list of 3 to 12 points like [x, y], each from -62 to 62", at));
                None
            } else {
                Some(GaugeShape::Polygon { pts, n, fill, line, c })
            }
        }
        other => {
            errs.push(format!("{}: unknown shape '{}' (known shapes: ring, dots, dot, ticks, glow, line, rect, polygon)", at, other));
            None
        }
    };
    if errs.len() != before {
        None
    } else {
        shape
    }
}

/// The list of shapes of `gauge.cpu_art` or `gauge.gpu_art`. Every problem is returned (the first twenty).
pub fn parse_gauge_art(v: &serde_json::Value) -> Result<Vec<GaugeShape>, Vec<String>> {
    let arr = match v.as_array() {
        Some(a) => a,
        None => return Err(vec!["must be a list of shapes like [ {\"shape\":\"ring\",\"r\":50,\"w\":4,\"color\":\"accent\"} ]".to_string()]),
    };
    if arr.is_empty() {
        return Err(vec!["must hold at least one shape".to_string()]);
    }
    if arr.len() > ART_MAX_SHAPES {
        return Err(vec![format!("has {} shapes, at most {} are allowed", arr.len(), ART_MAX_SHAPES)]);
    }
    let mut errs: Vec<String> = Vec::new();
    let mut out: Vec<GaugeShape> = Vec::new();
    for (i, s) in arr.iter().enumerate() {
        if let Some(x) = art_shape(s, i, &mut errs) {
            out.push(x);
        }
        if errs.len() >= 20 {
            errs.push("more problems follow; only the first ones are listed".to_string());
            break;
        }
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(errs)
    }
}

#[cfg(test)]
mod v2_tests_r8 {
    use super::*;

    const HEAD: &str = r##"{"schema":"l99-skin-pack-v2","name":"Art","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8","gauge":"##;

    fn pack(gauge: &str) -> String {
        format!("{}{}}}", HEAD, gauge)
    }

    const GOOD: &str = r##"{"cpu":"ring","cpu_art":[{"shape":"ring","r":52,"w":5,"color":"accent","from":12,"to":78},{"shape":"dots","r":38,"count":36,"size":1,"color":"dim"},{"shape":"dot","r":56,"angle":28,"size":1.8,"color":"#2ea8ff"},{"shape":"ticks","r0":40,"r1":46,"count":60,"w":1.5,"color":"bright"},{"shape":"glow","r":50,"w":6,"color":"accent","spread":8,"strength":60},{"shape":"line","x1":-50,"y1":0,"x2":-30,"y2":0,"w":2,"color":"rim"},{"shape":"rect","x":-40,"y":-40,"w":80,"h":80,"radius":8,"fill":false,"line":2,"color":"text"},{"shape":"polygon","points":[[0,-55],[48,-28],[48,28],[0,55],[-48,28],[-48,-28]],"fill":true,"color":"panel"}],"gpu_art":[{"shape":"ring","r":50,"w":3,"color":"secondary"}]}"##;

    #[test]
    fn a_drawn_picture_is_read_with_all_its_shapes_and_replaces_the_picture_style() {
        let s = parse_skin_pack(&pack(GOOD)).expect("valid");
        let cpu = s.gauge.cpu_art.expect("a cpu picture");
        assert_eq!(cpu.len(), 8);
        assert!(matches!(cpu[0], GaugeShape::Ring { r: 520, w: 50, from: 120, to: 780, full: false, .. }));
        assert!(matches!(cpu[1], GaugeShape::Dots { r: 380, count: 36, size: 10, start: 0, c: ArtColour::Dim }));
        assert!(matches!(cpu[2], GaugeShape::Dot { r: 560, angle: 280, size: 18, c: ArtColour::Hex(0x2e, 0xa8, 0xff) }));
        assert!(matches!(cpu[4], GaugeShape::Glow { spread: 80, strength: 600, .. }));
        assert!(matches!(cpu[7], GaugeShape::Polygon { n: 6, fill: true, .. }));
        assert_eq!(s.gauge.cpu, GaugeStyle::Hud);
        let gpu = s.gauge.gpu_art.expect("a gpu picture");
        assert_eq!(gpu.len(), 1);
        assert_eq!(s.gauge.gpu, GaugeStyle::Hud);
    }

    #[test]
    fn the_same_picture_is_stored_once_and_a_skin_without_one_has_none() {
        let a = parse_skin_pack(&pack(GOOD)).expect("valid").gauge.cpu_art.expect("art");
        let b = parse_skin_pack(&pack(GOOD)).expect("valid").gauge.cpu_art.expect("art");
        assert!(std::ptr::eq(a.as_ptr(), b.as_ptr()));
        let none = parse_skin_pack(&pack(r##"{"cpu":"hud"}"##)).expect("valid");
        assert!(none.gauge.cpu_art.is_none() && none.gauge.gpu_art.is_none());
        assert!(GaugeStyles::default().cpu_art.is_none() && GaugeStyles::default().gpu_art.is_none());
        for b in all().iter() {
            assert!(b.gauge.cpu_art.is_none() && b.gauge.gpu_art.is_none(), "{}", b.name);
        }
    }

    #[test]
    fn every_bad_shape_is_named_with_its_number() {
        let bad = r##"{"cpu_art":[{"shape":"ring","r":99,"w":5,"color":"accent"},{"shape":"star"},{"shape":"dots","r":38,"count":0,"size":1,"color":"red"},{"shape":"dot","r":10,"angle":0,"size":1,"color":"accent","extra":1},{"shape":"polygon","points":[[0,0],[1,1]],"color":"accent"},{"shape":"ring","r":40,"w":3,"color":"accent","from":10}]}"##;
        let p = parse_skin_pack(&pack(bad)).expect_err("refused");
        for part in [
            "shape 1: 'r' must be a number from 1 to 62",
            "shape 2: unknown shape 'star'",
            "shape 3: 'count' must be a whole number from 1 to 120",
            "shape 3: unknown colour 'red'",
            "shape 4: unknown field 'extra'",
            "shape 5: 'points' must be a list of 3 to 12 points",
            "shape 6: give both 'from' and 'to'",
        ]
        .iter()
        {
            assert!(p.iter().any(|x| x.contains(part)), "{}: {:?}", part, p);
        }
        assert!(p.iter().all(|x| x.starts_with("gauge.cpu_art ")), "{:?}", p);
    }

    #[test]
    fn the_size_of_a_picture_is_limited_and_a_list_must_be_a_list() {
        let one = r#"{"shape":"dot","r":40,"angle":0,"size":1,"color":"accent"}"#;
        let many = vec![one; ART_MAX_SHAPES + 1].join(",");
        let p = parse_skin_pack(&pack(&format!("{{\"cpu_art\":[{}]}}", many))).expect_err("refused");
        assert!(p.iter().any(|x| x.contains("at most 150")), "{:?}", p);
        let ok = vec![one; ART_MAX_SHAPES].join(",");
        assert!(parse_skin_pack(&pack(&format!("{{\"gpu_art\":[{}]}}", ok))).is_ok());
        let p = parse_skin_pack(&pack(r##"{"cpu_art":[]}"##)).expect_err("refused");
        assert!(p.iter().any(|x| x.contains("at least one shape")), "{:?}", p);
        let p = parse_skin_pack(&pack(r##"{"cpu_art":{"shape":"ring"}}"##)).expect_err("refused");
        assert!(p.iter().any(|x| x.contains("must be a list of shapes")), "{:?}", p);
        let pts: Vec<String> = (0..13).map(|i| format!("[{},{}]", i, i)).collect();
        let poly = format!("{{\"cpu_art\":[{{\"shape\":\"polygon\",\"points\":[{}],\"color\":\"accent\"}}]}}", pts.join(","));
        let p = parse_skin_pack(&pack(&poly)).expect_err("refused");
        assert!(p.iter().any(|x| x.contains("'points' must be a list of 3 to 12 points")), "{:?}", p);
    }

    #[test]
    fn the_gauge_message_lists_the_new_fields_and_the_old_rules_still_apply() {
        let p = parse_skin_pack(&pack(r##"{"cpu_art":[{"shape":"dot","r":40,"angle":0,"size":1,"color":"accent"}],"speed":3}"##)).expect_err("refused");
        assert!(p.iter().any(|x| x.contains("unknown gauge field 'speed' (known fields: cpu, gpu, cpu_art, gpu_art)")), "{:?}", p);
        let dim = pack(GOOD).replace("#f2f5f9", "#6b7d8a");
        assert!(parse_skin_pack(&dim).expect_err("refused").iter().any(|x| x.starts_with("text on panel")));
    }
}

// ---- Skin Pack v2, round 19b: a background picture under every page (`background`) -----------------------------------------------------------------
/// Most shapes in one background.
pub const BG_MAX_SHAPES: usize = 100;
/// Most glow shapes in one background (a glow fades out smoothly: every glow adds many shades, which makes the page picture of the screen larger).
pub const BG_MAX_GLOWS: usize = 6;
/// Fewest, most and default number of visible bands of a gradient.
pub const BG_STEPS_MIN: i32 = 2;
pub const BG_STEPS_MAX: i32 = 64;
pub const BG_STEPS_DEFAULT: i32 = 24;

/// The direction of a gradient: vertical runs from the top to the bottom, horizontal from the left to the right, diagonal from the top left corner to the
/// bottom right corner, radial from the middle of the page to the corners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BgGradientKind {
    Vertical,
    Horizontal,
    Diagonal,
    Radial,
}

/// A gradient of `steps` visible bands from the colour `from` to the colour `to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BgGradient {
    pub kind: BgGradientKind,
    pub from: ArtColour,
    pub to: ArtColour,
    pub steps: i32,
}

/// One shape of a background. Lengths are stored in tenths of a pixel and angles in tenths of a degree (523 is 52.3); (0, 0) is the top left corner of the
/// 320 x 480 screen, x goes right and y goes down. `alpha` is a whole percent from 5 to 100. A `strength` is stored in tenths of a percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BgShape {
    Rect { x: i32, y: i32, w: i32, h: i32, radius: i32, fill: bool, line: i32, alpha: i32, c: ArtColour },
    Line { x1: i32, y1: i32, x2: i32, y2: i32, w: i32, alpha: i32, c: ArtColour },
    Circle { x: i32, y: i32, r: i32, fill: bool, line: i32, alpha: i32, c: ArtColour },
    Dots { x: i32, y: i32, w: i32, h: i32, step: i32, size: i32, alpha: i32, c: ArtColour },
    Hatch { x: i32, y: i32, w: i32, h: i32, step: i32, angle: i32, line: i32, alpha: i32, c: ArtColour },
    Glow { x: i32, y: i32, r: i32, spread: i32, strength: i32, alpha: i32, c: ArtColour },
    Polygon { pts: [(i32, i32); 12], n: usize, fill: bool, line: i32, alpha: i32, c: ArtColour },
}

/// The background of a skin: an optional gradient and a list of shapes drawn on top of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Background {
    pub gradient: Option<BgGradient>,
    pub shapes: Vec<BgShape>,
}

static BG_STORE: std::sync::Mutex<Vec<&'static Background>> = std::sync::Mutex::new(Vec::new());

/// A parsed background is kept for the life of the program (a few kilobytes at most) so that a skin stays cheap to clone; the same background is stored once.
fn bg_intern(b: Background) -> &'static Background {
    let mut store = BG_STORE.lock().unwrap_or_else(|e| e.into_inner());
    for s in store.iter() {
        if **s == b {
            return *s;
        }
    }
    let leaked: &'static Background = Box::leak(Box::new(b));
    store.push(leaked);
    leaked
}

/// A colour that is given under any key (from, to) read with the rules of the shape colour.
fn bg_colour(v: &serde_json::Value, errs: &mut Vec<String>, at: &str) -> ArtColour {
    let mut m = ArtObject::new();
    m.insert("color".to_string(), v.clone());
    art_colour(&m, errs, at)
}

/// The optional `alpha` of a shape: a whole percent from 5 to 100, default 100.
fn bg_alpha(o: &ArtObject, errs: &mut Vec<String>, at: &str) -> i32 {
    match o.get("alpha") {
        None => 100,
        Some(v) => match v.as_f64() {
            Some(x) if x.is_finite() && x.fract() == 0.0 && x >= 5.0 && x <= 100.0 => x as i32,
            _ => {
                errs.push(format!("{}: 'alpha' must be a whole number from 5 to 100 (percent)", at));
                100
            }
        },
    }
}

fn bg_shape(v: &serde_json::Value, idx: usize, errs: &mut Vec<String>) -> Option<BgShape> {
    let at = format!("shape {}", idx + 1);
    let o = match v.as_object() {
        Some(o) => o,
        None => {
            errs.push(format!("{}: must be an object with a 'shape' field", at));
            return None;
        }
    };
    let kind = match o.get("shape").and_then(|x| x.as_str()) {
        Some(k) => k.trim().to_lowercase(),
        None => {
            errs.push(format!("{}: 'shape' is missing (rect, line, circle, dots, hatch, glow or polygon)", at));
            return None;
        }
    };
    let before = errs.len();
    let shape = match kind.as_str() {
        "rect" => {
            art_keys(o, &["shape", "x", "y", "w", "h", "radius", "fill", "line", "alpha", "color"], errs, &at);
            let x = art_num(o, "x", -40.0, 360.0, errs, &at);
            let y = art_num(o, "y", -40.0, 520.0, errs, &at);
            let w = art_num(o, "w", 1.0, 400.0, errs, &at);
            let h = art_num(o, "h", 1.0, 520.0, errs, &at);
            let radius = art_opt(o, "radius", 0.0, 100.0, 0, errs, &at);
            let fill = art_bool(o, "fill", true, errs, &at);
            let line = art_opt(o, "line", 0.5, 40.0, 10, errs, &at);
            let alpha = bg_alpha(o, errs, &at);
            let c = art_colour(o, errs, &at);
            match (x, y, w, h) {
                (Some(x), Some(y), Some(w), Some(h)) => Some(BgShape::Rect { x, y, w, h, radius, fill, line, alpha, c }),
                _ => None,
            }
        }
        "line" => {
            art_keys(o, &["shape", "x1", "y1", "x2", "y2", "w", "alpha", "color"], errs, &at);
            let x1 = art_num(o, "x1", -40.0, 360.0, errs, &at);
            let y1 = art_num(o, "y1", -40.0, 520.0, errs, &at);
            let x2 = art_num(o, "x2", -40.0, 360.0, errs, &at);
            let y2 = art_num(o, "y2", -40.0, 520.0, errs, &at);
            let w = art_num(o, "w", 0.5, 40.0, errs, &at);
            let alpha = bg_alpha(o, errs, &at);
            let c = art_colour(o, errs, &at);
            match (x1, y1, x2, y2, w) {
                (Some(x1), Some(y1), Some(x2), Some(y2), Some(w)) => Some(BgShape::Line { x1, y1, x2, y2, w, alpha, c }),
                _ => None,
            }
        }
        "circle" => {
            art_keys(o, &["shape", "x", "y", "r", "fill", "line", "alpha", "color"], errs, &at);
            let x = art_num(o, "x", -40.0, 360.0, errs, &at);
            let y = art_num(o, "y", -40.0, 520.0, errs, &at);
            let r = art_num(o, "r", 0.5, 400.0, errs, &at);
            let fill = art_bool(o, "fill", true, errs, &at);
            let line = art_opt(o, "line", 0.5, 40.0, 10, errs, &at);
            let alpha = bg_alpha(o, errs, &at);
            let c = art_colour(o, errs, &at);
            match (x, y, r) {
                (Some(x), Some(y), Some(r)) => Some(BgShape::Circle { x, y, r, fill, line, alpha, c }),
                _ => None,
            }
        }
        "dots" => {
            art_keys(o, &["shape", "x", "y", "w", "h", "step", "size", "alpha", "color"], errs, &at);
            let x = art_num(o, "x", -40.0, 360.0, errs, &at);
            let y = art_num(o, "y", -40.0, 520.0, errs, &at);
            let w = art_num(o, "w", 1.0, 400.0, errs, &at);
            let h = art_num(o, "h", 1.0, 520.0, errs, &at);
            let step = art_num(o, "step", 4.0, 200.0, errs, &at);
            let size = art_num(o, "size", 0.5, 20.0, errs, &at);
            let alpha = bg_alpha(o, errs, &at);
            let c = art_colour(o, errs, &at);
            match (x, y, w, h, step, size) {
                (Some(x), Some(y), Some(w), Some(h), Some(step), Some(size)) => Some(BgShape::Dots { x, y, w, h, step, size, alpha, c }),
                _ => None,
            }
        }
        "hatch" => {
            art_keys(o, &["shape", "x", "y", "w", "h", "step", "angle", "line", "alpha", "color"], errs, &at);
            let x = art_num(o, "x", -40.0, 360.0, errs, &at);
            let y = art_num(o, "y", -40.0, 520.0, errs, &at);
            let w = art_num(o, "w", 1.0, 400.0, errs, &at);
            let h = art_num(o, "h", 1.0, 520.0, errs, &at);
            let step = art_num(o, "step", 3.0, 200.0, errs, &at);
            let angle = art_opt(o, "angle", 0.0, 180.0, 450, errs, &at);
            let line = art_opt(o, "line", 0.5, 40.0, 10, errs, &at);
            let alpha = bg_alpha(o, errs, &at);
            let c = art_colour(o, errs, &at);
            match (x, y, w, h, step) {
                (Some(x), Some(y), Some(w), Some(h), Some(step)) => Some(BgShape::Hatch { x, y, w, h, step, angle, line, alpha, c }),
                _ => None,
            }
        }
        "glow" => {
            art_keys(o, &["shape", "x", "y", "r", "spread", "strength", "alpha", "color"], errs, &at);
            let x = art_num(o, "x", -40.0, 360.0, errs, &at);
            let y = art_num(o, "y", -40.0, 520.0, errs, &at);
            let r = art_opt(o, "r", 0.0, 200.0, 0, errs, &at);
            let spread = art_num(o, "spread", 1.0, 300.0, errs, &at);
            let strength = art_opt(o, "strength", 5.0, 100.0, 600, errs, &at);
            let alpha = bg_alpha(o, errs, &at);
            let c = art_colour(o, errs, &at);
            match (x, y, spread) {
                (Some(x), Some(y), Some(spread)) => Some(BgShape::Glow { x, y, r, spread, strength, alpha, c }),
                _ => None,
            }
        }
        "polygon" => {
            art_keys(o, &["shape", "points", "fill", "line", "alpha", "color"], errs, &at);
            let c = art_colour(o, errs, &at);
            let fill = art_bool(o, "fill", true, errs, &at);
            let line = art_opt(o, "line", 0.5, 40.0, 10, errs, &at);
            let alpha = bg_alpha(o, errs, &at);
            let mut pts = [(0i32, 0i32); 12];
            let mut n = 0usize;
            let mut ok = false;
            if let Some(list) = o.get("points").and_then(|p| p.as_array()) {
                if list.len() >= 3 && list.len() <= 12 {
                    ok = true;
                    for p in list.iter() {
                        let xy = p.as_array().filter(|a| a.len() == 2);
                        match xy {
                            Some(a) => {
                                let x = art_value(&a[0], "points", -40.0, 360.0, errs, &at);
                                let y = art_value(&a[1], "points", -40.0, 520.0, errs, &at);
                                match (x, y) {
                                    (Some(x), Some(y)) => {
                                        pts[n] = (x, y);
                                        n += 1;
                                    }
                                    _ => ok = false,
                                }
                            }
                            None => {
                                ok = false;
                                break;
                            }
                        }
                    }
                }
            }
            if !ok {
                errs.push(format!("{}: 'points' must be a list of 3 to 12 points like [x, y], x from -40 to 360 and y from -40 to 520", at));
                None
            } else {
                Some(BgShape::Polygon { pts, n, fill, line, alpha, c })
            }
        }
        other => {
            errs.push(format!("{}: unknown shape '{}' (known shapes: rect, line, circle, dots, hatch, glow, polygon)", at, other));
            None
        }
    };
    if errs.len() != before {
        None
    } else {
        shape
    }
}

fn bg_gradient(v: &serde_json::Value, errs: &mut Vec<String>) -> Option<BgGradient> {
    let at = "background.gradient";
    let o = match v.as_object() {
        Some(o) => o,
        None => {
            errs.push(format!("{} must be an object like kind, from, to, steps", at));
            return None;
        }
    };
    let before = errs.len();
    art_keys(o, &["kind", "from", "to", "steps"], errs, at);
    let kind = match o.get("kind").and_then(|k| k.as_str()).map(|k| k.trim().to_lowercase()).as_deref() {
        Some("vertical") => Some(BgGradientKind::Vertical),
        Some("horizontal") => Some(BgGradientKind::Horizontal),
        Some("diagonal") => Some(BgGradientKind::Diagonal),
        Some("radial") => Some(BgGradientKind::Radial),
        _ => {
            errs.push(format!("{}: 'kind' must be vertical, horizontal, diagonal or radial", at));
            None
        }
    };
    let from = match o.get("from") {
        Some(v) => Some(bg_colour(v, errs, at)),
        None => {
            errs.push(format!("{}: 'from' is missing (a colour name or a hex colour)", at));
            None
        }
    };
    let to = match o.get("to") {
        Some(v) => Some(bg_colour(v, errs, at)),
        None => {
            errs.push(format!("{}: 'to' is missing (a colour name or a hex colour)", at));
            None
        }
    };
    let steps = match o.get("steps") {
        None => Some(BG_STEPS_DEFAULT),
        Some(_) => art_int(o, "steps", BG_STEPS_MIN as i64, BG_STEPS_MAX as i64, errs, at),
    };
    if errs.len() != before {
        return None;
    }
    match (kind, from, to, steps) {
        (Some(kind), Some(from), Some(to), Some(steps)) => Some(BgGradient { kind, from, to, steps }),
        _ => None,
    }
}

/// The `background` object of a version 2 pack. Every problem is added to `problems` (the first twenty).
fn parse_background_field(o: &serde_json::Map<String, Value>, problems: &mut Vec<String>) -> Option<&'static Background> {
    let b = o.get("background")?;
    let m = match b.as_object() {
        Some(m) => m,
        None => {
            problems.push("background must be an object with a gradient and/or a list of shapes".to_string());
            return None;
        }
    };
    let mut errs: Vec<String> = Vec::new();
    art_keys(m, &["gradient", "shapes"], &mut errs, "background");
    if !m.contains_key("gradient") && !m.contains_key("shapes") {
        errs.push("background: give a 'gradient', a list of 'shapes', or both".to_string());
    }
    let mut gradient: Option<BgGradient> = None;
    if let Some(g) = m.get("gradient") {
        gradient = bg_gradient(g, &mut errs);
    }
    let mut shapes: Vec<BgShape> = Vec::new();
    if let Some(sv) = m.get("shapes") {
        match sv.as_array() {
            None => errs.push("background.shapes must be a list of shapes".to_string()),
            Some(arr) => {
                if arr.is_empty() {
                    errs.push("background.shapes must hold at least one shape (or leave it out)".to_string());
                } else if arr.len() > BG_MAX_SHAPES {
                    errs.push(format!("background.shapes has {} shapes, at most {} are allowed", arr.len(), BG_MAX_SHAPES));
                } else {
                    for (i, s) in arr.iter().enumerate() {
                        if let Some(x) = bg_shape(s, i, &mut errs) {
                            shapes.push(x);
                        }
                        if errs.len() >= 20 {
                            errs.push("more problems follow; only the first ones are listed".to_string());
                            break;
                        }
                    }
                    let glows = shapes.iter().filter(|s| matches!(s, BgShape::Glow { .. })).count();
                    if glows > BG_MAX_GLOWS {
                        errs.push(format!("background has {} glow shapes, at most {} are allowed", glows, BG_MAX_GLOWS));
                    }
                }
            }
        }
    }
    if !errs.is_empty() {
        for e in errs {
            if e.starts_with("background") {
                problems.push(e);
            } else {
                problems.push(format!("background.{}", e));
            }
        }
        return None;
    }
    Some(bg_intern(Background { gradient, shapes }))
}

#[cfg(test)]
mod v2_tests_r19b {
    use super::*;

    const HEAD: &str = r##"{"schema":"l99-skin-pack-v2","name":"Bg","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8""##;

    fn with(background: &str) -> String {
        format!("{},\"background\":{}}}", HEAD, background)
    }

    fn problems_of(text: &str) -> Vec<String> {
        parse_skin_pack(text).expect_err("must be refused")
    }

    /// The same example that the prompt of the Skin dialog shows to the AI.
    const EXAMPLE: &str = r##"{"gradient":{"kind":"vertical","from":"#0b0f14","to":"#1d1233","steps":24},"shapes":[{"shape":"glow","x":260,"y":70,"r":10,"spread":90,"strength":45,"color":"accent"},{"shape":"dots","x":0,"y":120,"w":320,"h":360,"step":20,"size":1,"color":"dim","alpha":50},{"shape":"line","x1":0,"y1":420,"x2":320,"y2":380,"w":1.5,"color":"rim","alpha":40}]}"##;

    #[test]
    fn the_example_of_the_prompt_is_accepted_and_every_shape_kind_is_read() {
        let sk = parse_skin_pack(&with(EXAMPLE)).expect("accepted");
        let b = sk.background.expect("a background");
        let g = b.gradient.expect("a gradient");
        assert_eq!(g.kind, BgGradientKind::Vertical);
        assert_eq!(g.steps, 24);
        assert_eq!(b.shapes.len(), 3);
        let all = r##"{"shapes":[{"shape":"rect","x":0,"y":120,"w":320,"h":2,"color":"rim"},{"shape":"line","x1":0,"y1":0,"x2":320,"y2":480,"w":2,"color":"#ff00aa"},{"shape":"circle","x":160,"y":240,"r":120,"fill":false,"line":2,"color":"accent","alpha":30},{"shape":"dots","x":0,"y":0,"w":320,"h":480,"step":16,"size":1,"color":"dim"},{"shape":"hatch","x":0,"y":0,"w":320,"h":480,"step":14,"angle":45,"line":1,"color":"dim"},{"shape":"glow","x":10,"y":10,"spread":50,"color":"bright"},{"shape":"polygon","points":[[10,300],[310,260],[310,480],[10,480]],"color":"panel"}]}"##;
        let sk2 = parse_skin_pack(&with(all)).expect("accepted");
        assert_eq!(sk2.background.expect("a background").shapes.len(), 7);
    }

    #[test]
    fn a_skin_without_a_background_has_none_and_the_built_in_skins_too() {
        let plain = format!("{}}}", HEAD);
        assert!(parse_skin_pack(&plain).expect("accepted").background.is_none());
        for s in all().iter() {
            assert!(s.background.is_none(), "{}", s.name);
        }
    }

    #[test]
    fn a_version_1_file_may_not_carry_a_background() {
        let v1 = with(EXAMPLE).replace("l99-skin-pack-v2", "l99-skin-pack-v1");
        let p = problems_of(&v1);
        assert!(p.iter().any(|x| x.contains("unknown field 'background'")), "{:?}", p);
    }

    #[test]
    fn the_rules_of_a_background_are_checked_and_every_problem_is_named() {
        let p = problems_of(&with(r##"{}"##));
        assert!(p.iter().any(|x| x.contains("give a 'gradient', a list of 'shapes', or both")), "{:?}", p);
        let p = problems_of(&with(r##"{"gradient":{"kind":"vertical","from":"#000000","to":"#111111","steps":1}}"##));
        assert!(p.iter().any(|x| x.contains("'steps' must be a whole number from 2 to 64")), "{:?}", p);
        let p = problems_of(&with(r##"{"gradient":{"kind":"sideways","from":"#000000","to":"#111111"}}"##));
        assert!(p.iter().any(|x| x.contains("'kind' must be vertical, horizontal, diagonal or radial")), "{:?}", p);
        let p = problems_of(&with(r##"{"shapes":[{"shape":"rect","x":0,"y":0,"w":10,"h":10,"color":"accent","speed":3}]}"##));
        assert!(p.iter().any(|x| x.contains("unknown field 'speed'")), "{:?}", p);
        let p = problems_of(&with(r##"{"shapes":[{"shape":"rect","x":0,"y":0,"w":10,"h":10,"color":"accent","alpha":3}]}"##));
        assert!(p.iter().any(|x| x.contains("'alpha' must be a whole number from 5 to 100")), "{:?}", p);
        let p = problems_of(&with(r##"{"shapes":[{"shape":"circle","x":0,"y":0,"r":900,"color":"accent"}]}"##));
        assert!(p.iter().any(|x| x.contains("'r' must be a number from 0.5 to 400")), "{:?}", p);
        let p = problems_of(&with(r##"{"shapes":[{"shape":"spiral","x":0,"y":0}]}"##));
        assert!(p.iter().any(|x| x.contains("unknown shape 'spiral'")), "{:?}", p);
        let p = problems_of(&with(r##"{"shapes":[]}"##));
        assert!(p.iter().any(|x| x.contains("at least one shape")), "{:?}", p);
        let p = problems_of(&with(r##"{"shapes":[{"shape":"polygon","points":[[1,1],[2,2]],"color":"accent"}]}"##));
        assert!(p.iter().any(|x| x.contains("'points' must be a list of 3 to 12 points")), "{:?}", p);
        let p = problems_of(&with(r##"{"shapes":"none"}"##));
        assert!(p.iter().any(|x| x.contains("must be a list of shapes")), "{:?}", p);
    }

    #[test]
    fn the_size_of_a_background_is_limited() {
        let one = r##"{"shape":"line","x1":0,"y1":0,"x2":10,"y2":10,"w":1,"color":"accent"}"##;
        let many = vec![one; BG_MAX_SHAPES + 1].join(",");
        let p = problems_of(&with(&format!("{{\"shapes\":[{}]}}", many)));
        assert!(p.iter().any(|x| x.contains("at most 100 are allowed")), "{:?}", p);
        let ok = vec![one; BG_MAX_SHAPES].join(",");
        assert!(parse_skin_pack(&with(&format!("{{\"shapes\":[{}]}}", ok))).is_ok());
        let glow = r##"{"shape":"glow","x":10,"y":10,"spread":50,"color":"accent"}"##;
        let seven = vec![glow; BG_MAX_GLOWS + 1].join(",");
        let p = problems_of(&with(&format!("{{\"shapes\":[{}]}}", seven)));
        assert!(p.iter().any(|x| x.contains("glow shapes, at most 6 are allowed")), "{:?}", p);
        let six = vec![glow; BG_MAX_GLOWS].join(",");
        assert!(parse_skin_pack(&with(&format!("{{\"shapes\":[{}]}}", six))).is_ok());
    }

    #[test]
    fn the_same_background_is_stored_once_and_the_readability_rules_still_apply() {
        let a = parse_skin_pack(&with(EXAMPLE)).expect("accepted").background.expect("a background");
        let b = parse_skin_pack(&with(EXAMPLE)).expect("accepted").background.expect("a background");
        assert!(std::ptr::eq(a, b), "the same picture must be interned once");
        let dim = with(EXAMPLE).replace("#f2f5f9", "#6b7d8a");
        assert!(parse_skin_pack(&dim).expect_err("refused").iter().any(|x| x.starts_with("text on panel")));
    }
}

// ---- Skin Pack v2, round PIC-R2: a picture under every page (`picture`) ---------------------------------------------------------------------------
/// The size of the screen: a picture is exactly this big.
pub const PIC_W: usize = 320;
pub const PIC_H: usize = 480;
/// Most colours in the palette of a picture (the screen picture is RGB565 and one chunk of it holds 256 colours).
pub const PIC_MAX_COLOURS: usize = 64;
/// Largest PNG file, in bytes after the base64 text is decoded.
pub const PIC_MAX_PNG_BYTES: usize = 120_000;

/// The picture of a skin: the bytes of a PNG file (320 x 480 pixels, 8 bits per pixel, a palette of 1 to 64 colours). The pixels are read by the renderer.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub png: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({} bytes)", self.png.len())
    }
}

static PIC_STORE: std::sync::Mutex<Vec<&'static Picture>> = std::sync::Mutex::new(Vec::new());

/// A parsed picture is kept for the life of the program so that a skin stays cheap to clone; the same picture is stored once.
fn pic_intern(p: Picture) -> &'static Picture {
    let mut store = PIC_STORE.lock().unwrap_or_else(|e| e.into_inner());
    for s in store.iter() {
        if **s == p {
            return *s;
        }
    }
    let leaked: &'static Picture = Box::leak(Box::new(p));
    store.push(leaked);
    leaked
}

fn b64_val(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Standard base64 with the = padding at the end and nothing else (no spaces, no line breaks); None when the text is not exactly that.
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    if b.is_empty() || b.len() % 4 != 0 {
        return None;
    }
    let groups = b.len() / 4;
    let mut out: Vec<u8> = Vec::with_capacity(groups * 3);
    for g in 0..groups {
        let q = &b[g * 4..g * 4 + 4];
        let pad = if g + 1 == groups { q.iter().rev().take_while(|c| **c == b'=').count() } else { 0 };
        if pad > 2 {
            return None;
        }
        let mut v: u32 = 0;
        for (i, c) in q.iter().enumerate() {
            let x: u32 = if i >= 4 - pad { 0 } else { b64_val(*c)? as u32 };
            v = (v << 6) | x;
        }
        out.push((v >> 16) as u8);
        if pad < 2 {
            out.push((v >> 8) as u8);
        }
        if pad < 1 {
            out.push(v as u8);
        }
    }
    Some(out)
}

fn be32(b: &[u8], o: usize) -> usize {
    ((b[o] as usize) << 24) | ((b[o + 1] as usize) << 16) | ((b[o + 2] as usize) << 8) | (b[o + 3] as usize)
}

/// Checks the header and the palette of a picture. The picture data itself is read (and checked) when the skin is loaded by the renderer.
fn check_picture_png(b: &[u8]) -> Result<(), String> {
    const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if b.len() < 33 || b[..8] != SIG {
        return Err("is not a PNG file".to_string());
    }
    if be32(b, 8) != 13 || &b[12..16] != b"IHDR" {
        return Err("has no PNG header".to_string());
    }
    let (w, h) = (be32(b, 16), be32(b, 20));
    if w != PIC_W || h != PIC_H {
        return Err(format!("must be {} x {} pixels, it is {} x {}", PIC_W, PIC_H, w, h));
    }
    if b[24] != 8 || b[25] != 3 {
        return Err("must be an indexed PNG with 8 bits per pixel (a palette picture)".to_string());
    }
    if b[28] != 0 {
        return Err("must not be interlaced".to_string());
    }
    let mut pos = 8usize;
    let mut plte: Option<usize> = None;
    let mut idat = false;
    while pos + 8 <= b.len() {
        let len = be32(b, pos);
        let kind = &b[pos + 4..pos + 8];
        if kind == b"PLTE" {
            plte = Some(len);
        } else if kind == b"IDAT" {
            idat = true;
        }
        let next = pos.saturating_add(12).saturating_add(len);
        if next > b.len() {
            break;
        }
        pos = next;
    }
    match plte {
        Some(n) if n % 3 == 0 && n >= 3 && n / 3 <= PIC_MAX_COLOURS => {}
        Some(n) => return Err(format!("has {} palette colours, 1 to {} are allowed", n / 3, PIC_MAX_COLOURS)),
        None => return Err("has no palette".to_string()),
    }
    if !idat {
        return Err("has no picture data".to_string());
    }
    Ok(())
}

/// The `picture` object of a version 2 pack: {"png": "<base64 text of a PNG file>"}. Every problem is added to `problems`.
fn parse_picture_field(o: &serde_json::Map<String, Value>, problems: &mut Vec<String>) -> Option<&'static Picture> {
    let p = o.get("picture")?;
    let m = match p.as_object() {
        Some(m) => m,
        None => {
            problems.push("picture must be an object like {\"png\": \"<base64 text of a PNG file>\"}".to_string());
            return None;
        }
    };
    let mut ok = true;
    for k in m.keys() {
        if k != "png" {
            problems.push(format!("picture: unknown field '{}' (the only field is png)", k));
            ok = false;
        }
    }
    let text = match m.get("png").and_then(|t| t.as_str()) {
        Some(t) => t,
        None => {
            problems.push("picture.png must be the base64 text of a PNG file".to_string());
            return None;
        }
    };
    if !ok {
        return None;
    }
    let bytes = match base64_decode(text) {
        Some(b) => b,
        None => {
            problems.push("picture.png is not valid base64 text (letters, digits, + and /, with = at the end, no spaces or line breaks)".to_string());
            return None;
        }
    };
    if bytes.len() > PIC_MAX_PNG_BYTES {
        problems.push(format!("picture.png is {} bytes, at most {} are allowed; use fewer colours", bytes.len(), PIC_MAX_PNG_BYTES));
        return None;
    }
    if let Err(e) = check_picture_png(&bytes) {
        problems.push(format!("picture.png {}", e));
        return None;
    }
    Some(pic_intern(Picture { png: bytes }))
}

#[cfg(test)]
mod v2_tests_pic {
    use super::*;

    const HEAD: &str = r##"{"schema":"l99-skin-pack-v2","name":"Pic","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8""##;
    const PIC: &str = "iVBORw0KGgoAAAANSUhEUgAAAUAAAAHgCAMAAADjUkR2AAAADFBMVEXIHh4eyB4eHsjw8PAVNgmMAAAB8UlEQVR42u3QMQEAIAwDsAH+PfP37c5EQmYAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHWoCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECEShQoEAEChQoEIECBQoUiECBAgUiUKBAgQgUKFAgAgUKFIhAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECycBLRaBAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUCACBQoUiECBAgUiUKBAgQgUKFCgQAQKFCgQgQIFCkSgQIECEShQoEAEChQoEIECBQpEoECBAhEoUKBABAoUKBCBAgUKRKBAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUCACBQoUSAY+KgIFChQoEIECBQpEoECBAhEoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECBSJQoECBCBQoUCACBQoUiECBAgUiUKBAgQgUKFAgAgUKFIhAgQIFIlCgQIEIFChQIAIFChQoEIECBQpEoECBAhEoUKBABAoUKBCBAgUKRKBAgQIRKFCgQMIHtXKELqIRWCQAAAAASUVORK5CYII=";
    const PIC_SMALL: &str = "iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAMAAAAoLQ9TAAAADFBMVEXIHh4eyB4eHsjw8PAVNgmMAAAAGklEQVR42mNgoAJgRAPkCDChAXIEmNEAGQIAeBABgWNCjaoAAAAASUVORK5CYII=";
    const PIC_65: &str = "iVBORw0KGgoAAAANSUhEUgAAAUAAAAHgCAMAAADjUkR2AAAAw1BMVEUAAAADBQcGCg4JDxUMFBwPGSMSHioVIzEYKDgbLT8eMkYhN00kPFQnQVsqRmItS2kwUHAzVXc2Wn45X4U8ZIw/aZNCbppFc6FIeKhLfa9OgrZRh71UjMRXkctaltJdm9lgoOBjpedmqu5pr/VstPxvuQNyvgp1wxF4yBh7zR9+0iaB1y2E3DSH4TuK5kKN60mQ8FCT9VeW+l6Z/2WcBGyfCXOiDnqlE4GoGIirHY+uIpaxJ520LKS3Mau6NrK9O7nAQMCl9FDEAAAD6UlEQVR42u3c1VUYAAAEsMPdtbi7Q9FC2X8qhrjHXzJIEjoDVDJIJUNUMkwlI1QySiVjVDJOJRNUMkklU1QyTSUzVDJLJXNUMk8lC1SySCVLVLJMJStUskola1SyTiV/qGSDSjapZItKtqlkh0p2qWSPSvap5IBKDqnkiEqOqeSESk6p5IxKzqnkgkouqeSKSq6p5IZKbqnkjkruqeSBSh6p5IlK/lLJM5W8UMkrlbxRyTuVfFDJPyr5pJIvKvlPJd9UBIoCRgGjgFHAiIBRwChgFDAiYBQwChgFjAgYBYwCRgEjAkYBo4BRwIiAUcAoYBQwImAUMAoYBYwIGAWMAkYBIwJGAaOAUcCIgFHAKGAUMCJgFDAKGAWMAkYEjAJGAaOAEQGjgFHAKGBEwChgFDAKGBEwChgFjAJGBIwCRgGjgBEBo4BRwChgRMAoYBQwChgRMAoYBYwCRgSMAkYBo4ARAaOAUcAoYETAKGAUMAoYBYwIGAWMAkYBIwJGAaOAUcCIgFHAKGAUMCJgFDAKGAWMCBgFjAJGASMCRgGjgFHAiIBRwChgFDAiYBQwChgFjAgYBYwCRgEjAkYBo4BRwChgRMAoYBQwChgRMAoYBYwCRgSMAkYBo4ARAaOAUcAoYETAKGAUMAoYETAKGAWMAkYEjAJGAaOAEQGjgFHAKGBEwChgFDAKGBEwChgFjAJGBIwCRgGjgFHAiIBRwChgFDAiYBQwChgFjAgYBYwCRgEjAkYBo4BRwIiAUcAoYBQwImAUMAoYBYwIGAWMAkYBIwJGAaOAUcCIgFHAKGAUMCJgFDAKGAWMAkYEjAJGAaOAEQGjgFHAKGBEwChgFDAKGBEwChgFjAJGBIwCRgGjgBEBo4BRwChgRMAoYBQwChgRMAoYBYwCRgSMAkYBo4ARAaOAUcAoYETAKGAUMAoYBYwIGAWMAkYBIwJGAaOAUcCIgFHAKGAUMCJgFDAKGAWMCBgFjAJGASMCRgGjgFHAiIBRwChgFDAiYBQwChgFjAgYBYwCRgEjAkYBo4BRwChgRMAoYBQwChgRMAoYBYwCRgSMAkYBo4ARAaOAUcAoYETAKGAUMAoYETAKGAWMAkYEjAJGAaOAEQGjgFHAKGBEwChgFDAKGBEwChgFjAJGBIwCRgGjgFHAiIBRwChgFDAiYBQwChgFjAgYBYwCRgEjAkYBo4BRwIiAUcAoYBQwImAUMAoYBYwIGAWMAkYBIwJGAaOAUcCIgFHAKGAUMCJgFDAKGAWMAkYEjAJGAaOAEQGjgFHAKGBEwChgFDAKGBEwChgFjAJGBIwCRgGjgBEBo4BRwChgRMD4S34ALuGTOSP5gGQAAAAASUVORK5CYII=";
    const PIC_CUT: &str = "iVBORw0KGgoAAAANSUhEUgAAAUAAAAHgCAMAAADjUkR2AAAADFBMVEXIHh4eyB4eHsjw8PAVNgmMAAAB8UlEQVR42u3QMQEAIAwDsAH+PfP37c5EQmYAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHWoCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECEShQoEAEChQoEIECBQoUiECBAgUiUKBAgQgUKFAgAgUKFIhAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECycBLRaBAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUCACBQoUiECBAg==";

    fn with_picture(b64: &str) -> String {
        format!("{},\"picture\":{{\"png\":\"{}\"}}}}", HEAD, b64)
    }

    fn problems_of(text: &str) -> Vec<String> {
        parse_skin_pack(text).expect_err("must be refused")
    }

    #[test]
    fn base64_is_decoded_exactly_and_everything_else_is_refused() {
        assert_eq!(base64_decode("TWFu").unwrap(), b"Man".to_vec());
        assert_eq!(base64_decode("TWE=").unwrap(), b"Ma".to_vec());
        assert_eq!(base64_decode("TQ==").unwrap(), b"M".to_vec());
        assert_eq!(base64_decode("aGVsbG8gd29ybGQh").unwrap(), b"hello world!".to_vec());
        assert!(base64_decode("").is_none());
        assert!(base64_decode("TWF").is_none(), "the length is not a multiple of 4");
        assert!(base64_decode("TW Fu").is_none(), "a space");
        assert!(base64_decode("TWF\nu===").is_none());
        assert!(base64_decode("TW==TWFu").is_none(), "padding in the middle");
        assert!(base64_decode("T===").is_none(), "three padding characters");
        assert!(base64_decode("TW-u").is_none(), "the URL alphabet is not accepted");
    }

    #[test]
    fn a_picture_of_the_right_size_and_palette_is_accepted_and_kept_once() {
        let sk = parse_skin_pack(&with_picture(PIC)).expect("accepted");
        let p = sk.picture.expect("a picture");
        assert_eq!(p.png, base64_decode(PIC).unwrap());
        assert_eq!(&p.png[..8], &[0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        let again = parse_skin_pack(&with_picture(PIC)).expect("accepted").picture.expect("a picture");
        assert!(std::ptr::eq(p, again), "the same picture must be interned once");
        assert!(sk.background.is_none());
    }

    #[test]
    fn a_skin_without_a_picture_has_none_and_so_have_the_built_in_skins() {
        let plain = format!("{}}}", HEAD);
        assert!(parse_skin_pack(&plain).expect("accepted").picture.is_none());
        for s in all().iter() {
            assert!(s.picture.is_none(), "{}", s.name);
        }
    }

    #[test]
    fn a_version_1_file_may_not_carry_a_picture() {
        let v1 = with_picture(PIC).replace("l99-skin-pack-v2", "l99-skin-pack-v1");
        let p = problems_of(&v1);
        assert!(p.iter().any(|x| x.contains("unknown field 'picture'")), "{:?}", p);
    }

    #[test]
    fn a_picture_that_cannot_be_used_is_refused_with_the_reason() {
        let p = problems_of(&format!("{},\"picture\":\"abc\"}}", HEAD));
        assert!(p.iter().any(|x| x.contains("picture must be an object")), "{:?}", p);
        let p = problems_of(&format!("{},\"picture\":{{\"png\":\"{}\",\"x\":1}}}}", HEAD, PIC));
        assert!(p.iter().any(|x| x.contains("unknown field 'x'")), "{:?}", p);
        let p = problems_of(&format!("{},\"picture\":{{}}}}", HEAD));
        assert!(p.iter().any(|x| x.contains("picture.png must be the base64 text")), "{:?}", p);
        let p = problems_of(&with_picture("%%%%"));
        assert!(p.iter().any(|x| x.contains("not valid base64")), "{:?}", p);
        let p = problems_of(&with_picture("aGVsbG8gd29ybGQh"));
        assert!(p.iter().any(|x| x.contains("is not a PNG file")), "{:?}", p);
        let p = problems_of(&with_picture(PIC_SMALL));
        assert!(p.iter().any(|x| x.contains("must be 320 x 480 pixels, it is 16 x 16")), "{:?}", p);
        let p = problems_of(&with_picture(PIC_65));
        assert!(p.iter().any(|x| x.contains("has 65 palette colours, 1 to 64 are allowed")), "{:?}", p);
    }

    #[test]
    fn a_picture_that_is_too_big_is_refused() {
        let mut big = base64_decode(PIC).unwrap();
        big.resize(PIC_MAX_PNG_BYTES + 1, 0);
        let mut text = String::new();
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        for c in big.chunks(3) {
            let n = ((c[0] as u32) << 16) | ((*c.get(1).unwrap_or(&0) as u32) << 8) | (*c.get(2).unwrap_or(&0) as u32);
            text.push(A[((n >> 18) & 63) as usize] as char);
            text.push(A[((n >> 12) & 63) as usize] as char);
            text.push(if c.len() > 1 { A[((n >> 6) & 63) as usize] as char } else { '=' });
            text.push(if c.len() > 2 { A[(n & 63) as usize] as char } else { '=' });
        }
        let p = problems_of(&with_picture(&text));
        assert!(p.iter().any(|x| x.contains("at most 120000 are allowed")), "{:?}", p);
    }

    #[test]
    fn a_gradient_cannot_be_combined_with_a_picture_but_shapes_can() {
        let bg_grad = r##""background":{"gradient":{"kind":"vertical","from":"#000000","to":"#111111"}}"##;
        let bg_shapes = r##""background":{"shapes":[{"shape":"rect","x":0,"y":0,"w":50,"h":50,"color":"accent","alpha":50}]}"##;
        let both = |bg: &str| format!("{},\"picture\":{{\"png\":\"{}\"}},{}}}", HEAD, PIC, bg);
        let p = problems_of(&both(bg_grad));
        assert!(p.iter().any(|x| x.contains("cannot be combined with a picture")), "{:?}", p);
        let sk = parse_skin_pack(&both(bg_shapes)).expect("accepted");
        assert!(sk.picture.is_some() && sk.background.is_some());
    }

    #[test]
    fn a_picture_that_is_cut_off_passes_the_header_check_but_not_the_decoder_of_the_renderer() {
        let sk = parse_skin_pack(&with_picture(PIC_CUT));
        assert!(sk.is_ok(), "the header and the palette are fine; the renderer finds the missing data: {:?}", sk.err());
    }
}

// ---- round R4: the automatic suggestion of `tile.opacity` ---------------------------------------------------------------------------------------------
/// The cells of the Home page that carry a label (x, y, width, height): the eight apps of the saved layout of the owner's keyboard and the four keys of the function bar.
/// Measured on the pictures of the real renderer (a grid 296 pixels wide from x 12 with 8 pixel gaps, rows from y 90, 281.5 pixels of rows, the bar at y 376).
pub fn home_label_cells() -> Vec<(usize, usize, usize, usize)> {
    let (cols, rows) = (12.0f64, 3.0f64);
    let cw = (296.0 - (cols - 1.0) * 8.0) / cols;
    let rh = (281.5 - (rows - 1.0) * 8.0) / rows;
    let bricks: [(f64, f64, f64, f64); 8] = [(0.0, 0.0, 6.0, 1.0), (6.0, 0.0, 6.0, 1.0), (0.0, 1.0, 3.0, 1.0), (3.0, 1.0, 3.0, 1.0), (6.0, 1.0, 3.0, 1.0), (9.0, 1.0, 3.0, 1.0), (0.0, 2.0, 3.0, 1.0), (3.0, 2.0, 3.0, 1.0)];
    let mut out: Vec<(usize, usize, usize, usize)> = Vec::new();
    for (x, y, w, h) in bricks.iter() {
        out.push(((12.0 + x * (cw + 8.0)) as usize, (90.0 + y * (rh + 8.0)) as usize, (w * cw + (w - 1.0) * 8.0) as usize, (h * rh + (h - 1.0) * 8.0) as usize));
    }
    for q in 0..4usize {
        out.push((12 + 74 * q + 3, 376, 68, 88));
    }
    out
}

/// The lowest tile opacity (percent, `lo` to 100) at which light text on every key of the Home page still has a contrast of `target` or more against what shows behind it.
/// `pic` is the 320 x 480 picture as RGB (153,600 x 3 values), `bg` the page colour, `panel` the tile colour, `text` the text colour, `dim` the Background dimming in percent.
/// What is behind the label of a key is the picture dimmed towards the page colour, mixed with the panel colour by the opacity. A light text is hardest to read on the
/// brightest part behind it: the 95th percentile of the lower third of the key is used, so that a single star or glint does not decide.
/// More see-through is better for showing the picture, so the answer is the smallest opacity that still reads well; when even a solid tile does not (it cannot happen with
/// a text that passes the rules of the skin), 100 is returned.
pub fn suggest_opacity(pic: &[f32], bg: Rgb, panel: Rgb, text: Rgb, dim: i32, target: f64, lo: u8) -> u8 {
    if pic.len() != 320 * 480 * 3 {
        return 100;
    }
    let lo = lo.max(10).min(100);
    let k = dim.max(0).min(100) as f32 / 100.0;
    let cells = home_label_cells();
    let lt = luminance(text);
    // the lightness of every pixel as shown (picture dimmed towards bg) is needed again for every opacity: compute the dimmed picture once
    let mut shown = vec![0.0f32; pic.len()];
    for i in 0..pic.len() / 3 {
        for c in 0..3 {
            let (p, b) = (pic[i * 3 + c], [bg[0], bg[1], bg[2]][c]);
            shown[i * 3 + c] = p * (1.0 - k) + b * k;
        }
    }
    let mut best: u8 = 100;
    let mut op = 100i32;
    while op >= lo as i32 {
        let f = op as f32 / 100.0;
        let mut worst = f64::MAX;
        for (x, y, w, h) in cells.iter() {
            let by = y + (*h as f64 * 0.62) as usize;
            let bh = ((*h as f64 * 0.33) as usize).max(1);
            let mut lums: Vec<f64> = Vec::with_capacity(w * bh);
            for yy in by..(by + bh).min(480) {
                for xx in *x..(x + w).min(320) {
                    let i = yy * 320 + xx;
                    let mix = [shown[i * 3] * (1.0 - f) + panel[0] * f, shown[i * 3 + 1] * (1.0 - f) + panel[1] * f, shown[i * 3 + 2] * (1.0 - f) + panel[2] * f];
                    lums.push(luminance(mix));
                }
            }
            if lums.is_empty() {
                continue;
            }
            lums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            // the 95th percentile with linear interpolation (the same as numpy.percentile)
            let pos = 0.95 * (lums.len() - 1) as f64;
            let (i0, frac) = (pos.floor() as usize, pos - pos.floor());
            let l95 = if i0 + 1 < lums.len() { lums[i0] + (lums[i0 + 1] - lums[i0]) * frac } else { lums[i0] };
            let (hi_l, lo_l) = if lt >= l95 { (lt, l95) } else { (l95, lt) };
            let c = (hi_l + 0.05) / (lo_l + 0.05);
            if c < worst {
                worst = c;
            }
        }
        if worst >= target {
            best = op as u8;
            op -= 1;
        } else {
            break;
        }
    }
    best
}

#[cfg(test)]
mod v2_tests_suggest {
    use super::*;

    fn flat_picture(v: f32) -> Vec<f32> {
        vec![v; 320 * 480 * 3]
    }

    const BG: Rgb = [20.0, 22.0, 30.0];
    const PANEL: Rgb = [36.0, 40.0, 54.0];
    const TEXT: Rgb = [245.0, 247.0, 250.0];

    #[test]
    fn there_are_twelve_cells_of_the_home_page_inside_the_screen() {
        let c = home_label_cells();
        assert_eq!(c.len(), 12);
        for (x, y, w, h) in c.iter() {
            assert!(*w > 0 && *h > 0 && x + w <= 320 && y + h <= 480, "{} {} {} {}", x, y, w, h);
        }
        assert_eq!(c[0], (12, 90, 144, 88), "Play: the left half of the first row");
        assert_eq!(c[11], (12 + 74 * 3 + 3, 376, 68, 88), "the last key of the bar");
    }

    #[test]
    fn a_dark_picture_may_be_as_see_through_as_allowed() {
        assert_eq!(suggest_opacity(&flat_picture(30.0), BG, PANEL, TEXT, 30, 4.5, 25), 25);
        assert_eq!(suggest_opacity(&flat_picture(30.0), BG, PANEL, TEXT, 30, 4.5, 40), 40, "the lower limit is respected");
    }

    #[test]
    fn a_bright_picture_needs_a_more_solid_tile_and_the_answer_reads_well_but_one_step_less_does_not() {
        let pic = flat_picture(230.0);
        let op = suggest_opacity(&pic, BG, PANEL, TEXT, 16, 4.5, 25);
        assert!(op > 25 && op < 100, "{}", op);
        // check the claim with the arithmetic of the contrast itself: at `op` the text reads with 4.5, one percent more see-through it does not
        let behind = |o: u8| -> Rgb {
            let f = o as f32 / 100.0;
            let shown = [230.0 * 0.84 + BG[0] * 0.16, 230.0 * 0.84 + BG[1] * 0.16, 230.0 * 0.84 + BG[2] * 0.16];
            [shown[0] * (1.0 - f) + PANEL[0] * f, shown[1] * (1.0 - f) + PANEL[1] * f, shown[2] * (1.0 - f) + PANEL[2] * f]
        };
        assert!(contrast(TEXT, behind(op)) >= 4.5, "{}", contrast(TEXT, behind(op)));
        assert!(contrast(TEXT, behind(op - 1)) < 4.5, "{}", contrast(TEXT, behind(op - 1)));
    }

    #[test]
    fn a_stronger_dimming_allows_a_more_see_through_tile() {
        let pic = flat_picture(230.0);
        let a = suggest_opacity(&pic, BG, PANEL, TEXT, 0, 4.5, 25);
        let b = suggest_opacity(&pic, BG, PANEL, TEXT, 50, 4.5, 25);
        let c = suggest_opacity(&pic, BG, PANEL, TEXT, 100, 4.5, 25);
        assert!(a >= b && b >= c, "{} {} {}", a, b, c);
        assert_eq!(c, 25, "a picture dimmed to nothing is the page colour");
    }

    #[test]
    fn one_bright_spot_does_not_decide_but_a_bright_area_does() {
        let mut pic = flat_picture(30.0);
        // one white pixel in the lower third of the first key
        let i = (90 + 70) * 320 + 40;
        for c in 0..3 {
            pic[i * 3 + c] = 255.0;
        }
        assert_eq!(suggest_opacity(&pic, BG, PANEL, TEXT, 0, 4.5, 25), 25, "one pixel is below the 95th percentile");
        // a bright band over the lower third of the first key
        for y in 90 + 56..90 + 85 {
            for x in 12..150 {
                for c in 0..3 {
                    pic[(y * 320 + x) * 3 + c] = 255.0;
                }
            }
        }
        assert!(suggest_opacity(&pic, BG, PANEL, TEXT, 0, 4.5, 25) > 25);
    }

    #[test]
    fn a_picture_of_the_wrong_size_gives_a_solid_tile() {
        assert_eq!(suggest_opacity(&[0.0; 10], BG, PANEL, TEXT, 30, 4.5, 25), 100);
    }
}

#[cfg(test)]
mod v2_tests_opacity {
    use super::*;

    const BASE: &str = r##"{"schema":"l99-skin-pack-v2","name":"Clear","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8","tile":{"shape":"rounded","corner":12,"border":2,"opacity":55}}"##;

    #[test]
    fn opacity_is_read_checked_and_defaults_to_solid() {
        assert_eq!(parse_skin_pack(BASE).expect("valid").tile.expect("a tile style").opacity, 55);
        let none = BASE.replace(",\"opacity\":55", "");
        assert_eq!(parse_skin_pack(&none).expect("valid").tile.expect("a tile style").opacity, 100);
        assert_eq!(TileStyle::default().opacity, 100);
        for ok in [10, 11, 99, 100] {
            let text = BASE.replace("\"opacity\":55", &format!("\"opacity\":{}", ok));
            assert_eq!(parse_skin_pack(&text).expect("valid").tile.expect("a tile style").opacity, ok);
        }
        for bad in ["9", "0", "101", "-5", "55.5", "\"55\"", "true", "null"] {
            let text = BASE.replace("\"opacity\":55", &format!("\"opacity\":{}", bad));
            let p = parse_skin_pack(&text).expect_err("refused");
            assert!(p.iter().any(|x| x.contains("tile.opacity must be a whole number from 10 to 100")), "{}: {:?}", bad, p);
        }
    }

    #[test]
    fn a_version_1_file_may_not_carry_a_tile_at_all_and_the_known_fields_name_opacity() {
        let v1 = BASE.replace("l99-skin-pack-v2", "l99-skin-pack-v1");
        let p = parse_skin_pack(&v1).expect_err("refused");
        assert!(p.iter().any(|x| x.contains("unknown field 'tile'")), "{:?}", p);
        let typo = BASE.replace("\"opacity\":55", "\"opacty\":55");
        let p = parse_skin_pack(&typo).expect_err("refused");
        assert!(p.iter().any(|x| x.contains("known fields") && x.contains("opacity")), "{:?}", p);
    }
}


#[cfg(test)]
mod v2_tests_r6 {
    use super::*;

    const HEAD: &str = r##"{"schema":"l99-skin-pack-v2","name":"Head","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8""##;

    fn with(extra: &str) -> String {
        format!("{}{}}}", HEAD, extra)
    }

    #[test]
    fn title_is_read_and_is_optional() {
        let sk = parse_skin_pack(&with(r##","title":"#ffd24a""##)).expect("valid");
        assert_eq!(sk.title, Some([255.0, 210.0, 74.0]));
        assert!(parse_skin_pack(&with("")).expect("valid").title.is_none());
        for s in all().iter() {
            assert!(s.title.is_none(), "{}", s.name);
            assert_eq!(s.status_opacity, 100, "{}", s.name);
        }
    }

    #[test]
    fn title_must_be_a_readable_colour_and_a_version_1_file_may_not_carry_it() {
        for bad in ["\"red\"", "\"#12\"", "12", "null", "\"#gggggg\""] {
            let p = parse_skin_pack(&with(&format!(",\"title\":{}", bad))).expect_err("refused");
            assert!(p.iter().any(|x| x.contains("title must be a colour like #1a2b3c")), "{}: {:?}", bad, p);
        }
        let p = parse_skin_pack(&with(r##","title":"#0c1016""##)).expect_err("refused");
        assert!(p.iter().any(|x| x.starts_with("title: contrast")), "{:?}", p);
        let v1 = with(r##","title":"#ffd24a""##).replace("l99-skin-pack-v2", "l99-skin-pack-v1");
        let p = parse_skin_pack(&v1).expect_err("refused");
        assert!(p.iter().any(|x| x.contains("unknown field 'title'")), "{:?}", p);
    }

    #[test]
    fn status_opacity_is_read_checked_and_defaults_to_solid() {
        assert_eq!(parse_skin_pack(&with(",\"status_opacity\":55")).expect("valid").status_opacity, 55);
        assert_eq!(parse_skin_pack(&with("")).expect("valid").status_opacity, 100);
        for ok in [10, 11, 99, 100] {
            assert_eq!(parse_skin_pack(&with(&format!(",\"status_opacity\":{}", ok))).expect("valid").status_opacity, ok);
        }
        for bad in ["9", "0", "101", "-5", "55.5", "\"55\"", "true", "null"] {
            let p = parse_skin_pack(&with(&format!(",\"status_opacity\":{}", bad))).expect_err("refused");
            assert!(p.iter().any(|x| x.contains("status_opacity must be a whole number from 10 to 100")), "{}: {:?}", bad, p);
        }
        let v1 = with(",\"status_opacity\":55").replace("l99-skin-pack-v2", "l99-skin-pack-v1");
        let p = parse_skin_pack(&v1).expect_err("refused");
        assert!(p.iter().any(|x| x.contains("unknown field 'status_opacity'")), "{:?}", p);
    }
}

// ---------------------------------------------------------------------------------------------------- Page 19 layout (R4 preview)
static DP_STORE: std::sync::Mutex<Vec<&'static DataPageLayout>> = std::sync::Mutex::new(Vec::new());

/// A parsed layout is kept for the life of the program; the same layout is stored once (a skin is read again every time the list is refreshed).
fn dp_intern(l: DataPageLayout) -> &'static DataPageLayout {
    let mut store = DP_STORE.lock().unwrap_or_else(|e| e.into_inner());
    for s in store.iter() {
        if **s == l {
            return *s;
        }
    }
    let leaked: &'static DataPageLayout = Box::leak(Box::new(l));
    store.push(leaked);
    leaked
}

/// Safe area of the Real-Time Data readouts: below the header, inside the side margins.
pub const DATA_SAFE: (i32, i32, i32, i32) = (8, 86, 312, 472);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataItem { Time, Weekday, Date, Temp, Humidity, Cpu, Gpu }

pub const DATA_ITEM_NAMES: [&str; 7] = ["time", "weekday", "date", "temp", "humidity", "cpu", "gpu"];

impl DataItem {
    pub fn from_name(s: &str) -> Option<DataItem> {
        match s {
            "time" => Some(DataItem::Time),
            "weekday" => Some(DataItem::Weekday),
            "date" => Some(DataItem::Date),
            "temp" => Some(DataItem::Temp),
            "humidity" => Some(DataItem::Humidity),
            "cpu" => Some(DataItem::Cpu),
            "gpu" => Some(DataItem::Gpu),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        DATA_ITEM_NAMES[self as usize]
    }
    /// (smallest size, largest size, characters of the longest sample text)
    fn limits(self) -> (i64, i64, usize) {
        match self {
            DataItem::Time => (28, 48, 8),
            DataItem::Weekday => (14, 32, 3),
            DataItem::Date => (14, 32, 10),
            DataItem::Temp => (14, 32, 4),
            DataItem::Humidity => (14, 32, 3),
            DataItem::Cpu | DataItem::Gpu => (18, 40, 4),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataAlign { Left, Center, Right }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataColor { Accent, Secondary, Rim, Text, Sub, Title }

fn data_color(s: &str) -> Option<DataColor> {
    match s {
        "accent" => Some(DataColor::Accent),
        "secondary" => Some(DataColor::Secondary),
        "rim" => Some(DataColor::Rim),
        "text" => Some(DataColor::Text),
        "sub" => Some(DataColor::Sub),
        "title" => Some(DataColor::Title),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataBox { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }

impl DataBox {
    pub fn overlaps(&self, o: &DataBox, gap: i32) -> bool {
        self.x < o.x + o.w + gap && o.x < self.x + self.w + gap && self.y < o.y + o.h + gap && o.y < self.y + self.h + gap
    }
    pub fn holds(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    fn in_safe(&self) -> bool {
        let (x0, y0, x1, y1) = DATA_SAFE;
        self.x >= x0 && self.y >= y0 && self.x + self.w <= x1 && self.y + self.h <= y1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataReadout { pub item: DataItem, pub r: DataBox, pub size: i32, pub align: DataAlign, pub label: bool, pub color: DataColor }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeterKind { Bar, Arc, Segments }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataMeter { pub kind: MeterKind, pub r: DataBox }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataBacking { pub r: DataBox, pub alpha: i32, pub frame: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecorKind { Line, Rect, Bracket, Ticks }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataDecor { pub kind: DecorKind, pub x1: i32, pub y1: i32, pub x2: i32, pub y2: i32, pub color: DataColor, pub alpha: i32, pub width: i32, pub count: i32 }

#[derive(Clone, Debug, PartialEq)]
pub struct DataPageLayout {
    pub items: Vec<DataReadout>,
    pub cpu: DataMeter,
    pub gpu: DataMeter,
    pub backing: Vec<DataBacking>,
    pub decor: Vec<DataDecor>,
}

impl DataPageLayout {
    pub fn item(&self, it: DataItem) -> Option<&DataReadout> {
        self.items.iter().find(|r| r.item == it)
    }
}

fn dp_keys(m: &serde_json::Map<String, Value>, known: &[&str], ctx: &str, errs: &mut Vec<String>) {
    for k in m.keys() {
        if !known.contains(&k.as_str()) {
            errs.push(format!("{}: unknown field '{}' (known fields: {})", ctx, k, known.join(", ")));
        }
    }
}

fn dp_int(m: &serde_json::Map<String, Value>, key: &str, lo: i64, hi: i64, ctx: &str, errs: &mut Vec<String>) -> Option<i32> {
    match m.get(key).and_then(Value::as_i64) {
        Some(n) if n >= lo && n <= hi => Some(n as i32),
        _ => {
            errs.push(format!("{}.{} must be a whole number from {} to {}", ctx, key, lo, hi));
            None
        }
    }
}

fn dp_box(m: &serde_json::Map<String, Value>, ctx: &str, errs: &mut Vec<String>) -> Option<DataBox> {
    let x = dp_int(m, "x", 0, 320, ctx, errs);
    let y = dp_int(m, "y", 0, 480, ctx, errs);
    let w = dp_int(m, "w", 8, 320, ctx, errs);
    let h = dp_int(m, "h", 8, 480, ctx, errs);
    let b = DataBox { x: x?, y: y?, w: w?, h: h? };
    if !b.in_safe() {
        let (x0, y0, x1, y1) = DATA_SAFE;
        errs.push(format!("{}: the box x {}..{}, y {}..{} must stay inside x {}..{} and y {}..{}", ctx, b.x, b.x + b.w, b.y, b.y + b.h, x0, x1, y0, y1));
    }
    Some(b)
}

/// Points along a segment, one per pixel.
fn dp_points(x1: i32, y1: i32, x2: i32, y2: i32) -> Vec<(i32, i32)> {
    let n = (x2 - x1).abs().max((y2 - y1).abs()).max(1);
    (0..=n).map(|i| (x1 + (x2 - x1) * i / n, y1 + (y2 - y1) * i / n)).collect()
}

/// The segments a decor shape draws (for the readout check and for the renderer).
pub fn decor_segments(d: &DataDecor) -> Vec<(i32, i32, i32, i32)> {
    let (x1, y1, x2, y2) = (d.x1.min(d.x2), d.y1.min(d.y2), d.x1.max(d.x2), d.y1.max(d.y2));
    match d.kind {
        DecorKind::Line => vec![(d.x1, d.y1, d.x2, d.y2)],
        DecorKind::Rect => vec![(x1, y1, x2, y1), (x2, y1, x2, y2), (x1, y2, x2, y2), (x1, y1, x1, y2)],
        DecorKind::Bracket => {
            let l = ((x2 - x1).min(y2 - y1) / 4).max(4);
            vec![
                (x1, y1, x1 + l, y1), (x1, y1, x1, y1 + l),
                (x2 - l, y1, x2, y1), (x2, y1, x2, y1 + l),
                (x1, y2, x1 + l, y2), (x1, y2 - l, x1, y2),
                (x2 - l, y2, x2, y2), (x2, y2 - l, x2, y2),
            ]
        }
        DecorKind::Ticks => {
            let mut v = vec![(d.x1, d.y1, d.x2, d.y2)];
            let n = d.count.max(2);
            for i in 0..n {
                let tx = d.x1 + (d.x2 - d.x1) * i / (n - 1);
                let ty = d.y1 + (d.y2 - d.y1) * i / (n - 1);
                if d.y1 == d.y2 { v.push((tx, ty - 6, tx, ty + 6)); } else { v.push((tx - 6, ty, tx + 6, ty)); }
            }
            v
        }
    }
}

/// Reads and checks a `data_page` object. Every rule is checked; all problems are returned together.
pub fn parse_data_page(v: &Value) -> Result<DataPageLayout, Vec<String>> {
    let mut errs: Vec<String> = Vec::new();
    let o = match v.as_object() {
        Some(o) => o,
        None => return Err(vec!["data_page must be an object".to_string()]),
    };
    dp_keys(o, &["items", "meters", "backing", "decor"], "data_page", &mut errs);
    // ---- items
    let mut items: Vec<DataReadout> = Vec::new();
    match o.get("items").and_then(Value::as_array) {
        None => errs.push("data_page.items must be a list of the 7 readouts".to_string()),
        Some(a) => {
            for (n, e) in a.iter().enumerate() {
                let ctx = format!("data_page.items[{}]", n);
                let m = match e.as_object() {
                    Some(m) => m,
                    None => {
                        errs.push(format!("{} must be an object", ctx));
                        continue;
                    }
                };
                dp_keys(m, &["item", "x", "y", "w", "h", "size", "align", "label", "color"], &ctx, &mut errs);
                let item = match m.get("item").and_then(Value::as_str).and_then(DataItem::from_name) {
                    Some(i) => i,
                    None => {
                        errs.push(format!("{}.item must be one of {}", ctx, DATA_ITEM_NAMES.join(", ")));
                        continue;
                    }
                };
                let ctx = format!("data_page.items {}", item.name());
                if items.iter().any(|r| r.item == item) {
                    errs.push(format!("{}: listed twice", ctx));
                    continue;
                }
                let (lo, hi, chars) = item.limits();
                let _ = chars;
                // size is kept for older answers; the keyboard draws fixed glyphs, so it only has to be in range.
                let size = if m.contains_key("size") { dp_int(m, "size", lo, hi, &ctx, &mut errs) } else { Some(lo as i32) };
                let align = match m.get("align").map(|a| a.as_str()) {
                    None | Some(Some("left")) => Some(DataAlign::Left),
                    Some(Some("center")) => Some(DataAlign::Center),
                    Some(Some("right")) => Some(DataAlign::Right),
                    _ => {
                        errs.push(format!("{}.align must be left, center or right", ctx));
                        None
                    }
                };
                let label = match m.get("label") {
                    None => false,
                    Some(Value::Bool(b)) => *b,
                    _ => {
                        errs.push(format!("{}.label must be true or false", ctx));
                        false
                    }
                };
                let color = match m.get("color").map(|c| c.as_str().and_then(data_color)) {
                    None => Some(DataColor::Text),
                    Some(Some(c)) => Some(c),
                    Some(None) => {
                        errs.push(format!("{}.color must be text, sub, accent, secondary, rim or title", ctx));
                        None
                    }
                };
                let r = dp_box(m, &ctx, &mut errs);
                if let (Some(size), Some(align), Some(color), Some(r)) = (size, align, color, r) {
                    items.push(DataReadout { item, r, size, align, label, color });
                }
            }
            for name in DATA_ITEM_NAMES.iter() {
                let it = DataItem::from_name(name).unwrap();
                if !a.iter().any(|e| e.get("item").and_then(Value::as_str) == Some(*name)) {
                    errs.push(format!("data_page.items: {} is missing", it.name()));
                }
            }
        }
    }
    for i in 0..items.len() {
        for j in (i + 1)..items.len() {
            if items[i].r.overlaps(&items[j].r, 4) {
                let (a, b) = (items[i].r, items[j].r);
                let gx = (b.x - (a.x + a.w)).max(a.x - (b.x + b.w));
                let gy = (b.y - (a.y + a.h)).max(a.y - (b.y + b.h));
                errs.push(format!("data_page.items {} and {} overlap or are closer than 4 px: {} box ({},{})-({},{}), {} box ({},{})-({},{}); the gap is {} px across and {} px down (a negative number is an overlap); move one box so that one of the two gaps is at least 4 px",
                    items[i].item.name(), items[j].item.name(), items[i].item.name(), a.x, a.y, a.x + a.w, a.y + a.h, items[j].item.name(), b.x, b.y, b.x + b.w, b.y + b.h, gx, gy));
            }
        }
    }
    // ---- meters
    let mut meters: Vec<Option<DataMeter>> = vec![None, None];
    match o.get("meters").and_then(Value::as_object) {
        None => errs.push("data_page.meters must be an object with cpu and gpu".to_string()),
        Some(mo) => {
            dp_keys(mo, &["cpu", "gpu"], "data_page.meters", &mut errs);
            for (k, key) in ["cpu", "gpu"].iter().enumerate() {
                let ctx = format!("data_page.meters.{}", key);
                let m = match mo.get(*key).and_then(Value::as_object) {
                    Some(m) => m,
                    None => {
                        errs.push(format!("{} is missing", ctx));
                        continue;
                    }
                };
                dp_keys(m, &["kind", "x", "y", "w", "h"], &ctx, &mut errs);
                let kind = match m.get("kind").and_then(Value::as_str) {
                    Some("bar") => Some(MeterKind::Bar),
                    Some("arc") => Some(MeterKind::Arc),
                    Some("segments") => Some(MeterKind::Segments),
                    _ => {
                        errs.push(format!("{}.kind must be bar, arc or segments", ctx));
                        None
                    }
                };
                let r = dp_box(m, &ctx, &mut errs);
                if let (Some(kind), Some(r)) = (kind, r) {
                    match kind {
                        MeterKind::Arc => {
                            if r.w.min(r.h) < 48 { errs.push(format!("{}: an arc needs w and h of 48 or more", ctx)); }
                        }
                        _ => {
                            if r.w < 40 || r.h < 4 || r.h > 24 { errs.push(format!("{}: a bar needs w 40 or more and h 4 to 24", ctx)); }
                        }
                    }
                    let own = if k == 0 { DataItem::Cpu } else { DataItem::Gpu };
                    for it in items.iter() {
                        if it.item == own {
                            if !r.overlaps(&it.r, 12) {
                                errs.push(format!("{}: the meter box ({},{})-({},{}) must be inside or within 12 px of the {} readout box ({},{})-({},{})", ctx, r.x, r.y, r.x + r.w, r.y + r.h, own.name(), it.r.x, it.r.y, it.r.x + it.r.w, it.r.y + it.r.h));
                            }
                        } else if r.overlaps(&it.r, 2) {
                            errs.push(format!("{}: the meter box ({},{})-({},{}) overlaps the {} readout box ({},{})-({},{}); keep it at least 2 px away", ctx, r.x, r.y, r.x + r.w, r.y + r.h, it.item.name(), it.r.x, it.r.y, it.r.x + it.r.w, it.r.y + it.r.h));
                        }
                    }
                    meters[k] = Some(DataMeter { kind, r });
                }
            }
        }
    }
    // ---- backing
    let mut backing: Vec<DataBacking> = Vec::new();
    if let Some(bv) = o.get("backing") {
        match bv.as_array() {
            Some(a) if a.len() <= 8 => {
                for (n, e) in a.iter().enumerate() {
                    let ctx = format!("data_page.backing[{}]", n);
                    let m = match e.as_object() {
                        Some(m) => m,
                        None => {
                            errs.push(format!("{} must be an object", ctx));
                            continue;
                        }
                    };
                    dp_keys(m, &["x", "y", "w", "h", "alpha", "frame"], &ctx, &mut errs);
                    let alpha = dp_int(m, "alpha", 20, 90, &ctx, &mut errs);
                    let frame = m.get("frame").and_then(Value::as_bool).unwrap_or(false);
                    if let (Some(r), Some(alpha)) = (dp_box(m, &ctx, &mut errs), alpha) {
                        let (x0, y0, x1, y1) = DATA_SAFE;
                        if r.w * r.h * 10 > (x1 - x0) * (y1 - y0) * 4 {
                            errs.push(format!("{}: too large: {} x {} covers {} percent of the page area (at most 40 percent; no full plates)", ctx, r.w, r.h, r.w * r.h * 100 / ((x1 - x0) * (y1 - y0))));
                        }
                        if !items.iter().any(|it| r.overlaps(&it.r, 0)) {
                            errs.push(format!("{}: the backing box ({},{})-({},{}) must sit behind at least one readout box", ctx, r.x, r.y, r.x + r.w, r.y + r.h));
                        }
                        backing.push(DataBacking { r, alpha, frame });
                    }
                }
            }
            _ => errs.push("data_page.backing must be a list of at most 8 areas".to_string()),
        }
    }
    // ---- decor
    let mut decor: Vec<DataDecor> = Vec::new();
    if let Some(dv) = o.get("decor") {
        match dv.as_array() {
            Some(a) if a.len() <= 40 => {
                for (n, e) in a.iter().enumerate() {
                    let ctx = format!("data_page.decor[{}]", n);
                    let m = match e.as_object() {
                        Some(m) => m,
                        None => {
                            errs.push(format!("{} must be an object", ctx));
                            continue;
                        }
                    };
                    dp_keys(m, &["kind", "x1", "y1", "x2", "y2", "color", "alpha", "width", "count"], &ctx, &mut errs);
                    let kind = match m.get("kind").and_then(Value::as_str) {
                        Some("line") => Some(DecorKind::Line),
                        Some("rect") => Some(DecorKind::Rect),
                        Some("bracket") => Some(DecorKind::Bracket),
                        Some("ticks") => Some(DecorKind::Ticks),
                        _ => {
                            errs.push(format!("{}.kind must be line, rect, bracket or ticks", ctx));
                            None
                        }
                    };
                    let x1 = dp_int(m, "x1", 0, 320, &ctx, &mut errs);
                    let y1 = dp_int(m, "y1", 82, 480, &ctx, &mut errs);
                    let x2 = dp_int(m, "x2", 0, 320, &ctx, &mut errs);
                    let y2 = dp_int(m, "y2", 82, 480, &ctx, &mut errs);
                    let color = match m.get("color").map(|c| c.as_str().and_then(data_color)) {
                        None => Some(DataColor::Accent),
                        Some(Some(c)) => Some(c),
                        Some(None) => {
                            errs.push(format!("{}.color must be text, sub, accent, secondary, rim or title", ctx));
                            None
                        }
                    };
                    let alpha = if m.contains_key("alpha") { dp_int(m, "alpha", 10, 100, &ctx, &mut errs) } else { Some(100) };
                    let width = if m.contains_key("width") { dp_int(m, "width", 1, 4, &ctx, &mut errs) } else { Some(1) };
                    let count = if m.contains_key("count") { dp_int(m, "count", 2, 24, &ctx, &mut errs) } else { Some(8) };
                    if let (Some(kind), Some(x1), Some(y1), Some(x2), Some(y2), Some(color), Some(alpha), Some(width), Some(count)) = (kind, x1, y1, x2, y2, color, alpha, width, count) {
                        if kind == DecorKind::Ticks && x1 != x2 && y1 != y2 {
                            errs.push(format!("{}: ticks must run horizontally or vertically", ctx));
                            continue;
                        }
                        let d = DataDecor { kind, x1, y1, x2, y2, color, alpha, width, count };
                        let pad = (width + 1) / 2;
                        let mut hits: Vec<(DataItem, (i32, i32, i32, i32), (i32, i32))> = Vec::new();
                        for (sa, sb, sc, se) in decor_segments(&d) {
                            for (px, py) in dp_points(sa, sb, sc, se) {
                                for it in items.iter() {
                                    if hits.iter().any(|h| h.0 == it.item) {
                                        continue;
                                    }
                                    let r = DataBox { x: it.r.x - pad, y: it.r.y - pad, w: it.r.w + 2 * pad, h: it.r.h + 2 * pad };
                                    if r.holds(px, py) {
                                        hits.push((it.item, (sa, sb, sc, se), (px, py)));
                                    }
                                }
                            }
                        }
                        let kname = match kind {
                            DecorKind::Line => "line",
                            DecorKind::Rect => "rect",
                            DecorKind::Bracket => "bracket",
                            DecorKind::Ticks => "ticks",
                        };
                        let arm = ((x2 - x1).abs().min((y2 - y1).abs()) / 4).max(4);
                        for (item, seg, pt) in hits.iter() {
                            let r = items.iter().find(|x| x.item == *item).map(|x| x.r).unwrap_or(DataBox { x: 0, y: 0, w: 0, h: 0 });
                            let extra = if kind == DecorKind::Bracket {
                                format!("; a bracket has an arm of {} px (a quarter of its shorter side, at least 4) along both edges of every corner, so a bracket must lie outside every readout box or be at least {} px bigger than the readouts it surrounds on every side", arm, pad + 4)
                            } else {
                                String::new()
                            };
                            errs.push(format!("{}: the {} draws a line ({},{})->({},{}) that crosses the {} readout box ({},{})-({},{}) at ({},{}) (decor must not touch text; keep every decor line at least {} px away from a readout box){}",
                                ctx, kname, seg.0, seg.1, seg.2, seg.3, item.name(), r.x, r.y, r.x + r.w, r.y + r.h, pt.0, pt.1, pad + 1, extra));
                        }
                        decor.push(d);
                    }
                }
            }
            _ => errs.push("data_page.decor must be a list of at most 40 shapes".to_string()),
        }
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    let lay = match (meters[0], meters[1]) {
        (Some(cpu), Some(gpu)) => DataPageLayout { items, cpu, gpu, backing, decor },
        _ => return Err(vec!["data_page.meters is incomplete".to_string()]),
    };
    device_placements(&lay)?;
    Ok(lay)
}

// ---------------------------------------------------------------------------------------------------- Page 19 device placement (R6)
/// Drawn size (w, h) of each live readout in the CN 1.0.1.4 screen image (icon table measured in run 58):
/// time HH:MM:SS 6 x 21 + 2 x 19, weekday one 70 px word, date YYYY/MM/DD 10 x 11, temp 2 x 10, humidity 3 x 10, cpu and gpu 3 x 14.
pub fn device_glyph(it: DataItem) -> (i32, i32) {
    match it {
        DataItem::Time => (164, 32),
        DataItem::Weekday => (70, 22),
        DataItem::Date => (110, 18),
        DataItem::Temp => (20, 13),
        DataItem::Humidity => (30, 13),
        DataItem::Cpu | DataItem::Gpu => (42, 20),
    }
}

/// The unit drawn into the page art after a number, its font size and the width kept for it.
pub fn device_unit(it: DataItem) -> (&'static str, f32, i32) {
    match it {
        DataItem::Temp => ("\u{b0}C", 15.0, 22),
        DataItem::Humidity => ("%", 15.0, 16),
        DataItem::Cpu | DataItem::Gpu => ("%", 20.0, 22),
        _ => ("", 0.0, 0),
    }
}

/// Stock live bar sprites: track 314 is 45 x 8, the fill sits 2 px inside it.
pub const DEVICE_BAR: (i32, i32) = (45, 8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DevicePlacement {
    pub item: DataItem,
    /// top-left of the glyph run
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// what the display record stores: top-left for the clocks, the right edge for the numbers
    pub record_x: i32,
    pub record_y: i32,
    /// where the unit art starts (0 when the item has none)
    pub unit_x: i32,
}

pub fn device_placements(l: &DataPageLayout) -> Result<Vec<DevicePlacement>, Vec<String>> {
    let mut out = Vec::new();
    let mut errs = Vec::new();
    for it in l.items.iter() {
        let (gw, gh) = device_glyph(it.item);
        let (unit, _, uw) = device_unit(it.item);
        let total = gw + if unit.is_empty() { 0 } else { 2 + uw };
        let top = it.r.y + if it.label { 12 } else { 0 };
        let avail_h = it.r.y + it.r.h - top;
        if total + 4 > it.r.w || gh > avail_h {
            errs.push(format!("data_page.items {}: the keyboard draws it {} x {}{}; the box is {} x {} and needs at least w {} and h {}",
                it.item.name(), total, gh, if unit.is_empty() { "" } else { " with its unit" }, it.r.w, it.r.h, total + 4, gh + if it.label { 12 } else { 0 }));
            continue;
        }
        let x = match it.align {
            DataAlign::Left => it.r.x + 2,
            DataAlign::Center => it.r.x + (it.r.w - total) / 2,
            DataAlign::Right => it.r.x + it.r.w - 2 - total,
        };
        let y = top + (avail_h - gh) / 2;
        let digits = matches!(it.item, DataItem::Temp | DataItem::Humidity | DataItem::Cpu | DataItem::Gpu);
        out.push(DevicePlacement {
            item: it.item, x, y, w: gw, h: gh,
            record_x: if digits { x + gw } else { x },
            record_y: y,
            unit_x: if unit.is_empty() { 0 } else { x + gw + 2 },
        });
    }
    if errs.is_empty() { Ok(out) } else { Err(errs) }
}

/// Where the live bar of a meter goes on the keyboard (bar and segments only; arc is preview only).
pub fn device_bar(m: &DataMeter) -> Result<(i32, i32), String> {
    match m.kind {
        MeterKind::Arc => Err("arc has no live equivalent on the keyboard; use bar or segments".to_string()),
        _ => {
            if m.r.w < DEVICE_BAR.0 || m.r.h < DEVICE_BAR.1 {
                Err(format!("the live bar is {} x {}; the meter box is {} x {}", DEVICE_BAR.0, DEVICE_BAR.1, m.r.w, m.r.h))
            } else {
                Ok((m.r.x, m.r.y + (m.r.h - DEVICE_BAR.1) / 2))
            }
        }
    }
}

#[cfg(test)]
mod data_page_r4_tests {
    use super::*;

    pub fn sample_split() -> Value {
        serde_json::json!({
            "items": [
                {"item":"time","x":16,"y":96,"w":176,"h":56,"size":40},
                {"item":"weekday","x":224,"y":96,"w":80,"h":26,"size":20,"align":"right","color":"accent"},
                {"item":"date","x":196,"y":128,"w":114,"h":24,"size":16,"align":"right","color":"sub"},
                {"item":"temp","x":16,"y":176,"w":96,"h":44,"size":24,"label":true},
                {"item":"humidity","x":16,"y":228,"w":96,"h":44,"size":24,"label":true},
                {"item":"cpu","x":40,"y":350,"w":84,"h":44,"size":28,"align":"center","label":true},
                {"item":"gpu","x":196,"y":350,"w":84,"h":44,"size":28,"align":"center","label":true}
            ],
            "meters": {"cpu":{"kind":"segments","x":22,"y":400,"w":120,"h":10},"gpu":{"kind":"segments","x":178,"y":400,"w":120,"h":10}},
            "backing": [{"x":10,"y":92,"w":300,"h":66,"alpha":55},{"x":10,"y":172,"w":108,"h":104,"alpha":60,"frame":true}],
            "decor": [
                {"kind":"bracket","x1":10,"y1":92,"x2":312,"y2":158},
                {"kind":"line","x1":124,"y1":276,"x2":304,"y2":196,"width":2,"alpha":70},
                {"kind":"ticks","x1":16,"y1":300,"x2":304,"y2":300,"count":16,"color":"sub","alpha":80},
                {"kind":"line","x1":160,"y1":310,"x2":160,"y2":460,"color":"sub","alpha":50},
                {"kind":"line","x1":8,"y1":464,"x2":312,"y2":464,"color":"rim","alpha":60}
            ]
        })
    }

    pub fn sample_center() -> Value {
        serde_json::json!({
            "items": [
                {"item":"weekday","x":40,"y":110,"w":240,"h":28,"size":18,"align":"center","color":"accent"},
                {"item":"time","x":40,"y":150,"w":240,"h":64,"size":48,"align":"center"},
                {"item":"date","x":40,"y":222,"w":240,"h":26,"size":16,"align":"center","color":"sub"},
                {"item":"cpu","x":16,"y":300,"w":72,"h":48,"size":24,"label":true},
                {"item":"gpu","x":16,"y":364,"w":72,"h":48,"size":24,"label":true},
                {"item":"temp","x":16,"y":424,"w":120,"h":40,"size":18,"label":true},
                {"item":"humidity","x":184,"y":424,"w":120,"h":40,"size":18,"label":true,"align":"right"}
            ],
            "meters": {"cpu":{"kind":"bar","x":96,"y":322,"w":208,"h":12},"gpu":{"kind":"segments","x":96,"y":386,"w":208,"h":12}},
            "backing": [{"x":32,"y":104,"w":256,"h":150,"alpha":40}],
            "decor": [
                {"kind":"rect","x1":28,"y1":100,"x2":292,"y2":256,"color":"sub","alpha":50},
                {"kind":"ticks","x1":16,"y1":284,"x2":304,"y2":284,"count":20,"alpha":80},
                {"kind":"line","x1":8,"y1":418,"x2":312,"y2":418,"color":"rim","alpha":60}
            ]
        })
    }

    #[test]
    fn the_answer_of_the_owner_is_refused_for_the_bracket_only_and_the_message_says_where() {
        let v = serde_json::json!({
            "items": [
                {"item":"time","x":16,"y":94,"w":196,"h":46,"align":"left","label":true,"color":"title"},
                {"item":"weekday","x":220,"y":94,"w":88,"h":34,"align":"right","label":true,"color":"accent"},
                {"item":"date","x":194,"y":144,"w":118,"h":30,"align":"right","label":true,"color":"sub"},
                {"item":"cpu","x":16,"y":312,"w":76,"h":36,"align":"left","label":true,"color":"accent"},
                {"item":"gpu","x":16,"y":360,"w":76,"h":36,"align":"left","label":true,"color":"secondary"},
                {"item":"temp","x":16,"y":416,"w":124,"h":38,"align":"left","label":true,"color":"text"},
                {"item":"humidity","x":156,"y":416,"w":152,"h":38,"align":"right","label":true,"color":"rim"}
            ],
            "meters": {"cpu":{"kind":"segments","x":100,"y":324,"w":208,"h":14},"gpu":{"kind":"bar","x":100,"y":372,"w":208,"h":14}},
            "backing": [{"x":12,"y":90,"w":300,"h":88,"alpha":45,"frame":true},{"x":12,"y":308,"w":220,"h":150,"alpha":40,"frame":false}],
            "decor": [
                {"kind":"line","x1":16,"y1":186,"x2":304,"y2":186,"color":"rim","alpha":45,"width":1},
                {"kind":"ticks","x1":16,"y1":298,"x2":304,"y2":298,"color":"sub","alpha":65,"width":1,"count":18},
                {"kind":"bracket","x1":12,"y1":90,"x2":312,"y2":178,"color":"accent","alpha":55,"width":2}
            ]
        });
        let e = parse_data_page(&v).unwrap_err();
        assert_eq!(e.len(), 1, "{:?}", e);
        let m = &e[0];
        assert!(m.starts_with("data_page.decor[2]: the bracket draws a line (312,156)->(312,178)"), "{}", m);
        assert!(m.contains("crosses the date readout box (194,144)-(312,174) at (312,156)"), "{}", m);
        assert!(m.contains("an arm of 22 px"), "{}", m);
        assert!(m.contains("at least 2 px away"), "{}", m);
    }

    #[test]
    fn the_same_answer_with_the_date_moved_four_pixels_is_accepted() {
        let mut v = serde_json::json!({
            "items": [
                {"item":"time","x":16,"y":94,"w":196,"h":46,"align":"left","label":true,"color":"title"},
                {"item":"weekday","x":220,"y":94,"w":88,"h":34,"align":"right","label":true,"color":"accent"},
                {"item":"date","x":194,"y":144,"w":118,"h":30,"align":"right","label":true,"color":"sub"},
                {"item":"cpu","x":16,"y":312,"w":76,"h":36,"align":"left","label":true,"color":"accent"},
                {"item":"gpu","x":16,"y":360,"w":76,"h":36,"align":"left","label":true,"color":"secondary"},
                {"item":"temp","x":16,"y":416,"w":124,"h":38,"align":"left","label":true,"color":"text"},
                {"item":"humidity","x":156,"y":416,"w":152,"h":38,"align":"right","label":true,"color":"rim"}
            ],
            "meters": {"cpu":{"kind":"segments","x":100,"y":324,"w":208,"h":14},"gpu":{"kind":"bar","x":100,"y":372,"w":208,"h":14}},
            "backing": [{"x":12,"y":90,"w":300,"h":88,"alpha":45,"frame":true},{"x":12,"y":308,"w":220,"h":150,"alpha":40,"frame":false}],
            "decor": [
                {"kind":"line","x1":16,"y1":186,"x2":304,"y2":186,"color":"rim","alpha":45,"width":1},
                {"kind":"ticks","x1":16,"y1":298,"x2":304,"y2":298,"color":"sub","alpha":65,"width":1,"count":18},
                {"kind":"bracket","x1":12,"y1":90,"x2":312,"y2":178,"color":"accent","alpha":55,"width":2}
            ]
        });
        v["items"][2]["x"] = serde_json::json!(190);
        assert!(parse_data_page(&v).is_ok(), "{:?}", parse_data_page(&v).err());
        let mut w = v.clone();
        w["decor"][2]["x2"] = serde_json::json!(314);
        assert!(parse_data_page(&w).is_ok());
    }

    #[test]
    fn the_messages_of_the_other_rules_carry_the_boxes_and_the_gaps() {
        let mut v = sample_center();
        v["items"][2]["y"] = serde_json::json!(200);
        let e = parse_data_page(&v).unwrap_err();
        assert!(e.iter().any(|x| x.contains("time box (40,150)-(280,214), date box (40,200)-(280,226)") && x.contains("the gap is") && x.contains("a negative number is an overlap")), "{:?}", e);
        let mut v = sample_center();
        v["backing"][0] = serde_json::json!({"x":8,"y":86,"w":304,"h":386,"alpha":50});
        assert!(parse_data_page(&v).unwrap_err().iter().any(|x| x.contains("covers 100 percent of the page area")));
        let mut v = sample_center();
        v["items"][1]["w"] = serde_json::json!(160);
        assert!(parse_data_page(&v).unwrap_err().iter().any(|x| x.contains("the box is 160 x 64 and needs at least w 168")));
        let mut v = sample_center();
        v["meters"]["cpu"]["y"] = serde_json::json!(140);
        assert!(parse_data_page(&v).unwrap_err().iter().any(|x| x.contains("the meter box (96,140)-(304,152)")));
    }

    #[test]
    fn the_same_layout_is_kept_once() {
        let a = parse_data_page(&sample_center()).unwrap();
        let p1 = dp_intern(a.clone());
        let p2 = dp_intern(a);
        assert!(std::ptr::eq(p1, p2));
    }

    #[test]
    fn two_different_samples_are_valid() {
        let a = parse_data_page(&sample_split()).unwrap();
        let b = parse_data_page(&sample_center()).unwrap();
        assert_ne!(a.item(DataItem::Time).unwrap().r, b.item(DataItem::Time).unwrap().r);
        assert_eq!(a.items.len(), 7);
    }

    #[test]
    fn device_placement_matches_the_stock_record_rules() {
        let l = parse_data_page(&sample_center()).unwrap();
        let p = device_placements(&l).unwrap();
        let t = p.iter().find(|x| x.item == DataItem::Time).unwrap();
        assert_eq!((t.x, t.record_x, t.w), (78, 78, 164));
        let c = p.iter().find(|x| x.item == DataItem::Cpu).unwrap();
        assert_eq!((c.x, c.record_x, c.unit_x), (18, 60, 62));
        assert_eq!(device_bar(&l.cpu).unwrap(), (96, 324));
        let a = parse_data_page(&sample_split()).unwrap();
        assert!(device_bar(&a.gpu).is_ok());
        let mut arc = a.cpu;
        arc.kind = MeterKind::Arc;
        assert!(device_bar(&arc).is_err());
    }

    #[test]
    fn overlapping_readouts_are_rejected() {
        let mut v = sample_center();
        v["items"][2]["y"] = serde_json::json!(200);
        let e = parse_data_page(&v).unwrap_err();
        assert!(e.iter().any(|x| x.contains("overlap")), "{:?}", e);
    }

    #[test]
    fn decor_through_text_is_rejected() {
        let mut v = sample_center();
        v["decor"][0] = serde_json::json!({"kind":"line","x1":8,"y1":180,"x2":312,"y2":180});
        let e = parse_data_page(&v).unwrap_err();
        assert!(e.iter().any(|x| x.contains("crosses the time")), "{:?}", e);
    }

    #[test]
    fn missing_items_small_time_and_full_plates_are_rejected() {
        let mut v = sample_center();
        v["items"].as_array_mut().unwrap().pop();
        assert!(parse_data_page(&v).unwrap_err().iter().any(|x| x.contains("humidity is missing")));
        let mut v = sample_center();
        v["items"][1]["w"] = serde_json::json!(160);
        assert!(parse_data_page(&v).unwrap_err().iter().any(|x| x.contains("the keyboard draws it 164 x 32")));
        let mut v = sample_center();
        v["backing"][0] = serde_json::json!({"x":8,"y":86,"w":304,"h":386,"alpha":50});
        assert!(parse_data_page(&v).unwrap_err().iter().any(|x| x.contains("too large")));
        let mut v = sample_center();
        v["widget_id"] = serde_json::json!(5);
        assert!(parse_data_page(&v).is_err());
    }
}

// ---------------------------------------------------------------------------------------------------- Page 19 style (R9D)
/// The fixed 2 x 2 arrangement of the Real-Time Data page in the Designer preview (x, y, w, h): TEMP and HUMIDITY boxes side by side,
/// above the CPU and GPU cells (124 x 124, their centres are the centres of the stock rings, 84,354 and 236,354).
pub const DS_ENV_TEMP: (i32, i32, i32, i32) = (22, 208, 124, 76);
pub const DS_ENV_HUM: (i32, i32, i32, i32) = (174, 208, 124, 76);
pub const DS_RING_CPU: (i32, i32, i32, i32) = (22, 292, 124, 124);
pub const DS_RING_GPU: (i32, i32, i32, i32) = (174, 292, 124, 124);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DsColour {
    Rim,
    Accent,
    Secondary,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingFrame {
    Off,
    Circle,
    Panel,
}

/// The look of the clock box and of the TEMP and HUMIDITY boxes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DsBoxes {
    pub shape: TileShape,
    pub corner: u8,
    pub border: u8,
    pub opacity: u8,
    pub glow: bool,
    pub edge: DsColour,
}

/// The look of the CPU and GPU rings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DsRings {
    pub thickness: u8,
    pub ticks: u8,
    pub tick_len: u8,
    pub track: u8,
    pub lit: DsColour,
    pub frame: RingFrame,
    pub frame_opacity: u8,
    pub glow: bool,
    pub number: DsColour,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataStyle {
    pub boxes: DsBoxes,
    pub rings: DsRings,
    pub bars: DsBars,
}

static DS_STORE: std::sync::Mutex<Vec<&'static DataStyle>> = std::sync::Mutex::new(Vec::new());

/// A parsed style is kept for the life of the program; the same style is stored once (the skin list is read again and again).
fn ds_intern(s: DataStyle) -> &'static DataStyle {
    let mut store = DS_STORE.lock().unwrap_or_else(|e| e.into_inner());
    for x in store.iter() {
        if **x == s {
            return *x;
        }
    }
    let leaked: &'static DataStyle = Box::leak(Box::new(s));
    store.push(leaked);
    leaked
}

fn ds_pick(m: &serde_json::Map<String, Value>, key: &str, names: &[&str], def: usize, ctx: &str, errs: &mut Vec<String>) -> usize {
    match m.get(key) {
        None => def,
        Some(v) => match v.as_str().and_then(|s| names.iter().position(|n| *n == s)) {
            Some(i) => i,
            None => {
                errs.push(format!("{}.{} must be one of {} (it is {})", ctx, key, names.join(", "), v));
                def
            }
        },
    }
}

fn ds_num(m: &serde_json::Map<String, Value>, key: &str, lo: i64, hi: i64, def: i64, ctx: &str, errs: &mut Vec<String>) -> u8 {
    match m.get(key) {
        None => def as u8,
        Some(v) => match v.as_i64() {
            Some(n) if n >= lo && n <= hi => n as u8,
            _ => {
                errs.push(format!("{}.{} must be a whole number from {} to {} (it is {})", ctx, key, lo, hi, v));
                def as u8
            }
        },
    }
}

/// Reads and checks a `data_style` object: only the look of the boxes and the rings; no position, no size, no list of items.
/// Every field is optional (a plain default); every value is checked and every problem is returned together with the value that was given.
pub fn parse_data_style(v: &Value) -> Result<DataStyle, Vec<String>> {
    let mut errs: Vec<String> = Vec::new();
    let o = match v.as_object() {
        Some(o) => o,
        None => return Err(vec!["data_style must be an object with boxes and rings".to_string()]),
    };
    dp_keys(o, &["boxes", "rings", "bars"], "data_style", &mut errs);
    let mut boxes = DsBoxes { shape: TileShape::Rounded, corner: 12, border: 2, opacity: 100, glow: false, edge: DsColour::Rim };
    let mut rings = DsRings { thickness: 8, ticks: 0, tick_len: 4, track: 30, lit: DsColour::Accent, frame: RingFrame::Off, frame_opacity: 40, glow: false, number: DsColour::Text };
    match o.get("boxes") {
        None => errs.push("data_style.boxes is missing".to_string()),
        Some(b) => match b.as_object() {
            None => errs.push("data_style.boxes must be an object".to_string()),
            Some(m) => {
                let ctx = "data_style.boxes";
                dp_keys(m, &["shape", "corner", "border", "opacity", "glow", "edge"], ctx, &mut errs);
                let i = ds_pick(m, "shape", &["square", "rounded", "chamfer"], 1, ctx, &mut errs);
                boxes.shape = [TileShape::Square, TileShape::Rounded, TileShape::Chamfer][i];
                boxes.corner = ds_num(m, "corner", 0, 16, 12, ctx, &mut errs);
                boxes.border = ds_num(m, "border", 1, 4, 2, ctx, &mut errs);
                boxes.opacity = ds_num(m, "opacity", 10, 100, 100, ctx, &mut errs);
                boxes.glow = ds_pick(m, "glow", &["none", "glow"], 0, ctx, &mut errs) == 1;
                let e = ds_pick(m, "edge", &["rim", "accent", "secondary", "text"], 0, ctx, &mut errs);
                boxes.edge = [DsColour::Rim, DsColour::Accent, DsColour::Secondary, DsColour::Text][e];
            }
        },
    }
    match o.get("rings") {
        None => errs.push("data_style.rings is missing".to_string()),
        Some(r) => match r.as_object() {
            None => errs.push("data_style.rings must be an object".to_string()),
            Some(m) => {
                let ctx = "data_style.rings";
                dp_keys(m, &["thickness", "ticks", "tick_len", "track", "lit", "frame", "frame_opacity", "glow", "number"], ctx, &mut errs);
                rings.thickness = ds_num(m, "thickness", 4, 14, 8, ctx, &mut errs);
                rings.ticks = ds_num(m, "ticks", 0, 24, 0, ctx, &mut errs);
                rings.tick_len = ds_num(m, "tick_len", 2, 8, 4, ctx, &mut errs);
                rings.track = ds_num(m, "track", 10, 100, 30, ctx, &mut errs);
                let l = ds_pick(m, "lit", &["accent", "secondary", "rim", "text"], 0, ctx, &mut errs);
                rings.lit = [DsColour::Accent, DsColour::Secondary, DsColour::Rim, DsColour::Text][l];
                let f = ds_pick(m, "frame", &["none", "circle", "box"], 0, ctx, &mut errs);
                rings.frame = [RingFrame::Off, RingFrame::Circle, RingFrame::Panel][f];
                rings.frame_opacity = ds_num(m, "frame_opacity", 10, 100, 40, ctx, &mut errs);
                rings.glow = ds_pick(m, "glow", &["none", "glow"], 0, ctx, &mut errs) == 1;
                let n = ds_pick(m, "number", &["text", "accent", "secondary"], 0, ctx, &mut errs);
                rings.number = [DsColour::Text, DsColour::Accent, DsColour::Secondary][n];
            }
        },
    }
    let mut bars = DsBars { style: DsBarStyle::Solid, count: 12, gap: 2, height: 8, cap: DsBarCap::None, frame: DsBarFrame::None, track: 30, lit: DsColour::Accent };
    if let Some(bv) = o.get("bars") {
        match bv.as_object() {
            None => errs.push("data_style.bars must be an object".to_string()),
            Some(m) => {
                let ctx = "data_style.bars";
                dp_keys(m, &["style", "count", "gap", "height", "cap", "frame", "track", "lit"], ctx, &mut errs);
                let st = ds_pick(m, "style", &["solid", "segments", "slanted", "chamfer", "ticks"], 0, ctx, &mut errs);
                bars.style = [DsBarStyle::Solid, DsBarStyle::Segments, DsBarStyle::Slanted, DsBarStyle::Chamfer, DsBarStyle::Ticks][st];
                bars.count = ds_num(m, "count", 4, 40, 12, ctx, &mut errs);
                bars.gap = ds_num(m, "gap", 1, 4, 2, ctx, &mut errs);
                bars.height = ds_num(m, "height", 4, 12, 8, ctx, &mut errs);
                let cp = ds_pick(m, "cap", &["none", "arrow", "notch"], 0, ctx, &mut errs);
                bars.cap = [DsBarCap::None, DsBarCap::Arrow, DsBarCap::Notch][cp];
                let fr = ds_pick(m, "frame", &["none", "lines", "brackets"], 0, ctx, &mut errs);
                bars.frame = [DsBarFrame::None, DsBarFrame::Lines, DsBarFrame::Brackets][fr];
                bars.track = ds_num(m, "track", 10, 100, 30, ctx, &mut errs);
                let li = ds_pick(m, "lit", &["accent", "secondary", "rim", "text"], 0, ctx, &mut errs);
                bars.lit = [DsColour::Accent, DsColour::Secondary, DsColour::Rim, DsColour::Text][li];
            }
        }
    }
    if errs.is_empty() {
        if let Err(e) = ds_bar_layout(&bars) {
            errs.push(format!("data_style.bars: {}", e));
        }
    }
    if errs.is_empty() {
        Ok(DataStyle { boxes, rings, bars })
    } else {
        Err(errs)
    }
}

/// Outer radius of a ring inside its 124 px cell: 54, less the room that the scale marks need (their length and 3 px of air).
pub fn ds_ring_outer_radius(ticks: u8, tick_len: u8) -> i32 {
    54 - if ticks > 0 { tick_len as i32 + 3 } else { 0 }
}

/// The scale marks around a ring of outer radius `r` and centre (cx, cy): `ticks` short lines across the 270 degree sweep (135 to 405 degrees, clockwise from east, y down).
pub fn ds_tick_segments(cx: f64, cy: f64, r: i32, ticks: u8, len: u8) -> Vec<(i32, i32, i32, i32)> {
    let mut v: Vec<(i32, i32, i32, i32)> = Vec::new();
    let n = ticks as i32;
    for i in 0..n {
        let deg = if n == 1 { 270.0 } else { 135.0 + 270.0 * (i as f64) / ((n - 1) as f64) };
        let a = deg.to_radians();
        let (c, s) = (a.cos(), a.sin());
        let r0 = r as f64 + 3.0;
        let r1 = r0 + len as f64;
        v.push(((cx + r0 * c).round() as i32, (cy + r0 * s).round() as i32, (cx + r1 * c).round() as i32, (cy + r1 * s).round() as i32));
    }
    v
}

#[cfg(test)]
mod data_style_tests {
    use super::*;

    const HEAD: &str = r##"{"schema":"l99-skin-pack-v2","name":"Style","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8""##;
    const EXAMPLE: &str = r##","data_style":{"boxes":{"shape":"chamfer","corner":8,"border":2,"opacity":70,"glow":"none","edge":"accent"},"rings":{"thickness":8,"ticks":12,"tick_len":4,"track":30,"lit":"accent","frame":"circle","frame_opacity":40,"glow":"glow","number":"text"}}}"##;

    #[test]
    fn the_example_of_the_prompt_is_accepted_and_kept_once() {
        let t = format!("{}{}", HEAD, EXAMPLE);
        let a = parse_skin_pack(&t).expect("accepted");
        let s = a.data_style.expect("a style");
        assert_eq!(s.boxes.shape, TileShape::Chamfer);
        assert_eq!(s.boxes.corner, 8);
        assert_eq!(s.boxes.opacity, 70);
        assert_eq!(s.rings.ticks, 12);
        assert_eq!(s.rings.frame, RingFrame::Circle);
        assert!(s.rings.glow);
        let b = parse_skin_pack(&t).expect("accepted").data_style.expect("a style");
        assert!(std::ptr::eq(s, b), "the same style must be kept once");
    }

    #[test]
    fn missing_fields_get_plain_defaults() {
        let s = parse_data_style(&serde_json::json!({"boxes": {}, "rings": {}})).unwrap();
        assert_eq!(s.boxes.shape, TileShape::Rounded);
        assert_eq!(s.boxes.opacity, 100);
        assert_eq!(s.rings.thickness, 8);
        assert_eq!(s.rings.ticks, 0);
        assert_eq!(s.rings.frame, RingFrame::Off);
    }

    #[test]
    fn positions_unknown_values_and_out_of_range_numbers_are_refused_with_the_value() {
        let e = parse_data_style(&serde_json::json!({"boxes": {}, "rings": {}, "items": []})).unwrap_err();
        assert!(e.iter().any(|x| x.contains("unknown field 'items'")), "{:?}", e);
        let e = parse_data_style(&serde_json::json!({"boxes": {"x": 5}, "rings": {}})).unwrap_err();
        assert!(e.iter().any(|x| x.contains("data_style.boxes: unknown field 'x'")), "{:?}", e);
        let e = parse_data_style(&serde_json::json!({"rings": {}})).unwrap_err();
        assert!(e.iter().any(|x| x.contains("data_style.boxes is missing")), "{:?}", e);
        let e = parse_data_style(&serde_json::json!({"boxes": {"shape": "circle"}, "rings": {}})).unwrap_err();
        assert!(e.iter().any(|x| x.contains("data_style.boxes.shape must be one of square, rounded, chamfer (it is \"circle\")")), "{:?}", e);
        let e = parse_data_style(&serde_json::json!({"boxes": {}, "rings": {"thickness": 20, "ticks": 2.5}})).unwrap_err();
        assert!(e.iter().any(|x| x.contains("data_style.rings.thickness must be a whole number from 4 to 14 (it is 20)")), "{:?}", e);
        assert!(e.iter().any(|x| x.contains("data_style.rings.ticks must be a whole number from 0 to 24 (it is 2.5)")), "{:?}", e);
        assert!(parse_data_style(&serde_json::json!("plain")).is_err());
    }

    #[test]
    fn ring_geometry_leaves_room_for_the_ticks() {
        assert_eq!(ds_ring_outer_radius(0, 4), 54);
        assert_eq!(ds_ring_outer_radius(12, 4), 47);
        assert_eq!(ds_ring_outer_radius(24, 8), 43);
        let segs = ds_tick_segments(62.0, 62.0, 47, 18, 4);
        assert_eq!(segs.len(), 18);
        for (x1, y1, x2, y2) in segs.iter() {
            for v in [*x1, *y1, *x2, *y2] {
                assert!(v >= 0 && v <= 124, "{:?}", segs);
            }
        }
        assert_eq!(ds_tick_segments(62.0, 62.0, 47, 1, 4)[0], (62, 12, 62, 8));
        assert!(ds_tick_segments(62.0, 62.0, 47, 0, 4).is_empty());
    }

    #[test]
    fn a_style_cannot_be_combined_with_data_page_and_a_version_1_file_may_not_carry_it() {
        let t = format!("{}{}", HEAD, EXAMPLE.replace("}}}", "}},\"data_page\":{}}"));
        let p = parse_skin_pack(&t).expect_err("refused");
        assert!(p.iter().any(|x| x.contains("cannot be used together")), "{:?}", p);
        let v1 = format!("{}{}", HEAD, EXAMPLE).replace("l99-skin-pack-v2", "l99-skin-pack-v1");
        let p = parse_skin_pack(&v1).expect_err("refused");
        assert!(p.iter().any(|x| x.contains("unknown field 'data_style'")), "{:?}", p);
        for s in all().iter() {
            assert!(s.data_style.is_none(), "{}", s.name);
        }
    }
}

// ---------------------------------------------------------------------------------------------------- Page 19 bars (R9E)
/// The live bar under the value of TEMP and HUMIDITY in the 2 x 2 arrangement: always 100 px wide (the end cap and the lean of slanted blocks are inside
/// that width), 12 px from the left edge of its box, and its bottom 10 px above the bottom edge of the box.
pub const DS_BAR_W: i32 = 100;
pub const DS_BAR_X: i32 = 12;

pub fn ds_bar_top(box_y: i32, box_h: i32, height: i32) -> i32 {
    box_y + box_h - 10 - height
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DsBarStyle {
    Solid,
    Segments,
    Slanted,
    Chamfer,
    Ticks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DsBarCap {
    None,
    Arrow,
    Notch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DsBarFrame {
    None,
    Lines,
    Brackets,
}

/// The look of the TEMP and HUMIDITY bars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DsBars {
    pub style: DsBarStyle,
    pub count: u8,
    pub gap: u8,
    pub height: u8,
    pub cap: DsBarCap,
    pub frame: DsBarFrame,
    pub track: u8,
    pub lit: DsColour,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DsBarLayout {
    /// width that the blocks use (100 less the end cap and the lean)
    pub width: i32,
    /// how far the top of a slanted block leans to the right (0 for the other styles)
    pub slant: i32,
    /// (x offset, width) of every block or mark; a solid bar is one cell
    pub cells: Vec<(i32, i32)>,
}

pub fn ds_bar_layout(b: &DsBars) -> Result<DsBarLayout, String> {
    let cap = match b.cap {
        DsBarCap::None => 0,
        DsBarCap::Arrow => 10,
        DsBarCap::Notch => 6,
    };
    let slant = if b.style == DsBarStyle::Slanted { ((b.height as i32) / 3).max(2).min(4) } else { 0 };
    let width = DS_BAR_W - cap - slant;
    let n = b.count as i32;
    let g = b.gap as i32;
    let cells: Vec<(i32, i32)> = match b.style {
        DsBarStyle::Solid => vec![(0, width)],
        DsBarStyle::Ticks => {
            if (width - 2) / (n - 1) < 3 {
                return Err(format!("the bar has room for at most {} marks (they must be 3 px apart at least); count is {}", (width - 2) / 3 + 1, n));
            }
            (0..n).map(|i| (i * (width - 2) / (n - 1), 2)).collect()
        }
        _ => {
            let cw = (width - g * (n - 1)) / n;
            if cw < 3 {
                return Err(format!("the bar has room for at most {} blocks with a gap of {} px (each block must be 3 px wide at least); count is {}", (width + g) / (3 + g), g, n));
            }
            (0..n).map(|i| (i * (cw + g), cw)).collect()
        }
    };
    Ok(DsBarLayout { width, slant, cells })
}

/// How much of the bar is lit at `pct` percent: the width in px for a solid bar, the number of blocks or marks for the others.
pub fn ds_bar_fill(l: &DsBarLayout, style: DsBarStyle, pct: i32) -> i32 {
    let p = pct.max(0).min(100);
    if style == DsBarStyle::Solid {
        l.width * p / 100
    } else {
        (p * l.cells.len() as i32 + 50) / 100
    }
}

#[cfg(test)]
mod data_bars_tests {
    use super::*;

    fn bars(style: DsBarStyle, count: u8, gap: u8, height: u8, cap: DsBarCap) -> DsBars {
        DsBars { style, count, gap, height, cap, frame: DsBarFrame::None, track: 30, lit: DsColour::Accent }
    }

    #[test]
    fn a_missing_bars_object_is_a_plain_solid_bar_and_a_given_one_is_read() {
        let s = parse_data_style(&serde_json::json!({"boxes": {}, "rings": {}})).unwrap();
        assert_eq!(s.bars, bars(DsBarStyle::Solid, 12, 2, 8, DsBarCap::None));
        let v = serde_json::json!({"boxes": {}, "rings": {}, "bars": {"style": "slanted", "count": 10, "gap": 3, "height": 10, "cap": "arrow", "frame": "brackets", "track": 50, "lit": "secondary"}});
        let s = parse_data_style(&v).unwrap();
        assert_eq!(s.bars.style, DsBarStyle::Slanted);
        assert_eq!((s.bars.count, s.bars.gap, s.bars.height, s.bars.track), (10, 3, 10, 50));
        assert_eq!((s.bars.cap, s.bars.frame, s.bars.lit), (DsBarCap::Arrow, DsBarFrame::Brackets, DsColour::Secondary));
    }

    #[test]
    fn bar_values_are_checked_and_a_refusal_names_the_value() {
        let e = parse_data_style(&serde_json::json!({"boxes": {}, "rings": {}, "bars": {"style": "wave", "count": 3, "x": 4}})).unwrap_err();
        assert!(e.iter().any(|x| x.contains("data_style.bars.style must be one of solid, segments, slanted, chamfer, ticks (it is \"wave\")")), "{:?}", e);
        assert!(e.iter().any(|x| x.contains("data_style.bars.count must be a whole number from 4 to 40 (it is 3)")), "{:?}", e);
        assert!(e.iter().any(|x| x.contains("data_style.bars: unknown field 'x'")), "{:?}", e);
        let e = parse_data_style(&serde_json::json!({"boxes": {}, "rings": {}, "bars": "plain"})).unwrap_err();
        assert!(e.iter().any(|x| x.contains("data_style.bars must be an object")), "{:?}", e);
    }

    #[test]
    fn the_blocks_must_fit_the_width_of_the_bar() {
        let e = parse_data_style(&serde_json::json!({"boxes": {}, "rings": {}, "bars": {"style": "segments", "count": 24, "gap": 4}})).unwrap_err();
        assert!(e.iter().any(|x| x.contains("data_style.bars: the bar has room for at most 14 blocks with a gap of 4 px") && x.contains("count is 24")), "{:?}", e);
        let e = parse_data_style(&serde_json::json!({"boxes": {}, "rings": {}, "bars": {"style": "ticks", "count": 40}})).unwrap_err();
        assert!(e.iter().any(|x| x.contains("at most 33 marks") && x.contains("count is 40")), "{:?}", e);
        assert!(parse_data_style(&serde_json::json!({"boxes": {}, "rings": {}, "bars": {"style": "ticks", "count": 33}})).is_ok());
    }

    #[test]
    fn the_layout_of_the_cells() {
        let l = ds_bar_layout(&bars(DsBarStyle::Solid, 12, 2, 8, DsBarCap::None)).unwrap();
        assert_eq!((l.width, l.slant, l.cells.clone()), (100, 0, vec![(0, 100)]));
        let l = ds_bar_layout(&bars(DsBarStyle::Segments, 12, 2, 8, DsBarCap::None)).unwrap();
        assert_eq!((l.cells[0], l.cells[11]), ((0, 6), (88, 6)));
        let l = ds_bar_layout(&bars(DsBarStyle::Chamfer, 12, 2, 10, DsBarCap::Arrow)).unwrap();
        assert_eq!((l.width, l.cells[0].1), (90, 5));
        let l = ds_bar_layout(&bars(DsBarStyle::Slanted, 10, 2, 8, DsBarCap::None)).unwrap();
        assert_eq!((l.width, l.slant), (98, 2));
        let last = *l.cells.last().unwrap();
        assert!(last.0 + last.1 + l.slant <= DS_BAR_W);
        let l = ds_bar_layout(&bars(DsBarStyle::Ticks, 20, 2, 8, DsBarCap::Notch)).unwrap();
        assert_eq!((l.width, l.cells[0], l.cells[19]), (94, (0, 2), (92, 2)));
        assert_eq!(ds_bar_top(208, 76, 8), 266);
    }

    #[test]
    fn the_fill_follows_the_percentage() {
        let solid = ds_bar_layout(&bars(DsBarStyle::Solid, 12, 2, 8, DsBarCap::None)).unwrap();
        assert_eq!((ds_bar_fill(&solid, DsBarStyle::Solid, 0), ds_bar_fill(&solid, DsBarStyle::Solid, 37), ds_bar_fill(&solid, DsBarStyle::Solid, 100)), (0, 37, 100));
        let seg = ds_bar_layout(&bars(DsBarStyle::Segments, 12, 2, 8, DsBarCap::None)).unwrap();
        assert_eq!((ds_bar_fill(&seg, DsBarStyle::Segments, 0), ds_bar_fill(&seg, DsBarStyle::Segments, 4), ds_bar_fill(&seg, DsBarStyle::Segments, 50), ds_bar_fill(&seg, DsBarStyle::Segments, 100)), (0, 0, 6, 12));
        assert_eq!(ds_bar_fill(&seg, DsBarStyle::Segments, 250), 12);
        assert_eq!(ds_bar_fill(&seg, DsBarStyle::Segments, -5), 0);
    }
}
