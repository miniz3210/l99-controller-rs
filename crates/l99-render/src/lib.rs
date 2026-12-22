//! l99-render: draws the screen preview pages from a layout and a skin, with no Python and no system fonts.
//!
//! Stage 1: the Page 22 (OpenDeck) preview. Stage 2: Home, Play, Numpad and Real-Time Data (sample values).
//! The drawing primitives, tile tables, panels with their glow, icon instructions and the glass overlay reproduce the current renderer
//! pixel for pixel; only text and the Gaming 3D skin differ (see docs/STAGE1.md and docs/STAGE2.md).

pub mod canvas;
pub mod compare;
pub mod fonts;
pub mod glass;
pub mod glyphfill;
pub mod icondata;
pub mod icons;
pub mod page22;
pub mod pages;
pub mod panel;
pub mod raster;
pub mod resample;
pub mod skins;
pub mod statusbar;
pub mod tiles;
pub mod vfont;

pub const SCREEN_WIDTH: u32 = 320;
pub const SCREEN_HEIGHT: u32 = 480;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_is_portrait() {
        assert!(SCREEN_HEIGHT > SCREEN_WIDTH);
    }
}
pub mod gaming3d;
pub mod tilestyle;
pub mod gaugeart;
