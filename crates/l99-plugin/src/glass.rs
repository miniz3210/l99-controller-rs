//! Global Glass: ONE setting for every page, ON by default.
//!
//! The setting is the `glass` value of `%APPDATA%\L99Live\home_layout.json` (the checkbox "Glass effect (all pages)" on the Designer's Skin tab saves it there).
//! When no value is saved, or the saved value is not true or false, Glass is ON (`DEFAULT_GLASS`). A Page 22 brick without a Glass flag counts as ON too.
//! Home, Play, Real-Time Data and Numpad follow the setting directly (`home_effective` for a posted Home layout). Page 22 keeps a Glass flag on every brick in `layout.json` (the Python screen builder
//! reads them), so this module makes the bricks follow the global setting:
//!   * `effective_page22`: what a Page 22 preview draws. If the bricks agree with each other (all on or all off) that is used, so an unsaved choice of the
//!     Skin tab shows at once; if they disagree (older layouts with per-brick Glass) the global setting wins.
//!   * `sync`: after the user saves page settings or a layout, every brick of `layout.json` is set to the global value (a backup is kept first, the file is
//!     replaced atomically, nothing is written when the bricks already agree).
//!   * `apply`: the one-click unification. It saves the chosen value as the global setting in `home_layout.json` (backup first) and then runs `sync`.
//! Nothing here runs by itself and nothing talks to a device. The Designer calls it through `/api/glass`, `/api/glass/sync` and `/api/glass/apply`.

use serde_json::{json, Value};
use std::path::Path;

pub const HOME_FILE: &str = "home_layout.json";
pub const LAYOUT_FILE: &str = "layout.json";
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

fn bricks_of(v: &Value) -> Option<&Vec<Value>> {
    let l = v.get("layout").unwrap_or(v);
    l.get("bricks")?.as_array()
}

fn brick_glass(b: &Value) -> bool {
    b.get("glass_enabled").and_then(|g| g.as_bool()).unwrap_or(DEFAULT_GLASS)
}

/// (number of bricks, number of bricks with Glass on) of a Page 22 layout (`{"layout":{"bricks":[..]}}` or `{"bricks":[..]}`).
/// A brick without a flag counts as ON.
pub fn brick_flags(v: &Value) -> (usize, usize) {
    match bricks_of(v) {
        Some(b) => (b.len(), b.iter().filter(|x| brick_glass(x)).count()),
        None => (0, 0),
    }
}

/// What a Page 22 preview draws (see the module text).
pub fn effective_page22(dir: &Path, layout: &Value) -> bool {
    let (n, on) = brick_flags(layout);
    if n > 0 && (on == 0 || on == n) {
        return on == n;
    }
    global_or_default(dir)
}

/// Set the Glass flag of every brick; returns how many bricks changed (a missing flag counts as a change, it is written).
pub fn set_all(v: &mut Value, glass: bool) -> usize {
    let has_layout = v.get("layout").is_some();
    let target = if has_layout { &mut v["layout"] } else { v };
    let mut n = 0usize;
    if let Some(arr) = target.get_mut("bricks").and_then(|b| b.as_array_mut()) {
        for b in arr.iter_mut() {
            if let Some(o) = b.as_object_mut() {
                let cur = o.get("glass_enabled").and_then(|g| g.as_bool());
                if cur != Some(glass) {
                    o.insert("glass_enabled".to_string(), Value::Bool(glass));
                    n += 1;
                }
            }
        }
    }
    n
}

fn on_off(g: bool) -> &'static str {
    if g {
        "ON"
    } else {
        "OFF"
    }
}

/// The state for the Designer: the global setting, what Page 22 has, and a sentence to show.
pub fn state(dir: &Path) -> Value {
    let global = read_global(dir);
    let eff = global.unwrap_or(DEFAULT_GLASS);
    let layout = read_json(&dir.join(LAYOUT_FILE));
    let (n, on) = layout.as_ref().map(brick_flags).unwrap_or((0, 0));
    let consistent = n == 0 || (eff && on == n) || (!eff && on == 0);
    let how = if global.is_some() { "" } else { " (default, no setting saved yet)" };
    let message = if consistent {
        if n == 0 {
            format!("Glass is {} for the pages{} (no Page 22 layout is saved yet).", on_off(eff), how)
        } else {
            format!("Glass is {} for all pages{}.", on_off(eff), how)
        }
    } else {
        format!(
            "Pages differ: Home, Play, Real-Time Data and Numpad follow the setting ({}), Page 22 has Glass on for {} of {} bricks. Press Save page settings to make every page the same.",
            on_off(eff),
            on,
            n
        )
    };
    json!({
        "global": global,
        "effective": eff,
        "default": DEFAULT_GLASS,
        "page22_bricks": n,
        "page22_on": on,
        "consistent": consistent,
        "message": message
    })
}

/// Copy `name` to `<name>.pre_global_glass_<time>` (a counter is added when that name exists); returns the backup's file name.
fn backup(dir: &Path, name: &str) -> Result<String, String> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    for k in 0..10u32 {
        let bn = if k == 0 { format!("{}.pre_global_glass_{}", name, stamp) } else { format!("{}.pre_global_glass_{}_{}", name, stamp, k + 1) };
        let bak = dir.join(&bn);
        if !bak.exists() {
            std::fs::copy(dir.join(name), &bak).map_err(|e| format!("BACKUP_FAILED: {}", e))?;
            return Ok(bn);
        }
    }
    Err("BACKUP_FAILED: too many backups with the same time".to_string())
}

/// Make every brick of `layout.json` follow the global setting (the saved one, else ON). Returns what happened.
pub fn sync(dir: &Path) -> Result<Value, String> {
    let g = global_or_default(dir);
    let path = dir.join(LAYOUT_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return Ok(json!({ "changed": 0, "global": g, "backup": Value::Null, "note": "no Page 22 layout is saved", "state": state(dir) })),
    };
    let mut v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("LAYOUT_NOT_JSON: {}", e))?;
    let changed = set_all(&mut v, g);
    let mut bak: Option<String> = None;
    if changed > 0 {
        bak = Some(backup(dir, LAYOUT_FILE)?);
        let tmp = dir.join("layout.json.tmp");
        let bytes = serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, bytes).map_err(|e| format!("WRITE_FAILED: {}", e))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("WRITE_FAILED: {}", e))?;
    }
    Ok(json!({ "changed": changed, "global": g, "backup": bak, "state": state(dir) }))
}

/// The one-click unification: save `glass` as the global setting in `home_layout.json` (backup first, atomic write, everything else in the file kept)
/// and make every Page 22 brick follow it. Returns what changed and the backups made. Needs a saved Home layout (`NO_HOME_LAYOUT` otherwise).
pub fn apply(dir: &Path, glass: bool) -> Result<Value, String> {
    let hp = dir.join(HOME_FILE);
    let text = std::fs::read_to_string(&hp).map_err(|_| "NO_HOME_LAYOUT".to_string())?;
    let mut v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("HOME_NOT_JSON: {}", e))?;
    if !v.is_object() {
        return Err("HOME_NOT_OBJECT".to_string());
    }
    let mut backups: Vec<String> = Vec::new();
    let mut home_changed = false;
    if v.get("glass").and_then(|g| g.as_bool()) != Some(glass) {
        backups.push(backup(dir, HOME_FILE)?);
        v["glass"] = Value::Bool(glass);
        let tmp = dir.join("home_layout.json.tmp");
        let bytes = serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, bytes).map_err(|e| format!("WRITE_FAILED: {}", e))?;
        std::fs::rename(&tmp, &hp).map_err(|e| format!("WRITE_FAILED: {}", e))?;
        home_changed = true;
    }
    let s = sync(dir)?;
    if let Some(b) = s.get("backup").and_then(|b| b.as_str()) {
        backups.push(b.to_string());
    }
    Ok(json!({ "home_changed": home_changed, "bricks_changed": s["changed"].clone(), "backups": backups, "global": glass, "state": state(dir) }))
}

/// The Designer's routes `/api/glass`, `/api/glass/sync` and `/api/glass/apply`. `None` means the path is not ours.
pub fn route(method: &str, path: &str, is_json: bool, body: &[u8], dir: &Path) -> Option<(&'static str, Value)> {
    match (method, path) {
        ("GET", "/api/glass") => Some(("200 OK", state(dir))),
        ("POST", "/api/glass/sync") => {
            if !is_json {
                return Some(("415 Unsupported Media Type", json!({ "error": "JSON_REQUIRED" })));
            }
            match sync(dir) {
                Ok(v) => Some(("200 OK", v)),
                Err(e) => Some(("500 Internal Server Error", json!({ "error": "SYNC_FAILED", "detail": e }))),
            }
        }
        ("POST", "/api/glass/apply") => {
            if !is_json {
                return Some(("415 Unsupported Media Type", json!({ "error": "JSON_REQUIRED" })));
            }
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            if v.get("confirm").and_then(|c| c.as_bool()) != Some(true) {
                return Some(("400 Bad Request", json!({ "error": "CONFIRM_REQUIRED", "detail": "applying Glass to every page changes your saved settings and needs confirm: true" })));
            }
            let glass = v.get("glass").and_then(|g| g.as_bool()).unwrap_or(DEFAULT_GLASS);
            match apply(dir, glass) {
                Ok(r) => Some(("200 OK", r)),
                Err(e) if e == "NO_HOME_LAYOUT" => Some(("409 Conflict", json!({ "error": e, "detail": "no Home layout is saved yet; save the Home tab once first" }))),
                Err(e) => Some(("500 Internal Server Error", json!({ "error": "APPLY_FAILED", "detail": e }))),
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("l99_glass_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn layout(flags: &[Option<bool>]) -> Value {
        let bricks: Vec<Value> = flags
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let mut b = json!({ "brick_id": format!("b{:02}", i), "btn_id": i, "grid_x": i, "grid_y": 0, "grid_width": 1, "grid_height": 1 });
                if let Some(g) = f {
                    b["glass_enabled"] = Value::Bool(*g);
                }
                b
            })
            .collect();
        json!({ "layout": { "name": "t", "grid": { "rows": 3, "columns": 4 }, "bricks": bricks } })
    }

    fn home(glass: Option<bool>) -> Value {
        let mut v = json!({ "cols": 4, "rows": 3, "bricks": [ { "app": "play", "x": 0, "y": 0, "w": 2, "h": 1 } ], "headers": {} });
        if let Some(g) = glass {
            v["glass"] = Value::Bool(g);
        }
        v
    }

    fn write(dir: &Path, name: &str, v: &Value) {
        std::fs::write(dir.join(name), serde_json::to_vec_pretty(v).unwrap()).unwrap();
    }

    fn read(dir: &Path, name: &str) -> Value {
        serde_json::from_str(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap()
    }

    fn backups(dir: &Path, prefix: &str) -> usize {
        std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(prefix)).count()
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

    #[test]
    fn a_brick_without_a_flag_counts_as_on_in_both_layout_shapes() {
        assert_eq!(brick_flags(&layout(&[Some(true), Some(false), None, Some(true)])), (4, 3));
        assert_eq!(brick_flags(&json!({ "bricks": [ { "glass_enabled": true }, {} ] })), (2, 2));
        assert_eq!(brick_flags(&json!({ "bricks": [ { "glass_enabled": false }, {} ] })), (2, 1));
        assert_eq!(brick_flags(&json!({})), (0, 0));
        assert_eq!(brick_flags(&json!({ "layout": { "bricks": [] } })), (0, 0));
        assert_eq!(brick_flags(&json!({ "bricks": "no" })), (0, 0));
    }

    #[test]
    fn a_preview_follows_the_bricks_when_they_agree_and_the_global_setting_when_they_do_not() {
        let d = temp("effective");
        // nothing saved: the default is ON, bricks that agree decide, a mix follows the default
        assert!(effective_page22(&d, &layout(&[Some(true), Some(true)])));
        assert!(!effective_page22(&d, &layout(&[Some(false), Some(false)])));
        assert!(effective_page22(&d, &layout(&[Some(false), None])));
        assert!(effective_page22(&d, &layout(&[Some(true), Some(false)])));
        assert!(effective_page22(&d, &layout(&[])));
        assert!(effective_page22(&d, &layout(&[None, None])));
        // saved OFF: a mix is OFF, bricks that agree are never overruled (an unsaved choice of the Skin tab)
        write(&d, HOME_FILE, &json!({ "glass": false }));
        assert!(!effective_page22(&d, &layout(&[Some(true), Some(false)])));
        assert!(effective_page22(&d, &layout(&[Some(true), Some(true)])));
        assert!(!effective_page22(&d, &layout(&[])));
        // saved ON
        write(&d, HOME_FILE, &json!({ "glass": true }));
        assert!(effective_page22(&d, &layout(&[Some(true), Some(false)])));
        assert!(!effective_page22(&d, &layout(&[Some(false), Some(false)])));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn set_all_changes_only_what_differs_and_writes_missing_flags() {
        let mut v = layout(&[Some(true), Some(false), None]);
        assert_eq!(set_all(&mut v, true), 2);
        assert_eq!(brick_flags(&v), (3, 3));
        assert_eq!(set_all(&mut v, true), 0);
        assert_eq!(set_all(&mut v, false), 3);
        assert_eq!(brick_flags(&v), (3, 0));
        let mut flat = json!({ "bricks": [ { "glass_enabled": true }, { "btn_id": 1 } ] });
        assert_eq!(set_all(&mut flat, false), 2);
        assert_eq!(flat["bricks"][1]["glass_enabled"], false);
        assert_eq!(flat["bricks"][1]["btn_id"], 1, "other fields are kept");
        let mut none = json!({ "layout": { "grid": {} } });
        assert_eq!(set_all(&mut none, true), 0);
    }

    #[test]
    fn the_state_tells_what_is_consistent_and_what_is_not() {
        let d = temp("state");
        let s = state(&d);
        assert_eq!(s["global"], Value::Null);
        assert_eq!(s["effective"], true);
        assert_eq!(s["default"], true);
        assert_eq!(s["consistent"], true);
        assert!(s["message"].as_str().unwrap().contains("default, no setting saved yet"));
        write(&d, HOME_FILE, &json!({ "glass": false }));
        let s = state(&d);
        assert_eq!((s["global"].clone(), s["consistent"].clone()), (json!(false), json!(true)));
        assert!(s["message"].as_str().unwrap().contains("no Page 22 layout"));
        write(&d, LAYOUT_FILE, &layout(&[Some(true), Some(true), Some(false)]));
        let s = state(&d);
        assert_eq!((s["page22_bricks"].as_u64(), s["page22_on"].as_u64()), (Some(3), Some(2)));
        assert_eq!(s["consistent"], false);
        assert!(s["message"].as_str().unwrap().contains("Page 22 has Glass on for 2 of 3 bricks"));
        assert!(s["message"].as_str().unwrap().contains("Press Save page settings"));
        write(&d, LAYOUT_FILE, &layout(&[Some(false), Some(false)]));
        assert_eq!(state(&d)["message"], "Glass is OFF for all pages.");
        write(&d, HOME_FILE, &json!({ "glass": true }));
        assert_eq!(state(&d)["consistent"], false);
        write(&d, LAYOUT_FILE, &layout(&[Some(true), Some(true)]));
        assert_eq!(state(&d)["message"], "Glass is ON for all pages.");
        // nothing saved for Home but every brick on: consistent with the default
        write(&d, HOME_FILE, &home(None));
        let s = state(&d);
        assert_eq!(s["consistent"], true);
        assert!(s["message"].as_str().unwrap().contains("ON for all pages (default"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_sync_makes_every_brick_follow_the_global_setting_and_keeps_a_backup() {
        let d = temp("sync");
        write(&d, HOME_FILE, &json!({ "glass": false }));
        let original = layout(&[Some(true), Some(true), Some(false), None]);
        write(&d, LAYOUT_FILE, &original);
        let r = sync(&d).unwrap();
        assert_eq!(r["changed"], 3);
        assert_eq!(r["state"]["consistent"], true);
        let after = read(&d, LAYOUT_FILE);
        assert_eq!(brick_flags(&after), (4, 0));
        assert_eq!(after["layout"]["name"], "t", "everything else in the file is kept");
        assert_eq!(after["layout"]["bricks"][3]["btn_id"], 3);
        let bak = r["backup"].as_str().expect("a backup name").to_string();
        assert!(bak.starts_with("layout.json.pre_global_glass_"));
        assert_eq!(read(&d, &bak), original);
        assert!(!d.join("layout.json.tmp").exists());
        // the same again: nothing to do, nothing written
        let r2 = sync(&d).unwrap();
        assert_eq!(r2["changed"], 0);
        assert_eq!(r2["backup"], Value::Null);
        assert_eq!(backups(&d, "layout.json.pre_global_glass_"), 1);
        // the other way
        write(&d, HOME_FILE, &json!({ "glass": true }));
        let r3 = sync(&d).unwrap();
        assert_eq!(r3["changed"], 4);
        assert_eq!(brick_flags(&read(&d, LAYOUT_FILE)), (4, 4));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn without_a_saved_setting_a_sync_uses_the_default_on() {
        let d = temp("sync_default");
        write(&d, LAYOUT_FILE, &layout(&[Some(false), Some(false), None]));
        let r = sync(&d).unwrap();
        assert_eq!(r["global"], true);
        assert_eq!(r["changed"], 3);
        assert_eq!(brick_flags(&read(&d, LAYOUT_FILE)), (3, 3));
        // no layout file: nothing happens and no file is invented
        let e = temp("sync_nolayout");
        write(&e, HOME_FILE, &json!({ "glass": true }));
        let r = sync(&e).unwrap();
        assert_eq!(r["changed"], 0);
        assert!(!e.join(LAYOUT_FILE).exists());
        // a broken layout is reported and left as it is
        let f = temp("sync_broken");
        std::fs::write(f.join(LAYOUT_FILE), "{ broken").unwrap();
        assert!(sync(&f).unwrap_err().starts_with("LAYOUT_NOT_JSON"));
        assert_eq!(std::fs::read_to_string(f.join(LAYOUT_FILE)).unwrap(), "{ broken");
        for p in [&d, &e, &f].iter() {
            let _ = std::fs::remove_dir_all(p);
        }
    }

    #[test]
    fn apply_saves_the_setting_and_unifies_every_page_with_backups() {
        let d = temp("apply");
        let h0 = home(Some(false));
        write(&d, HOME_FILE, &h0);
        write(&d, LAYOUT_FILE, &layout(&[Some(true), Some(false), None]));
        let r = apply(&d, true).unwrap();
        assert_eq!(r["home_changed"], true);
        assert_eq!(r["bricks_changed"], 2);
        assert_eq!(r["backups"].as_array().unwrap().len(), 2);
        assert_eq!(r["global"], true);
        assert_eq!(r["state"]["consistent"], true);
        let h1 = read(&d, HOME_FILE);
        assert_eq!(h1["glass"], true);
        assert_eq!(h1["cols"], 4);
        assert_eq!(h1["bricks"].as_array().unwrap().len(), 1, "the rest of the Home layout is kept");
        assert_eq!(brick_flags(&read(&d, LAYOUT_FILE)), (3, 3));
        // the Home backup is the file as it was
        let names: Vec<String> = r["backups"].as_array().unwrap().iter().map(|b| b.as_str().unwrap().to_string()).collect();
        let hb = names.iter().find(|n| n.starts_with("home_layout.json.pre_global_glass_")).expect("a Home backup");
        assert_eq!(read(&d, hb), h0);
        assert!(names.iter().any(|n| n.starts_with("layout.json.pre_global_glass_")));
        assert!(!d.join("home_layout.json.tmp").exists());
        // the same again: nothing changes and no new backup is made
        let r2 = apply(&d, true).unwrap();
        assert_eq!((r2["home_changed"].clone(), r2["bricks_changed"].clone()), (json!(false), json!(0)));
        assert_eq!(r2["backups"].as_array().unwrap().len(), 0);
        assert_eq!(backups(&d, "home_layout.json.pre_global_glass_"), 1);
        // the other way
        let r3 = apply(&d, false).unwrap();
        assert_eq!((r3["home_changed"].clone(), r3["bricks_changed"].clone()), (json!(true), json!(3)));
        assert_eq!(read(&d, HOME_FILE)["glass"], false);
        assert_eq!(brick_flags(&read(&d, LAYOUT_FILE)), (3, 0));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn apply_when_home_already_agrees_only_changes_the_bricks() {
        let d = temp("apply_bricks");
        write(&d, HOME_FILE, &home(Some(true)));
        write(&d, LAYOUT_FILE, &layout(&[Some(true), Some(false)]));
        let r = apply(&d, true).unwrap();
        assert_eq!((r["home_changed"].clone(), r["bricks_changed"].clone()), (json!(false), json!(1)));
        assert_eq!(r["backups"].as_array().unwrap().len(), 1);
        assert_eq!(backups(&d, "home_layout.json.pre_global_glass_"), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn apply_without_a_usable_home_layout_changes_nothing() {
        let d = temp("apply_none");
        write(&d, LAYOUT_FILE, &layout(&[Some(false)]));
        let before = std::fs::read(d.join(LAYOUT_FILE)).unwrap();
        assert_eq!(apply(&d, true).unwrap_err(), "NO_HOME_LAYOUT");
        assert_eq!(std::fs::read(d.join(LAYOUT_FILE)).unwrap(), before);
        std::fs::write(d.join(HOME_FILE), "[1, 2]").unwrap();
        assert_eq!(apply(&d, true).unwrap_err(), "HOME_NOT_OBJECT");
        std::fs::write(d.join(HOME_FILE), "{ nope").unwrap();
        assert!(apply(&d, true).unwrap_err().starts_with("HOME_NOT_JSON"));
        assert_eq!(std::fs::read(d.join(LAYOUT_FILE)).unwrap(), before);
        assert_eq!(std::fs::read_to_string(d.join(HOME_FILE)).unwrap(), "{ nope");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_routes_answer_and_refuse_what_they_should() {
        let d = temp("route");
        let (s, v) = route("GET", "/api/glass", false, b"", &d).unwrap();
        assert_eq!((s, v["consistent"].clone()), ("200 OK", json!(true)));
        assert_eq!(route("POST", "/api/glass/sync", false, b"{}", &d).unwrap().0, "415 Unsupported Media Type");
        assert_eq!(route("POST", "/api/glass/apply", false, b"{}", &d).unwrap().0, "415 Unsupported Media Type");
        // a sync with nothing saved is fine (the default applies)
        assert_eq!(route("POST", "/api/glass/sync", true, b"{}", &d).unwrap().0, "200 OK");
        // apply needs the confirmation
        for body in [&b"{}"[..], &b"{\"confirm\":false}"[..], &b"{\"confirm\":\"yes\"}"[..], &b"not json"[..]].iter() {
            let (s, v) = route("POST", "/api/glass/apply", true, body, &d).unwrap();
            assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "CONFIRM_REQUIRED"));
        }
        // and a saved Home layout
        let (s, v) = route("POST", "/api/glass/apply", true, b"{\"confirm\":true}", &d).unwrap();
        assert_eq!((s, v["error"].as_str().unwrap()), ("409 Conflict", "NO_HOME_LAYOUT"));
        write(&d, HOME_FILE, &home(Some(false)));
        write(&d, LAYOUT_FILE, &layout(&[Some(false), Some(false)]));
        let (s, v) = route("POST", "/api/glass/apply", true, b"{\"confirm\":true}", &d).unwrap();
        assert_eq!(s, "200 OK");
        assert_eq!((v["global"].clone(), v["bricks_changed"].clone(), v["state"]["consistent"].clone()), (json!(true), json!(2), json!(true)));
        // an explicit value is honoured
        let (s, v) = route("POST", "/api/glass/apply", true, b"{\"confirm\":true,\"glass\":false}", &d).unwrap();
        assert_eq!((s, v["global"].clone()), ("200 OK", json!(false)));
        assert_eq!(read(&d, HOME_FILE)["glass"], false);
        assert!(route("GET", "/api/other", true, b"", &d).is_none());
        assert!(route("DELETE", "/api/glass", true, b"", &d).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
