//! p1check: read-only P1 acceptance against a candidate image built by the project's Python builders (golden reference).
//!
//! p1check --image <candidate .bin> --sha256 <64 hex> --layout22 <layout json> --out <report file>
//!
//! 1. LT: every page background of the restyled pages (1, 2, 3, 18, 19, 21, 22) is decoded and encoded again with `l99_fw::lt::encode`;
//!    the bytes must equal the image's (Python `lt_encode` wrote them). Other pages are reported for information only (vendor encoder).
//! 2. Background slot: the container is rebuilt from its own pixels with `InterfaceFile::wallpaper_container`; the bytes must be equal.
//! 3. Width layout: the Page 22 rectangles computed by `l99_fw::units` from the layout must equal the touch records of page 22
//!    (record index = OpenDeck position); positions not in the layout must be 0,0,0,0 (records 16 and 17 may be the probes, 18 is Home).
//! Reads only; writes only the report. NEVER opens a device.

use l99_fw::hash::sha256_hex;
use l99_fw::interface::{rd16, rd32, InterfaceFile, Profile, FORMAT_LT, PAGE_COUNT, WALLPAPER_BASE};
use l99_fw::lt;
use l99_fw::units::{check, touch_rect, Brick};
use std::path::PathBuf;

const RESTYLED: [usize; 7] = [1, 2, 3, 18, 19, 21, 22];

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

fn as_usize(v: &serde_json::Value, k: &str) -> Result<usize, String> {
    v.get(k).and_then(|x| x.as_u64()).map(|x| x as usize).ok_or_else(|| format!("brick field {} missing or not an integer", k))
}

fn run() -> Result<i32, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut image: Option<PathBuf> = None;
    let mut sha: Option<String> = None;
    let mut layout: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut i = 0;
    while i < argv.len() {
        let val = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", argv[i]))?;
        match argv[i].as_str() {
            "--image" => image = Some(PathBuf::from(val)),
            "--sha256" => sha = Some(val),
            "--layout22" => layout = Some(PathBuf::from(val)),
            "--out" => out = Some(PathBuf::from(val)),
            o => return Err(format!("unknown argument {}", o)),
        }
        i += 2;
    }
    let image = image.ok_or("--image is required")?;
    let sha = sha.ok_or("--sha256 is required")?;
    let layout = layout.ok_or("--layout22 is required")?;
    let out = out.ok_or("--out is required")?;
    let mut lines: Vec<String> = Vec::new();
    let mut fails = 0usize;
    let mut say = |l: String, fail: bool, fails: &mut usize| {
        if fail {
            *fails += 1;
        }
        println!("{}", l);
        lines.push(l);
    };
    say("P1CHECK (read only, never opens a device)".to_string(), false, &mut fails);
    let bytes = std::fs::read(&image).map_err(|e| format!("{}: {}", image.display(), e))?;
    let got = sha256_hex(&bytes);
    if !got.eq_ignore_ascii_case(&sha) {
        return Err(format!("SHA-256 {} is not the expected {}", got, sha));
    }
    say(format!("IMAGE {} SHA-256 {}", image.display(), got), false, &mut fails);
    let mut profile = Profile::screen_a();
    profile.stock_sha256 = None;
    profile.anchor = None;
    let f = InterfaceFile::open_with(bytes, profile).map_err(|e| e.to_string())?;

    // ---- 1. LT
    let mut lt_req = 0usize;
    let mut lt_ok = 0usize;
    for page in 0..PAGE_COUNT {
        let b = f.background(page).map_err(|e| e.to_string())?;
        if b.format != FORMAT_LT || b.size == 0 {
            continue;
        }
        let raw = f.background_bytes(page).map_err(|e| e.to_string())?;
        let required = RESTYLED.contains(&page);
        let res = (|| -> Result<(bool, usize, usize), String> {
            let d = lt::decode(raw).map_err(|e| e.to_string())?;
            let e = lt::encode(&d.pixels, d.width, d.height).map_err(|e| e.to_string())?;
            let pad_ok = raw.len() == e.len() || (raw.len() == e.len() + 1 && raw[e.len()] == 0);
            Ok((raw.len() >= e.len() && raw[..e.len()] == e[..] && pad_ok, e.len(), raw[6] as usize))
        })();
        match res {
            Ok((same, n, chunks)) => {
                if required {
                    lt_req += 1;
                    if same {
                        lt_ok += 1;
                    }
                }
                say(format!("{} LT page {:>2}: {} chunks, {} bytes, re-encoded {}", if same { "PASS" } else if required { "FAIL" } else { "INFO" }, page, chunks, raw.len(), if same { "identical" } else { "different" }), required && !same, &mut fails);
                let _ = n;
            }
            Err(e) => say(format!("{} LT page {:>2}: {}", if required { "FAIL" } else { "INFO" }, page, e), required, &mut fails),
        }
    }
    say(format!("LT_RESTYLED identical {}/{}", lt_ok, lt_req), lt_req == 0, &mut fails);

    // ---- 2. Background slot
    let fb = f.bytes();
    if WALLPAPER_BASE + 11 <= fb.len() {
        let size = rd32(fb, WALLPAPER_BASE);
        let (w, h) = (rd16(fb, WALLPAPER_BASE + 4), rd16(fb, WALLPAPER_BASE + 6));
        if size == 320 * 480 * 2 && w == 320 && h == 480 && WALLPAPER_BASE + 11 + size <= fb.len() {
            let px: Vec<u16> = (0..320 * 480usize).map(|k| rd16(fb, WALLPAPER_BASE + 11 + 2 * k) as u16).collect();
            let c = InterfaceFile::wallpaper_container(&px).map_err(|e| e.to_string())?;
            let same = fb[WALLPAPER_BASE..WALLPAPER_BASE + c.len()] == c[..];
            say(format!("{} WALLPAPER container rebuilt from its pixels is {}", if same { "PASS" } else { "FAIL" }, if same { "identical" } else { "different" }), !same, &mut fails);
        } else {
            say(format!("FAIL WALLPAPER slot header: size {} {}x{}", size, w, h), true, &mut fails);
        }
    }

    // ---- 3. Width layout of page 22
    let text = std::fs::read_to_string(&layout).map_err(|e| format!("{}: {}", layout.display(), e))?;
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let lay = v.get("layout").unwrap_or(&v);
    let rows = lay.get("grid").and_then(|g| g.get("rows")).and_then(|r| r.as_u64()).ok_or("layout.grid.rows missing")? as usize;
    let mut bricks: Vec<Brick> = Vec::new();
    for b in lay.get("bricks").and_then(|x| x.as_array()).ok_or("layout.bricks missing")?.iter() {
        let btn = as_usize(b, "btn_id").or_else(|_| as_usize(b, "open_deck_position"))?;
        bricks.push(Brick { x: as_usize(b, "unit_x")?, y: as_usize(b, "grid_y")?, w: as_usize(b, "unit_w")?, h: as_usize(b, "grid_height")?, btn });
    }
    check(rows, &bricks).map_err(|e| e.to_string())?;
    let recs = f.touch_records(22).map_err(|e| e.to_string())?;
    let words = |k: usize| -> Option<[usize; 4]> {
        recs.get(k).filter(|r| r.length == 16).map(|r| [rd16(fb, r.offset), rd16(fb, r.offset + 2), rd16(fb, r.offset + 4), rd16(fb, r.offset + 6)])
    };
    let mut used: Vec<usize> = Vec::new();
    for b in bricks.iter() {
        let pos = b.open_deck_position();
        used.push(pos);
        let want = touch_rect(b, rows);
        let have = words(pos);
        let same = have == Some(want);
        say(format!("{} UNITS brick btn {} (position {}): computed {:?}, record {:?}", if same { "PASS" } else { "FAIL" }, b.btn, pos, want, have), !same, &mut fails);
    }
    for pos in 0..16usize {
        if used.contains(&pos) {
            continue;
        }
        let have = words(pos);
        let hidden = have == Some([0, 0, 0, 0]);
        say(format!("{} UNITS position {} not in the layout: record {:?}", if hidden { "PASS" } else { "FAIL" }, pos, have), !hidden, &mut fails);
    }
    say(format!("P1CHECK_RESULT={}", if fails == 0 { "PASS" } else { "FAIL" }), false, &mut fails);
    std::fs::write(&out, lines.join("\n") + "\n").map_err(|e| format!("{}: {}", out.display(), e))?;
    Ok(if fails == 0 { 0 } else { 3 })
}
