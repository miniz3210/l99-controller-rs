//! How the plugin's Designer draws its previews (no Python).
//!
//! Two ways to run the render tools `render_pages` and `render_page22`, with the same arguments and the same pictures:
//!   * in the plugin itself (feature `inproc`, the default of the release build): their source is compiled into this crate, see `cli_args` and `inproc`;
//!   * as separate programs from a tools folder (`Backend::Spawn`, used by the smoke test to compare, and when `inproc` is not built).
//! The fonts are inside the plugin: the variable font Inter is embedded and written once to `%APPDATA%\L99Live\runtime\fonts` (only when no
//! folder with an Inter font is configured). The Designer copies the pictures to the file names its page already uses. Nothing here talks to a device.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

pub const DEFAULT_TOOLS_DIR: &str = r"C:\temp\l99-controller-rs\target\release";

/// The font of every preview, inside the program (SIL Open Font License 1.1, see assets/fonts and THIRD_PARTY_NOTICES.md).
pub const EMBEDDED_INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Variable.ttf");
const EMBEDDED_NAME: &str = "Inter-Variable.ttf";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Backend {
    InProc,
    Spawn,
}

/// In the plugin when this build has the `inproc` feature, else as separate programs.
pub fn default_backend() -> Backend {
    if cfg!(feature = "inproc") {
        Backend::InProc
    } else {
        Backend::Spawn
    }
}

fn tool_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{}.exe", base)
    } else {
        base.to_string()
    }
}

pub fn has_fonts(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten().any(|e| {
                let n = e.file_name().to_string_lossy().to_lowercase();
                n.starts_with("inter") && n.ends_with(".ttf")
            })
        })
        .unwrap_or(false)
}

pub fn has_tools(dir: &Path) -> bool {
    dir.join(tool_name("render_pages")).is_file() && dir.join(tool_name("render_page22")).is_file()
}

fn first_match(candidates: Vec<PathBuf>, ok: fn(&Path) -> bool) -> PathBuf {
    for p in candidates.iter() {
        if ok(p) {
            return p.clone();
        }
    }
    candidates.into_iter().next().unwrap_or_default()
}

/// The folder the plugin writes its embedded font to: `%APPDATA%\L99Live\runtime\fonts`.
pub fn runtime_fonts_dir() -> PathBuf {
    std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("L99Live")
        .join("runtime")
        .join("fonts")
}

/// The folder with the fonts: the configured one, the `fonts` folder next to the plugin, the repository's `assets\fonts`, each only when it holds
/// an Inter font; else the runtime folder (where `ensure_fonts` writes the embedded font).
pub fn resolve_fonts(configured: &str, exe_dir: Option<&Path>, repo: &Path) -> PathBuf {
    let mut c: Vec<PathBuf> = Vec::new();
    if !configured.trim().is_empty() {
        c.push(PathBuf::from(configured));
    }
    if let Some(d) = exe_dir {
        c.push(d.join("fonts"));
    }
    c.push(repo.join("assets").join("fonts"));
    for p in c.iter() {
        if has_fonts(p) {
            return p.clone();
        }
    }
    runtime_fonts_dir()
}

/// A folder with an Inter font: `dir` itself when it already has one (it is never touched then), else `dir` after the embedded font was written to it.
pub fn ensure_fonts(dir: &Path) -> Result<PathBuf, String> {
    if has_fonts(dir) {
        return Ok(dir.to_path_buf());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    let target = dir.join(EMBEDDED_NAME);
    let tmp = dir.join(format!("{}.tmp", EMBEDDED_NAME));
    std::fs::write(&tmp, EMBEDDED_INTER).map_err(|e| format!("{}: {}", tmp.display(), e))?;
    std::fs::rename(&tmp, &target).map_err(|e| format!("{}: {}", target.display(), e))?;
    Ok(dir.to_path_buf())
}

pub fn fonts_ready(dir: &Path) -> bool {
    ensure_fonts(dir).is_ok()
}

/// The folder with render_pages and render_page22 (only used by `Backend::Spawn`).
pub fn resolve_tools(configured: &str, exe_dir: Option<&Path>) -> PathBuf {
    let mut c: Vec<PathBuf> = Vec::new();
    if !configured.trim().is_empty() {
        c.push(PathBuf::from(configured));
    }
    if let Some(d) = exe_dir {
        c.push(d.to_path_buf());
        c.push(d.join("tools"));
    }
    c.push(PathBuf::from(DEFAULT_TOOLS_DIR));
    first_match(c, has_tools)
}

/// True when previews can be drawn: fonts are there (or can be written) and, if the tools run as separate programs, the tools are there.
pub fn tools_ready(tools: &Path, fonts: &Path) -> bool {
    fonts_ready(fonts) && (default_backend() == Backend::InProc || has_tools(tools))
}

fn check_ready(backend: Backend, tools: &Path, fonts: &Path) -> Result<PathBuf, String> {
    let f = ensure_fonts(fonts).map_err(|e| format!("FONTS_NOT_AVAILABLE {}", e))?;
    if backend == Backend::Spawn && !has_tools(tools) {
        return Err(format!("TOOLS_NOT_FOUND {} (render_pages and render_page22 must be in this folder)", tools.display()));
    }
    Ok(f)
}

/// Width and height from the header of a PNG file.
pub fn png_size(path: &Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut b = [0u8; 24];
    f.read_exact(&mut b).ok()?;
    if b[..8] != [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] || &b[12..16] != b"IHDR" {
        return None;
    }
    Some((u32::from_be_bytes([b[16], b[17], b[18], b[19]]), u32::from_be_bytes([b[20], b[21], b[22], b[23]])))
}

pub fn list_pngs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().map(|x| x.to_string_lossy().to_lowercase() == "png").unwrap_or(false))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn lower_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// The 320 x 480 picture that render_page22 wrote (a comparison or difference picture is never taken).
pub fn pick_page22(dir: &Path) -> Option<PathBuf> {
    let all: Vec<PathBuf> = list_pngs(dir).into_iter().filter(|p| png_size(p) == Some((320, 480))).collect();
    let plain: Vec<&PathBuf> = all
        .iter()
        .filter(|p| {
            let n = lower_name(p);
            !n.contains("compare") && !n.contains("diff") && !n.contains("montage")
        })
        .collect();
    plain.first().map(|p| (*p).clone()).or_else(|| all.first().cloned())
}

/// The page picture whose file name ends with `<tag>.png` (tag like "_home"), 320 x 480.
pub fn pick_page(dir: &Path, tag: &str) -> Option<PathBuf> {
    let want = format!("{}.png", tag.to_lowercase());
    list_pngs(dir).into_iter().find(|p| lower_name(p).ends_with(&want) && png_size(p) == Some((320, 480)))
}

fn s(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

fn on_off(b: bool) -> String {
    if b {
        "on".to_string()
    } else {
        "off".to_string()
    }
}

/// Run a program with a time limit; returns what it printed, or the last lines of its output when it failed.
pub fn run_tool(exe: &Path, args: &[String], timeout_s: u64) -> Result<String, String> {
    let mut cmd = Command::new(exe);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let child = cmd.spawn().map_err(|e| format!("SPAWN_FAILED {} {}", exe.display(), e))?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(Duration::from_secs(timeout_s)) {
        Ok(Ok(o)) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).trim().to_string()),
        Ok(Ok(o)) => {
            let all = format!("{} {}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            let lines: Vec<&str> = all.lines().filter(|l| !l.trim().is_empty()).collect();
            Err(format!("RENDER_FAILED {}", lines[lines.len().saturating_sub(6)..].join(" | ")))
        }
        Ok(Err(e)) => Err(format!("RENDER_FAILED {}", e)),
        Err(_) => Err(format!("RENDER_TIMEOUT_{}S", timeout_s)),
    }
}

#[cfg(feature = "inproc")]
fn run_inproc(tool: &str, args: &[String]) -> Result<String, String> {
    crate::inproc::run(tool, args)
}

#[cfg(not(feature = "inproc"))]
fn run_inproc(_tool: &str, _args: &[String]) -> Result<String, String> {
    Err("INPROC_NOT_BUILT this plugin was built without the inproc feature".to_string())
}

fn run_cli(backend: Backend, tools: &Path, tool: &str, args: &[String], timeout_s: u64) -> Result<String, String> {
    match backend {
        Backend::InProc => run_inproc(tool, args),
        Backend::Spawn => run_tool(&tools.join(tool_name(tool)), args, timeout_s),
    }
}

fn last_line(log: &str) -> &str {
    log.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("")
}

/// Page 22 (OpenDeck) with the chosen backend: leaves the picture as PAGE22_FULL_320x480.png in `out_dir`.
pub fn render_page22_with(backend: Backend, tools: &Path, fonts: &Path, assets: &Path, layout_file: &Path, out_dir: &Path, skin: &str, glass: bool) -> Result<String, String> {
    let fonts_dir = check_ready(backend, tools, fonts)?;
    std::fs::create_dir_all(out_dir).map_err(|e| format!("WRITE_FAILED {}", e))?;
    let mut a: Vec<String> = vec![
        "--layout".to_string(), s(layout_file),
        "--fonts".to_string(), s(&fonts_dir),
        "--out".to_string(), s(out_dir),
        "--skin".to_string(), skin.to_string(),
        "--glass".to_string(), on_off(glass),
        "--name".to_string(), "P22".to_string(),
    ];
    if assets.is_dir() {
        a.push("--assets".to_string());
        a.push(s(assets));
    }
    let log = run_cli(backend, tools, "render_page22", &a, 90)?;
    let pick = pick_page22(out_dir).ok_or_else(|| format!("RENDER_NO_PAGE22_PNG in {}", out_dir.display()))?;
    std::fs::copy(&pick, out_dir.join("PAGE22_FULL_320x480.png")).map_err(|e| format!("WRITE_FAILED {}", e))?;
    Ok(format!("{} RENDER=RUST {} CHECK=NOT_COMPARED", last_line(&log), if backend == Backend::InProc { "IN_PLUGIN" } else { "TOOL" }))
}

pub fn render_page22(tools: &Path, fonts: &Path, assets: &Path, layout_file: &Path, out_dir: &Path, skin: &str, glass: bool) -> Result<String, String> {
    render_page22_with(default_backend(), tools, fonts, assets, layout_file, out_dir, skin, glass)
}

/// Home, Play, Real-Time Data and Numpad with the chosen backend: leaves the pictures under the names the Designer uses
/// (EMULATED_PAGE01_WITH_WIDGETS.png, EMULATED_PAGE01.png, EMULATED_PAGE18.png, EMULATED_PAGE19_WITH_WIDGETS.png, EMULATED_PAGE21.png).
pub fn render_pages_with(backend: Backend, tools: &Path, fonts: &Path, home_layout: &Path, out_dir: &Path, skin: &str, glass: bool) -> Result<String, String> {
    let fonts_dir = check_ready(backend, tools, fonts)?;
    std::fs::create_dir_all(out_dir).map_err(|e| format!("WRITE_FAILED {}", e))?;
    let a: Vec<String> = vec![
        "--fonts".to_string(), s(&fonts_dir),
        "--out".to_string(), s(out_dir),
        "--page".to_string(), "all".to_string(),
        "--skin".to_string(), skin.to_string(),
        "--glass".to_string(), on_off(glass),
        "--home-layout".to_string(), s(home_layout),
        "--name".to_string(), "PG".to_string(),
    ];
    let log = run_cli(backend, tools, "render_pages", &a, 120)?;
    let map: Vec<(&str, Vec<&str>)> = vec![
        ("_home", vec!["EMULATED_PAGE01_WITH_WIDGETS.png", "EMULATED_PAGE01.png"]),
        ("_play", vec!["EMULATED_PAGE18.png"]),
        ("_data", vec!["EMULATED_PAGE19_WITH_WIDGETS.png"]),
        ("_numpad", vec!["EMULATED_PAGE21.png"]),
    ];
    for (tag, names) in map.iter() {
        let src = pick_page(out_dir, tag).ok_or_else(|| format!("RENDER_NO_PNG for {} in {}", tag, out_dir.display()))?;
        for n in names.iter() {
            std::fs::copy(&src, out_dir.join(n)).map_err(|e| format!("WRITE_FAILED {}", e))?;
        }
    }
    Ok(format!("{} RENDER=RUST {} CHECK=NOT_COMPARED", last_line(&log), if backend == Backend::InProc { "IN_PLUGIN" } else { "TOOL" }))
}

pub fn render_pages(tools: &Path, fonts: &Path, home_layout: &Path, out_dir: &Path, skin: &str, glass: bool) -> Result<String, String> {
    render_pages_with(default_backend(), tools, fonts, home_layout, out_dir, skin, glass)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("l99_designer_render_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("temp folder");
        d
    }

    fn fake_png(path: &Path, w: u32, h: u32) {
        let mut b: Vec<u8> = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R'];
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&h.to_be_bytes());
        std::fs::write(path, b).expect("write");
    }

    #[test]
    fn png_size_reads_the_header_and_refuses_other_files() {
        let d = temp("size");
        fake_png(&d.join("a.png"), 320, 480);
        std::fs::write(d.join("b.png"), b"not a png at all, just text of some length").unwrap();
        std::fs::write(d.join("c.png"), b"short").unwrap();
        assert_eq!(png_size(&d.join("a.png")), Some((320, 480)));
        assert_eq!(png_size(&d.join("b.png")), None);
        assert_eq!(png_size(&d.join("c.png")), None);
        assert_eq!(png_size(&d.join("missing.png")), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn page22_picture_is_the_plain_320_by_480_one() {
        let d = temp("p22");
        fake_png(&d.join("P22_compare.png"), 320, 480);
        fake_png(&d.join("P22_wide.png"), 960, 480);
        assert_eq!(pick_page22(&d).unwrap().file_name().unwrap().to_string_lossy(), "P22_compare.png", "a compare picture is taken only when nothing else is there");
        fake_png(&d.join("P22_Preset_3.png"), 320, 480);
        assert_eq!(pick_page22(&d).unwrap().file_name().unwrap().to_string_lossy(), "P22_Preset_3.png");
        let empty = temp("p22_empty");
        assert!(pick_page22(&empty).is_none());
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn page_pictures_are_found_by_their_ending() {
        let d = temp("pages");
        for n in ["PG_HOME.png", "PG_PLAY.png", "PG_DATA.png", "PG_NUMPAD.png"].iter() {
            fake_png(&d.join(n), 320, 480);
        }
        fake_png(&d.join("PG.png"), 1300, 480);
        assert!(pick_page(&d, "_home").is_some());
        assert!(pick_page(&d, "_numpad").is_some());
        assert!(pick_page(&d, "_page22").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_embedded_font_is_a_real_font_file() {
        assert!(EMBEDDED_INTER.len() > 100_000, "{} bytes", EMBEDDED_INTER.len());
        let tag = &EMBEDDED_INTER[..4];
        assert!(tag == [0x00, 0x01, 0x00, 0x00] || tag == b"OTTO" || tag == b"true", "{:?}", tag);
    }

    #[test]
    fn the_embedded_font_is_written_once_and_a_folder_with_a_font_is_never_touched() {
        let d = temp("fonts");
        let runtime = d.join("runtime");
        assert!(!has_fonts(&runtime));
        assert_eq!(ensure_fonts(&runtime).unwrap(), runtime);
        assert!(has_fonts(&runtime));
        assert_eq!(std::fs::read(runtime.join(EMBEDDED_NAME)).unwrap().len(), EMBEDDED_INTER.len());
        assert!(!runtime.join(format!("{}.tmp", EMBEDDED_NAME)).exists());
        // a folder that already has an Inter font is left as it is, whatever its content
        let own = d.join("own");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("Inter-Custom.ttf"), b"mine").unwrap();
        assert_eq!(ensure_fonts(&own).unwrap(), own);
        assert_eq!(std::fs::read(own.join("Inter-Custom.ttf")).unwrap(), b"mine");
        assert!(!own.join(EMBEDDED_NAME).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folder_that_cannot_be_created_is_reported() {
        let d = temp("blocked");
        let file = d.join("blocked");
        std::fs::write(&file, b"x").unwrap();
        assert!(ensure_fonts(&file).is_err());
        assert!(!fonts_ready(&file));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn fonts_and_tools_folders_are_resolved_by_content() {
        let d = temp("resolve");
        let fonts = d.join("fonts");
        let other = d.join("other");
        std::fs::create_dir_all(&fonts).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(fonts.join("Inter-Variable.ttf"), b"x").unwrap();
        // the configured folder has no font, the one next to the plugin has
        assert_eq!(resolve_fonts(other.to_str().unwrap(), Some(d.as_path()), &d.join("repo")), fonts);
        // the configured folder wins when it has one
        let mine = d.join("mine");
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::write(mine.join("Inter-Bold.ttf"), b"x").unwrap();
        assert_eq!(resolve_fonts(mine.to_str().unwrap(), Some(d.as_path()), &d.join("repo")), mine);
        // nothing has a font: the runtime folder (where the embedded font is written)
        let none = temp("resolve_none");
        assert_eq!(resolve_fonts("", Some(none.as_path()), &none.join("repo")), runtime_fonts_dir());
        let tools = d.join("tools");
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::write(tools.join(tool_name("render_pages")), b"x").unwrap();
        assert!(!has_tools(&tools));
        std::fs::write(tools.join(tool_name("render_page22")), b"x").unwrap();
        assert!(has_tools(&tools));
        assert_eq!(resolve_tools("", Some(d.as_path())), tools);
        assert!(tools_ready(&tools, &fonts));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&none);
    }

    #[test]
    fn missing_fonts_or_tools_give_a_clear_error_before_anything_runs() {
        let d = temp("errors");
        let blocked = d.join("blocked");
        std::fs::write(&blocked, b"x").unwrap();
        for backend in [Backend::InProc, Backend::Spawn].iter() {
            let e = render_page22_with(*backend, &d.join("no_tools"), &blocked, &d, &d.join("l.json"), &d.join("out"), "Factory", false).unwrap_err();
            assert!(e.starts_with("FONTS_NOT_AVAILABLE"), "{}", e);
            let e2 = render_pages_with(*backend, &d.join("no_tools"), &blocked, &d.join("h.json"), &d.join("out"), "Factory", false).unwrap_err();
            assert!(e2.starts_with("FONTS_NOT_AVAILABLE"), "{}", e2);
        }
        // fonts fine, tools missing: only the separate-program way needs the tools
        let e3 = render_pages_with(Backend::Spawn, &d.join("no_tools"), &d.join("fonts_ok"), &d.join("h.json"), &d.join("out"), "Factory", false).unwrap_err();
        assert!(e3.starts_with("TOOLS_NOT_FOUND"), "{}", e3);
        assert!(!d.join("out").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_tool_that_cannot_start_is_reported() {
        let r = run_tool(Path::new("this_program_does_not_exist_l99"), &[], 5);
        assert!(r.unwrap_err().starts_with("SPAWN_FAILED"));
    }

    #[cfg(feature = "inproc")]
    fn page22_layout() -> String {
        let bricks: Vec<serde_json::Value> = (0u8..4)
            .map(|i| {
                serde_json::json!({
                    "brick_id": format!("b{:02}", i), "brick_type": "1x1_button",
                    "grid_x": i, "grid_y": 0, "grid_width": 1, "grid_height": 1,
                    "open_deck_position": i, "btn_id": i,
                    "static_icon": "", "static_label": "", "label_enabled": true,
                    "label_position": "bottom", "glass_enabled": false
                })
            })
            .collect();
        serde_json::json!({ "layout": { "name": "t", "version": "t", "grid": { "rows": 3, "columns": 4 }, "bricks": bricks } }).to_string()
    }

    #[cfg(feature = "inproc")]
    #[test]
    fn the_pages_are_drawn_inside_the_plugin_with_the_embedded_font() {
        let d = temp("inproc_pages");
        let fonts = d.join("fonts");
        let home = d.join("home_layout.json");
        std::fs::write(&home, r#"{"cols":4,"rows":3,"glass":false,"bricks":[{"app":"play","x":0,"y":0,"w":2,"h":1},{"app":"data","x":2,"y":0,"w":1,"h":1},{"app":"numpad","x":0,"y":1,"w":1,"h":1}]}"#).unwrap();
        let out = d.join("out");
        let log = render_pages(&d.join("no_tools_needed"), &fonts, &home, &out, "Preset 3", false).expect("pages are drawn");
        assert!(log.contains("IN_PLUGIN"), "{}", log);
        for n in ["EMULATED_PAGE01_WITH_WIDGETS.png", "EMULATED_PAGE01.png", "EMULATED_PAGE18.png", "EMULATED_PAGE19_WITH_WIDGETS.png", "EMULATED_PAGE21.png"].iter() {
            assert_eq!(png_size(&out.join(n)), Some((320, 480)), "{}", n);
        }
        assert!(has_fonts(&fonts), "the embedded font was written");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(feature = "inproc")]
    #[test]
    fn page_22_is_drawn_inside_the_plugin() {
        let d = temp("inproc_p22");
        let layout = d.join("layout.json");
        std::fs::write(&layout, page22_layout()).unwrap();
        let out = d.join("out");
        let log = render_page22(&d.join("no_tools_needed"), &d.join("fonts"), &d.join("no_assets"), &layout, &out, "Night Circuit", false).expect("page 22 is drawn");
        assert!(log.contains("IN_PLUGIN"), "{}", log);
        assert_eq!(png_size(&out.join("PAGE22_FULL_320x480.png")), Some((320, 480)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(feature = "inproc")]
    #[test]
    fn a_broken_layout_is_reported_not_panicked() {
        let d = temp("inproc_bad");
        let home = d.join("home_layout.json");
        std::fs::write(&home, r#"{"cols":5,"bricks":[]}"#).unwrap();
        let e = render_pages(&d, &d.join("fonts"), &home, &d.join("out"), "Preset 3", false).unwrap_err();
        assert!(e.starts_with("RENDER_FAILED"), "{}", e);
        let _ = std::fs::remove_dir_all(&d);
    }
}
