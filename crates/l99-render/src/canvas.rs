//! Pixel buffers: an opaque RGB canvas, coverage masks, straight-alpha images and PNG input/output.

use std::fs::File;
use std::io::{BufWriter, Cursor};
use std::path::Path;

pub type Rgb = [f32; 3];

/// Coverage values 0..1 for a w x h area.
#[derive(Clone, Debug)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub a: Vec<f32>,
}

impl Mask {
    pub fn new(w: usize, h: usize) -> Mask {
        Mask { w, h, a: vec![0.0; w * h] }
    }

    /// Build a mask by calling `f(px, py)` at every pixel centre (x + 0.5, y + 0.5).
    pub fn from_fn<F: Fn(f32, f32) -> f32>(w: usize, h: usize, f: F) -> Mask {
        let mut m = Mask::new(w, h);
        for y in 0..h {
            for x in 0..w {
                m.a[y * w + x] = f(x as f32 + 0.5, y as f32 + 0.5);
            }
        }
        m
    }

    pub fn sum(&self) -> f32 {
        self.a.iter().sum()
    }

    pub fn mul(&self, o: &Mask) -> Mask {
        let mut m = Mask::new(self.w, self.h);
        for i in 0..self.a.len().min(o.a.len()) {
            m.a[i] = self.a[i] * o.a[i];
        }
        m
    }

    pub fn one_minus(&self) -> Mask {
        let mut m = Mask::new(self.w, self.h);
        for i in 0..self.a.len() {
            m.a[i] = 1.0 - self.a[i];
        }
        m
    }

    /// Crisp rounded rectangle: a pixel is inside if its centre lies inside the rectangle inset by `inset`
    /// whose corners have radius `r - inset`.
    pub fn rounded_rect(w: usize, h: usize, r: f32, inset: f32) -> Mask {
        let (x0, y0, x1, y1) = (inset, inset, w as f32 - inset, h as f32 - inset);
        let rr = (r - inset).max(0.0);
        Mask::from_fn(w, h, |px, py| {
            let cx = px.max(x0 + rr).min(x1 - rr);
            let cy = py.max(y0 + rr).min(y1 - rr);
            let d2 = (px - cx) * (px - cx) + (py - cy) * (py - cy);
            if px >= x0 && px <= x1 && py >= y0 && py <= y1 && d2 <= rr * rr + 1e-9 {
                1.0
            } else {
                0.0
            }
        })
    }
}

/// Straight-alpha image: colours 0..255, alpha 0..1.
#[derive(Clone, Debug)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<f32>,
    pub a: Vec<f32>,
}

impl Image {
    pub fn from_rgba8(w: usize, h: usize, data: &[u8]) -> Image {
        let mut rgb = vec![0.0f32; w * h * 3];
        let mut a = vec![0.0f32; w * h];
        for i in 0..w * h {
            rgb[i * 3] = data[i * 4] as f32;
            rgb[i * 3 + 1] = data[i * 4 + 1] as f32;
            rgb[i * 3 + 2] = data[i * 4 + 2] as f32;
            a[i] = data[i * 4 + 3] as f32 / 255.0;
        }
        Image { w, h, rgb, a }
    }

    /// Area-average resize (premultiplied), used to fit a custom icon into its box.
    pub fn resized(&self, nw: usize, nh: usize) -> Image {
        let nw = nw.max(1);
        let nh = nh.max(1);
        let mut out = Image { w: nw, h: nh, rgb: vec![0.0; nw * nh * 3], a: vec![0.0; nw * nh] };
        for dy in 0..nh {
            let sy0 = (dy * self.h) / nh;
            let sy1 = (((dy + 1) * self.h + nh - 1) / nh).max(sy0 + 1).min(self.h);
            for dx in 0..nw {
                let sx0 = (dx * self.w) / nw;
                let sx1 = (((dx + 1) * self.w + nw - 1) / nw).max(sx0 + 1).min(self.w);
                let mut ar = 0.0f32;
                let mut ag = 0.0f32;
                let mut ab = 0.0f32;
                let mut aa = 0.0f32;
                let mut n = 0.0f32;
                for sy in sy0..sy1 {
                    for sx in sx0..sx1 {
                        let i = sy * self.w + sx;
                        let al = self.a[i];
                        ar += self.rgb[i * 3] * al;
                        ag += self.rgb[i * 3 + 1] * al;
                        ab += self.rgb[i * 3 + 2] * al;
                        aa += al;
                        n += 1.0;
                    }
                }
                let o = dy * nw + dx;
                if aa > 0.0 {
                    out.rgb[o * 3] = ar / aa;
                    out.rgb[o * 3 + 1] = ag / aa;
                    out.rgb[o * 3 + 2] = ab / aa;
                }
                out.a[o] = if n > 0.0 { aa / n } else { 0.0 };
            }
        }
        out
    }
}

/// Opaque RGB canvas, colours 0..255 as f32.
#[derive(Clone, Debug)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<f32>,
}

pub fn to_u8(v: f32) -> u8 {
    let r = (v + 0.5).floor();
    if r < 0.0 {
        0
    } else if r > 255.0 {
        255
    } else {
        r as u8
    }
}

impl Canvas {
    pub fn new(w: usize, h: usize, color: Rgb) -> Canvas {
        let mut px = vec![0.0f32; w * h * 3];
        for i in 0..w * h {
            px[i * 3] = color[0];
            px[i * 3 + 1] = color[1];
            px[i * 3 + 2] = color[2];
        }
        Canvas { w, h, px }
    }

    pub fn get(&self, x: usize, y: usize) -> Rgb {
        let i = (y * self.w + x) * 3;
        [self.px[i], self.px[i + 1], self.px[i + 2]]
    }

    pub fn get_u8(&self, x: usize, y: usize) -> [u8; 3] {
        let c = self.get(x, y);
        [to_u8(c[0]), to_u8(c[1]), to_u8(c[2])]
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        for yy in y.max(0)..(y + h).min(self.h as i32) {
            for xx in x.max(0)..(x + w).min(self.w as i32) {
                let i = (yy as usize * self.w + xx as usize) * 3;
                self.px[i] = c[0];
                self.px[i + 1] = c[1];
                self.px[i + 2] = c[2];
            }
        }
    }

    /// Blend colour `c` through coverage mask `m` placed with its top-left corner at (x0, y0).
    pub fn blend_mask(&mut self, x0: i32, y0: i32, m: &Mask, c: Rgb) {
        for my in 0..m.h {
            let yy = y0 + my as i32;
            if yy < 0 || yy >= self.h as i32 {
                continue;
            }
            for mx in 0..m.w {
                let xx = x0 + mx as i32;
                if xx < 0 || xx >= self.w as i32 {
                    continue;
                }
                let a = m.a[my * m.w + mx];
                if a <= 0.0 {
                    continue;
                }
                let i = (yy as usize * self.w + xx as usize) * 3;
                for k in 0..3 {
                    self.px[i + k] = self.px[i + k] * (1.0 - a) + c[k] * a;
                }
            }
        }
    }

    pub fn blend_image(&mut self, x0: i32, y0: i32, img: &Image) {
        for iy in 0..img.h {
            let yy = y0 + iy as i32;
            if yy < 0 || yy >= self.h as i32 {
                continue;
            }
            for ix in 0..img.w {
                let xx = x0 + ix as i32;
                if xx < 0 || xx >= self.w as i32 {
                    continue;
                }
                let a = img.a[iy * img.w + ix];
                if a <= 0.0 {
                    continue;
                }
                let i = (yy as usize * self.w + xx as usize) * 3;
                let s = (iy * img.w + ix) * 3;
                for k in 0..3 {
                    self.px[i + k] = self.px[i + k] * (1.0 - a) + img.rgb[s + k] * a;
                }
            }
        }
    }

    pub fn to_rgb8(&self) -> Vec<u8> {
        self.px.iter().map(|v| to_u8(*v)).collect()
    }

    pub fn write_png(&self, path: &Path) -> Result<(), String> {
        let rgb = self.to_rgb8();
        let file = File::create(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let buf = BufWriter::new(file);
        let mut enc = png::Encoder::new(buf, self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        {
            let mut writer = enc.write_header().map_err(|e| e.to_string())?;
            writer.write_image_data(&rgb).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Read a PNG as an opaque canvas (transparent pixels are blended over black).
    pub fn read_png(path: &Path) -> Result<Canvas, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let (w, h, rgba) = decode_png(&bytes)?;
        let mut c = Canvas::new(w, h, [0.0, 0.0, 0.0]);
        for i in 0..w * h {
            let a = rgba[i * 4 + 3] as f32 / 255.0;
            for k in 0..3 {
                c.px[i * 3 + k] = rgba[i * 4 + k] as f32 * a;
            }
        }
        Ok(c)
    }
}

/// Decode a PNG into 8-bit RGBA.
pub fn decode_png(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let data = &buf[..info.buffer_size()];
    let w = info.width as usize;
    let h = info.height as usize;
    let mut out = vec![255u8; w * h * 4];
    match info.color_type {
        png::ColorType::Rgba => {
            out.copy_from_slice(&data[..w * h * 4]);
        }
        png::ColorType::Rgb => {
            for i in 0..w * h {
                out[i * 4] = data[i * 3];
                out[i * 4 + 1] = data[i * 3 + 1];
                out[i * 4 + 2] = data[i * 3 + 2];
            }
        }
        png::ColorType::Grayscale => {
            for i in 0..w * h {
                out[i * 4] = data[i];
                out[i * 4 + 1] = data[i];
                out[i * 4 + 2] = data[i];
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for i in 0..w * h {
                out[i * 4] = data[i * 2];
                out[i * 4 + 1] = data[i * 2];
                out[i * 4 + 2] = data[i * 2];
                out[i * 4 + 3] = data[i * 2 + 1];
            }
        }
        png::ColorType::Indexed => {
            return Err("indexed PNG was not expanded".to_string());
        }
    }
    Ok((w, h, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_round_trip() {
        let mut c = Canvas::new(8, 6, [10.0, 20.0, 30.0]);
        c.fill_rect(2, 2, 3, 2, [200.0, 100.0, 50.0]);
        let dir = std::env::temp_dir().join("l99_render_png_round_trip.png");
        c.write_png(&dir).unwrap();
        let back = Canvas::read_png(&dir).unwrap();
        assert_eq!(back.w, 8);
        assert_eq!(back.h, 6);
        assert_eq!(back.get_u8(3, 3), [200, 100, 50]);
        assert_eq!(back.get_u8(0, 0), [10, 20, 30]);
        let _ = std::fs::remove_file(&dir);
    }

    #[test]
    fn rounded_rect_counts_match_the_python_mirror() {
        // numbers from the Python mirror used to calibrate the renderer
        let outer = Mask::rounded_rect(74, 94, 8.0, 0.0).sum();
        let inner = Mask::rounded_rect(74, 94, 8.0, 2.0).sum();
        assert_eq!(outer as i64, 6908);
        assert_eq!(inner as i64, 6268);
    }

    #[test]
    fn area_resize_keeps_a_flat_colour() {
        let img = Image::from_rgba8(4, 4, &vec![100u8; 4 * 4 * 4]);
        let r = img.resized(2, 2);
        assert!((r.rgb[0] - 100.0).abs() < 1e-3);
        assert!((r.a[0] - 100.0 / 255.0).abs() < 1e-3);
    }
}
