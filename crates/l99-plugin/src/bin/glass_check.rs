//! glass_check: looks at, and on a COPY of the files changes, the global Glass setting. Used by the plugin build script to test the whole chain on copies
//! of your own files. It refuses to change anything inside %APPDATA%\L99Live (the live folder).
//!
//! glass_check --dir <folder with home_layout.json and layout.json> [--set-global on|off] [--sync] [--apply on|off]
//! Prints STATE_BEFORE, SET_GLOBAL, SYNC, APPLY and STATE_AFTER as one line of JSON each, and RESULT=OK.

use l99_plugin::glass;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn main() {
    let code = match run() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("ERROR: {}", e);
            2
        }
    };
    std::process::exit(code);
}

fn same(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.to_string_lossy().to_lowercase().replace('/', "\\").trim_end_matches('\\').to_string();
    n(a) == n(b)
}

fn on_off(key: &str, val: &str) -> Result<bool, String> {
    match val.to_lowercase().as_str() {
        "on" | "true" => Ok(true),
        "off" | "false" => Ok(false),
        _ => Err(format!("{} must be on or off", key)),
    }
}

fn run() -> Result<i32, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let (mut dir, mut set, mut apply, mut sync) = (None::<PathBuf>, None::<bool>, None::<bool>, false);
    let mut i = 0;
    while i < argv.len() {
        let key = argv[i].as_str();
        if key == "--sync" {
            sync = true;
            i += 1;
            continue;
        }
        let val = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", key))?;
        match key {
            "--dir" => dir = Some(PathBuf::from(val)),
            "--set-global" => set = Some(on_off(key, &val)?),
            "--apply" => apply = Some(on_off(key, &val)?),
            other => return Err(format!("unknown argument {}", other)),
        }
        i += 2;
    }
    let dir = dir.ok_or_else(|| "--dir <folder> is required".to_string())?;
    if set.is_some() || sync || apply.is_some() {
        if let Ok(app) = std::env::var("APPDATA") {
            if same(&dir, &PathBuf::from(app).join("L99Live")) {
                return Err("refusing to change the live L99Live folder; use a copy".to_string());
            }
        }
    }
    println!("STATE_BEFORE={}", glass::state(&dir));
    if let Some(g) = set {
        let p = dir.join(glass::HOME_FILE);
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {}", p.display(), e))?;
        let mut v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {}", p.display(), e))?;
        v["glass"] = Value::Bool(g);
        std::fs::write(&p, serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        println!("SET_GLOBAL={}", g);
    }
    if let Some(g) = apply {
        match glass::apply(&dir, g) {
            Ok(v) => println!("APPLY={}", v),
            Err(e) => return Err(format!("apply failed: {}", e)),
        }
    }
    if sync {
        match glass::sync(&dir) {
            Ok(v) => println!("SYNC={}", v),
            Err(e) => return Err(format!("sync failed: {}", e)),
        }
    }
    println!("STATE_AFTER={}", glass::state(&dir));
    println!("RESULT=OK");
    Ok(0)
}
