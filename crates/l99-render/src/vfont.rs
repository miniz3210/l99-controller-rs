//! Variable-font text. With the `vfont` feature, outlines come from ttf-parser at weights 400 and 700 and are filled by
//! `glyphfill`. Without the feature this module only provides an inert stand-in so the rest of the code needs no `cfg`.

#[cfg(not(feature = "vfont"))]
use crate::canvas::Mask;

#[cfg(feature = "vfont")]
mod imp {
    use crate::canvas::Mask;
    use crate::glyphfill::fill_contours;
    use ttf_parser::{Face, OutlineBuilder, Tag};

    pub struct VarFonts {
        regular: Face<'static>,
        bold: Face<'static>,
    }

    struct Collector {
        contours: Vec<Vec<(f64, f64)>>,
        cur: Vec<(f64, f64)>,
        ox: f64,
        oy: f64,
        sc: f64,
    }

    impl Collector {
        fn new(ox: f64, oy: f64, sc: f64) -> Collector {
            Collector { contours: Vec::new(), cur: Vec::new(), ox, oy, sc }
        }

        fn map(&self, x: f32, y: f32) -> (f64, f64) {
            (self.ox + x as f64 * self.sc, self.oy - y as f64 * self.sc)
        }

        fn flush(&mut self) {
            if self.cur.len() >= 2 {
                let c = std::mem::take(&mut self.cur);
                self.contours.push(c);
            } else {
                self.cur.clear();
            }
        }
    }

    impl OutlineBuilder for Collector {
        fn move_to(&mut self, x: f32, y: f32) {
            self.flush();
            let p = self.map(x, y);
            self.cur.push(p);
        }

        fn line_to(&mut self, x: f32, y: f32) {
            let p = self.map(x, y);
            self.cur.push(p);
        }

        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
            let p0 = match self.cur.last() {
                Some(p) => *p,
                None => return,
            };
            let c = self.map(x1, y1);
            let e = self.map(x, y);
            for i in 1..=8 {
                let t = i as f64 / 8.0;
                let mt = 1.0 - t;
                self.cur.push((mt * mt * p0.0 + 2.0 * mt * t * c.0 + t * t * e.0, mt * mt * p0.1 + 2.0 * mt * t * c.1 + t * t * e.1));
            }
        }

        fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
            let p0 = match self.cur.last() {
                Some(p) => *p,
                None => return,
            };
            let c1 = self.map(x1, y1);
            let c2 = self.map(x2, y2);
            let e = self.map(x, y);
            for i in 1..=12 {
                let t = i as f64 / 12.0;
                let mt = 1.0 - t;
                let px = mt * mt * mt * p0.0 + 3.0 * mt * mt * t * c1.0 + 3.0 * mt * t * t * c2.0 + t * t * t * e.0;
                let py = mt * mt * mt * p0.1 + 3.0 * mt * mt * t * c1.1 + 3.0 * mt * t * t * c2.1 + t * t * t * e.1;
                self.cur.push((px, py));
            }
        }

        fn close(&mut self) {
            self.flush();
        }
    }

    impl VarFonts {
        pub fn new(data: Vec<u8>) -> Result<VarFonts, String> {
            // the font data lives as long as the program: it is leaked once per loaded font
            let leaked: &'static [u8] = Box::leak(data.into_boxed_slice());
            let mut regular = Face::parse(leaked, 0).map_err(|e| format!("{:?}", e))?;
            let mut bold = Face::parse(leaked, 0).map_err(|e| format!("{:?}", e))?;
            regular
                .set_variation(Tag::from_bytes(b"wght"), 400.0)
                .ok_or_else(|| "the font has no wght axis".to_string())?;
            bold
                .set_variation(Tag::from_bytes(b"wght"), 700.0)
                .ok_or_else(|| "the font has no wght axis".to_string())?;
            Ok(VarFonts { regular, bold })
        }

        fn face(&self, bold: bool) -> &Face<'static> {
            if bold {
                &self.bold
            } else {
                &self.regular
            }
        }

        pub fn width(&self, txt: &str, size: f32, bold: bool) -> f32 {
            let face = self.face(bold);
            let sc = size as f64 / face.units_per_em() as f64;
            let mut total = 0.0f64;
            for ch in txt.chars() {
                match face.glyph_index(ch) {
                    Some(gid) => total += face.glyph_hor_advance(gid).unwrap_or(0) as f64 * sc,
                    None => total += size as f64 * 0.5,
                }
            }
            total as f32
        }

        pub fn run(&self, txt: &str, frac: f32, size: f32, bold: bool) -> (Mask, i32, i32) {
            let face = self.face(bold);
            let sc = size as f64 / face.units_per_em() as f64;
            let pad: i32 = 3;
            let total = self.width(txt, size, bold);
            let w = total.ceil() as usize + 2 * pad as usize + 4;
            let h = (size * 1.8).ceil() as usize + 4;
            let base_row = (size * 1.25).ceil() as i32 + 2;
            let mut mask = Mask::new(w, h);
            let mut pen = pad as f64 + frac as f64;
            for ch in txt.chars() {
                match face.glyph_index(ch) {
                    Some(gid) => {
                        let mut col = Collector::new(pen, base_row as f64, sc);
                        let _ = face.outline_glyph(gid, &mut col);
                        col.flush();
                        if !col.contours.is_empty() {
                            let cov = fill_contours(&col.contours, w, h);
                            for i in 0..w * h {
                                if cov[i] > mask.a[i] {
                                    mask.a[i] = cov[i];
                                }
                            }
                        }
                        pen += face.glyph_hor_advance(gid).unwrap_or(0) as f64 * sc;
                    }
                    None => pen += size as f64 * 0.5,
                }
            }
            (mask, base_row, pad)
        }
    }
}

#[cfg(feature = "vfont")]
pub use imp::VarFonts;

#[cfg(not(feature = "vfont"))]
pub struct VarFonts;

#[cfg(not(feature = "vfont"))]
impl VarFonts {
    pub fn new(_data: Vec<u8>) -> Result<VarFonts, String> {
        Err("built without the vfont feature".to_string())
    }

    pub fn width(&self, _txt: &str, _size: f32, _bold: bool) -> f32 {
        0.0
    }

    pub fn run(&self, _txt: &str, _frac: f32, _size: f32, _bold: bool) -> (Mask, i32, i32) {
        (Mask::new(1, 1), 0, 0)
    }
}
