//! The Designer's Firmware tab, server side: the user's STOCK firmware, the images built from it, the check before a flash, and the routes behind them.
//!
//! THIS VERSION NEVER FLASHES AND NEVER OPENS A DEVICE. It keeps the verified stock file, lists the offline images, and re-checks an image against the
//! stock file (an independent check: the image must be exactly the stock firmware with the status bar sprites found in the image applied to it). The flash itself is shown by the page as a SIMULATION.
//!
//! Stock: the user opens their original `UartTFT-II_Flash.bin` in the browser; the page checks the hash, then sends the file in pieces
//! (`/api/flash/stock/begin`, `chunk`, `finish`). The plugin hashes the pieces as they arrive and accepts the file only when size and SHA-256 equal the trusted
//! original; then it is kept in `%APPDATA%\L99Live\firmware\stock` and the time of the check is recorded (`stock.json`), so the file does not have to be opened again.
//! Paths shown to the user use `%USERPROFILE%` instead of the account name.

use l99_fw::hash::{crc32_screen, sha256_hex};
use l99_fw::interface::{InterfaceFile, Profile, STOCK_SHA256, STOCK_SIZE};
use l99_fw::statusbar::{apply, gate, Sprite};
use l99_render::fonts::Fonts;
use l99_render::statusbar::catalogue;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// What a flash is expected to take until a real flash has been measured: 10 minutes (the owner's figure). After a real flash the last measured speed is used (`estimate_json`).
pub const ASSUMED_FLASH_SECONDS: u32 = 600;
/// Size of the pieces the page sends (the plugin's request limit is 1 MiB; a piece travels as base64 text).
pub const CHUNK_BYTES: usize = 512 * 1024;
/// A piece as base64 text may be at most this long (512 KiB becomes 699,052 characters).
pub const MAX_CHUNK_B64: usize = 700_000;

type Failure = (&'static str, String);

fn fail<T>(code: &'static str, detail: impl Into<String>) -> Result<T, Failure> {
    Err((code, detail.into()))
}

/// The one firmware the plugin trusts (size and SHA-256 of the original screen image).
#[derive(Clone, Debug)]
pub struct Trust {
    pub size: usize,
    pub sha256: String,
    pub label: &'static str,
}

impl Trust {
    pub fn production() -> Trust {
        Trust { size: STOCK_SIZE, sha256: STOCK_SHA256.to_string(), label: "Chinese 1.0.1.4" }
    }
}

// ---------------------------------------------------------------------------------------------------- paths
pub fn fw_dir(dir: &Path) -> PathBuf {
    dir.join("firmware")
}

pub fn stock_dir(dir: &Path) -> PathBuf {
    fw_dir(dir).join("stock")
}

pub fn out_dir(dir: &Path) -> PathBuf {
    fw_dir(dir).join("out")
}

fn stock_record(dir: &Path) -> PathBuf {
    fw_dir(dir).join("stock.json")
}

fn compat_state(dir: &Path) -> PathBuf {
    fw_dir(dir).join("firmware.json")
}

/// A path as it is shown to the user: the profile folder is written `%USERPROFILE%`, so the account name is not shown (the match ignores letter case and the slash direction).
pub fn display_path_with(p: &str, userprofile: Option<&str>) -> String {
    if let Some(up) = userprofile {
        let up_n = up.trim_end_matches(|c| c == '\\' || c == '/').replace('/', "\\");
        let p_n = p.replace('/', "\\");
        if !up_n.is_empty() {
            if let Some(head) = p_n.get(..up_n.len()) {
                if head.eq_ignore_ascii_case(&up_n) {
                    let rest = &p_n[up_n.len()..];
                    if rest.is_empty() || rest.starts_with('\\') {
                        return format!("%USERPROFILE%{}", rest);
                    }
                }
            }
        }
    }
    p.to_string()
}

pub fn display_path(p: &Path) -> String {
    display_path_with(&p.to_string_lossy(), std::env::var("USERPROFILE").ok().as_deref())
}

fn now_text() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn hex_upper(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02X}", b)).collect::<String>()
}

fn write_json_atomic(path: &Path, v: &Value) -> Result<(), String> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v).unwrap_or_default()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn read_json(path: &Path) -> Option<Value> {
    let t = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

fn hash_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex_upper(h.finalize().as_slice()))
}

// ---------------------------------------------------------------------------------------------------- the stock record
/// Record a verified stock file: `stock.json` (what this tab uses) and `firmware.json` (what the offline image build reads, as before).
fn record_stock(dir: &Path, file: &Path, trust: &Trust, problem: Option<&str>) -> Result<(), String> {
    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let when = now_text();
    let rec = json!({
        "path": file.to_string_lossy(),
        "file": name,
        "sha256": trust.sha256,
        "size": trust.size,
        "verified_at": when,
        "problem": problem
    });
    write_json_atomic(&stock_record(dir), &rec)?;
    if problem.is_none() {
        let compat = json!({ "original_path": file.to_string_lossy(), "sha256": trust.sha256, "verified_at": when, "copy_kept": true });
        write_json_atomic(&compat_state(dir), &compat)?;
    }
    Ok(())
}

/// The state of the stock firmware: present, verified, when, and why not.
pub fn stock_json(dir: &Path, trust: &Trust) -> Value {
    let sdir = display_path(&stock_dir(dir));
    let rec = read_json(&stock_record(dir));
    let Some(r) = rec else {
        // an earlier version of this tab only wrote firmware.json: accept it when it names a file in the stock folder with the trusted size
        if let Some(c) = read_json(&compat_state(dir)) {
            let p = c.get("original_path").and_then(|p| p.as_str()).map(PathBuf::from);
            let same = c.get("sha256").and_then(|s| s.as_str()).map(|s| s.eq_ignore_ascii_case(&trust.sha256)).unwrap_or(false);
            if let Some(p) = p {
                if same && p.starts_with(stock_dir(dir)) && std::fs::metadata(&p).map(|m| m.len() as usize == trust.size).unwrap_or(false) {
                    return json!({
                        "present": true, "verified": true, "file": p.file_name().map(|n| n.to_string_lossy().to_string()),
                        "sha256": trust.sha256, "size": trust.size, "verified_at": c.get("verified_at").cloned().unwrap_or(Value::Null),
                        "dir_display": sdir, "problem": Value::Null
                    });
                }
            }
        }
        return json!({ "present": false, "verified": false, "dir_display": sdir });
    };
    let path = r.get("path").and_then(|p| p.as_str()).map(PathBuf::from).unwrap_or_default();
    let mut problem: Option<String> = r.get("problem").and_then(|p| p.as_str()).map(|s| s.to_string());
    let meta = std::fs::metadata(&path);
    if problem.is_none() {
        match meta {
            Err(_) => problem = Some("the stock file is missing".to_string()),
            Ok(m) => {
                if m.len() as usize != trust.size {
                    problem = Some(format!("the stock file has {} bytes, expected {}", m.len(), trust.size));
                } else if !r.get("sha256").and_then(|s| s.as_str()).map(|s| s.eq_ignore_ascii_case(&trust.sha256)).unwrap_or(false) {
                    problem = Some("the recorded hash is not the trusted one".to_string());
                }
            }
        }
    }
    json!({
        "present": path.is_file(), "verified": problem.is_none(),
        "file": r.get("file").cloned().unwrap_or(Value::Null), "sha256": r.get("sha256").cloned().unwrap_or(Value::Null),
        "size": r.get("size").cloned().unwrap_or(Value::Null), "verified_at": r.get("verified_at").cloned().unwrap_or(Value::Null),
        "dir_display": sdir, "problem": problem
    })
}

fn stock_path_verified(dir: &Path, trust: &Trust) -> Result<PathBuf, Failure> {
    let j = stock_json(dir, trust);
    if j["verified"] != json!(true) {
        return fail("NO_STOCK", "the stock firmware is not verified yet");
    }
    let r = read_json(&stock_record(dir)).or_else(|| read_json(&compat_state(dir)));
    let p = r.and_then(|r| r.get("path").or_else(|| r.get("original_path")).and_then(|p| p.as_str()).map(PathBuf::from));
    match p {
        Some(p) if p.is_file() => Ok(p),
        _ => fail("NO_STOCK", "the stock file was not found"),
    }
}

// ---------------------------------------------------------------------------------------------------- the images built here
pub fn image_name_ok(name: &str) -> bool {
    name.starts_with("OFFLINE_ONLY_")
        && name.ends_with("_NOT_FOR_FLASH.bin")
        && name.len() <= 160
        && !name.contains("..")
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b'.')
}

pub fn list_images(dir: &Path) -> Vec<Value> {
    let mut v: Vec<(String, u64, u64)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(out_dir(dir)) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !image_name_ok(&name) {
                continue;
            }
            if let Ok(m) = e.metadata() {
                let secs = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
                v.push((name, m.len(), secs));
            }
        }
    }
    v.sort_by(|a, b| b.2.cmp(&a.2).then(b.0.cmp(&a.0)));
    v.into_iter()
        .take(30)
        .map(|(n, s, t)| {
            let parsed = parse_image_name(&n);
            json!({
                "name": n,
                "size": s,
                "modified_unix": t,
                "skin_key": parsed.as_ref().map(|p| p.0.clone()),
                "skin_name": parsed.as_ref().map(|p| p.0.replace('_', " ")),
                "built_at": parsed.as_ref().map(|p| p.1.clone())
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------- the state for the page
pub fn state_json(dir: &Path, trust: &Trust) -> Value {
    let skins: Vec<String> = l99_render::skins::all_with_user().0.iter().map(|s| s.name.to_string()).collect();
    let last = read_json(&dir.join("flash_state.json"));
    json!({
        "mode": "SIMULATION",
        "trusted": { "sha256": trust.sha256, "size": trust.size, "label": trust.label },
        "stock": stock_json(dir, trust),
        "out_dir_display": display_path(&out_dir(dir)),
        "images": list_images(dir),
        "skins": skins,
        "estimate": estimate_json(last.as_ref(), trust.size),
        "chunk_bytes": CHUNK_BYTES,
        "last_flash": last
    })
}

/// The last successful flash that can give a speed: a record of `flash_state.json` with `result` "OK", `bytes` and `duration_s` (a real flash writes these; this version never flashes).
#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    pub time: String,
    pub duration_s: f64,
    pub bytes: f64,
    pub bytes_per_s: f64,
}

/// A record that gives a speed, or None. Values outside 1 MB and below, and 5 seconds to 2 hours, are not believed.
pub fn measured_flash(last: Option<&Value>) -> Option<Measured> {
    let r = last?;
    if r.get("result").and_then(|x| x.as_str()) != Some("OK") {
        return None;
    }
    let d = r.get("duration_s").and_then(|x| x.as_f64())?;
    let b = r.get("bytes").and_then(|x| x.as_f64())?;
    if !d.is_finite() || !b.is_finite() || !(5.0..=7200.0).contains(&d) || b < 1_000_000.0 {
        return None;
    }
    let when = r.get("time").and_then(|t| t.as_str()).unwrap_or("").to_string();
    Some(Measured { time: when, duration_s: d, bytes: b, bytes_per_s: b / d })
}

/// The expected time of a flash of `size` bytes: the owner's 10 minutes until a flash has been measured, then the speed of the last measured flash.
pub fn estimate_json(last: Option<&Value>, size: usize) -> Value {
    match measured_flash(last) {
        Some(m) => {
            let secs = ((size as f64) / m.bytes_per_s).round().clamp(1.0, 36_000.0) as u64;
            json!({
                "seconds": secs,
                "basis": "measured",
                "basis_text": "the speed of your last flash",
                "measured": { "time": m.time, "duration_s": m.duration_s, "bytes": m.bytes, "bytes_per_s": m.bytes_per_s }
            })
        }
        None => json!({ "seconds": ASSUMED_FLASH_SECONDS, "basis": "assumed", "basis_text": "10 minutes until a flash has been measured", "measured": Value::Null }),
    }
}

// ---------------------------------------------------------------------------------------------------- the upload of the stock file
struct Upload {
    id: String,
    expected: usize,
    received: usize,
    hasher: Sha256,
    part: PathBuf,
}

static UPLOAD: Mutex<Option<Upload>> = Mutex::new(None);
static UPLOAD_COUNTER: AtomicU64 = AtomicU64::new(1);

fn clear_upload(g: &mut Option<Upload>) {
    if let Some(u) = g.take() {
        let _ = std::fs::remove_file(&u.part);
    }
}

pub fn upload_begin(dir: &Path, trust: &Trust, name: &str, size: u64) -> Result<Value, Failure> {
    if !name.to_lowercase().ends_with(".bin") || name.len() > 200 || name.chars().any(|c| (c as u32) < 32) {
        return fail("NAME_REFUSED", "the file must be a .bin file");
    }
    if size as usize != trust.size {
        return fail("WRONG_SIZE", format!("this file has {} bytes, the trusted original has {}", size, trust.size));
    }
    let sdir = stock_dir(dir);
    std::fs::create_dir_all(&sdir).map_err(|e| ("IO_FAILED", e.to_string()))?;
    let part = sdir.join("incoming.part");
    let id = format!("{:x}-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0), UPLOAD_COUNTER.fetch_add(1, Ordering::SeqCst));
    let mut g = UPLOAD.lock().unwrap_or_else(|e| e.into_inner());
    clear_upload(&mut g);
    std::fs::File::create(&part).map_err(|e| ("IO_FAILED", e.to_string()))?;
    *g = Some(Upload { id: id.clone(), expected: trust.size, received: 0, hasher: Sha256::new(), part });
    Ok(json!({ "id": id, "chunk_bytes": CHUNK_BYTES }))
}

pub fn upload_chunk(id: &str, offset: u64, data_b64: &str) -> Result<Value, Failure> {
    use base64::Engine as _;
    if data_b64.len() > MAX_CHUNK_B64 {
        return fail("CHUNK_TOO_LARGE", "a piece may have at most about 512 KiB");
    }
    let mut g = UPLOAD.lock().unwrap_or_else(|e| e.into_inner());
    let Some(u) = g.as_mut() else {
        return fail("NO_UPLOAD", "no upload was started");
    };
    if u.id != id {
        return fail("NO_UPLOAD", "this is not the upload that is running");
    }
    if offset as usize != u.received {
        return fail("OFFSET_MISMATCH", format!("expected offset {}, got {}", u.received, offset));
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data_b64.as_bytes()).map_err(|_| ("BAD_BASE64", "the piece is not valid base64".to_string()))?;
    if bytes.is_empty() {
        return fail("EMPTY_CHUNK", "an empty piece");
    }
    if u.received + bytes.len() > u.expected {
        return fail("TOO_MUCH_DATA", "more data than the trusted size");
    }
    let mut f = std::fs::OpenOptions::new().append(true).open(&u.part).map_err(|e| ("IO_FAILED", e.to_string()))?;
    f.write_all(&bytes).map_err(|e| ("IO_FAILED", e.to_string()))?;
    u.hasher.update(&bytes);
    u.received += bytes.len();
    Ok(json!({ "received": u.received }))
}

pub fn upload_abort() {
    let mut g = UPLOAD.lock().unwrap_or_else(|e| e.into_inner());
    clear_upload(&mut g);
}

pub fn upload_finish(dir: &Path, trust: &Trust, id: &str) -> Result<Value, Failure> {
    let u = {
        let mut g = UPLOAD.lock().unwrap_or_else(|e| e.into_inner());
        let is_it = g.as_ref().map(|x| x.id == id).unwrap_or(false);
        if !is_it {
            return fail("NO_UPLOAD", "this is not the upload that is running");
        }
        match g.take() {
            Some(x) => x,
            None => return fail("NO_UPLOAD", "this is not the upload that is running"),
        }
    };
    if u.received != u.expected {
        let _ = std::fs::remove_file(&u.part);
        return fail("INCOMPLETE", format!("{} of {} bytes arrived", u.received, u.expected));
    }
    let sha = hex_upper(u.hasher.finalize().as_slice());
    if !sha.eq_ignore_ascii_case(&trust.sha256) {
        let _ = std::fs::remove_file(&u.part);
        return fail("NOT_TRUSTED", format!("SHA-256 {}... is not the trusted original", &sha[..16]));
    }
    let final_path = stock_dir(dir).join(format!("UartTFT-II_Flash-{}.bin", &sha[..8]));
    if final_path.is_file() {
        let _ = std::fs::remove_file(&u.part);
    } else {
        std::fs::rename(&u.part, &final_path).map_err(|e| ("IO_FAILED", e.to_string()))?;
    }
    record_stock(dir, &final_path, trust, None).map_err(|e| ("IO_FAILED", e))?;
    Ok(state_json(dir, trust))
}

/// Hash the stock file again on the PC and update the record (the time of the check, or the problem).
pub fn stock_recheck(dir: &Path, trust: &Trust) -> Result<Value, Failure> {
    let rec = read_json(&stock_record(dir));
    let path = rec.as_ref().and_then(|r| r.get("path")).and_then(|p| p.as_str()).map(PathBuf::from);
    let Some(path) = path else {
        return fail("NO_STOCK", "no stock file is recorded");
    };
    if !path.is_file() {
        record_stock(dir, &path, trust, Some("the stock file is missing")).map_err(|e| ("IO_FAILED", e))?;
        return Ok(state_json(dir, trust));
    }
    let sha = hash_file(&path).map_err(|e| ("IO_FAILED", e))?;
    let size_ok = std::fs::metadata(&path).map(|m| m.len() as usize == trust.size).unwrap_or(false);
    if size_ok && sha.eq_ignore_ascii_case(&trust.sha256) {
        record_stock(dir, &path, trust, None).map_err(|e| ("IO_FAILED", e))?;
    } else {
        record_stock(dir, &path, trust, Some("the stock file no longer has the trusted size and SHA-256")).map_err(|e| ("IO_FAILED", e))?;
    }
    Ok(state_json(dir, trust))
}

// ---------------------------------------------------------------------------------------------------- the check of an image against the stock file
#[derive(Clone, Debug)]
pub struct Gate {
    pub ok: bool,
    pub lines: Vec<String>,
}

fn gate_fail(line: String) -> Gate {
    Gate { ok: false, lines: vec![line] }
}

/// The independent check before a flash. The sprites of the 35 status bar icons are READ from the image; the same sprites are then applied to your stock firmware with the
/// patcher, and the result must equal the image byte for byte. So the image is proven to be "stock + these sprites" and nothing else: any other changed byte anywhere
/// (a page, a record, a descriptor of another icon, the bootloader area) shows up as a difference. The patcher's own output gate must pass as well.
/// An image that was not built by this tab (another tool, another order of the sprites) is refused, which is the safe answer.
pub fn gate_against_stock(stock: Vec<u8>, image: &[u8], profile: Profile, fonts_dir: &Path) -> Gate {
    if stock.len() != image.len() {
        return gate_fail(format!("the image has {} bytes, the stock firmware has {}", image.len(), stock.len()));
    }
    let fonts = match Fonts::load_dir(fonts_dir) {
        Ok(f) => f,
        Err(e) => return gate_fail(format!("the fonts could not be loaded: {}", e)),
    };
    let sk = match l99_core::skin::by_name("Factory") {
        Some(s) => s,
        None => return gate_fail("the built-in skin Factory was not found".to_string()),
    };
    let shapes: Vec<(usize, usize, usize)> = catalogue(&fonts, &sk).iter().map(|p| (p.icon as usize, p.layer.w, p.layer.h)).collect();
    // 1. the sprites that the image holds
    let mut sprites: Vec<Sprite> = Vec::new();
    {
        let mut ip = profile.clone();
        ip.stock_sha256 = None;
        ip.anchor = None;
        let img_f = match InterfaceFile::open_with(image.to_vec(), ip) {
            Ok(f) => f,
            Err(e) => return gate_fail(format!("the image does not have the structure of a screen image: {}", e)),
        };
        for (id, w, h) in shapes.iter() {
            match img_f.pixels(*id, 0) {
                Ok(px) => sprites.push(Sprite { id: *id, width: *w, height: *h, pixels: px }),
                Err(e) => return gate_fail(format!("icon {} cannot be read from the image: {}", id, e)),
            }
        }
    }
    // 2. the same sprites applied to the stock firmware
    let mut stock_f = match InterfaceFile::open_with(stock, profile) {
        Ok(f) => f,
        Err(e) => return gate_fail(format!("the stock firmware is not accepted: {}", e)),
    };
    let rep = match apply(&mut stock_f, &sprites) {
        Ok(r) => r,
        Err(e) => return gate_fail(format!("the sprites of the image do not fit your stock firmware: {}", e)),
    };
    let g = gate(&stock_f);
    if !g.ok {
        return Gate { ok: false, lines: g.lines.iter().map(|l| format!("the patcher's output gate fails: {}", l)).take(5).collect() };
    }
    // 3. the result must be the image
    let exp = stock_f.bytes();
    if exp.len() != image.len() {
        return gate_fail("the reproduced image has another size".to_string());
    }
    let mut bad: Vec<String> = Vec::new();
    let n = exp.len();
    let mut i = 0usize;
    'blocks: while i < n {
        let end = (i + 4096).min(n);
        if exp[i..end] == image[i..end] {
            i = end;
            continue;
        }
        for k in i..end {
            if exp[k] != image[k] {
                bad.push(format!("byte 0x{:08X} is not what stock + the image's sprites give", k));
                if bad.len() >= 5 {
                    break 'blocks;
                }
            }
        }
        i = end;
    }
    if !bad.is_empty() {
        return Gate { ok: false, lines: bad };
    }
    let mut lines = vec!["The image is exactly your stock firmware with the 35 status bar sprites found in the image applied to it (reproduced on this PC), and nothing else differs.".to_string()];
    for l in rep.lines().into_iter().take(3) {
        lines.push(l);
    }
    Gate { ok: true, lines }
}

/// The check before a flash: the image is one this program built (name and folder), has the trusted size, and passes the check against the verified stock file.
pub fn prepare_with(dir: &Path, trust: &Trust, profile: Profile, image: &str, fonts_dir: &Path) -> Result<Value, Failure> {
    if !image_name_ok(image) {
        return fail("IMAGE_REFUSED", "only images built by this tab can be flashed");
    }
    let path = out_dir(dir).join(image);
    let meta = std::fs::metadata(&path).map_err(|_| ("IMAGE_NOT_FOUND", "the image file was not found".to_string()))?;
    if meta.len() as usize != trust.size {
        return fail("WRONG_SIZE", format!("the image has {} bytes, expected {}", meta.len(), trust.size));
    }
    let stock_path = stock_path_verified(dir, trust)?;
    let fonts = crate::designer_render::ensure_fonts(fonts_dir).map_err(|e| ("FONTS_NOT_AVAILABLE", e))?;
    let bytes = std::fs::read(&path).map_err(|e| ("IO_FAILED", e.to_string()))?;
    let sha = sha256_hex(&bytes);
    let crc = crc32_screen(&bytes);
    let stock = std::fs::read(&stock_path).map_err(|e| ("IO_FAILED", e.to_string()))?;
    let gate = gate_against_stock(stock, &bytes, profile, &fonts);
    Ok(json!({
        "name": image, "size": bytes.len(), "sha256": sha, "crc32": format!("0x{:08X}", crc),
        "gate": { "ok": gate.ok, "lines": gate.lines }
    }))
}

// ---------------------------------------------------------------------------------------------------- the routes
// ---------------------------------------------------------------------------------------------------- one custom firmware, and deleting
/// `UartTFT-II_Flash-<8 hex digits>.bin`: the only file names that the stock folder is allowed to lose in a delete.
pub fn stock_name_ok(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("UartTFT-II_Flash-") else { return false };
    let Some(hex) = rest.strip_suffix(".bin") else { return false };
    hex.len() == 8 && hex.bytes().all(|c| c.is_ascii_digit() || (b'A'..=b'F').contains(&c) || (b'a'..=b'f').contains(&c))
}

/// `OFFLINE_ONLY_STATUSBAR_<skin>_<YYYYMMDD>-<HHMMSS>_NOT_FOR_FLASH.bin` gives the skin as it is written in the name (spaces are underscores there) and "YYYY-MM-DD HH:MM:SS".
pub fn parse_image_name(name: &str) -> Option<(String, String)> {
    if !image_name_ok(name) {
        return None;
    }
    let rest = name.strip_prefix("OFFLINE_ONLY_STATUSBAR_")?;
    let rest = rest.strip_suffix("_NOT_FOR_FLASH.bin")?;
    let cut = rest.rfind('_')?;
    let skin = &rest[..cut];
    let stamp = &rest[cut + 1..];
    let b = stamp.as_bytes();
    let ok = b.len() == 15 && b[8] == b'-' && b[..8].iter().all(|c| c.is_ascii_digit()) && b[9..].iter().all(|c| c.is_ascii_digit());
    if !ok || skin.is_empty() {
        return None;
    }
    Some((skin.to_string(), format!("{}-{}-{} {}:{}:{}", &stamp[0..4], &stamp[4..6], &stamp[6..8], &stamp[9..11], &stamp[11..13], &stamp[13..15])))
}

/// One line per delete in `firmware\delete.log`: the time, what, the file names (never a path) and the size.
fn delete_log(dir: &Path, what: &str, names: &[String], bytes: u64) {
    let list = if names.is_empty() { "nothing".to_string() } else { names.join(", ") };
    let line = format!("{} | {} | {} | {} bytes\n", now_text(), what, list, bytes);
    let p = fw_dir(dir).join("delete.log");
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Delete the plain files of `folder` whose names pass `ok`; links and folders are never touched. Gives the names (sorted) and the size.
fn remove_matching(folder: &Path, ok: &dyn Fn(&str) -> bool) -> Result<(Vec<String>, u64), Failure> {
    let mut names: Vec<String> = Vec::new();
    let mut bytes = 0u64;
    let rd = match std::fs::read_dir(folder) {
        Ok(r) => r,
        Err(_) => return Ok((names, bytes)),
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !ok(&name) {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if !ft.is_file() {
            continue;
        }
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        std::fs::remove_file(e.path()).map_err(|er| ("IO_FAILED", format!("{}: {}", name, er)))?;
        names.push(name);
        bytes += size;
    }
    names.sort();
    Ok((names, bytes))
}

/// Remove what an interrupted build left in the staging folder.
pub fn clear_staging(dir: &Path) -> Result<(), Failure> {
    let staging = out_dir(dir).join("staging");
    remove_matching(&staging, &|n: &str| image_name_ok(n))?;
    let _ = std::fs::remove_dir(&staging);
    Ok(())
}

/// Make a freshly built image THE custom firmware: move it from the staging folder into the images folder, and only then remove every other image there.
/// If the move fails nothing else is touched. Gives the names of the images that were replaced.
pub fn adopt_image(dir: &Path, staged: &Path) -> Result<Vec<String>, String> {
    let out = out_dir(dir);
    let staging = out.join("staging");
    let name = staged.file_name().map(|n| n.to_string_lossy().to_string()).ok_or_else(|| "the built image has no file name".to_string())?;
    if !image_name_ok(&name) {
        return Err(format!("the built image has an unexpected name: {}", name));
    }
    if staged.parent() != Some(staging.as_path()) {
        return Err("the built image is not in the staging folder".to_string());
    }
    std::fs::rename(staged, out.join(&name)).map_err(|e| format!("the built image could not be moved into place: {}", e))?;
    let (names, _bytes) = remove_matching(&out, &|n: &str| image_name_ok(n) && n != name.as_str()).map_err(|e| e.1)?;
    let _ = std::fs::remove_dir(&staging);
    Ok(names)
}

/// In a line of text, the staging folder becomes the images folder and the profile folder is written %USERPROFILE%.
pub fn scrub_line(line: &str, staging: &Path, out: &Path) -> String {
    let from = staging.to_string_lossy().to_string();
    let to = out.to_string_lossy().to_string();
    let mut s = line.replace(from.as_str(), to.as_str());
    if let Ok(up) = std::env::var("USERPROFILE") {
        if !up.is_empty() {
            s = s.replace(up.as_str(), "%USERPROFILE%");
        }
    }
    s
}

fn require_delete_confirmation(v: &Value) -> Result<(), Failure> {
    let confirmed = v.get("confirm").and_then(|c| c.as_bool()) == Some(true);
    let word_ok = v.get("word").and_then(|w| w.as_str()).map(|w| w.trim().eq_ignore_ascii_case("DELETE")).unwrap_or(false);
    if confirmed && word_ok {
        Ok(())
    } else {
        fail("CONFIRM_REQUIRED", "deleting needs confirm: true and the word DELETE")
    }
}

/// Delete the custom firmware: every `OFFLINE_ONLY_..._NOT_FOR_FLASH.bin` in the images folder (and what a build left in its staging folder). Nothing else.
pub fn delete_custom(dir: &Path, trust: &Trust) -> Result<Value, Failure> {
    if crate::designer_extra::BUILDING.load(Ordering::SeqCst) {
        return fail("BUSY", "an image is being built");
    }
    let out = out_dir(dir);
    let (mut names, mut bytes) = remove_matching(&out, &|n: &str| image_name_ok(n))?;
    let (n2, b2) = remove_matching(&out.join("staging"), &|n: &str| image_name_ok(n))?;
    names.extend(n2);
    bytes += b2;
    let _ = std::fs::remove_dir(out.join("staging"));
    delete_log(dir, "custom firmware", &names, bytes);
    Ok(json!({ "deleted": names, "freed_bytes": bytes, "state": state_json(dir, trust) }))
}

/// Remove the stock firmware: the verified copy in the stock folder (its name has to be `UartTFT-II_Flash-<8 hex digits>.bin`), what an interrupted copy left there, and the two records.
/// The user's own original file, the custom firmware and the flash record are not touched.
pub fn delete_stock(dir: &Path, trust: &Trust) -> Result<Value, Failure> {
    {
        let g = UPLOAD.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_some() {
            return fail("UPLOAD_RUNNING", "a stock file is being copied");
        }
    }
    let sdir = stock_dir(dir);
    let (mut names, mut bytes) = remove_matching(&sdir, &|n: &str| stock_name_ok(n))?;
    let (n2, b2) = remove_matching(&sdir, &|n: &str| n == "incoming.part")?;
    names.extend(n2);
    bytes += b2;
    for rec in [stock_record(dir), compat_state(dir)].iter() {
        if rec.is_file() {
            std::fs::remove_file(rec).map_err(|e| ("IO_FAILED", e.to_string()))?;
            names.push(rec.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        }
    }
    delete_log(dir, "stock firmware", &names, bytes);
    Ok(json!({ "deleted": names, "freed_bytes": bytes, "state": state_json(dir, trust) }))
}

fn bad_request(e: Failure) -> (&'static str, Value) {
    let status = if e.0 == "IO_FAILED" { "500 Internal Server Error" } else if e.0 == "NO_STOCK" || e.0 == "BUSY" || e.0 == "UPLOAD_RUNNING" { "409 Conflict" } else { "400 Bad Request" };
    (status, json!({ "error": e.0, "detail": e.1 }))
}

fn body_json(body: &[u8]) -> Result<Value, Failure> {
    serde_json::from_slice::<Value>(body).map_err(|_| ("INVALID_JSON", "the body is not JSON".to_string()))
}

fn text_field<'a>(v: &'a Value, key: &str) -> Result<&'a str, Failure> {
    v.get(key).and_then(|x| x.as_str()).ok_or(("FIELD_REQUIRED", format!("{} is required (text)", key)))
}

/// Handle a request of the Firmware tab. `None` means the path is not ours.
pub fn route_with(method: &str, path: &str, is_json: bool, body: &[u8], dir: &Path, fonts_dir: &Path, trust: &Trust, profile: &Profile) -> Option<(&'static str, Value)> {
    if !path.starts_with("/api/flash") {
        return None;
    }
    if method == "GET" && path == "/api/flash/state" {
        return Some(("200 OK", state_json(dir, trust)));
    }
    if method != "POST" {
        return None;
    }
    let known = ["/api/flash/stock/begin", "/api/flash/stock/chunk", "/api/flash/stock/finish", "/api/flash/stock/abort", "/api/flash/stock/recheck", "/api/flash/prepare", "/api/flash/stock/delete", "/api/flash/custom/delete"];
    if !known.contains(&path) {
        return None;
    }
    if !is_json {
        return Some(("415 Unsupported Media Type", json!({ "error": "JSON_REQUIRED" })));
    }
    let run = || -> Result<(&'static str, Value), Failure> {
        let v = body_json(body)?;
        match path {
            "/api/flash/stock/begin" => {
                let name = text_field(&v, "name")?;
                let size = v.get("size").and_then(|s| s.as_u64()).ok_or(("FIELD_REQUIRED", "size is required (a whole number)".to_string()))?;
                Ok(("200 OK", upload_begin(dir, trust, name, size)?))
            }
            "/api/flash/stock/chunk" => {
                let id = text_field(&v, "id")?;
                let off = v.get("offset").and_then(|s| s.as_u64()).ok_or(("FIELD_REQUIRED", "offset is required (a whole number)".to_string()))?;
                let data = text_field(&v, "data")?;
                Ok(("200 OK", upload_chunk(id, off, data)?))
            }
            "/api/flash/stock/finish" => Ok(("200 OK", upload_finish(dir, trust, text_field(&v, "id")?)?)),
            "/api/flash/stock/abort" => {
                upload_abort();
                Ok(("200 OK", json!({ "ok": true })))
            }
            "/api/flash/stock/recheck" => Ok(("200 OK", stock_recheck(dir, trust)?)),
            "/api/flash/stock/delete" => {
                require_delete_confirmation(&v)?;
                Ok(("200 OK", delete_stock(dir, trust)?))
            }
            "/api/flash/custom/delete" => {
                require_delete_confirmation(&v)?;
                Ok(("200 OK", delete_custom(dir, trust)?))
            }
            _ => Ok(("200 OK", prepare_with(dir, trust, profile.clone(), text_field(&v, "image")?, fonts_dir)?)),
        }
    };
    Some(run().unwrap_or_else(bad_request))
}

pub fn route(method: &str, path: &str, is_json: bool, body: &[u8], dir: &Path, fonts_dir: &Path) -> Option<(&'static str, Value)> {
    route_with(method, path, is_json, body, dir, fonts_dir, &Trust::production(), &Profile::screen_a())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use l99_fw::synthetic;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("l99_flash_ui_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn payload() -> Vec<u8> {
        (0..5000u32).map(|i| (i * 7 % 251) as u8).collect()
    }

    fn trust_for(data: &[u8]) -> Trust {
        Trust { size: data.len(), sha256: sha256_hex(data), label: "test firmware" }
    }

    fn b64(d: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(d)
    }

    fn upload_all(dir: &Path, trust: &Trust, data: &[u8], piece: usize) -> Result<Value, Failure> {
        let b = upload_begin(dir, trust, "UartTFT-II_Flash.bin", data.len() as u64)?;
        let id = b["id"].as_str().unwrap().to_string();
        let mut off = 0usize;
        while off < data.len() {
            let end = (off + piece).min(data.len());
            upload_chunk(&id, off as u64, &b64(&data[off..end]))?;
            off = end;
        }
        upload_finish(dir, trust, &id)
    }

    #[test]
    fn paths_are_shown_with_the_profile_folder_hidden() {
        let up = Some("C:\\Users\\Someone");
        assert_eq!(display_path_with("C:\\Users\\Someone\\AppData\\Roaming\\L99Live\\firmware\\out", up), "%USERPROFILE%\\AppData\\Roaming\\L99Live\\firmware\\out");
        assert_eq!(display_path_with("c:/users/someone/AppData/Roaming/L99Live", up), "%USERPROFILE%\\AppData\\Roaming\\L99Live");
        assert_eq!(display_path_with("C:\\Users\\Someone", up), "%USERPROFILE%");
        assert_eq!(display_path_with("C:\\Users\\Someone\\", Some("C:\\Users\\Someone\\")), "%USERPROFILE%\\");
        // another account with the same start, another drive, and no profile folder are shown as they are
        assert_eq!(display_path_with("C:\\Users\\SomeoneElse\\x", up), "C:\\Users\\SomeoneElse\\x");
        assert_eq!(display_path_with("D:\\data\\x", up), "D:\\data\\x");
        assert_eq!(display_path_with("D:\\data\\x", None), "D:\\data\\x");
        assert_eq!(display_path_with("C:\\x", Some("")), "C:\\x");
        // a short path and a multi-byte character at the cut do not panic
        assert_eq!(display_path_with("C:\\", up), "C:\\");
        assert_eq!(display_path_with("C:\\Users\\Someon\u{e9}\\x", up), "C:\\Users\\Someon\u{e9}\\x");
    }

    #[test]
    fn image_names_are_only_those_this_tab_writes() {
        assert!(image_name_ok("OFFLINE_ONLY_STATUSBAR_Preset_3_20261215-101500_NOT_FOR_FLASH.bin"));
        for bad in ["UartTFT-II_Flash.bin", "OFFLINE_ONLY_x.bin", "..\\OFFLINE_ONLY_x_NOT_FOR_FLASH.bin", "OFFLINE_ONLY_a/b_NOT_FOR_FLASH.bin", "OFFLINE_ONLY_a b_NOT_FOR_FLASH.bin", "OFFLINE_ONLY_.._NOT_FOR_FLASH.bin", ""].iter() {
            assert!(!image_name_ok(bad), "{}", bad);
        }
        assert!(!image_name_ok(&format!("OFFLINE_ONLY_{}_NOT_FOR_FLASH.bin", "x".repeat(200))));
    }

    #[test]
    fn a_file_with_the_trusted_size_and_hash_is_kept_as_stock_and_recorded() {
        let _g = lock();
        let d = temp("stock_ok");
        let data = payload();
        let trust = trust_for(&data);
        assert_eq!(stock_json(&d, &trust)["verified"], false);
        let st = upload_all(&d, &trust, &data, 1500).expect("accepted");
        assert_eq!(st["stock"]["verified"], true);
        assert_eq!(st["stock"]["present"], true);
        assert!(st["stock"]["verified_at"].as_str().unwrap().len() >= 19);
        assert_eq!(st["mode"], "SIMULATION");
        let kept = stock_dir(&d).join(format!("UartTFT-II_Flash-{}.bin", &trust.sha256[..8]));
        assert_eq!(std::fs::read(&kept).unwrap(), data);
        assert!(!stock_dir(&d).join("incoming.part").exists());
        let rec = read_json(&stock_record(&d)).unwrap();
        assert_eq!(rec["sha256"], trust.sha256);
        assert!(rec["problem"].is_null());
        let compat = read_json(&compat_state(&d)).unwrap();
        assert_eq!(compat["original_path"], kept.to_string_lossy().to_string());
        assert_eq!(compat["copy_kept"], true);
        // the state after a restart (a fresh read) still says verified: the file does not have to be opened again
        assert_eq!(state_json(&d, &trust)["stock"]["verified"], true);
        // the same file again: kept once, still verified
        let again = upload_all(&d, &trust, &data, 5000).expect("accepted again");
        assert_eq!(again["stock"]["verified"], true);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_wrong_file_is_refused_and_nothing_is_kept() {
        let _g = lock();
        let d = temp("stock_bad");
        let data = payload();
        let trust = trust_for(&data);
        // wrong size at the start
        let e = upload_begin(&d, &trust, "UartTFT-II_Flash.bin", 123).unwrap_err();
        assert_eq!(e.0, "WRONG_SIZE");
        // not a .bin
        assert_eq!(upload_begin(&d, &trust, "notes.txt", data.len() as u64).unwrap_err().0, "NAME_REFUSED");
        // same size, other content
        let mut other = data.clone();
        other[100] ^= 0xFF;
        let e = upload_all(&d, &trust, &other, 2000).unwrap_err();
        assert_eq!(e.0, "NOT_TRUSTED");
        assert!(!e.1.contains(&trust.sha256), "only the start of the hash is shown");
        assert!(!stock_dir(&d).join("incoming.part").exists());
        assert!(stock_dir(&d).read_dir().unwrap().next().is_none(), "no file is kept");
        assert!(!stock_record(&d).exists());
        assert_eq!(stock_json(&d, &trust)["verified"], false);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn pieces_must_arrive_in_order_and_be_sound() {
        let _g = lock();
        let d = temp("stock_pieces");
        let data = payload();
        let trust = trust_for(&data);
        let b = upload_begin(&d, &trust, "UartTFT-II_Flash.bin", data.len() as u64).unwrap();
        let id = b["id"].as_str().unwrap().to_string();
        assert_eq!(upload_chunk("other", 0, &b64(&data[..10])).unwrap_err().0, "NO_UPLOAD");
        assert_eq!(upload_chunk(&id, 5, &b64(&data[..10])).unwrap_err().0, "OFFSET_MISMATCH");
        assert_eq!(upload_chunk(&id, 0, "not base64 !!").unwrap_err().0, "BAD_BASE64");
        assert_eq!(upload_chunk(&id, 0, "").unwrap_err().0, "EMPTY_CHUNK");
        assert_eq!(upload_chunk(&id, 0, &"A".repeat(MAX_CHUNK_B64 + 1)).unwrap_err().0, "CHUNK_TOO_LARGE");
        assert_eq!(upload_chunk(&id, 0, &b64(&vec![1u8; data.len() + 1])).unwrap_err().0, "TOO_MUCH_DATA");
        // after the refused pieces the upload is still where it was
        assert_eq!(upload_chunk(&id, 0, &b64(&data[..1000])).unwrap()["received"], 1000);
        // finishing early is refused and the partial file is removed
        let e = upload_finish(&d, &trust, &id).unwrap_err();
        assert_eq!(e.0, "INCOMPLETE");
        assert!(!stock_dir(&d).join("incoming.part").exists());
        assert_eq!(upload_chunk(&id, 1000, &b64(&data[1000..2000])).unwrap_err().0, "NO_UPLOAD", "a finished or failed upload cannot be continued");
        // an abort removes the part and a new upload starts clean
        let b2 = upload_begin(&d, &trust, "UartTFT-II_Flash.bin", data.len() as u64).unwrap();
        let id2 = b2["id"].as_str().unwrap().to_string();
        upload_chunk(&id2, 0, &b64(&data[..100])).unwrap();
        upload_abort();
        assert!(!stock_dir(&d).join("incoming.part").exists());
        assert_eq!(upload_chunk(&id2, 100, &b64(&data[100..200])).unwrap_err().0, "NO_UPLOAD");
        // a second begin replaces a running upload
        let b3 = upload_begin(&d, &trust, "UartTFT-II_Flash.bin", data.len() as u64).unwrap();
        let b4 = upload_begin(&d, &trust, "UartTFT-II_Flash.bin", data.len() as u64).unwrap();
        assert_ne!(b3["id"], b4["id"]);
        assert_eq!(upload_chunk(b3["id"].as_str().unwrap(), 0, &b64(&data[..10])).unwrap_err().0, "NO_UPLOAD");
        upload_abort();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_stock_file_that_changes_is_noticed_and_a_recheck_updates_the_record() {
        let _g = lock();
        let d = temp("stock_recheck");
        let data = payload();
        let trust = trust_for(&data);
        upload_all(&d, &trust, &data, 2500).unwrap();
        let kept = stock_dir(&d).join(format!("UartTFT-II_Flash-{}.bin", &trust.sha256[..8]));
        let st = stock_recheck(&d, &trust).unwrap();
        assert_eq!(st["stock"]["verified"], true);
        // the file is damaged on disk: same size, other content
        let mut broken = data.clone();
        broken[10] ^= 1;
        std::fs::write(&kept, &broken).unwrap();
        let st2 = stock_recheck(&d, &trust).unwrap();
        assert_eq!(st2["stock"]["verified"], false);
        assert!(st2["stock"]["problem"].as_str().unwrap().contains("no longer"));
        assert!(stock_path_verified(&d, &trust).is_err());
        // the file is gone
        std::fs::remove_file(&kept).unwrap();
        let st3 = stock_recheck(&d, &trust).unwrap();
        assert_eq!(st3["stock"]["verified"], false);
        assert_eq!(stock_recheck(&temp("stock_recheck_none"), &trust).unwrap_err().0, "NO_STOCK");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_estimate_is_ten_minutes_until_a_flash_is_measured_then_the_last_speed() {
        assert_eq!(ASSUMED_FLASH_SECONDS, 600);
        let none = estimate_json(None, 127_599_044);
        assert_eq!((none["seconds"].clone(), none["basis"].clone()), (json!(600), json!("assumed")));
        assert!(none["measured"].is_null());
        // a good record: the same size in 412 s gives 412 s, half the size gives half the time
        let rec = json!({ "time": "2026-12-15 09:00:00", "result": "OK", "bytes": 127_599_044u64, "duration_s": 412.0 });
        let e = estimate_json(Some(&rec), 127_599_044);
        assert_eq!((e["seconds"].clone(), e["basis"].clone()), (json!(412), json!("measured")));
        assert_eq!(e["measured"]["time"], "2026-12-15 09:00:00");
        assert_eq!(e["measured"]["duration_s"], 412.0);
        assert_eq!(estimate_json(Some(&rec), 63_799_522)["seconds"], 206);
        // a whole number of seconds is accepted too
        let rec_int = json!({ "result": "OK", "bytes": 100_000_000u64, "duration_s": 400 });
        assert_eq!(estimate_json(Some(&rec_int), 100_000_000)["seconds"], 400);
        // records that cannot give a speed fall back to the ten minutes
        let bads = vec![
            json!({ "result": "FAILED", "bytes": 127_599_044u64, "duration_s": 412.0 }),
            json!({ "bytes": 127_599_044u64, "duration_s": 412.0 }),
            json!({ "result": "OK", "duration_s": 412.0 }),
            json!({ "result": "OK", "bytes": 127_599_044u64 }),
            json!({ "result": "OK", "bytes": 127_599_044u64, "duration_s": 0 }),
            json!({ "result": "OK", "bytes": 127_599_044u64, "duration_s": 3.0 }),
            json!({ "result": "OK", "bytes": 127_599_044u64, "duration_s": 99999.0 }),
            json!({ "result": "OK", "bytes": 10u64, "duration_s": 412.0 }),
            json!({ "result": "OK", "bytes": "big", "duration_s": 412.0 }),
            json!("text"),
            json!(null),
            json!([1, 2]),
        ];
        for bad in bads.iter() {
            assert_eq!(estimate_json(Some(bad), 127_599_044)["basis"], "assumed", "{}", bad);
        }
    }

    #[test]
    fn the_state_uses_the_flash_record_of_the_folder() {
        let d = temp("estimate_state");
        let trust = Trust { size: 10_000_000, sha256: "00".to_string(), label: "test" };
        let st0 = state_json(&d, &trust);
        assert_eq!(st0["estimate"]["seconds"], 600);
        assert!(st0["last_flash"].is_null());
        write_json_atomic(&d.join("flash_state.json"), &json!({ "time": "2026-12-15 09:00:00", "result": "OK", "bytes": 5_000_000u64, "duration_s": 50.0 })).unwrap();
        let st = state_json(&d, &trust);
        assert_eq!((st["estimate"]["seconds"].clone(), st["estimate"]["basis"].clone()), (json!(100), json!("measured")));
        assert_eq!(st["last_flash"]["time"], "2026-12-15 09:00:00");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn built_images_are_listed_newest_first_by_their_names_only() {
        let d = temp("images");
        let out = out_dir(&d);
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("OFFLINE_ONLY_STATUSBAR_Preset_3_20261214-100000_NOT_FOR_FLASH.bin"), b"abc").unwrap();
        std::fs::write(out.join("something_else.bin"), b"abc").unwrap();
        std::fs::write(out.join("notes.txt"), b"abc").unwrap();
        let v = list_images(&d);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0]["size"], 3);
        let st = state_json(&d, &Trust::production());
        assert!(st["out_dir_display"].as_str().unwrap().ends_with("firmware\\out") || st["out_dir_display"].as_str().unwrap().ends_with("firmware/out"));
        assert!(st["skins"].as_array().unwrap().iter().any(|s| s == "Preset 3"));
        assert_eq!(st["estimate"]["seconds"], 600);
        assert_eq!(st["estimate"]["basis"], "assumed");
        assert_eq!(st["chunk_bytes"], CHUNK_BYTES);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The synthetic stock image and an image built from it by the same code as the Firmware tab's build, written to `out/`.
    fn built_image(d: &Path) -> (Vec<u8>, Vec<u8>, PathBuf, String) {
        let fonts = crate::designer_render::ensure_fonts(&d.join("fonts")).unwrap();
        let sk = l99_core::skin::by_name("Preset 3").unwrap();
        let r = crate::firmware_build::build_with_profile(synthetic::image(), synthetic::profile(), &fonts, &sk, Some(&out_dir(d)));
        assert!(r.ok, "{:#?}", r.lines);
        let path = r.image.clone().expect("an image was written");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        (synthetic::image(), std::fs::read(&path).unwrap(), path, name)
    }

    #[test]
    fn the_check_accepts_an_image_built_here_and_refuses_everything_else() {
        let d = temp("gate");
        let fonts = d.join("fonts");
        let (stock, img, _path, _name) = built_image(&d);
        let g = gate_against_stock(stock.clone(), &img, synthetic::profile(), &fonts);
        assert!(g.ok, "{:?}", g.lines);
        assert!(g.lines[0].contains("exactly your stock firmware"), "{:?}", g.lines);
        // a changed byte inside the old part of the image
        let mut other = img.clone();
        other[0x3000] ^= 1;
        assert!(!gate_against_stock(stock.clone(), &other, synthetic::profile(), &fonts).ok);
        // a changed byte in the empty padding at the far end (nothing may be written there)
        let mut tail = img.clone();
        let last = tail.len() - 10;
        tail[last] = 0x5A;
        assert!(!gate_against_stock(stock.clone(), &tail, synthetic::profile(), &fonts).ok, "a byte in the padding");
        // a byte of the header
        let mut head = img.clone();
        head[0x40] ^= 0xFF;
        assert!(!gate_against_stock(stock.clone(), &head, synthetic::profile(), &fonts).ok);
        // the stock itself is not a built image (it has none of the appended art)
        let g2 = gate_against_stock(stock.clone(), &stock, synthetic::profile(), &fonts);
        assert!(!g2.ok, "{:?}", g2.lines);
        // a different size
        let g3 = gate_against_stock(stock.clone(), &img[..img.len() - 1], synthetic::profile(), &fonts);
        assert!(!g3.ok && g3.lines[0].contains("bytes"), "{:?}", g3.lines);
        // a stock that the profile does not accept
        let short = stock[..stock.len() - 1].to_vec();
        let g4 = gate_against_stock(short, &img[..img.len() - 1], synthetic::profile(), &fonts);
        assert!(!g4.ok, "{:?}", g4.lines);
        // no fonts
        let g5 = gate_against_stock(stock, &img, synthetic::profile(), &d.join("no_such_fonts"));
        assert!(!g5.ok && g5.lines[0].contains("fonts"), "{:?}", g5.lines);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn prepare_checks_the_name_the_size_the_stock_and_the_gate() {
        let _g = lock();
        let d = temp("prepare");
        let (stock, img, path, name) = built_image(&d);
        let trust = trust_for(&stock);
        let profile = synthetic::profile();
        let fonts = d.join("fonts");
        assert_eq!(prepare_with(&d, &trust, profile.clone(), "..\\x.bin", &fonts).unwrap_err().0, "IMAGE_REFUSED");
        assert_eq!(prepare_with(&d, &trust, profile.clone(), "OFFLINE_ONLY_x_NOT_FOR_FLASH.bin", &fonts).unwrap_err().0, "IMAGE_NOT_FOUND");
        let short_name = "OFFLINE_ONLY_short_NOT_FOR_FLASH.bin";
        std::fs::write(out_dir(&d).join(short_name), &img[..100]).unwrap();
        assert_eq!(prepare_with(&d, &trust, profile.clone(), short_name, &fonts).unwrap_err().0, "WRONG_SIZE");
        assert_eq!(prepare_with(&d, &trust, profile.clone(), &name, &fonts).unwrap_err().0, "NO_STOCK", "no stock yet");
        upload_all(&d, &trust, &stock, 100_000).expect("stock kept");
        let p = prepare_with(&d, &trust, profile.clone(), &name, &fonts).expect("prepared");
        assert_eq!(p["gate"]["ok"], true, "{}", p["gate"]);
        assert_eq!(p["name"], name.as_str());
        assert_eq!(p["size"], img.len());
        assert_eq!(p["sha256"], sha256_hex(&img));
        assert_eq!(p["crc32"], format!("0x{:08X}", crc32_screen(&img)));
        // a damaged image: the answer is a refusal inside the data, not an error
        let mut bad = img.clone();
        bad[0x3000] ^= 1;
        std::fs::write(&path, &bad).unwrap();
        let p2 = prepare_with(&d, &trust, profile, &name, &fonts).expect("answered");
        assert_eq!(p2["gate"]["ok"], false);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_routes_follow_the_rules() {
        let _g = lock();
        let d = temp("routes");
        let data = payload();
        let trust = trust_for(&data);
        let profile = synthetic::profile();
        let fonts = d.join("fonts");
        let call = |m: &str, p: &str, json: bool, body: &str| route_with(m, p, json, body.as_bytes(), &d, &fonts, &trust, &profile);
        let (s, v) = call("GET", "/api/flash/state", false, "").unwrap();
        assert_eq!((s, v["mode"].clone()), ("200 OK", json!("SIMULATION")));
        assert!(call("GET", "/api/other", true, "").is_none());
        assert!(call("GET", "/api/flash/unknown", true, "").is_none());
        assert!(call("DELETE", "/api/flash/state", true, "").is_none());
        assert!(call("POST", "/api/flash/start", true, "{}").is_none(), "there is no route that starts a flash");
        assert!(call("POST", "/api/flash/flash", true, "{}").is_none());
        for p in ["/api/flash/stock/begin", "/api/flash/stock/chunk", "/api/flash/stock/finish", "/api/flash/stock/abort", "/api/flash/stock/recheck", "/api/flash/prepare"].iter() {
            assert_eq!(call("POST", p, false, "{}").unwrap().0, "415 Unsupported Media Type", "{}", p);
            assert_eq!(call("POST", p, true, "not json").unwrap().1["error"], "INVALID_JSON", "{}", p);
        }
        assert_eq!(call("POST", "/api/flash/stock/begin", true, "{}").unwrap().1["error"], "FIELD_REQUIRED");
        assert_eq!(call("POST", "/api/flash/stock/begin", true, "{\"name\":\"a.bin\"}").unwrap().1["error"], "FIELD_REQUIRED");
        assert_eq!(call("POST", "/api/flash/stock/begin", true, "{\"name\":\"a.bin\",\"size\":\"big\"}").unwrap().1["error"], "FIELD_REQUIRED");
        assert_eq!(call("POST", "/api/flash/stock/begin", true, "{\"name\":\"a.bin\",\"size\":12}").unwrap().1["error"], "WRONG_SIZE");
        assert_eq!(call("POST", "/api/flash/prepare", true, "{}").unwrap().1["error"], "FIELD_REQUIRED");
        assert_eq!(call("POST", "/api/flash/prepare", true, "{\"image\":5}").unwrap().1["error"], "FIELD_REQUIRED");
        let (s, v) = call("POST", "/api/flash/prepare", true, "{\"image\":\"OFFLINE_ONLY_x_NOT_FOR_FLASH.bin\"}").unwrap();
        assert_eq!((s, v["error"].clone()), ("400 Bad Request", json!("IMAGE_NOT_FOUND")));
        let (s, v) = call("POST", "/api/flash/stock/recheck", true, "{}").unwrap();
        assert_eq!((s, v["error"].clone()), ("409 Conflict", json!("NO_STOCK")));
        // a whole upload through the routes
        let (_s, b) = call("POST", "/api/flash/stock/begin", true, &format!("{{\"name\":\"UartTFT-II_Flash.bin\",\"size\":{}}}", data.len())).unwrap();
        let id = b["id"].as_str().unwrap().to_string();
        let body = format!("{{\"id\":\"{}\",\"offset\":0,\"data\":\"{}\"}}", id, b64(&data));
        assert_eq!(call("POST", "/api/flash/stock/chunk", true, &body).unwrap().1["received"], data.len());
        let (s, st) = call("POST", "/api/flash/stock/finish", true, &format!("{{\"id\":\"{}\"}}", id)).unwrap();
        assert_eq!((s, st["stock"]["verified"].clone()), ("200 OK", json!(true)));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn stage_file(dir: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn image_and_stock_names_are_read_and_checked() {
        let n = "OFFLINE_ONLY_STATUSBAR_Night_Circuit_20261215-113430_NOT_FOR_FLASH.bin";
        assert_eq!(parse_image_name(n), Some(("Night_Circuit".to_string(), "2026-12-15 11:34:30".to_string())));
        assert_eq!(parse_image_name("OFFLINE_ONLY_STATUSBAR_Preset_3_20261214-100000_NOT_FOR_FLASH.bin").unwrap().0, "Preset_3");
        for bad in [
            "OFFLINE_ONLY_STATUSBAR_X_2026121-100000_NOT_FOR_FLASH.bin",
            "OFFLINE_ONLY_STATUSBAR__20261215-113430_NOT_FOR_FLASH.bin",
            "OFFLINE_ONLY_x_NOT_FOR_FLASH.bin",
            "something.bin",
            "OFFLINE_ONLY_STATUSBAR_X_20261215-11343a_NOT_FOR_FLASH.bin",
        ]
        .iter()
        {
            assert_eq!(parse_image_name(bad), None, "{}", bad);
        }
        assert!(stock_name_ok("UartTFT-II_Flash-4CB3FA5C.bin"));
        assert!(stock_name_ok("UartTFT-II_Flash-4cb3fa5c.bin"));
        for bad in [
            "UartTFT-II_Flash.bin",
            "UartTFT-II_Flash-4CB3FA5.bin",
            "UartTFT-II_Flash-4CB3FA5CC.bin",
            "UartTFT-II_Flash-4CB3FA5G.bin",
            "UartTFT-II_Flash-4CB3FA5C.bin.part",
            "..\\UartTFT-II_Flash-4CB3FA5C.bin",
            "x/UartTFT-II_Flash-4CB3FA5C.bin",
        ]
        .iter()
        {
            assert!(!stock_name_ok(bad), "{}", bad);
        }
    }

    #[test]
    fn the_list_of_images_names_the_skin_and_the_time() {
        let d = temp("img_skin");
        stage_file(&d, "firmware/out/OFFLINE_ONLY_STATUSBAR_Night_Circuit_20261215-113430_NOT_FOR_FLASH.bin", b"abc");
        stage_file(&d, "firmware/out/OFFLINE_ONLY_odd_NOT_FOR_FLASH.bin", b"abcd");
        let v = list_images(&d);
        assert_eq!(v.len(), 2);
        let named: Vec<&Value> = v.iter().filter(|x| x["size"] == 3).collect();
        assert_eq!(named[0]["skin_key"], "Night_Circuit");
        assert_eq!(named[0]["skin_name"], "Night Circuit");
        assert_eq!(named[0]["built_at"], "2026-12-15 11:34:30");
        let odd: Vec<&Value> = v.iter().filter(|x| x["size"] == 4).collect();
        assert!(odd[0]["skin_key"].is_null() && odd[0]["built_at"].is_null());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_new_build_replaces_the_older_images_and_a_wrong_one_changes_nothing() {
        let d = temp("adopt");
        let out = out_dir(&d);
        let old1 = "OFFLINE_ONLY_STATUSBAR_Gaming_3D_20261215-101003_NOT_FOR_FLASH.bin";
        let old2 = "OFFLINE_ONLY_STATUSBAR_Factory_20261215-110000_NOT_FOR_FLASH.bin";
        let new = "OFFLINE_ONLY_STATUSBAR_Night_Circuit_20261215-113430_NOT_FOR_FLASH.bin";
        stage_file(&d, &format!("firmware/out/{}", old1), b"old one");
        stage_file(&d, &format!("firmware/out/{}", old2), b"old two");
        let notes = stage_file(&d, "firmware/out/notes.txt", b"notes");
        let other = stage_file(&d, "firmware/out/something_else.bin", b"x");
        let staged = stage_file(&d, &format!("firmware/out/staging/{}", new), b"new image");
        let replaced = adopt_image(&d, &staged).expect("adopted");
        assert_eq!(replaced, vec![old2.to_string(), old1.to_string()]);
        let v = list_images(&d);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0]["name"], new);
        assert_eq!(std::fs::read(out.join(new)).unwrap(), b"new image");
        assert!(notes.is_file() && other.is_file(), "files that are not images stay");
        assert!(!out.join("staging").exists(), "the staging folder is removed when it is empty");
        // an image from anywhere else, and a name that is not an image: refused, nothing is removed
        let outside = stage_file(&d, "somewhere/OFFLINE_ONLY_STATUSBAR_X_20261215-120000_NOT_FOR_FLASH.bin", b"z");
        assert!(adopt_image(&d, &outside).is_err());
        let wrong = stage_file(&d, "firmware/out/staging/notes.bin", b"z");
        assert!(adopt_image(&d, &wrong).is_err());
        assert!(out.join(new).is_file() && outside.is_file() && wrong.is_file());
        // a build that was interrupted leaves an image in the staging folder: it is cleared before the next build
        let left = stage_file(&d, &format!("firmware/out/staging/{}", old1), b"half");
        clear_staging(&d).unwrap();
        assert!(!left.exists());
        assert!(wrong.is_file(), "only images are removed from the staging folder");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn deleting_the_custom_firmware_removes_images_and_nothing_else() {
        let _g = lock();
        let d = temp("del_custom");
        let trust = trust_for(&payload());
        let a = "OFFLINE_ONLY_STATUSBAR_Gaming_3D_20261215-101003_NOT_FOR_FLASH.bin";
        let b = "OFFLINE_ONLY_STATUSBAR_Factory_20261215-110000_NOT_FOR_FLASH.bin";
        stage_file(&d, &format!("firmware/out/{}", a), &[1u8; 100]);
        stage_file(&d, &format!("firmware/out/{}", b), &[2u8; 50]);
        stage_file(&d, &format!("firmware/out/staging/{}", a), &[3u8; 7]);
        let notes = stage_file(&d, "firmware/out/notes.txt", b"notes");
        let other = stage_file(&d, "firmware/out/something_else.bin", b"x");
        let flash_state = stage_file(&d, "flash_state.json", b"{}");
        let r = delete_custom(&d, &trust).expect("deleted");
        assert_eq!(r["deleted"].as_array().unwrap().len(), 3);
        assert_eq!(r["freed_bytes"], 157);
        assert_eq!(r["state"]["images"].as_array().unwrap().len(), 0);
        assert!(notes.is_file() && other.is_file() && flash_state.is_file());
        assert!(!out_dir(&d).join("staging").exists());
        let log = std::fs::read_to_string(fw_dir(&d).join("delete.log")).unwrap();
        assert!(log.contains("custom firmware") && log.contains(a) && log.contains("157 bytes"), "{}", log);
        let dir_text = d.to_string_lossy().to_string();
        assert!(!log.contains(dir_text.as_str()), "the log has no path");
        // again: nothing to delete, still fine
        let r2 = delete_custom(&d, &trust).unwrap();
        assert_eq!(r2["deleted"].as_array().unwrap().len(), 0);
        // not while an image is being built
        crate::designer_extra::BUILDING.store(true, Ordering::SeqCst);
        let busy = delete_custom(&d, &trust);
        crate::designer_extra::BUILDING.store(false, Ordering::SeqCst);
        assert_eq!(busy.unwrap_err().0, "BUSY");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn deleting_the_stock_keeps_the_custom_firmware_the_users_files_and_the_flash_record() {
        let _g = lock();
        let d = temp("del_stock");
        let data = payload();
        let trust = trust_for(&data);
        upload_all(&d, &trust, &data, 2000).expect("stock kept");
        let image = stage_file(&d, "firmware/out/OFFLINE_ONLY_STATUSBAR_Preset_3_20261215-100000_NOT_FOR_FLASH.bin", b"img");
        let mine = stage_file(&d, "firmware/stock/UartTFT-II_Flash.bin", b"a file of the user in the stock folder");
        stage_file(&d, "firmware/stock/incoming.part", b"half");
        let flash_state = stage_file(&d, "flash_state.json", b"{}");
        let r = delete_stock(&d, &trust).expect("removed");
        let names: Vec<String> = r["deleted"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
        assert!(names.iter().any(|n| stock_name_ok(n)), "{:?}", names);
        assert!(names.contains(&"incoming.part".to_string()) && names.contains(&"stock.json".to_string()) && names.contains(&"firmware.json".to_string()), "{:?}", names);
        assert_eq!(r["state"]["stock"]["verified"], false);
        assert_eq!(r["state"]["stock"]["present"], false);
        assert!(image.is_file() && mine.is_file() && flash_state.is_file());
        assert!(!stock_record(&d).exists() && !compat_state(&d).exists());
        assert_eq!(r["state"]["images"].as_array().unwrap().len(), 1, "the custom firmware is still listed");
        // again: nothing to delete
        assert_eq!(delete_stock(&d, &trust).unwrap()["deleted"].as_array().unwrap().len(), 0);
        // not while a copy is running
        upload_begin(&d, &trust, "UartTFT-II_Flash.bin", data.len() as u64).unwrap();
        assert_eq!(delete_stock(&d, &trust).unwrap_err().0, "UPLOAD_RUNNING");
        upload_abort();
        assert!(delete_stock(&d, &trust).is_ok());
        let log = std::fs::read_to_string(fw_dir(&d).join("delete.log")).unwrap();
        let dir_text = d.to_string_lossy().to_string();
        assert!(log.contains("stock firmware") && !log.contains(dir_text.as_str()), "{}", log);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_delete_routes_need_the_confirmation_and_the_word() {
        let _g = lock();
        let d = temp("del_routes");
        let data = payload();
        let trust = trust_for(&data);
        let profile = synthetic::profile();
        let fonts = d.join("fonts");
        let call = |m: &str, p: &str, json: bool, body: &str| route_with(m, p, json, body.as_bytes(), &d, &fonts, &trust, &profile);
        for p in ["/api/flash/stock/delete", "/api/flash/custom/delete"].iter() {
            assert_eq!(call("POST", p, false, "{}").unwrap().0, "415 Unsupported Media Type", "{}", p);
            assert!(call("GET", p, true, "").is_none(), "{}", p);
            for body in ["{}", "{\"confirm\":true}", "{\"word\":\"DELETE\"}", "{\"confirm\":false,\"word\":\"DELETE\"}", "{\"confirm\":\"yes\",\"word\":\"DELETE\"}", "{\"confirm\":true,\"word\":\"delete me\"}"].iter() {
                let (s, v) = call("POST", p, true, body).unwrap();
                assert_eq!((s, v["error"].clone()), ("400 Bad Request", json!("CONFIRM_REQUIRED")), "{} {}", p, body);
            }
            assert_eq!(call("POST", p, true, "not json").unwrap().1["error"], "INVALID_JSON");
        }
        stage_file(&d, "firmware/out/OFFLINE_ONLY_STATUSBAR_Preset_3_20261215-100000_NOT_FOR_FLASH.bin", b"img");
        let (s, v) = call("POST", "/api/flash/custom/delete", true, "{\"confirm\":true,\"word\":\"delete\"}").unwrap();
        assert_eq!(s, "200 OK");
        assert_eq!(v["deleted"].as_array().unwrap().len(), 1);
        upload_all(&d, &trust, &data, 5000).unwrap();
        let (s2, v2) = call("POST", "/api/flash/stock/delete", true, "{\"confirm\":true,\"word\":\" DELETE \"}").unwrap();
        assert_eq!(s2, "200 OK");
        assert_eq!(v2["state"]["stock"]["verified"], false);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn paths_in_a_line_of_text_are_changed_to_the_images_folder() {
        let s = scrub_line("WRITTEN /tmp/x/firmware/out/staging/a.bin (read back from disk: identical)", Path::new("/tmp/x/firmware/out/staging"), Path::new("/tmp/x/firmware/out"));
        assert_eq!(s, "WRITTEN /tmp/x/firmware/out/a.bin (read back from disk: identical)");
        assert_eq!(scrub_line("no path here", Path::new("/a"), Path::new("/b")), "no path here");
    }

    #[test]
    fn nothing_in_this_module_can_start_a_flash() {
        let src = include_str!("flash_ui.rs");
        let code: String = src.split("#[cfg(test)]").next().unwrap_or("").to_string();
        for forbidden in ["serialport", "COM4", "CreateFile", "HidApi", "hidapi", "send_feature_report", "std::process::Command"].iter() {
            assert!(!code.contains(forbidden), "flash_ui.rs mentions {}", forbidden);
        }
    }
}
