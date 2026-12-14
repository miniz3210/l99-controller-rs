//! Hashes used for the screen image.
//!
//! * SHA-256 (upper case hex): the trust list is keyed by it.
//! * The screen's CRC32: reflected polynomial 0xEDB88320, initial value 0, NO final xor (this is not the zlib CRC32).
//!   Test vector: the CRC32 of the ASCII text "123456789" is 0x2DFD2D88 (zlib's would be 0xCBF43926).

use sha2::{Digest, Sha256};

/// SHA-256 of `data` as 64 upper case hex digits.
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut s = String::with_capacity(64);
    for b in digest.iter() {
        s.push_str(&format!("{:02X}", b));
    }
    s
}

fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    for i in 0..256usize {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
        t[i] = c;
    }
    t
}

/// Continue a running screen CRC32 over more bytes (`init` is the value so far, 0 at the start).
pub fn crc32_screen_update(init: u32, data: &[u8]) -> u32 {
    let t = crc_table();
    let mut c = init;
    for b in data.iter() {
        c = (c >> 8) ^ t[((c ^ (*b as u32)) & 0xFF) as usize];
    }
    c
}

/// The screen's CRC32 of a whole buffer.
pub fn crc32_screen(data: &[u8]) -> u32 {
    crc32_screen_update(0, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(sha256_hex(b"abc"), "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD");
        assert_eq!(sha256_hex(b""), "E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855");
    }

    #[test]
    fn screen_crc32_is_not_the_zlib_one() {
        assert_eq!(crc32_screen(b"123456789"), 0x2DFD_2D88);
        assert_ne!(crc32_screen(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32_screen(b""), 0);
    }

    #[test]
    fn running_crc_continues_over_pieces() {
        let whole = crc32_screen(b"hello world");
        let part = crc32_screen(b"hello ");
        assert_eq!(crc32_screen_update(part, b"world"), whole);
        assert_eq!(whole, 0x66CD_A069);
    }
}
