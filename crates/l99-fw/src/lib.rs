//! l99-fw: firmware trust and the screen image patcher.
//!
//! * `hash`: SHA-256 and the screen's CRC32.
//! * `interface`: opening the trusted original screen image and changing it in a provable way (allowed ranges, validate).
//! * `statusbar`: the status bar patch (35 icons) and its output gate.
//! * `homebar`: Flash 2 edits on a pinned base: opaque status bar copies for the Home family pages 1, 2, 3 and the two probe records hidden.
//! * `lt`: the compressed page background picture (read only).
//! * `synthetic`: a small test image (not firmware).
//! * `units`: Page 22 Width geometry (twelfths), the Rust form of l99_units.py.
//!
//! There is NO flash code and NO device access in this crate. The flash transport is ported later (docs/RUST_STAGE0_SPEC.md section 3.10).

pub mod hash;
pub mod homebar;
pub mod interface;
pub mod lt;
pub mod statusbar;
pub mod synthetic;
pub mod units;
pub mod p1b;
pub mod p1b_gate;

/// Built-in trust list, embedded in the executable. Entries are keyed by the SHA-256 of the original `.bin`.
pub const TRUST_BUILTIN_JSON: &str = include_str!("trust_builtin.json");

/// Size and SHA-256 of one trusted original `.bin`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedBin {
    pub size_bytes: u64,
    pub sha256_hex: &'static str,
}

/// The one project entry known today. Its version label is Chinese 1.0.1.4 (the name the project's builder gives this exact image).
pub const FIRST_ENTRY: TrustedBin = TrustedBin {
    size_bytes: 127_599_044,
    sha256_hex: "4CB3FA5C77EEA973A2B62CA61873F071692694F4C9A1832507FE2C8C9BA582B4",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_list_mentions_the_first_entry() {
        assert!(TRUST_BUILTIN_JSON.contains(FIRST_ENTRY.sha256_hex));
        assert!(TRUST_BUILTIN_JSON.contains(&FIRST_ENTRY.size_bytes.to_string()));
    }

    #[test]
    fn hash_is_64_upper_hex_characters() {
        let h = FIRST_ENTRY.sha256_hex;
        assert_eq!(h.len(), 64);
        assert!(h.chars().all(|c| c.is_ascii_digit() || ('A'..='F').contains(&c)));
    }

    #[test]
    fn the_trust_entry_equals_the_patcher_profile() {
        assert_eq!(FIRST_ENTRY.sha256_hex, interface::STOCK_SHA256);
        assert_eq!(FIRST_ENTRY.size_bytes as usize, interface::STOCK_SIZE);
        let p = interface::Profile::screen_a();
        assert_eq!(p.stock_sha256, Some(interface::STOCK_SHA256));
        assert_eq!(p.stock_size, interface::STOCK_SIZE);
        assert!(TRUST_BUILTIN_JSON.contains("Chinese 1.0.1.4"));
    }
}
pub mod flash;
pub mod flash_sim;
pub mod flash_wire;
pub mod flash_replay;
