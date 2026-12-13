//! l99-fw: firmware trust and (later) image building and flashing.
//!
//! This skeleton contains NO flash or device code. The transport is ported later, after it has been read
//! (see docs/RUST_STAGE0_SPEC.md section 3 and the open question list).

/// Built-in trust list, embedded in the executable. Entries are keyed by the SHA-256 of the original `.bin`.
pub const TRUST_BUILTIN_JSON: &str = include_str!("trust_builtin.json");

/// Size and SHA-256 of one trusted original `.bin`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedBin {
    pub size_bytes: u64,
    pub sha256_hex: &'static str,
}

/// The one project entry known today. The label and version are still unconfirmed.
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
}
