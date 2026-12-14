//! l99-core: pure data and geometry. No device access, no rendering, no file access.
//!
//! * `layout`: the 12-unit grid, brick rectangles and a tolerant reader for the Designer's layout JSON.
//! * `skin`: the five skins (drawing mode plus colours) used by the renderer.

pub mod layout;
pub mod skin;

/// Number of hidden horizontal units per row in the Home and Page 22 layouts.
pub const COLS: u32 = 12;

/// Width in percent of one unit, for canvases that position bricks by percentage.
pub fn unit_percent() -> f64 {
    100.0 / COLS as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_units_fill_the_row() {
        assert!((unit_percent() * COLS as f64 - 100.0).abs() < 1e-9);
    }
}
