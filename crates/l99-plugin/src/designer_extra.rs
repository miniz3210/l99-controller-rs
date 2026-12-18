//! The Designer's Firmware and Live tabs: the HTTP routes behind them.
//!
//! The routes are called from the plugin's `designer_route` after its Host check (127.0.0.1 or localhost with the plugin's port) and only for
//! requests with a JSON body. Two groups:
//!   * `/api/firmware...`: check the user's original screen image and build OFFLINE images with the status bar of a skin. Files only; nothing is flashed.
//!   * `/api/live...`: the settings of the live data sender, a preview of the packet (no device), and the two actions that touch the keyboard:
//!     switching the sender on and sending one packet. Both need `"confirm": true` in the request; the page asks the user first.
//! The weather API key can be stored but is never returned.

use crate::designer_render::ensure_fonts;
use crate::firmware_build::{build_trusted, BuildReport};
use crate::live::{self, runner};
use crate::live_config;
use l99_fw::hash::sha256_hex;
use l99_fw::interface::{STOCK_SHA256, STOCK_SIZE};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Extra<'a> {
    /// the L99Live folder
    pub dir: &'a Path,
    /// the folder with (or for) the embedded font
    pub fonts: &'a Path,
}

type Reply = Option<(&'static str, Value)>;

fn ok(v: Value) -> Reply {
    Some(("200 OK", v))
}

fn bad(code: &str) -> Reply {
    Some(("400 Bad Request", json!({ "error": code })))
}

fn bad_with(code: &str, detail: &str) -> Reply {
    Some(("400 Bad Request", json!({ "error": code, "detail": detail })))
}

fn fail(code: &str, detail: &str) -> Reply {
    Some(("500 Internal Server Error", json!({ "error": code, "detail": detail })))
}

pub static BUILDING: AtomicBool = AtomicBool::new(false);

/// Clears the "an image is being built" flag when it goes out of scope, also if the build panics.
struct BuildGuard;

impl Drop for BuildGuard {
    fn drop(&mut self) {
        BUILDING.store(false, Ordering::SeqCst);
    }
}

// ---------------------------------------------------------------------------------------------------- firmware
fn fw_dir(dir: &Path) -> PathBuf {
    dir.join("firmware")
}

fn fw_state_file(dir: &Path) -> PathBuf {
    fw_dir(dir).join("firmware.json")
}

fn fw_out_dir(dir: &Path) -> PathBuf {
    fw_dir(dir).join("out")
}

fn read_state(dir: &Path) -> Value {
    std::fs::read_to_string(fw_state_file(dir)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

fn write_state(dir: &Path, v: &Value) -> Result<(), String> {
    std::fs::create_dir_all(fw_dir(dir)).map_err(|e| e.to_string())?;
    let tmp = fw_dir(dir).join("firmware.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v).unwrap_or_default()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, fw_state_file(dir)).map_err(|e| e.to_string())
}

fn list_images(dir: &Path) -> Vec<Value> {
    let mut v: Vec<(String, u64, u64)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(fw_out_dir(dir)) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !(name.starts_with("OFFLINE_ONLY_") && name.ends_with("_NOT_FOR_FLASH.bin")) {
                continue;
            }
            if let Ok(m) = e.metadata() {
                let secs = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
                v.push((name, m.len(), secs));
            }
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().take(30).map(|(n, s, t)| json!({ "name": n, "size": s, "modified_unix": t })).collect()
}

fn skin_names() -> Vec<String> {
    l99_render::skins::all_with_user().0.iter().map(|s| s.name.to_string()).collect()
}

fn firmware_json(dir: &Path) -> Value {
    let st = read_state(dir);
    let path = st.get("original_path").and_then(|p| p.as_str()).map(|s| s.to_string());
    let exists = path.as_ref().map(|p| Path::new(p).is_file()).unwrap_or(false);
    json!({
        "original": {
            "path": path,
            "exists": exists,
            "verified_sha256": st.get("sha256").cloned().unwrap_or(Value::Null),
            "verified_at": st.get("verified_at").cloned().unwrap_or(Value::Null),
            "copy_kept": st.get("copy_kept").cloned().unwrap_or(Value::Bool(false)),
            "trusted_sha256": STOCK_SHA256,
            "trusted_size": STOCK_SIZE
        },
        "skins": skin_names(),
        "images": list_images(dir),
        "out_dir": fw_out_dir(dir).to_string_lossy(),
        "notice": "Offline only: this tab builds files. Nothing is flashed or sent to the device from here."
    })
}

/// Check a file against the trusted original: size and SHA-256.
fn verify_original(path: &Path) -> Result<String, (String, String)> {
    let meta = std::fs::metadata(path).map_err(|e| ("NOT_A_FILE".to_string(), e.to_string()))?;
    if !meta.is_file() {
        return Err(("NOT_A_FILE".to_string(), path.display().to_string()));
    }
    if meta.len() as usize != STOCK_SIZE {
        return Err(("WRONG_SIZE".to_string(), format!("{} bytes, the trusted original has {}", meta.len(), STOCK_SIZE)));
    }
    let bytes = std::fs::read(path).map_err(|e| ("READ_FAILED".to_string(), e.to_string()))?;
    let sha = sha256_hex(&bytes);
    if sha != STOCK_SHA256 {
        return Err(("NOT_TRUSTED".to_string(), format!("SHA-256 {} is not the trusted value", sha)));
    }
    Ok(sha)
}

fn route_firmware_original(x: &Extra, body: &[u8]) -> Reply {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return bad("INVALID_JSON");
    };
    let Some(p) = v.get("path").and_then(|p| p.as_str()) else {
        return bad("PATH_REQUIRED");
    };
    let p = p.trim().trim_matches('"');
    if p.is_empty() || p.len() > 400 || !p.to_lowercase().ends_with(".bin") {
        return bad_with("PATH_INVALID", "the path must end with .bin");
    }
    let keep = v.get("keep_copy").and_then(|k| k.as_bool()).unwrap_or(true);
    let path = PathBuf::from(p);
    let sha = match verify_original(&path) {
        Ok(s) => s,
        Err((code, detail)) => return bad_with(&code, &detail),
    };
    let mut use_path = path.clone();
    let mut copy_kept = false;
    if keep {
        let dest_dir = fw_dir(x.dir).join("stock");
        let dest = dest_dir.join(format!("UartTFT-II_Flash-{}.bin", &sha[..8]));
        if let Err(e) = std::fs::create_dir_all(&dest_dir) {
            return fail("COPY_FAILED", &e.to_string());
        }
        if dest.is_file() && verify_original(&dest).is_ok() {
            use_path = dest;
            copy_kept = true;
        } else if !dest.exists() {
            if let Err(e) = std::fs::copy(&path, &dest) {
                return fail("COPY_FAILED", &e.to_string());
            }
            match verify_original(&dest) {
                Ok(_) => {
                    use_path = dest;
                    copy_kept = true;
                }
                Err((code, detail)) => {
                    let _ = std::fs::remove_file(&dest);
                    return fail("COPY_NOT_VERIFIED", &format!("{} {}", code, detail));
                }
            }
        } else {
            return fail("COPY_FAILED", "a different file with the copy's name exists; it was not touched");
        }
    }
    let state = json!({
        "original_path": use_path.to_string_lossy(),
        "sha256": sha,
        "verified_at": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "copy_kept": copy_kept
    });
    if let Err(e) = write_state(x.dir, &state) {
        return fail("SAVE_FAILED", &e);
    }
    ok(firmware_json(x.dir))
}

fn report_json(r: &BuildReport) -> Value {
    json!({
        "ok": r.ok,
        "skin": r.skin,
        "lines": r.lines,
        "sha256": r.sha256,
        "crc32": format!("0x{:08X}", r.crc32),
        "size": r.size,
        "image": r.image.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string())
    })
}

fn route_firmware_build(x: &Extra, body: &[u8]) -> Reply {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return bad("INVALID_JSON");
    };
    let Some(name) = v.get("skin").and_then(|s| s.as_str()) else {
        return bad("SKIN_REQUIRED");
    };
    let Some(sk) = l99_render::skins::find(name) else {
        return bad("UNKNOWN_SKIN");
    };
    let dry = v.get("dry_run").and_then(|d| d.as_bool()).unwrap_or(false);
    let st = read_state(x.dir);
    let Some(orig) = st.get("original_path").and_then(|p| p.as_str()) else {
        return Some(("409 Conflict", json!({ "error": "NO_ORIGINAL", "detail": "verify the original image first" })));
    };
    let fonts = match ensure_fonts(x.fonts) {
        Ok(f) => f,
        Err(e) => return fail("FONTS_NOT_AVAILABLE", &e),
    };
    if BUILDING.swap(true, Ordering::SeqCst) {
        return Some(("409 Conflict", json!({ "error": "BUSY", "detail": "an image is being built" })));
    }
    let _guard = BuildGuard;
    let out = fw_out_dir(x.dir);
    let staging = out.join("staging");
    if !dry {
        // an earlier build that was interrupted may have left an image in the staging folder: it is never a finished image
        let _ = crate::flash_ui::clear_staging(x.dir);
    }
    let mut report = build_trusted(Path::new(orig), &fonts, &sk, if dry { None } else { Some(staging.as_path()) });
    let mut replaced: Vec<String> = Vec::new();
    if !dry && report.ok {
        if let Some(staged) = report.image.clone() {
            // the new image becomes THE custom firmware: it is moved into place first, and only then are the older ones removed
            match crate::flash_ui::adopt_image(x.dir, &staged) {
                Ok(names) => {
                    replaced = names;
                    report.image = Some(out.join(staged.file_name().unwrap_or(std::ffi::OsStr::new(""))));
                }
                Err(e) => {
                    report.ok = false;
                    report.image = None;
                    report.lines.push(format!("BLOCKED: {}", e));
                }
            }
        }
    }
    for l in report.lines.iter_mut() {
        *l = crate::flash_ui::scrub_line(l, &staging, &out);
    }
    let mut j = report_json(&report);
    j["dry_run"] = Value::Bool(dry);
    j["replaced"] = json!(replaced);
    j["state"] = firmware_json(x.dir);
    ok(j)
}

// ---------------------------------------------------------------------------------------------------- live
fn live_json(dir: &Path) -> Value {
    let cfg = live_config::load_from(dir);
    json!({
        "config": serde_json::to_value(&cfg).unwrap_or(Value::Null),
        "has_key": live::has_key("openweathermap"),
        "state": serde_json::to_value(runner().state()).unwrap_or(Value::Null),
        "device": "wired keyboard 0C45:800A (vendor collection 0xFF13:1) when the cable mode is used, otherwise the 2.4G dongle 05AC:024F (vendor collection 0xFF60:0x61; clock, stats and weather; counted only when the keyboard answers). Bluetooth is not supported. The vendor program DeviceDriver.exe must be closed.",
        "default_off": "Live sending is off until you switch it on here; nothing is sent while it is off."
    })
}

fn confirmed(v: &Value) -> bool {
    v.get("confirm").and_then(|c| c.as_bool()).unwrap_or(false)
}

fn route_live_config(x: &Extra, body: &[u8]) -> Reply {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return bad("INVALID_JSON");
    };
    let mut cfg = live_config::load_from(x.dir);
    let was_enabled = cfg.enabled;
    let notes = match live_config::apply_update(&mut cfg, &v) {
        Ok(n) => n,
        Err(e) => return bad_with("SETTINGS_REFUSED", &e),
    };
    if cfg.enabled && !was_enabled && !confirmed(&v) {
        return bad_with("CONFIRM_REQUIRED", "switching live sending on needs confirm: true");
    }
    if let Err(e) = live_config::save_to(x.dir, &cfg) {
        return fail("SAVE_FAILED", &e);
    }
    if cfg.enabled {
        if let Err(e) = runner().start(x.dir.to_path_buf()) {
            return fail("START_FAILED", &e);
        }
    } else {
        runner().stop();
    }
    let mut j = live_json(x.dir);
    j["notes"] = json!(notes);
    ok(j)
}

fn route_live_key(body: &[u8]) -> Reply {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return bad("INVALID_JSON");
    };
    let provider = v.get("provider").and_then(|p| p.as_str()).unwrap_or("openweathermap");
    let Some(key) = v.get("key").and_then(|k| k.as_str()) else {
        return bad("KEY_REQUIRED");
    };
    if let Some(p) = live::key_problem(provider, key) {
        return bad_with("KEY_REFUSED", &p);
    }
    match live::set_key(provider, key) {
        Ok(()) => ok(json!({ "stored": true, "has_key": live::has_key(provider) })),
        Err(e) => fail("KEY_NOT_STORED", &e),
    }
}

/// Handle a request of the Firmware or Live tab. `None` means the path is not one of ours.
pub fn route(method: &str, path: &str, is_json: bool, body: &[u8], x: &Extra) -> Reply {
    let post = method == "POST";
    if post && !is_json {
        return Some(("415 Unsupported Media Type", json!({ "error": "JSON_REQUIRED" })));
    }
    match (method, path) {
        ("GET", "/api/firmware") => ok(firmware_json(x.dir)),
        ("POST", "/api/firmware/original") => route_firmware_original(x, body),
        ("POST", "/api/firmware/build") => route_firmware_build(x, body),
        ("GET", "/api/live") => ok(live_json(x.dir)),
        ("POST", "/api/live/config") => route_live_config(x, body),
        ("POST", "/api/live/key") => route_live_key(body),
        ("POST", "/api/live/preview") => ok(live::preview(x.dir)),
        ("POST", "/api/live/search") => Some(crate::live_search::run(body)),
        ("POST", "/api/live/send-once") => {
            let v = serde_json::from_slice::<Value>(body).unwrap_or(Value::Null);
            if !confirmed(&v) {
                return bad_with("CONFIRM_REQUIRED", "sending one packet to the keyboard needs confirm: true");
            }
            match live::send_once(x.dir) {
                Ok(msg) => ok(json!({ "sent": true, "detail": msg, "state": serde_json::to_value(runner().state()).unwrap_or(Value::Null) })),
                Err(e) => Some(("502 Bad Gateway", json!({ "error": "SEND_FAILED", "detail": e }))),
            }
        }
        ("POST", "/api/live/stop") => {
            let mut cfg = live_config::load_from(x.dir);
            cfg.enabled = false;
            if let Err(e) = live_config::save_to(x.dir, &cfg) {
                return fail("SAVE_FAILED", &e);
            }
            runner().stop();
            ok(live_json(x.dir))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("l99_designer_extra_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn call(dir: &Path, method: &str, path: &str, body: &str) -> (&'static str, Value) {
        let fonts = dir.join("fonts");
        let x = Extra { dir, fonts: &fonts };
        route(method, path, true, body.as_bytes(), &x).unwrap_or(("404 Not Found", json!({ "error": "NOT_FOUND" })))
    }

    #[test]
    fn paths_that_are_not_ours_are_not_handled() {
        let d = temp("other");
        let fonts = d.join("f");
        let x = Extra { dir: &d, fonts: &fonts };
        assert!(route("GET", "/api/state", true, b"", &x).is_none());
        assert!(route("GET", "/api/firmware/nope", true, b"", &x).is_none());
        assert!(route("POST", "/api/live/nope", true, b"{}", &x).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_post_without_json_is_refused() {
        let d = temp("json");
        let fonts = d.join("f");
        let x = Extra { dir: &d, fonts: &fonts };
        for p in ["/api/firmware/original", "/api/firmware/build", "/api/live/config", "/api/live/key", "/api/live/send-once", "/api/live/preview", "/api/live/stop"].iter() {
            let r = route("POST", p, false, b"{}", &x).unwrap();
            assert_eq!(r.0, "415 Unsupported Media Type", "{}", p);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_firmware_state_lists_skins_and_no_original_at_first() {
        let d = temp("fwstate");
        let (s, v) = call(&d, "GET", "/api/firmware", "");
        assert_eq!(s, "200 OK");
        assert_eq!(v["original"]["path"], Value::Null);
        assert_eq!(v["original"]["exists"], false);
        assert_eq!(v["original"]["trusted_sha256"], STOCK_SHA256);
        assert!(v["skins"].as_array().unwrap().iter().any(|n| n == "Preset 3"));
        assert_eq!(v["images"].as_array().unwrap().len(), 0);
        assert!(v["notice"].as_str().unwrap().contains("Nothing is flashed"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_original_that_is_wrong_is_refused_with_the_reason_and_nothing_is_saved() {
        let d = temp("fworig");
        for (body, code) in [
            (r#"{}"#, "PATH_REQUIRED"),
            (r#"{"path":""}"#, "PATH_INVALID"),
            (r#"{"path":"C:\\x\\file.txt"}"#, "PATH_INVALID"),
            (r#"{"path":"C:\\this\\does\\not\\exist.bin"}"#, "NOT_A_FILE"),
        ]
        .iter()
        {
            let (s, v) = call(&d, "POST", "/api/firmware/original", body);
            assert_eq!(s, "400 Bad Request", "{}", body);
            assert_eq!(v["error"], *code, "{}", body);
        }
        let small = d.join("small.bin");
        std::fs::write(&small, b"not a screen image").unwrap();
        let body = json!({ "path": small.to_string_lossy() }).to_string();
        let (s, v) = call(&d, "POST", "/api/firmware/original", &body);
        assert_eq!(s, "400 Bad Request");
        assert_eq!(v["error"], "WRONG_SIZE");
        assert!(!fw_state_file(&d).exists());
        let (s2, v2) = call(&d, "POST", "/api/firmware/original", "not json");
        assert_eq!((s2, v2["error"].as_str().unwrap()), ("400 Bad Request", "INVALID_JSON"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_build_needs_a_verified_original_and_a_known_skin() {
        let d = temp("fwbuild");
        let (s, v) = call(&d, "POST", "/api/firmware/build", r#"{"skin":"Preset 3"}"#);
        assert_eq!((s, v["error"].as_str().unwrap()), ("409 Conflict", "NO_ORIGINAL"));
        let (s, v) = call(&d, "POST", "/api/firmware/build", r#"{"skin":"No such skin"}"#);
        assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "UNKNOWN_SKIN"));
        let (s, v) = call(&d, "POST", "/api/firmware/build", r#"{}"#);
        assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "SKIN_REQUIRED"));
        assert!(!fw_out_dir(&d).exists(), "nothing is written");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn built_images_are_listed_by_their_names_only() {
        let d = temp("fwlist");
        let out = fw_out_dir(&d);
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("OFFLINE_ONLY_STATUSBAR_Preset_3_20261214-100000_NOT_FOR_FLASH.bin"), b"abc").unwrap();
        std::fs::write(out.join("something_else.bin"), b"abc").unwrap();
        std::fs::write(out.join("notes.txt"), b"abc").unwrap();
        let (_s, v) = call(&d, "GET", "/api/firmware", "");
        let imgs = v["images"].as_array().unwrap();
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0]["size"], 3);
        assert!(imgs[0]["name"].as_str().unwrap().ends_with("_NOT_FOR_FLASH.bin"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn live_settings_are_saved_and_checked_and_nothing_is_switched_on_by_default() {
        let d = temp("livecfg");
        let (s, v) = call(&d, "POST", "/api/live/config", r#"{"fahrenheit":true,"lat":40.7,"lon":-74.0}"#);
        assert_eq!(s, "200 OK");
        assert_eq!(v["config"]["fahrenheit"], true);
        assert_eq!(v["config"]["enabled"], false);
        assert_eq!(live_config::load_from(&d).lat, Some(40.7));
        let (s, v) = call(&d, "POST", "/api/live/config", r#"{"lat":123.0}"#);
        assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "SETTINGS_REFUSED"));
        assert_eq!(live_config::load_from(&d).lat, Some(40.7), "a refused change changes nothing");
        let (s, v) = call(&d, "POST", "/api/live/config", r#"{"nonsense":1}"#);
        assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "SETTINGS_REFUSED"));
        assert!(!runner().state().running);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn switching_live_sending_on_needs_a_confirmation_and_is_refused_without_one() {
        let d = temp("liveon");
        let (s, v) = call(&d, "POST", "/api/live/config", r#"{"enabled":true}"#);
        assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "CONFIRM_REQUIRED"));
        assert!(!live_config::load_from(&d).enabled, "nothing was saved");
        assert!(!runner().state().running, "nothing was started");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_single_send_needs_a_confirmation_and_never_runs_without_one() {
        let d = temp("livesend");
        for body in [r#"{}"#, r#"{"confirm":false}"#, r#"{"confirm":"yes"}"#, "not json"].iter() {
            let (s, v) = call(&d, "POST", "/api/live/send-once", body);
            assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "CONFIRM_REQUIRED"), "{}", body);
        }
        assert_eq!(runner().state().sends_ok + runner().state().sends_failed, 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn keys_are_checked_first_and_never_echoed() {
        let d = temp("livekey");
        for (body, code) in [(r#"{}"#, "KEY_REQUIRED"), (r#"{"key":"short"}"#, "KEY_REFUSED"), (r#"{"provider":"x","key":"0123456789abcdef"}"#, "KEY_REFUSED")].iter() {
            let (s, v) = call(&d, "POST", "/api/live/key", body);
            assert_eq!(s, "400 Bad Request", "{}", body);
            assert_eq!(v["error"], *code);
            assert!(!v.to_string().contains("0123456789abcdef"));
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_live_state_reports_the_device_limits_and_no_secrets() {
        let d = temp("livestate");
        let (s, v) = call(&d, "GET", "/api/live", "");
        assert_eq!(s, "200 OK");
        assert!(v["device"].as_str().unwrap().contains("2.4G dongle"));
        assert_eq!(v["config"]["enabled"], false);
        assert!(v["has_key"].is_boolean());
        assert!(v["config"].get("api_key").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stopping_turns_the_saved_switch_off() {
        let d = temp("livestop");
        let mut c = live_config::Config::default();
        c.enabled = true;
        live_config::save_to(&d, &c).unwrap();
        let (s, v) = call(&d, "POST", "/api/live/stop", "{}");
        assert_eq!(s, "200 OK");
        assert_eq!(v["config"]["enabled"], false);
        assert!(!live_config::load_from(&d).enabled);
        let _ = std::fs::remove_dir_all(&d);
    }
}
