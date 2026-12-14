//! Skins. A skin is a drawing mode plus eight colours (see docs/RUST_STAGE0_SPEC.md, Skin Pack).
//!
//! The five built-in skins are taken from the `STYLES` table of the current renderer (lego_skin_page_preview.py).

/// RGB colour, each channel 0..255 as f32.
pub type Rgb = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinMode {
    Flat,
    Neon,
    Gaming3D,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SkinParams {
    pub name: &'static str,
    pub mode: SkinMode,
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
    /// muted text, status badges
    pub sub: Rgb,
}

/// The five built-in skins, in the order of the current Skins tab.
pub fn all() -> Vec<SkinParams> {
    vec![
        SkinParams {
            name: "Factory",
            mode: SkinMode::Flat,
            bg: [10.0, 20.0, 34.0],
            panel: [19.0, 35.0, 58.0],
            rim: [89.0, 168.0, 255.0],
            accent: [89.0, 168.0, 255.0],
            secondary: [159.0, 208.0, 255.0],
            text: [255.0, 255.0, 255.0],
            sub: [159.0, 179.0, 200.0],
        },
        SkinParams {
            name: "Night Circuit",
            mode: SkinMode::Neon,
            bg: [5.0, 6.0, 12.0],
            panel: [13.0, 18.0, 32.0],
            rim: [45.0, 226.0, 230.0],
            accent: [45.0, 226.0, 230.0],
            secondary: [255.0, 60.0, 142.0],
            text: [233.0, 251.0, 255.0],
            sub: [127.0, 155.0, 176.0],
        },
        SkinParams {
            name: "Preset 2",
            mode: SkinMode::Neon,
            bg: [18.0, 12.0, 6.0],
            panel: [33.0, 23.0, 12.0],
            rim: [255.0, 179.0, 71.0],
            accent: [255.0, 179.0, 71.0],
            secondary: [255.0, 94.0, 58.0],
            text: [255.0, 246.0, 232.0],
            sub: [184.0, 156.0, 122.0],
        },
        SkinParams {
            name: "Preset 3",
            mode: SkinMode::Neon,
            bg: [6.0, 18.0, 12.0],
            panel: [12.0, 33.0, 23.0],
            rim: [57.0, 255.0, 136.0],
            accent: [57.0, 255.0, 136.0],
            secondary: [0.0, 179.0, 255.0],
            text: [234.0, 255.0, 242.0],
            sub: [127.0, 179.0, 154.0],
        },
        SkinParams {
            name: "Gaming 3D",
            mode: SkinMode::Gaming3D,
            bg: [7.0, 11.0, 20.0],
            panel: [20.0, 28.0, 43.0],
            rim: [36.0, 231.0, 243.0],
            accent: [36.0, 231.0, 243.0],
            secondary: [233.0, 72.0, 166.0],
            text: [245.0, 251.0, 255.0],
            sub: [143.0, 166.0, 189.0],
        },
    ]
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase().replace('_', " ").replace('-', " ")
}

/// Look a skin up by name (case and separator insensitive).
pub fn by_name(name: &str) -> Option<SkinParams> {
    let want = norm(name);
    for s in all() {
        if norm(s.name) == want {
            return Some(s);
        }
    }
    None
}

pub fn night_circuit() -> SkinParams {
    by_name("Night Circuit").expect("built-in skin")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_skins_in_order() {
        let names: Vec<&str> = all().iter().map(|s| s.name).collect();
        assert_eq!(names, vec!["Factory", "Night Circuit", "Preset 2", "Preset 3", "Gaming 3D"]);
    }

    #[test]
    fn preset_three_colours_match_the_style_table() {
        let s = by_name("preset_3").expect("known skin");
        assert_eq!(s.mode, SkinMode::Neon);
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
}
