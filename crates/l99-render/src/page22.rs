//! Page 22 (OpenDeck) preview: header, one tile per brick, content (glyph, custom image or text), label, glass.

use crate::canvas::{decode_png, Canvas, Image};
use crate::draw::{draw_header, draw_text, icon_box, tile_base, tile_glass_and_rim, Anchor};
use crate::fonts::Fonts;
use crate::glyphs;
use l99_core::layout::{unit_rect, Brick, PageSpec, SCREEN_H, SCREEN_W};
use l99_core::skin::SkinParams;
use std::path::{Path, PathBuf};

pub struct RenderOptions {
    /// the single global Glass switch
    pub glass: bool,
    /// folder with custom icon images (`asset:<file>` in a brick's icon)
    pub assets_dir: Option<PathBuf>,
}

#[derive(Debug, Default)]
pub struct RenderReport {
    pub tiles: usize,
    pub warnings: Vec<String>,
}

enum Icon {
    Asset(String),
    Glyph(String),
    Text(String),
    Placeholder,
}

fn resolve_icon(b: &Brick) -> Icon {
    let raw = b.icon.trim();
    if raw.to_lowercase().starts_with("asset:") {
        return Icon::Asset(raw[6..].to_string());
    }
    let mut k = raw.to_lowercase();
    let stripped = k.strip_prefix("icon_").map(|r| r.to_string());
    if let Some(rest) = stripped {
        k = rest;
    }
    if k == "icon" {
        k = String::new();
    }
    if k == "img" {
        return Icon::Placeholder;
    }
    if glyphs::is_glyph(&k) {
        return Icon::Glyph(k);
    }
    if k.is_empty() || k.chars().all(|c| c.is_ascii_digit()) || k.starts_with("big_") || k.starts_with("v_") || k.starts_with("h_") {
        return Icon::Glyph(glyphs::default_for(b.btn).to_string());
    }
    Icon::Text(raw.chars().take(2).collect())
}

/// Only plain file names of PNG images are accepted (no folders, no traversal).
fn safe_png_name(name: &str) -> bool {
    let n = name.trim();
    if n.len() < 5 || n.len() > 104 || !n.to_lowercase().ends_with(".png") {
        return false;
    }
    let stem = &n[..n.len() - 4];
    !stem.is_empty() && stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn load_asset(dir: &Path, name: &str) -> Result<Image, String> {
    if !safe_png_name(name) {
        return Err(format!("custom icon '{}' is not a plain .png file name (Stage 1 reads PNG only)", name));
    }
    let p = dir.join(name.trim());
    let meta = std::fs::metadata(&p).map_err(|e| format!("{}: {}", p.display(), e))?;
    if meta.len() > 12 * 1024 * 1024 {
        return Err(format!("{} is larger than 12 MiB", p.display()));
    }
    let bytes = std::fs::read(&p).map_err(|e| format!("{}: {}", p.display(), e))?;
    let (w, h, rgba) = decode_png(&bytes)?;
    Ok(Image::from_rgba8(w, h, &rgba))
}

pub fn render_page22(spec: &PageSpec, fonts: &Fonts, sk: &SkinParams, opts: &RenderOptions) -> (Canvas, RenderReport) {
    let mut rep = RenderReport::default();
    let mut cv = Canvas::new(SCREEN_W as usize, SCREEN_H as usize, sk.bg);
    cv.fill_rect(0, 0, SCREEN_W, 80, sk.plate);
    draw_header(&mut cv, sk, fonts, &spec.header_top, &spec.header_title, &spec.header_code);
    let rows = if spec.rows == 0 { 4 } else { spec.rows };
    for b in spec.bricks.iter() {
        let r = unit_rect(b.x, b.y, b.w, b.h, rows);
        let (tw, th) = (r.width(), r.height());
        if tw < 12 || th < 12 {
            rep.warnings.push(format!("Btn {}: tile {}x{} is too small, skipped", b.btn, tw, th));
            continue;
        }
        tile_base(&mut cv, r, sk);
        let label: String = b.label.trim().chars().take(10).collect();
        let has_label = b.label_enabled && !label.is_empty();
        let (ix, iy, s) = icon_box(tw, th, has_label);
        let (ax, ay) = (r.x1 + ix, r.y1 + iy);
        match resolve_icon(b) {
            Icon::Glyph(name) => {
                if let Some(m) = glyphs::glyph_mask(&name, s as usize, Some(&fonts.ui)) {
                    cv.blend_mask(ax, ay, &m, sk.accent);
                }
            }
            Icon::Asset(name) => {
                let loaded = match &opts.assets_dir {
                    Some(d) => load_asset(d, &name),
                    None => Err("no assets folder given".to_string()),
                };
                match loaded {
                    Ok(img) => {
                        let side = s.max(1) as usize;
                        let scale = (side as f32 / img.w as f32).min(side as f32 / img.h as f32);
                        let nw = ((img.w as f32 * scale).round() as usize).max(1);
                        let nh = ((img.h as f32 * scale).round() as usize).max(1);
                        let small = img.resized(nw, nh);
                        cv.blend_image(ax + (side as i32 - nw as i32) / 2, ay + (side as i32 - nh as i32) / 2, &small);
                    }
                    Err(e) => {
                        rep.warnings.push(format!("Btn {}: {} (drawing IMG instead)", b.btn, e));
                        draw_text(&mut cv, &fonts.ui, "IMG", r.x1 + tw / 2, ay + s / 2, 14.0, sk.accent, Anchor::Middle, true);
                    }
                }
            }
            Icon::Text(t) => {
                draw_text(&mut cv, &fonts.ui, &t, r.x1 + tw / 2, ay + s / 2, 14.0, sk.accent, Anchor::Middle, true);
            }
            Icon::Placeholder => {
                draw_text(&mut cv, &fonts.ui, "IMG", r.x1 + tw / 2, ay + s / 2, 14.0, sk.accent, Anchor::Middle, true);
            }
        }
        if has_label {
            // Stage 1 draws every label at the bottom; top and centre positions are not implemented yet
            if b.label_position != "bottom" {
                rep.warnings.push(format!("Btn {}: label position '{}' drawn at the bottom", b.btn, b.label_position));
            }
            draw_text(&mut cv, &fonts.ui, &label, r.x1 + tw / 2, r.y2 - 15, 9.0, sk.text, Anchor::Middle, false);
        }
        tile_glass_and_rim(&mut cv, r, sk, opts.glass);
        rep.tiles += 1;
    }
    (cv, rep)
}

/// The built-in sample: the 4 x 4 page that was used to calibrate the renderer (labels "Open URL" and "Edge").
pub fn sample_page22_4x4() -> PageSpec {
    let mut spec = PageSpec::new(4);
    for i in 0..16u32 {
        let (icon, label) = match i {
            0 => ("img", "Open URL"),
            1 => ("edge", "Edge"),
            _ => (glyphs::default_for(i as i32), ""),
        };
        spec.bricks.push(Brick {
            btn: i as i32,
            x: (i % 4) * 3,
            y: i / 4,
            w: 3,
            h: 1,
            icon: icon.to_string(),
            label: label.to_string(),
            label_enabled: !label.is_empty(),
            label_position: "bottom".to_string(),
        });
    }
    spec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_name_check() {
        assert!(safe_png_name("13f3cad1105d6db37d0bb85db94f63c0a3e81ddb9ae99f5469a8149440d04136.png"));
        assert!(!safe_png_name("../x.png"));
        assert!(!safe_png_name("a/b.png"));
        assert!(!safe_png_name("a.jpg"));
        assert!(!safe_png_name(".png"));
    }

    #[test]
    fn icon_names_resolve() {
        let mut b = sample_page22_4x4().bricks[2].clone();
        b.icon = "icon_gear".to_string();
        assert!(matches!(resolve_icon(&b), Icon::Glyph(ref n) if n == "gear"));
        b.icon = "asset:abc.png".to_string();
        assert!(matches!(resolve_icon(&b), Icon::Asset(ref n) if n == "abc.png"));
        b.icon = "icon_07".to_string();
        assert!(matches!(resolve_icon(&b), Icon::Glyph(_)));
        b.icon = "".to_string();
        assert!(matches!(resolve_icon(&b), Icon::Glyph(_)));
        b.icon = "Zx".to_string();
        assert!(matches!(resolve_icon(&b), Icon::Text(ref t) if t == "Zx"));
    }

    #[test]
    fn sample_has_sixteen_tiles_with_the_known_rectangles() {
        let s = sample_page22_4x4();
        assert_eq!(s.bricks.len(), 16);
        let r = unit_rect(s.bricks[5].x, s.bricks[5].y, s.bricks[5].w, s.bricks[5].h, s.rows);
        assert_eq!((r.x1, r.y1, r.x2, r.y2), (83, 183, 157, 277));
    }
}
