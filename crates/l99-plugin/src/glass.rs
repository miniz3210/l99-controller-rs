//! Global Glass: ONE setting for every page, ON by default.
//!
//! The setting is the `glass` value of `%APPDATA%\L99Live\home_layout.json` (the checkbox "Glass effect (all pages)" on the Designer's Skin tab saves it there).
//! When no value is saved, or the saved value is not true or false, Glass is ON (`DEFAULT_GLASS`). Home, Play, Real-Time Data, Numpad and Page 22 all follow this one setting;
//! a Page 22 brick has no Glass flag of its own any more (a `glass_enabled` that an old `layout.json` still carries is ignored). The Designer hands the value to the render tools as `--glass on|off`.

use serde_json::Value;
use std::path::Path;

pub const HOME_FILE: &str = "home_layout.json";

/// Glass when nothing is saved: ON.
pub const DEFAULT_GLASS: bool = true;

fn read_json(p: &Path) -> Option<Value> {
    let t = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

/// The saved global setting; None when the file is missing, unreadable, or has no true/false value.
pub fn read_global(dir: &Path) -> Option<bool> {
    read_json(&dir.join(HOME_FILE))?.get("glass")?.as_bool()
}

/// The global setting that applies: the saved one, else the default (ON).
pub fn global_or_default(dir: &Path) -> bool {
    read_global(dir).unwrap_or(DEFAULT_GLASS)
}

/// The Glass setting of a Home layout (a posted layout or the content of the file): its value, else ON.
pub fn home_effective(v: &Value) -> bool {
    v.get("glass").and_then(|g| g.as_bool()).unwrap_or(DEFAULT_GLASS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("l99_glass_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(dir: &Path, name: &str, v: &Value) {
        std::fs::write(dir.join(name), serde_json::to_vec_pretty(v).unwrap()).unwrap();
    }

    #[test]
    fn glass_is_on_when_nothing_is_saved() {
        let d = temp("default");
        assert!(DEFAULT_GLASS);
        assert_eq!(read_global(&d), None);
        assert!(global_or_default(&d));
        write(&d, HOME_FILE, &json!({ "cols": 4 }));
        assert_eq!(read_global(&d), None);
        assert!(global_or_default(&d));
        write(&d, HOME_FILE, &json!({ "glass": false }));
        assert_eq!(read_global(&d), Some(false));
        assert!(!global_or_default(&d));
        write(&d, HOME_FILE, &json!({ "glass": true }));
        assert!(global_or_default(&d));
        write(&d, HOME_FILE, &json!({ "glass": "yes" }));
        assert_eq!(read_global(&d), None);
        assert!(global_or_default(&d), "a value that is not true or false means the default");
        std::fs::write(d.join(HOME_FILE), "\u{feff}{\"glass\": false}").unwrap();
        assert_eq!(read_global(&d), Some(false), "a byte order mark is ignored");
        std::fs::write(d.join(HOME_FILE), "not json").unwrap();
        assert_eq!(read_global(&d), None);
        assert!(global_or_default(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_home_layout_without_a_value_means_glass_on() {
        assert!(home_effective(&json!({})));
        assert!(home_effective(&json!({ "glass": true })));
        assert!(!home_effective(&json!({ "glass": false })));
        assert!(home_effective(&json!({ "glass": "yes" })), "a value that is not true or false means the default");
        assert!(home_effective(&json!({ "cols": 4, "bricks": [] })));
    }
}


// ---- round 19b: the saved Background dimming (`bg_dim` of home_layout.json), read like the Glass setting ---------------------------------------------
/// Background dimming when nothing is saved: 30 percent (the same value as the render code uses).
pub const DEFAULT_BG_DIM: i32 = l99_core::pages::DEFAULT_BG_DIM;

fn bg_dim_value(v: &Value) -> Option<i32> {
    let d = v.get("bg_dim")?.as_i64()?;
    if (0..=100).contains(&d) {
        Some(d as i32)
    } else {
        None
    }
}

/// The saved Background dimming; None when the file is missing, unreadable, or has no whole number from 0 to 100 under bg_dim.
pub fn read_bg_dim(dir: &Path) -> Option<i32> {
    bg_dim_value(&read_json(&dir.join(HOME_FILE))?)
}

/// The Background dimming that applies: the saved one, else the default (30 percent).
pub fn bg_dim_or_default(dir: &Path) -> i32 {
    read_bg_dim(dir).unwrap_or(DEFAULT_BG_DIM)
}

#[cfg(test)]
mod bg_dim_tests {
    use super::*;
    use serde_json::json;

    fn temp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("l99_bgdim_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_dimming_is_thirty_percent_when_nothing_usable_is_saved() {
        let d = temp("default");
        assert_eq!(read_bg_dim(&d), None);
        assert_eq!(bg_dim_or_default(&d), 30);
        std::fs::write(d.join(HOME_FILE), serde_json::to_vec(&json!({ "cols": 4 })).unwrap()).unwrap();
        assert_eq!(read_bg_dim(&d), None);
        for bad in [json!({ "bg_dim": 101 }), json!({ "bg_dim": -3 }), json!({ "bg_dim": "40" }), json!({ "bg_dim": 40.5 })] {
            std::fs::write(d.join(HOME_FILE), serde_json::to_vec(&bad).unwrap()).unwrap();
            assert_eq!(read_bg_dim(&d), None, "{}", bad);
            assert_eq!(bg_dim_or_default(&d), 30);
        }
        std::fs::write(d.join(HOME_FILE), "not json").unwrap();
        assert_eq!(bg_dim_or_default(&d), 30);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_saved_dimming_from_0_to_100_is_used() {
        let d = temp("saved");
        for v in [0, 1, 45, 99, 100] {
            std::fs::write(d.join(HOME_FILE), serde_json::to_vec(&json!({ "glass": false, "bg_dim": v })).unwrap()).unwrap();
            assert_eq!(read_bg_dim(&d), Some(v));
            assert_eq!(bg_dim_or_default(&d), v);
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
