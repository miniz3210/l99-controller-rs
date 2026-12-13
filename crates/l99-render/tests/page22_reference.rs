//! Compares the Rust render of the built-in sample with two reference renders made by the current Python renderer
//! (Night Circuit, glass off and glass on). The frame metric ignores the content area of each tile, so it does not depend on fonts or icons.
//! The tests skip (and say so) when no font folder or no reference image is available.

use l99_core::skin::night_circuit;
use l99_render::canvas::Canvas;
use l99_render::compare::metrics;
use l99_render::fonts::{test_font_dir, Fonts};
use l99_render::page22::{render_page22, sample_page22_4x4, RenderOptions};
use std::path::Path;

fn check(glass: bool, reference_name: &str, max_frame: f32) {
    let dir = match test_font_dir() {
        Some(d) => d,
        None => {
            eprintln!("SKIP: no font folder (set L99_FONT_DIR or put Inter*.ttf in assets/fonts)");
            return;
        }
    };
    let fonts = match Fonts::load_dir(&dir) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("SKIP: {}", e);
            return;
        }
    };
    let rp = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("tests").join("vectors").join(reference_name);
    if !rp.is_file() {
        eprintln!("SKIP: reference image missing: {}", rp.display());
        return;
    }
    let reference = Canvas::read_png(&rp).expect("reference png");
    let spec = sample_page22_4x4();
    let (cv, rep) = render_page22(&spec, &fonts, &night_circuit(), &RenderOptions { glass, assets_dir: None });
    assert_eq!(rep.tiles, 16);
    let m = metrics(&reference, &cv, &spec);
    eprintln!("glass={} whole={:.2} body={:.2} frame={:.2} header={:.2}", glass, m.whole, m.body, m.frame, m.header);
    assert!(m.frame <= max_frame, "frame difference {:.2} is above {:.2}", m.frame, max_frame);
}

#[test]
fn glass_off_matches_the_reference_frames() {
    check(false, "page22_ref_glass_off.png", 2.5);
}

#[test]
fn glass_on_is_close_to_the_reference_frames() {
    check(true, "page22_ref_glass_on.png", 13.0);
}
