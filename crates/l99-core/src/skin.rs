//! Skin parameters. A skin is a drawing mode plus seven colours (see docs/RUST_STAGE0_SPEC.md, Skin Pack).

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
    pub name: String,
    pub mode: SkinMode,
    /// page background below the header
    pub bg: Rgb,
    /// header strip background (rows 0..80, where the firmware draws the status bar)
    pub plate: Rgb,
    /// tile body
    pub panel: Rgb,
    /// rim and icons
    pub accent: Rgb,
    /// header back label, header code and underline
    pub secondary: Rgb,
    /// labels and header title
    pub text: Rgb,
}

fn c(r: u8, g: u8, b: u8) -> Rgb {
    [r as f32, g as f32, b as f32]
}

/// Night Circuit.
/// ESTIMATED from one reference render (pixel samples of the Page 22 preview made by the current Python renderer),
/// NOT read from the Python STYLES table. Replace with the table values once they are read.
pub fn night_circuit() -> SkinParams {
    SkinParams {
        name: "Night Circuit".to_string(),
        mode: SkinMode::Neon,
        bg: c(5, 6, 12),
        plate: c(0, 4, 8),
        panel: c(13, 18, 32),
        accent: c(45, 226, 230),
        secondary: c(255, 60, 139),
        text: c(233, 251, 255),
    }
}

/// Look a skin up by name. Stage 1 only knows Night Circuit.
pub fn by_name(name: &str) -> Option<SkinParams> {
    let n = name.trim().to_lowercase();
    if n == "night circuit" || n == "night_circuit" || n == "nightcircuit" {
        Some(night_circuit())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn night_circuit_is_known() {
        let s = by_name("Night Circuit").expect("known skin");
        assert_eq!(s.accent, [45.0, 226.0, 230.0]);
        assert!(by_name("Preset 3").is_none());
    }
}
