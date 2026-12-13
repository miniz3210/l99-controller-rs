//! l99-render: draws the screen preview pages from a layout and a skin, with no Python and no system fonts.
//!
//! Stage 1 of docs/RUST_STAGE0_SPEC.md: the Page 22 (OpenDeck) preview. The screen is 320 x 480 pixels.

pub mod canvas;
pub mod compare;
pub mod draw;
pub mod fonts;
pub mod glyphs;
pub mod page22;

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
