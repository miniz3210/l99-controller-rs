//! The screen's compressed picture container ("LT"), used for the full-page backgrounds: `decode` and `encode`.
//! `encode` follows the project's Python builder (`lt_encode` of l99_page22_fw_build.py) step for step, so the two give the same bytes:
//! a chunk takes pixels until a 257th colour would be needed; its palette is in order of first use, padded with zeros; run length
//! pairs are used when they are not longer than the raw indices.
//!
//! Layout (as decoded by gregbrunk's `LTImage`, MIT licence, and checked by him against the stock images; re-implemented here, not copied):
//!   "LT", width u16, height u16, chunk count u8, flags u8 (3), total length u32;
//!   then per chunk: u32 (length | mode << 24) and a 256 entry RGB565 palette (516 bytes in all);
//!   then the data of the chunks. Mode 1 is run length pairs (count - 1, palette index); mode 0 is raw palette indices.

use crate::interface::{Failure, Res};

pub struct Decoded {
    pub width: usize,
    pub height: usize,
    /// RGB565, rows from the top
    pub pixels: Vec<u16>,
}

fn u16le(b: &[u8], o: usize) -> usize {
    (b[o] as usize) | ((b[o + 1] as usize) << 8)
}

fn u32le(b: &[u8], o: usize) -> usize {
    u16le(b, o) | (u16le(b, o + 2) << 16)
}

fn refused(s: &str) -> Failure {
    Failure::Refused(format!("LT: {}", s))
}

pub fn decode(b: &[u8]) -> Res<Decoded> {
    if b.len() < 12 || b[0] != 0x4C || b[1] != 0x54 {
        return Err(refused("bad header"));
    }
    let w = u16le(b, 2);
    let h = u16le(b, 4);
    let n = b[6] as usize;
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return Err(refused("impossible size"));
    }
    let mut cur = 12 + n * 516;
    if cur > b.len() {
        return Err(refused("truncated chunk table"));
    }
    let want = w * h;
    let mut px: Vec<u16> = Vec::with_capacity(want);
    for c in 0..n {
        let t = 12 + c * 516;
        let head = u32le(b, t);
        let len = head & 0xFF_FFFF;
        let mode = head >> 24;
        let mut pal = [0u16; 256];
        for k in 0..256usize {
            pal[k] = u16le(b, t + 4 + 2 * k) as u16;
        }
        if cur + len > b.len() {
            return Err(refused("truncated"));
        }
        if mode == 1 {
            let mut k = cur;
            while k + 1 < cur + len {
                let count = (b[k] as usize) + 1;
                let col = pal[b[k + 1] as usize];
                for _ in 0..count {
                    px.push(col);
                }
                k += 2;
                if px.len() > want {
                    return Err(refused("more pixels than the size says"));
                }
            }
        } else {
            for k in cur..cur + len {
                px.push(pal[b[k] as usize]);
            }
        }
        cur += len;
        if px.len() > want {
            return Err(refused("more pixels than the size says"));
        }
    }
    if px.len() != want {
        return Err(refused(&format!("decoded {} pixels, expected {}", px.len(), want)));
    }
    Ok(Decoded { width: w, height: h, pixels: px })
}

/// Encodes RGB565 pixels (rows from the top) as an LT picture. Refused when there would be more than 255 chunks.
pub fn encode(px: &[u16], width: usize, height: usize) -> Res<Vec<u8>> {
    if width == 0 || height == 0 || width > 0xFFFF || height > 0xFFFF || px.len() != width * height {
        return Err(refused("pixel count doesn't match the size"));
    }
    let n = px.len();
    let mut chunks: Vec<(u8, Vec<u8>, Vec<u16>)> = Vec::new();
    let mut i = 0usize;
    while i < n {
        let mut map: std::collections::HashMap<u16, u8> = std::collections::HashMap::new();
        let mut order: Vec<u16> = Vec::new();
        let mut idx: Vec<u8> = Vec::new();
        let mut j = i;
        while j < n {
            let v = px[j];
            let k = match map.get(&v) {
                Some(k) => *k,
                None => {
                    if order.len() >= 256 {
                        break;
                    }
                    let k = order.len() as u8;
                    map.insert(v, k);
                    order.push(v);
                    k
                }
            };
            idx.push(k);
            j += 1;
        }
        let mut rle: Vec<u8> = Vec::new();
        let mut k = 0usize;
        while k < idx.len() {
            let mut r = 1usize;
            while k + r < idx.len() && r < 256 && idx[k + r] == idx[k] {
                r += 1;
            }
            rle.push((r - 1) as u8);
            rle.push(idx[k]);
            k += r;
        }
        let use_rle = rle.len() <= idx.len();
        while order.len() < 256 {
            order.push(0);
        }
        if use_rle {
            chunks.push((1, rle, order));
        } else {
            chunks.push((0, idx, order));
        }
        i = j;
    }
    if chunks.len() >= 256 {
        return Err(refused(&format!("{} chunks; limit 255", chunks.len())));
    }
    let total = 12 + chunks.len() * 516 + chunks.iter().map(|c| c.1.len()).sum::<usize>();
    let mut out: Vec<u8> = vec![0x4C, 0x54, (width & 0xFF) as u8, (width >> 8) as u8, (height & 0xFF) as u8, (height >> 8) as u8, chunks.len() as u8, 3];
    out.extend_from_slice(&(total as u32).to_le_bytes());
    for (mode, body, pal) in chunks.iter() {
        let head = (body.len() as u32) | ((*mode as u32) << 24);
        out.extend_from_slice(&head.to_le_bytes());
        for v in pal.iter() {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    for (_m, body, _p) in chunks.iter() {
        out.extend_from_slice(body);
    }
    Ok(out)
}

/// RGB565 to 8-bit channels (the same rounding the screen tools use for previews).
pub fn rgb565_to_888(v: u16) -> [u8; 3] {
    let r = ((v >> 11) & 31) as u32;
    let g = ((v >> 5) & 63) as u32;
    let b = (v & 31) as u32;
    [((r * 255 + 15) / 31) as u8, ((g * 255 + 31) / 63) as u8, ((b * 255 + 15) / 31) as u8]
}

/// A tiny 8 x 4 picture (upper half red, lower half green) in the LT layout. Used by the tests and the synthetic image.
pub fn tiny_lt() -> Vec<u8> {
    let body: [u8; 4] = [15, 0, 15, 1];
    let mut out: Vec<u8> = vec![0x4C, 0x54, 8, 0, 4, 0, 1, 3];
    let total = 12 + 516 + body.len();
    for k in 0..4 {
        out.push(((total >> (8 * k)) & 0xFF) as u8);
    }
    let head = body.len() | (1usize << 24);
    for k in 0..4 {
        out.push(((head >> (8 * k)) & 0xFF) as u8);
    }
    for i in 0..256usize {
        let v: u16 = if i == 0 {
            0xF800
        } else if i == 1 {
            0x07E0
        } else {
            0
        };
        out.push((v & 0xFF) as u8);
        out.push((v >> 8) as u8);
    }
    out.extend_from_slice(&body);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiny_picture_decodes() {
        let d = decode(&tiny_lt()).expect("valid");
        assert_eq!((d.width, d.height), (8, 4));
        assert_eq!(d.pixels.len(), 32);
        assert_eq!(d.pixels[0], 0xF800);
        assert_eq!(d.pixels[15], 0xF800);
        assert_eq!(d.pixels[16], 0x07E0);
        assert_eq!(d.pixels[31], 0x07E0);
    }

    #[test]
    fn broken_pictures_are_refused_not_panicked() {
        let good = tiny_lt();
        assert!(decode(&good[..11]).is_err());
        let mut bad = good.clone();
        bad[0] = 0;
        assert!(decode(&bad).is_err());
        let cut = good[..good.len() - 1].to_vec();
        assert!(decode(&cut).is_err());
        let mut size = good.clone();
        size[2] = 9;
        assert!(decode(&size).is_err());
        let mut zero = good.clone();
        zero[2] = 0;
        zero[3] = 0;
        assert!(decode(&zero).is_err());
    }

    #[test]
    fn encode_round_trips_and_matches_the_tiny_picture() {
        let d = decode(&tiny_lt()).unwrap();
        let e = encode(&d.pixels, 8, 4).unwrap();
        assert_eq!(e, tiny_lt());
        // many colours: more than one chunk, raw mode where runs do not pay
        let px: Vec<u16> = (0..320 * 20).map(|i| ((i * 7919) % 65521) as u16).collect();
        let e2 = encode(&px, 320, 20).unwrap();
        assert!(e2[6] > 1);
        let back = decode(&e2).unwrap();
        assert_eq!(back.pixels, px);
        // one colour: one chunk of runs
        let flat = vec![0x1234u16; 320 * 480];
        let e3 = encode(&flat, 320, 480).unwrap();
        assert_eq!(e3[6], 1);
        assert_eq!(decode(&e3).unwrap().pixels, flat);
        assert!(encode(&flat, 320, 479).is_err());
    }

    #[test]
    fn rgb565_expands_to_the_full_range() {
        assert_eq!(rgb565_to_888(0x0000), [0, 0, 0]);
        assert_eq!(rgb565_to_888(0xFFFF), [255, 255, 255]);
        assert_eq!(rgb565_to_888(0xF800), [255, 0, 0]);
        assert_eq!(rgb565_to_888(0x07E0), [0, 255, 0]);
        assert_eq!(rgb565_to_888(0x001F), [0, 0, 255]);
    }
}
