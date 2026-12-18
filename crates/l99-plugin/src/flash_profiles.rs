//! Which screens `flash_run` may flash: the device profile table.
//!
//! The key is the whole identity the screen gives in the handshake (10 bytes of device information plus the two 4-byte flash ids,
//! 18 bytes), not only the information bytes: two screens can share the information bytes and still carry different flash chips
//! (owner's L99: `01 17 01 24 ...` with flash id `AA EF FF 00 21 AA EF 00`; the reference project's L99: `01 16 09 25 ...` with a GD5F1GQ4).
//!
//! * Trusted: the captured profile (logs of 2026-12-11, the flash of 2026-12-15, the identify and restart tests of 2026-12-18).
//! * Learned: a profile that the owner flashed with an override and whose verify ended with a matching CRC (`7E 31`); kept in
//!   `%APPDATA%\L99Live\flash_profiles.json` with the observed verify lag, the date, the image and its CRC.
//! * Unknown: anything else. Refused unless the owner overrides it for one flash with a longer typed confirmation.
//! Only a verified success adds a profile. Nothing here opens a device.

use l99_fw::flash_wire::CAPTURED_IDENTITY_RAW;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "flash_profiles.json";
pub const SCHEMA: &str = "l99-flash-profiles-v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnedProfile {
    /// 36 upper-case hex digits (18 bytes)
    pub identity: String,
    pub observed_verify_lag: u64,
    pub learned_at: String,
    pub image_sha256: String,
    pub image_crc32: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileFile {
    pub schema: String,
    pub learned: Vec<LearnedProfile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trust {
    Trusted,
    Learned(LearnedProfile),
    Unknown,
}

impl Trust {
    pub fn name(&self) -> &'static str {
        match self {
            Trust::Trusted => "trusted",
            Trust::Learned(_) => "learned",
            Trust::Unknown => "unknown",
        }
    }
}

pub fn hex(raw: &[u8]) -> String {
    raw.iter().map(|b| format!("{:02X}", b)).collect()
}

fn valid_identity(s: &str) -> bool {
    s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase())
}

/// `%APPDATA%\L99Live\flash_profiles.json`.
pub fn default_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("L99Live").join(FILE_NAME))
}

/// The learned profiles of a file. A missing file is an empty list; a broken file is an error (it is never overwritten silently).
pub fn load(path: &Path) -> Result<Vec<LearnedProfile>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let f: ProfileFile = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {}", path.display(), e))?;
    if f.schema != SCHEMA {
        return Err(format!("{}: schema {} is not {}", path.display(), f.schema, SCHEMA));
    }
    for p in f.learned.iter() {
        if !valid_identity(&p.identity) {
            return Err(format!("{}: identity {} is not 18 bytes of upper-case hex", path.display(), p.identity));
        }
    }
    Ok(f.learned)
}

pub fn classify(raw: &[u8], learned: &[LearnedProfile]) -> Trust {
    if raw[..] == CAPTURED_IDENTITY_RAW[..] {
        return Trust::Trusted;
    }
    let h = hex(raw);
    match learned.iter().find(|p| p.identity == h) {
        Some(p) => Trust::Learned(p.clone()),
        None => Trust::Unknown,
    }
}

/// Adds a profile after a verified success (an existing entry for the same identity is kept, not replaced). Writes a new file next to
/// the old one and renames it, so a failure leaves the old file as it was.
pub fn add(path: &Path, p: LearnedProfile) -> Result<bool, String> {
    if !valid_identity(&p.identity) {
        return Err(format!("identity {} is not 18 bytes of upper-case hex", p.identity));
    }
    let mut list = load(path)?;
    if list.iter().any(|x| x.identity == p.identity) {
        return Ok(false);
    }
    list.push(p);
    let f = ProfileFile { schema: SCHEMA.to_string(), learned: list };
    let text = serde_json::to_string_pretty(&f).map_err(|e| e.to_string())?;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {}", d.display(), e))?;
    }
    let tmp = path.with_extension("json.new");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {}", tmp.display(), e))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {}", path.display(), e))?;
    Ok(true)
}

/// The sentence the owner types: trusted and learned `WRITE <image8> TO <port>`; unknown with the override
/// `UNKNOWN <identity8> WRITE <image8> TO <port>`; unknown without the override: none (refused).
pub fn confirmation(trust: &Trust, identity_hex: &str, image_sha: &str, port: &str, allow_unknown: bool) -> Option<String> {
    let img = &image_sha[..8.min(image_sha.len())];
    match trust {
        Trust::Trusted | Trust::Learned(_) => Some(format!("WRITE {} TO {}", img, port)),
        Trust::Unknown if allow_unknown => Some(format!("UNKNOWN {} WRITE {} TO {}", &identity_hex[..8.min(identity_hex.len())], img, port)),
        Trust::Unknown => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("l99_profiles_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join(FILE_NAME)
    }

    fn other() -> Vec<u8> {
        let mut r = CAPTURED_IDENTITY_RAW.to_vec();
        r[1] = 0x16;
        r
    }

    #[test]
    fn the_captured_profile_is_trusted_and_others_are_unknown() {
        assert_eq!(classify(&CAPTURED_IDENTITY_RAW, &[]), Trust::Trusted);
        assert_eq!(classify(&other(), &[]), Trust::Unknown);
        assert_eq!(hex(&CAPTURED_IDENTITY_RAW), "011701248100BAEE504FAAEFFF0021AAEF00");
    }

    #[test]
    fn a_learned_profile_is_found_and_kept_once() {
        let p = tmp("learn");
        let lp = LearnedProfile { identity: hex(&other()), observed_verify_lag: 0x20000, learned_at: "2026-12-18 12:00:00".into(), image_sha256: "AB".repeat(32), image_crc32: "0x12345678".into() };
        assert_eq!(add(&p, lp.clone()), Ok(true));
        assert_eq!(add(&p, lp.clone()), Ok(false));
        let l = load(&p).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(classify(&other(), &l), Trust::Learned(lp));
    }

    #[test]
    fn a_broken_file_is_an_error_and_is_not_overwritten() {
        let p = tmp("broken");
        std::fs::write(&p, "{ not json").unwrap();
        assert!(load(&p).is_err());
        let lp = LearnedProfile { identity: hex(&other()), observed_verify_lag: 1, learned_at: "x".into(), image_sha256: "y".into(), image_crc32: "z".into() };
        assert!(add(&p, lp).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{ not json");
        assert!(load(&tmp("missing")).unwrap().is_empty());
    }

    #[test]
    fn the_confirmation_depends_on_the_trust() {
        let sha = "D252CAB890F798AA5CD169412E8F83A0F29934C50B8E30884732AFE911397AFC";
        let id = hex(&other());
        assert_eq!(confirmation(&Trust::Trusted, &id, sha, "COM4", false).unwrap(), "WRITE D252CAB8 TO COM4");
        assert_eq!(confirmation(&Trust::Unknown, &id, sha, "COM4", false), None);
        assert_eq!(confirmation(&Trust::Unknown, &id, sha, "COM4", true).unwrap(), format!("UNKNOWN {} WRITE D252CAB8 TO COM4", &id[..8]));
    }
}
