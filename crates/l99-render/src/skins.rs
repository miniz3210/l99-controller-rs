//! Finding skins: the five built-in skins and the user's Skin Pack files (docs/SKINS.md).
//!
//! The folder is `%APPDATA%\L99Live\skins`, or the folder named by the environment variable `L99_SKINS_DIR`. Every `*.json` file in it is
//! read as a Skin Pack and checked by `l99_core::skin::parse_skin_pack`. A file that fails is skipped and the reasons are reported;
//! a missing folder is not a problem. Files larger than 160 KiB are not read (a skin with a picture is about 90 KiB).

use l99_core::skin::{self, norm_name, parse_skin_pack, SkinParams};
use std::path::{Path, PathBuf};

pub const MAX_FILE_BYTES: u64 = 160 * 1024;

/// The folder with the user's Skin Pack files.
pub fn user_dir() -> Option<PathBuf> {
    if let Ok(d) = std::env::var("L99_SKINS_DIR") {
        if !d.trim().is_empty() {
            return Some(PathBuf::from(d));
        }
    }
    std::env::var("APPDATA").ok().map(|a| PathBuf::from(a).join("L99Live").join("skins"))
}

/// Every valid skin of a folder (in file name order) and one line for every problem found.
pub fn load_dir(dir: &Path) -> (Vec<SkinParams>, Vec<String>) {
    let mut skins: Vec<SkinParams> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return (skins, problems),
    };
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        let is_json = p.extension().map(|x| x.to_string_lossy().to_lowercase() == "json").unwrap_or(false);
        if p.is_file() && is_json {
            files.push(p);
        }
    }
    files.sort();
    for p in files.iter() {
        let fname = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let len = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        if len > MAX_FILE_BYTES {
            problems.push(format!("{}: larger than {} bytes, skipped", fname, MAX_FILE_BYTES));
            continue;
        }
        let text = match std::fs::read_to_string(p) {
            Ok(t) => t,
            Err(e) => {
                problems.push(format!("{}: {}", fname, e));
                continue;
            }
        };
        match parse_skin_pack(&text) {
            Ok(s) => {
                if let Some(p) = s.picture {
                    let readable = match crate::canvas::decode_png(&p.png) {
                        Ok((w, h, _)) if w == 320 && h == 480 => Ok(()),
                        Ok((w, h, _)) => Err(format!("the picture is {} x {} pixels, it must be 320 x 480", w, h)),
                        Err(e) => Err(e),
                    };
                    if let Err(e) = readable {
                        problems.push(format!("{}: the picture cannot be read: {}", fname, e));
                        continue;
                    }
                }
                let used = skins.iter().any(|o| norm_name(o.name) == norm_name(s.name));
                if used {
                    problems.push(format!("{}: the name '{}' is already used by another file, skipped", fname, s.name));
                } else {
                    skins.push(s);
                }
            }
            Err(list) => {
                for m in list {
                    problems.push(format!("{}: {}", fname, m));
                }
            }
        }
    }
    (skins, problems)
}

/// A built-in skin, else a skin of the given folder.
pub fn find_in(name: &str, dir: Option<&Path>) -> Option<SkinParams> {
    if let Some(s) = skin::by_name(name) {
        return Some(s);
    }
    let d = dir?;
    let want = norm_name(name);
    load_dir(d).0.into_iter().find(|s| norm_name(s.name) == want)
}

/// A built-in skin, else a skin of the user's folder.
pub fn find(name: &str) -> Option<SkinParams> {
    let d = user_dir();
    find_in(name, d.as_deref())
}

/// The built-in skins followed by the user's, and the problems found in the user's folder.
pub fn all_with_user() -> (Vec<SkinParams>, Vec<String>) {
    let mut v = skin::all();
    match user_dir() {
        Some(d) => {
            let (u, p) = load_dir(&d);
            v.extend(u);
            (v, p)
        }
        None => (v, Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use l99_core::skin::{BarShape, SkinMode};

    const GOOD: &str = r##"{"schema":"l99-skin-pack-v1","name":"Sunset","mode":"neon","bar":"chamfer","bg":"#140a14","panel":"#26142a","rim":"#ff7ac8","accent":"#ff7ac8","secondary":"#ffb86b","text":"#fff2fa","sub":"#c79bb8"}"##;
    const MINT: &str = r##"{"schema":"l99-skin-pack-v1","name":"Mint","mode":"flat","bg":"#0b1512","panel":"#14261f","rim":"#7ee0c1","accent":"#7ee0c1","secondary":"#bdf3e1","text":"#f2fffa","sub":"#9dc2b6"}"##;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("l99_skins_test_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("temp folder");
        d
    }

    #[test]
    fn a_missing_folder_is_not_a_problem() {
        let (s, p) = load_dir(Path::new("this_folder_does_not_exist_l99"));
        assert!(s.is_empty() && p.is_empty());
        assert!(find_in("Preset 3", None).is_some());
        assert!(find_in("Sunset", None).is_none());
    }

    #[test]
    fn valid_files_are_loaded_in_name_order_and_found_by_name() {
        let d = temp_dir("valid");
        std::fs::write(d.join("b_mint.json"), MINT).unwrap();
        std::fs::write(d.join("a_sunset.JSON"), GOOD).unwrap();
        std::fs::write(d.join("notes.txt"), "not a skin").unwrap();
        let (s, p) = load_dir(&d);
        assert!(p.is_empty(), "{:?}", p);
        let names: Vec<&str> = s.iter().map(|x| x.name).collect();
        assert_eq!(names, vec!["Sunset", "Mint"]);
        assert_eq!((s[0].mode, s[0].bar), (SkinMode::Neon, BarShape::Chamfer));
        assert_eq!((s[1].mode, s[1].bar), (SkinMode::Flat, BarShape::Soft));
        let f = find_in("sunset", Some(&d)).expect("found by a lower case name");
        assert_eq!(f.accent, [255.0, 122.0, 200.0]);
        assert!(find_in("MINT", Some(&d)).is_some());
        // a built-in skin is found first
        assert_eq!(find_in("Preset 3", Some(&d)).unwrap().name, "Preset 3");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn broken_files_are_skipped_with_their_file_name_in_the_message() {
        let d = temp_dir("broken");
        std::fs::write(d.join("good.json"), GOOD).unwrap();
        std::fs::write(d.join("broken.json"), "{ nope").unwrap();
        std::fs::write(d.join("reserved.json"), GOOD.replace("Sunset", "Preset 3")).unwrap();
        std::fs::write(d.join("dim.json"), GOOD.replace("Sunset", "Dim").replace("#fff2fa", "#6b7d8a")).unwrap();
        let (s, p) = load_dir(&d);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].name, "Sunset");
        assert!(p.iter().any(|x| x.starts_with("broken.json: not valid JSON")), "{:?}", p);
        assert!(p.iter().any(|x| x.starts_with("reserved.json:") && x.contains("built-in")), "{:?}", p);
        assert!(p.iter().any(|x| x.starts_with("dim.json:") && x.contains("text on panel")), "{:?}", p);
        assert!(find_in("Dim", Some(&d)).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_same_name_in_two_files_is_used_once() {
        let d = temp_dir("twice");
        std::fs::write(d.join("one.json"), GOOD).unwrap();
        std::fs::write(d.join("two.json"), GOOD).unwrap();
        let (s, p) = load_dir(&d);
        assert_eq!(s.len(), 1);
        assert!(p.iter().any(|x| x.starts_with("two.json:") && x.contains("already used")), "{:?}", p);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_that_is_too_large_is_not_read() {
        let d = temp_dir("large");
        let big = format!("{}{}", GOOD, " ".repeat(170 * 1024));
        std::fs::write(d.join("big.json"), big).unwrap();
        let (s, p) = load_dir(&d);
        assert!(s.is_empty());
        assert!(p.iter().any(|x| x.starts_with("big.json: larger than")), "{:?}", p);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn all_with_user_starts_with_the_five_built_in_skins() {
        let (v, _p) = all_with_user();
        assert!(v.len() >= 5);
        assert_eq!(v[0].name, "Factory");
        assert_eq!(v[4].name, "Gaming 3D");
    }
}


#[cfg(test)]
mod pic_tests {
    use super::*;

    const HEAD: &str = r##"{"schema":"l99-skin-pack-v2","name":"Pic","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8""##;
    const PIC: &str = "iVBORw0KGgoAAAANSUhEUgAAAUAAAAHgCAMAAADjUkR2AAAADFBMVEXIHh4eyB4eHsjw8PAVNgmMAAAB8UlEQVR42u3QMQEAIAwDsAH+PfP37c5EQmYAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHWoCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECEShQoEAEChQoEIECBQoUiECBAgUiUKBAgQgUKFAgAgUKFIhAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECycBLRaBAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUCACBQoUiECBAgUiUKBAgQgUKFCgQAQKFCgQgQIFCkSgQIECEShQoEAEChQoEIECBQpEoECBAhEoUKBABAoUKBCBAgUKRKBAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUCACBQoUSAY+KgIFChQoEIECBQpEoECBAhEoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECBSJQoECBCBQoUCACBQoUiECBAgUiUKBAgQgUKFAgAgUKFIhAgQIFIlCgQIEIFChQIAIFChQoEIECBQpEoECBAhEoUKBABAoUKBCBAgUKRKBAgQIRKFCgQMIHtXKELqIRWCQAAAAASUVORK5CYII=";
    const PIC_CUT: &str = "iVBORw0KGgoAAAANSUhEUgAAAUAAAAHgCAMAAADjUkR2AAAADFBMVEXIHh4eyB4eHsjw8PAVNgmMAAAB8UlEQVR42u3QMQEAIAwDsAH+PfP37c5EQmYAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHWoCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECEShQoEAEChQoEIECBQoUiECBAgUiUKBAgQgUKFAgAgUKFIhAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUKBABAoUKBCBAgUKRKBAgQIRKFCgQAQKFCgQgQIFCkSgQIECycBLRaBAgQIFIlCgQIEIFChQIAIFChSIQIECBSJQoECBCBQoUCACBQoUiECBAg==";

    fn pack(name: &str, b64: &str) -> String {
        format!("{},\"picture\":{{\"png\":\"{}\"}}}}", HEAD.replace("\"Pic\"", &format!("\"{}\"", name)), b64)
    }

    #[test]
    fn a_skin_with_a_picture_is_loaded_and_one_whose_picture_cannot_be_read_is_refused() {
        let d = std::env::temp_dir().join(format!("l99_skins_pic_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("Good.json"), pack("Good Pic", PIC)).unwrap();
        std::fs::write(d.join("Cut.json"), pack("Cut Pic", PIC_CUT)).unwrap();
        let (skins, problems) = load_dir(&d);
        assert_eq!(skins.len(), 1, "{:?}", problems);
        assert_eq!(skins[0].name, "Good Pic");
        assert!(skins[0].picture.is_some());
        assert!(problems.iter().any(|p| p.starts_with("Cut.json: the picture cannot be read")), "{:?}", problems);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_size_limit_of_a_skin_file_leaves_room_for_a_picture() {
        assert!(MAX_FILE_BYTES >= 160 * 1024);
        assert!((pack("Good Pic", PIC).len() as u64) < MAX_FILE_BYTES);
    }
}
