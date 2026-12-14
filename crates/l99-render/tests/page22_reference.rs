//! Compares the Rust render with the Designer's own render of the same page (Preset 3, glass off, the layout of the
//! maintainer's PC). Text and the custom-image tile differ because of the font and the missing asset, so the checks
//! look at what does not depend on them: the tile frames, the icons of tiles without labels or letters, and status bar pixels.
//! The tests skip (and say so) when no font folder is available.

use l99_core::skin::by_name;
use l99_render::canvas::Canvas;
use l99_render::compare::metrics;
use l99_render::fonts::{test_font_dir, Fonts};
use l99_render::page22::{render_page22, sample_page22_4x4, RenderOptions};
use std::path::Path;

fn setup() -> Option<(Canvas, Canvas, l99_core::layout::PageSpec)> {
    let dir = match test_font_dir() {
        Some(d) => d,
        None => {
            eprintln!("SKIP: no font folder (set L99_FONT_DIR or put Inter*.ttf in assets/fonts)");
            return None;
        }
    };
    let fonts = match Fonts::load_dir(&dir) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("SKIP: {}", e);
            return None;
        }
    };
    let rp = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("tests").join("vectors").join("page22_plugin_preset3_glass_off.png");
    if !rp.is_file() {
        eprintln!("SKIP: reference image missing: {}", rp.display());
        return None;
    }
    let reference = Canvas::read_png(&rp).expect("reference png");
    let mut spec = sample_page22_4x4();
    spec.bricks[0].icon = "asset:13f3cad1105d6db37d0bb85db94f63c0a3e81ddb9ae99f5469a8149440d04136.png".to_string();
    let sk = by_name("Preset 3").unwrap();
    let mut ro = RenderOptions::new(false);
    ro.status_values = false;
    let (cv, rep) = render_page22(&spec, &fonts, &sk, &ro);
    assert_eq!(rep.tiles, 16);
    eprintln!("text engine: {}", fonts.engine());
    Some((reference, cv, spec))
}

#[test]
fn tile_frames_equal_the_designer_render() {
    let (reference, cv, spec) = match setup() {
        Some(t) => t,
        None => return,
    };
    let m = metrics(&reference, &cv, &spec);
    eprintln!("whole={:.3} body={:.3} frame={:.3} header={:.3} status={:.3}", m.whole, m.body, m.frame, m.header, m.status);
    assert!(m.frame <= 0.35, "frame difference {:.3}", m.frame);
}

#[test]
fn icons_of_plain_tiles_equal_the_designer_render() {
    let (reference, cv, _spec) = match setup() {
        Some(t) => t,
        None => return,
    };
    // tiles without a label and without a letter in the icon: positions 2, 3 and 7 to 15
    let plain: [usize; 11] = [2, 3, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let mut worst = 0.0f64;
    for p in plain.iter() {
        let (r, c) = (p / 4, p % 4);
        let (x1, y1) = (3 + 80 * c, 83 + 100 * r);
        let mut sum = 0.0f64;
        for y in y1..y1 + 94 {
            for x in x1..x1 + 74 {
                let a = reference.get_u8(x, y);
                let b = cv.get_u8(x, y);
                sum += ((a[0] as i32 - b[0] as i32).abs() + (a[1] as i32 - b[1] as i32).abs() + (a[2] as i32 - b[2] as i32).abs()) as f64 / 3.0;
            }
        }
        let mean = sum / (94.0 * 74.0);
        if mean > worst {
            worst = mean;
        }
        assert!(mean <= 0.6, "tile at position {} differs by {:.3}", p, mean);
    }
    eprintln!("worst plain tile difference {:.3}", worst);
}

#[test]
fn status_bar_pixels_that_do_not_depend_on_text() {
    let (reference, cv, _spec) = match setup() {
        Some(t) => t,
        None => return,
    };
    // (x, y, colour) read from the Designer render: the glow under the status bar line
    let samples: [(usize, usize, [i32; 3]); 14] = [(235, 18, [6, 18, 12]), (235, 19, [6, 18, 12]), (235, 20, [6, 18, 12]), (235, 21, [6, 19, 12]), (235, 22, [7, 25, 16]), (235, 23, [11, 42, 24]), (235, 24, [15, 62, 35]), (235, 25, [57, 255, 136]), (235, 26, [15, 62, 35]), (235, 27, [11, 42, 24]), (235, 28, [7, 25, 16]), (235, 29, [6, 19, 12]), (235, 30, [6, 18, 12]), (235, 31, [6, 18, 12])];
    for (x, y, c) in samples.iter() {
        let g = cv.get_u8(*x, *y);
        for k in 0..3 {
            assert!((g[k] as i32 - c[k]).abs() <= 2, "pixel {},{}: got {:?} expected {:?}", x, y, g, c);
        }
    }
    // the status bar line itself
    let line: [(usize, usize, [i32; 3]); 5] = [(3, 25, [57, 255, 136]), (100, 25, [57, 255, 136]), (160, 25, [57, 255, 136]), (230, 25, [57, 255, 136]), (300, 25, [57, 255, 136])];
    for (x, y, c) in line.iter() {
        let g = cv.get_u8(*x, *y);
        let r = reference.get_u8(*x, *y);
        for k in 0..3 {
            assert!((g[k] as i32 - c[k]).abs() <= 2, "line pixel {},{}: got {:?} expected {:?}", x, y, g, c);
            assert!((r[k] as i32 - c[k]).abs() <= 2);
        }
    }
}
