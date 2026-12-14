//! Pixel buffers: an opaque RGB canvas, coverage masks, straight-alpha layers and PNG input/output.
//!
//! Layer and canvas values are kept at whole numbers 0..255 (like an 8-bit image) so that compositing rounds the way
//! the current renderer's image library does.

use crate::resample::resize_plane;
use std::fs::File;
use std::io::{BufWriter, Cursor};
use std::path::Path;

pub type Rgb = [f32; 3];

pub fn rnd(v: f64) -> f64 {
    (v + 0.5).floor()
}

pub fn clip255(v: f64) -> f64 {
    if v < 0.0 {
        0.0
    } else if v > 255.0 {
        255.0
    } else {
        v
    }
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

/// Coverage values 0..1 for a w x h area (used for text).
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

    pub fn sum(&self) -> f32 {
        self.a.iter().sum()
    }
}

/// Straight-alpha RGBA layer, colours and alpha both 0..255 and whole numbers.
#[derive(Clone, Debug)]
pub struct Layer {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<f32>,
    pub a: Vec<f32>,
}

impl Layer {
    /// Fully transparent layer.
    pub fn new(w: usize, h: usize) -> Layer {
        Layer { w, h, rgb: vec![0.0; w * h * 3], a: vec![0.0; w * h] }
    }

    pub fn from_rgba8(w: usize, h: usize, data: &[u8]) -> Layer {
        let mut l = Layer::new(w, h);
        for i in 0..w * h {
            l.rgb[i * 3] = data[i * 4] as f32;
            l.rgb[i * 3 + 1] = data[i * 4 + 1] as f32;
            l.rgb[i * 3 + 2] = data[i * 4 + 2] as f32;
            l.a[i] = data[i * 4 + 3] as f32;
        }
        l
    }

    /// Overwrite one pixel (like drawing a shape with an opaque ink).
    pub fn set_px(&mut self, x: usize, y: usize, c: Rgb, a: f32) {
        let i = y * self.w + x;
        self.rgb[i * 3] = c[0];
        self.rgb[i * 3 + 1] = c[1];
        self.rgb[i * 3 + 2] = c[2];
        self.a[i] = a;
    }

    /// Straight-alpha "over" of one source pixel onto the pixel (x, y).
    pub fn over_px(&mut self, x: usize, y: usize, c: [f32; 3], sa255: f32) {
        let i = y * self.w + x;
        let sa = sa255 as f64 / 255.0;
        if sa <= 0.0 {
            return;
        }
        let da = self.a[i] as f64 / 255.0;
        let oa = sa + da * (1.0 - sa);
        if oa <= 0.0 {
            return;
        }
        for k in 0..3 {
            let dv = self.rgb[i * 3 + k] as f64;
            let sv = c[k] as f64;
            self.rgb[i * 3 + k] = rnd((sv * sa + dv * da * (1.0 - sa)) / oa) as f32;
        }
        self.a[i] = rnd(oa * 255.0) as f32;
    }

    /// alpha_composite `src` onto this layer with its top-left corner at (x0, y0).
    pub fn over(&mut self, x0: i32, y0: i32, src: &Layer) {
        for sy in 0..src.h {
            let y = y0 + sy as i32;
            if y < 0 || y >= self.h as i32 {
                continue;
            }
            for sx in 0..src.w {
                let x = x0 + sx as i32;
                if x < 0 || x >= self.w as i32 {
                    continue;
                }
                let si = sy * src.w + sx;
                let a = src.a[si];
                if a <= 0.0 {
                    continue;
                }
                let c = [src.rgb[si * 3], src.rgb[si * 3 + 1], src.rgb[si * 3 + 2]];
                self.over_px(x as usize, y as usize, c, a);
            }
        }
    }

    /// Text on an RGBA tile: every channel (alpha included) moves towards the ink by the coverage.
    pub fn blend_mask(&mut self, x0: i32, y0: i32, m: &Mask, color: Rgb) {
        for my in 0..m.h {
            let y = y0 + my as i32;
            if y < 0 || y >= self.h as i32 {
                continue;
            }
            for mx in 0..m.w {
                let x = x0 + mx as i32;
                if x < 0 || x >= self.w as i32 {
                    continue;
                }
                let cov = m.a[my * m.w + mx] as f64;
                if cov <= 0.0 {
                    continue;
                }
                let i = y as usize * self.w + x as usize;
                for k in 0..3 {
                    let d = self.rgb[i * 3 + k] as f64;
                    self.rgb[i * 3 + k] = rnd(d * (1.0 - cov) + color[k] as f64 * cov) as f32;
                }
                let da = self.a[i] as f64;
                self.a[i] = rnd(da * (1.0 - cov) + 255.0 * cov) as f32;
            }
        }
    }

    /// Resize with the Lanczos filter on premultiplied colours (how the current renderer resizes RGBA images).
    pub fn resized(&self, nw: usize, nh: usize) -> Layer {
        let n = self.w * self.h;
        let mut planes: Vec<Vec<f64>> = vec![vec![0.0; n]; 4];
        for i in 0..n {
            let a = self.a[i] as f64 / 255.0;
            for k in 0..3 {
                planes[k][i] = rnd(self.rgb[i * 3 + k] as f64 * a);
            }
            planes[3][i] = self.a[i] as f64;
        }
        let mut res: Vec<Vec<f64>> = Vec::new();
        for k in 0..4 {
            res.push(resize_plane(&planes[k], self.w, self.h, nw, nh));
        }
        let mut out = Layer::new(nw, nh);
        for i in 0..nw * nh {
            let al = res[3][i];
            out.a[i] = al as f32;
            if al > 0.0 {
                for k in 0..3 {
                    out.rgb[i * 3 + k] = clip255(rnd(res[k][i] * 255.0 / al)) as f32;
                }
            }
        }
        out
    }
}

/// Opaque RGB canvas, colours 0..255 as whole numbers.
#[derive(Clone, Debug)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<f32>,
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

    /// Fill the inclusive rectangle x0..=x1, y0..=y1 (clipped), like a drawn rectangle.
    pub fn fill_rect_incl(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgb) {
        let ya = y0.max(0);
        let yb = y1.min(self.h as i32 - 1);
        let xa = x0.max(0);
        let xb = x1.min(self.w as i32 - 1);
        let mut y = ya;
        while y <= yb {
            let mut x = xa;
            while x <= xb {
                let i = (y as usize * self.w + x as usize) * 3;
                self.px[i] = c[0];
                self.px[i + 1] = c[1];
                self.px[i + 2] = c[2];
                x += 1;
            }
            y += 1;
        }
    }

    /// alpha_composite a layer onto this opaque canvas.
    pub fn over_layer(&mut self, x0: i32, y0: i32, src: &Layer) {
        for sy in 0..src.h {
            let y = y0 + sy as i32;
            if y < 0 || y >= self.h as i32 {
                continue;
            }
            for sx in 0..src.w {
                let x = x0 + sx as i32;
                if x < 0 || x >= self.w as i32 {
                    continue;
                }
                let si = sy * src.w + sx;
                let sa = src.a[si] as f64 / 255.0;
                if sa <= 0.0 {
                    continue;
                }
                let i = (y as usize * self.w + x as usize) * 3;
                for k in 0..3 {
                    let dv = self.px[i + k] as f64;
                    let sv = src.rgb[si * 3 + k] as f64;
                    self.px[i + k] = rnd(sv * sa + dv * (1.0 - sa)) as f32;
                }
            }
        }
    }

    /// Text on the canvas: colour towards the ink by the coverage.
    pub fn blend_mask(&mut self, x0: i32, y0: i32, m: &Mask, color: Rgb) {
        for my in 0..m.h {
            let y = y0 + my as i32;
            if y < 0 || y >= self.h as i32 {
                continue;
            }
            for mx in 0..m.w {
                let x = x0 + mx as i32;
                if x < 0 || x >= self.w as i32 {
                    continue;
                }
                let cov = m.a[my * m.w + mx] as f64;
                if cov <= 0.0 {
                    continue;
                }
                let i = (y as usize * self.w + x as usize) * 3;
                for k in 0..3 {
                    let d = self.px[i + k] as f64;
                    self.px[i + k] = rnd(d * (1.0 - cov) + color[k] as f64 * cov) as f32;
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
                c.px[i * 3 + k] = rnd(rgba[i * 4 + k] as f64 * a as f64) as f32;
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
        c.fill_rect_incl(2, 2, 4, 3, [200.0, 100.0, 50.0]);
        let file = std::env::temp_dir().join("l99_render_png_round_trip.png");
        c.write_png(&file).unwrap();
        let back = Canvas::read_png(&file).unwrap();
        assert_eq!(back.w, 8);
        assert_eq!(back.h, 6);
        assert_eq!(back.get_u8(3, 3), [200, 100, 50]);
        assert_eq!(back.get_u8(0, 0), [10, 20, 30]);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn over_rounds_like_an_8_bit_image() {
        let mut l = Layer::new(1, 1);
        l.set_px(0, 0, [0.0, 0.0, 0.0], 255.0);
        l.over_px(0, 0, [255.0, 255.0, 255.0], 128.0);
        // 255 * 128 / 255 = 128
        assert_eq!(l.rgb[0], 128.0);
        assert_eq!(l.a[0], 255.0);
    }

    #[test]
    fn transparent_layer_takes_the_colour_of_a_half_covered_source() {
        let mut l = Layer::new(1, 1);
        l.over_px(0, 0, [10.0, 20.0, 30.0], 100.0);
        assert_eq!(l.rgb[0], 10.0);
        assert_eq!(l.a[0], 100.0);
    }

    #[test]
    fn inclusive_rectangle() {
        let mut c = Canvas::new(10, 10, [0.0, 0.0, 0.0]);
        c.fill_rect_incl(2, 3, 4, 3, [9.0, 9.0, 9.0]);
        assert_eq!(c.get_u8(2, 3), [9, 9, 9]);
        assert_eq!(c.get_u8(4, 3), [9, 9, 9]);
        assert_eq!(c.get_u8(5, 3), [0, 0, 0]);
        assert_eq!(c.get_u8(3, 4), [0, 0, 0]);
    }

    #[test]
    fn layer_resize_keeps_a_flat_colour() {
        let mut l = Layer::new(8, 8);
        for y in 0..8 {
            for x in 0..8 {
                l.set_px(x, y, [100.0, 50.0, 200.0], 255.0);
            }
        }
        let r = l.resized(2, 2);
        assert_eq!(r.rgb[0], 100.0);
        assert_eq!(r.rgb[2], 200.0);
        assert_eq!(r.a[3], 255.0);
    }
}
