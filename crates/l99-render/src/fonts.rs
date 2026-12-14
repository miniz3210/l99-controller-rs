//! Fonts and text runs.
//!
//! The UI font is Inter and the monospace font is JetBrains Mono (both SIL OFL 1.1, see assets/fonts).
//! With the `vfont` feature, regular (wght 400) and bold (wght 700) are taken from the variable font itself.
//! Without it the font's default weight is rasterised with fontdue and bold is emulated by thickening each stroke.

use crate::canvas::Mask;
use fontdue::{Font, FontSettings};
use std::path::{Path, PathBuf};

/// Position of the text baseline relative to the middle of the line, in em. 0.414 is the value of the font that the
/// current renderer uses (ascent 1.079, descent 0.251: (1.079 - 0.251) / 2).
pub const BASELINE_K: f32 = 0.414;
/// Ascent of that font in em; the icon letters are placed by the top of the text line.
pub const ASCENT_K: f32 = 1.079;

pub struct Fonts {
    ui: Font,
    mono: Option<Font>,
    pub ui_path: PathBuf,
    pub mono_path: Option<PathBuf>,
    vf: Option<crate::vfont::VarFonts>,
}

fn load_font(bytes: &[u8], path: &Path) -> Result<Font, String> {
    Font::from_bytes(bytes.to_vec(), FontSettings::default()).map_err(|e| format!("{}: {}", path.display(), e))
}

fn find_font(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut names: Vec<PathBuf> = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if name.starts_with(&prefix.to_lowercase()) && name.ends_with(".ttf") && !name.contains("italic") {
            names.push(p);
        }
    }
    names.sort();
    names.into_iter().next()
}

impl Fonts {
    /// Load `Inter*.ttf` (UI font) and optionally `JetBrainsMono*.ttf` from `dir`.
    pub fn load_dir(dir: &Path) -> Result<Fonts, String> {
        let ui_path = find_font(dir, "inter").ok_or_else(|| format!("no Inter*.ttf in {}", dir.display()))?;
        let ui_bytes = std::fs::read(&ui_path).map_err(|e| format!("{}: {}", ui_path.display(), e))?;
        let ui = load_font(&ui_bytes, &ui_path)?;
        let mono_path = find_font(dir, "jetbrainsmono");
        let mono = match &mono_path {
            Some(p) => {
                let b = std::fs::read(p).map_err(|e| format!("{}: {}", p.display(), e))?;
                Some(load_font(&b, p)?)
            }
            None => None,
        };
        // None unless the `vfont` feature is on and the font has a weight axis
        let vf = crate::vfont::VarFonts::new(ui_bytes.clone()).ok();
        Ok(Fonts { ui, mono, ui_path, mono_path, vf })
    }

    /// Short description of the text engine in use.
    pub fn engine(&self) -> &'static str {
        if self.vf.is_some() {
            "variable font weights 400 and 700 (ttf-parser)"
        } else if cfg!(feature = "vfont") {
            "fontdue (the variable font has no weight axis or could not be read)"
        } else {
            "fontdue, default weight, bold emulated"
        }
    }

    pub fn has_mono(&self) -> bool {
        self.mono.is_some()
    }

    /// Width of a text line in pixels.
    pub fn width(&self, txt: &str, size: f32, bold: bool) -> f32 {
        if let Some(v) = &self.vf {
            return v.width(txt, size, bold);
        }
        let mut total = 0.0f32;
        for c in txt.chars() {
            total += self.ui.metrics(c, size).advance_width;
        }
        total
    }

    /// Coverage mask of a text line. Returns the mask, the row of the baseline inside it and the column of the pen start.
    fn run(&self, txt: &str, frac: f32, size: f32, bold: bool) -> (Mask, i32, i32) {
        if let Some(v) = &self.vf {
            return v.run(txt, frac, size, bold);
        }
        self.run_fontdue(txt, frac, size, bold)
    }

    fn run_fontdue(&self, txt: &str, frac: f32, size: f32, bold: bool) -> (Mask, i32, i32) {
        let pad: i32 = 3;
        let total = self.width(txt, size, bold);
        let w = total.ceil() as usize + 2 * pad as usize + 4;
        let h = (size * 1.8).ceil() as usize + 4;
        let base_row = (size * 1.25).ceil() as i32 + 2;
        let mut m = Mask::new(w, h);
        let mut pen = pad as f32 + frac;
        for c in txt.chars() {
            let (mt, bmp) = self.ui.rasterize(c, size);
            let gx = (pen + mt.xmin as f32).round() as i32;
            let gy = base_row - mt.ymin - mt.height as i32;
            for by in 0..mt.height {
                for bx in 0..mt.width {
                    let x = gx + bx as i32;
                    let y = gy + by as i32;
                    if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                        let cov = bmp[by * mt.width + bx] as f32 / 255.0;
                        let i = y as usize * w + x as usize;
                        if cov > m.a[i] {
                            m.a[i] = cov;
                        }
                    }
                }
            }
            pen += mt.advance_width;
        }
        if bold {
            for y in 0..h {
                let mut x = w - 1;
                while x >= 1 {
                    let left = m.a[y * w + x - 1];
                    if left > m.a[y * w + x] {
                        m.a[y * w + x] = left;
                    }
                    x -= 1;
                }
            }
        }
        (m, base_row, pad)
    }

    /// A text line whose pen starts at `start_x` (may be fractional) with its baseline at `baseline` (rounded).
    /// Returns the mask and the position (x0, y0) of its top-left corner in the target.
    pub fn run_at(&self, txt: &str, start_x: f32, baseline: f32, size: f32, bold: bool) -> (Mask, i32, i32) {
        let ix = start_x.floor();
        let frac = start_x - ix;
        let (mask, base_row, pad) = self.run(txt, frac, size, bold);
        let x0 = ix as i32 - pad;
        let y0 = baseline.round() as i32 - base_row;
        (mask, x0, y0)
    }
}

/// Find a font folder for tests: `L99_FONT_DIR`, else `<workspace>/assets/fonts`.
pub fn test_font_dir() -> Option<PathBuf> {
    if let Ok(d) = std::env::var("L99_FONT_DIR") {
        let p = PathBuf::from(d);
        if p.is_dir() {
            return Some(p);
        }
    }
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets").join("fonts");
    if p.is_dir() {
        Some(p)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_run_has_ink_and_a_sensible_width() {
        let dir = match test_font_dir() {
            Some(d) => d,
            None => return,
        };
        let f = match Fonts::load_dir(&dir) {
            Ok(f) => f,
            Err(_) => return,
        };
        let w = f.width("OPENDECK", 22.0, true);
        assert!(w > 80.0 && w < 200.0, "width {}", w);
        let (m, x0, y0) = f.run_at("OPENDECK", 22.0, 79.0, 22.0, true);
        assert!(m.sum() > 100.0);
        assert!(x0 < 22 && y0 < 79);
    }

    #[test]
    fn bold_is_wider_ink_than_regular() {
        let dir = match test_font_dir() {
            Some(d) => d,
            None => return,
        };
        let f = match Fonts::load_dir(&dir) {
            Ok(f) => f,
            Err(_) => return,
        };
        let (a, _, _) = f.run_at("Open URL", 10.0, 30.0, 16.0, false);
        let (b, _, _) = f.run_at("Open URL", 10.0, 30.0, 16.0, true);
        assert!(b.sum() > a.sum() * 1.05, "regular {} bold {}", a.sum(), b.sum());
    }
}
