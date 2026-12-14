//! Builds a screen image with the status bar of a skin from the user's trusted original, OFFLINE, and proves what it changed.
//!
//! This is the same work as the command line tool `sbpatch`, as a library function for the Designer's Firmware tab: open the trusted original (size, SHA-256,
//! tables), draw the 35 sprites of the skin, append them after the project's end and repoint the 70 icon descriptors, run the output gate, read the new
//! art back from both language banks, compare the bar drawn from the image's own pixels with the preview, and (when asked) write ONE new file
//! `OFFLINE_ONLY_STATUSBAR_<skin>_<time>_NOT_FOR_FLASH.bin`. It never overwrites a file. NOTHING IN THIS FILE FLASHES OR OPENS A DEVICE.

use crate::sbtools::{demo_states, layer_from_words, placement};
use l99_core::skin::SkinParams;
use l99_fw::hash::{crc32_screen, sha256_hex};
use l99_fw::interface::{InterfaceFile, Profile};
use l99_fw::statusbar::{apply, gate, Sprite};
use l99_render::canvas::{Canvas, Layer};
use l99_render::fonts::Fonts;
use l99_render::statusbar::{argb4444_words, catalogue, draw_plate, draw_sprites, placed};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct BuildReport {
    pub ok: bool,
    pub skin: String,
    pub lines: Vec<String>,
    pub sha256: String,
    pub crc32: u32,
    pub size: usize,
    /// the file that was written (None for a dry run, a failure, or when no folder was given)
    pub image: Option<PathBuf>,
}

fn blocked(skin: &str, lines: Vec<String>) -> BuildReport {
    BuildReport { ok: false, skin: skin.to_string(), lines, sha256: String::new(), crc32: 0, size: 0, image: None }
}

fn safe_name(skin: &str) -> String {
    skin.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

/// Build from an already opened profile and bytes. `out_dir` None = dry run.
pub fn build_with_profile(bytes: Vec<u8>, profile: Profile, fonts_dir: &Path, sk: &SkinParams, out_dir: Option<&Path>) -> BuildReport {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("skin {} ({} mode, {} bar)", sk.name, sk.mode.name(), sk.bar.name()));
    let mut file = match InterfaceFile::open_with(bytes, profile) {
        Ok(f) => f,
        Err(e) => {
            lines.push(format!("BLOCKED: {}", e));
            return blocked(sk.name, lines);
        }
    };
    lines.push(format!("OPENED_AS_TRUSTED ({}), project end 0x{:08X}", file.profile().name, file.project_end()));
    let fonts = match Fonts::load_dir(fonts_dir) {
        Ok(f) => f,
        Err(e) => {
            lines.push(format!("BLOCKED: fonts: {}", e));
            return blocked(sk.name, lines);
        }
    };
    let cat = catalogue(&fonts, sk);
    let mut sprites: Vec<Sprite> = Vec::new();
    for p in cat.iter() {
        sprites.push(Sprite { id: p.icon as usize, width: p.layer.w, height: p.layer.h, pixels: argb4444_words(&p.layer) });
    }
    let rep = match apply(&mut file, &sprites) {
        Ok(r) => r,
        Err(e) => {
            lines.push(format!("BLOCKED: {}", e));
            return blocked(sk.name, lines);
        }
    };
    for l in rep.lines().into_iter().take(3) {
        lines.push(l);
    }
    let g = gate(&file);
    lines.push(format!("OUTPUT GATE: {}", if g.ok { "PASS" } else { "FAIL" }));
    for l in g.lines.iter() {
        lines.push(format!("  {}", l));
    }
    for l in file.summary_lines() {
        lines.push(format!("  {}", l));
    }
    let mut problems: Vec<String> = Vec::new();
    if !g.ok {
        problems.push("the output gate has a FAIL line".to_string());
    }
    // read the new art back from both banks
    let mut readback_bad = 0usize;
    let mut cache: HashMap<u16, Layer> = HashMap::new();
    for s in sprites.iter() {
        for bank in 0..2usize {
            match file.pixels(s.id, bank) {
                Ok(px) => {
                    if px != s.pixels {
                        readback_bad += 1;
                    }
                    if bank == 0 {
                        cache.insert(s.id as u16, layer_from_words(s.width, s.height, &px));
                    }
                }
                Err(_) => readback_bad += 1,
            }
        }
    }
    lines.push(format!("READBACK: {} icons x 2 banks, differences {}", sprites.len(), readback_bad));
    if readback_bad > 0 {
        problems.push(format!("{} icon read-backs differ from the sprites", readback_bad));
    }
    // preview equals install: the bar drawn from the image's own pixels against the preview
    let mut diff_total = 0usize;
    let mut place_bad = 0usize;
    for (_label, st) in demo_states().iter() {
        let mut prev = Canvas::new(320, 34, sk.bg);
        draw_plate(&mut prev, sk);
        draw_sprites(&mut prev, &fonts, sk, st);
        let mut inst = Canvas::new(320, 34, sk.bg);
        draw_plate(&mut inst, sk);
        let want = placement(st);
        for (id, x, y) in want.iter() {
            if let Some(l) = cache.get(id) {
                inst.over_layer(*x, *y, l);
            }
        }
        let got: Vec<(u16, i32, i32)> = placed(&fonts, sk, st).iter().map(|p| (p.icon, p.x, p.y)).collect();
        if got != want {
            place_bad += 1;
        }
        for y in 0..34usize {
            for x in 0..320usize {
                if prev.get_u8(x, y) != inst.get_u8(x, y) {
                    diff_total += 1;
                }
            }
        }
    }
    lines.push(format!("PREVIEW EQUALS INSTALL: differing pixels {} in 6 states, placements that differ {}", diff_total, place_bad));
    if diff_total > 0 || place_bad > 0 {
        problems.push("the status bar drawn from the image differs from the preview".to_string());
    }
    let sha = sha256_hex(file.bytes());
    let crc = crc32_screen(file.bytes());
    let size = file.bytes().len();
    lines.push(format!("IMAGE: {} bytes, SHA-256 {}, screen CRC32 0x{:08X}, project end 0x{:08X}", size, sha, crc, file.project_end()));
    if !problems.is_empty() {
        for p in problems.iter() {
            lines.push(format!("BLOCKED_BECAUSE: {}", p));
        }
        return BuildReport { ok: false, skin: sk.name.to_string(), lines, sha256: sha, crc32: crc, size, image: None };
    }
    let mut image: Option<PathBuf> = None;
    match out_dir {
        None => lines.push("DRY RUN: no image was written".to_string()),
        Some(dir) => {
            if let Err(e) = std::fs::create_dir_all(dir) {
                lines.push(format!("BLOCKED: {}: {}", dir.display(), e));
                return BuildReport { ok: false, skin: sk.name.to_string(), lines, sha256: sha, crc32: crc, size, image: None };
            }
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let path = dir.join(format!("OFFLINE_ONLY_STATUSBAR_{}_{}_NOT_FOR_FLASH.bin", safe_name(sk.name), stamp));
            let wrote = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).and_then(|mut fh| {
                fh.write_all(file.bytes())?;
                fh.flush()
            });
            match wrote {
                Err(e) => {
                    lines.push(format!("BLOCKED: {}: {}", path.display(), e));
                    return BuildReport { ok: false, skin: sk.name.to_string(), lines, sha256: sha, crc32: crc, size, image: None };
                }
                Ok(()) => {
                    // the file on disk once more, through a fresh parser
                    let back = std::fs::read(&path).unwrap_or_default();
                    let same = sha256_hex(&back) == sha;
                    lines.push(format!("WRITTEN {} (read back from disk: {})", path.display(), if same { "identical" } else { "DIFFERENT" }));
                    if !same {
                        return BuildReport { ok: false, skin: sk.name.to_string(), lines, sha256: sha, crc32: crc, size, image: None };
                    }
                    image = Some(path);
                }
            }
        }
    }
    lines.push("This image is for offline use only. Flashing needs your explicit approval in a separate step; nothing here sends anything to the device.".to_string());
    BuildReport { ok: true, skin: sk.name.to_string(), lines, sha256: sha, crc32: crc, size, image }
}

/// Build from the user's original file: it is checked against the trusted SHA-256 and size before anything else.
pub fn build_trusted(stock: &Path, fonts_dir: &Path, sk: &SkinParams, out_dir: Option<&Path>) -> BuildReport {
    let bytes = match std::fs::read(stock) {
        Ok(b) => b,
        Err(e) => return blocked(sk.name, vec![format!("BLOCKED: cannot read {}: {}", stock.display(), e)]),
    };
    build_with_profile(bytes, Profile::screen_a(), fonts_dir, sk, out_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::designer_render::ensure_fonts;
    use l99_core::skin::by_name;
    use l99_fw::synthetic;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("l99_fw_build_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_synthetic_image_gets_the_status_bar_and_every_check_passes() {
        let d = temp("ok");
        let fonts = ensure_fonts(&d.join("fonts")).unwrap();
        let sk = by_name("Preset 3").unwrap();
        let r = build_with_profile(synthetic::image(), synthetic::profile(), &fonts, &sk, None);
        assert!(r.ok, "{:#?}", r.lines);
        assert!(r.lines.iter().any(|l| l.contains("OUTPUT GATE: PASS")));
        assert!(r.lines.iter().any(|l| l.contains("READBACK: 35 icons x 2 banks, differences 0")), "{:#?}", r.lines);
        assert!(r.lines.iter().any(|l| l.contains("differing pixels 0 in 6 states")), "{:#?}", r.lines);
        assert!(r.lines.iter().any(|l| l.contains("DRY RUN")));
        assert_eq!(r.sha256.len(), 64);
        assert_eq!(r.size, synthetic::LEN);
        assert!(r.image.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn two_skins_make_two_different_images() {
        let d = temp("two");
        let fonts = ensure_fonts(&d.join("fonts")).unwrap();
        let a = build_with_profile(synthetic::image(), synthetic::profile(), &fonts, &by_name("Factory").unwrap(), None);
        let b = build_with_profile(synthetic::image(), synthetic::profile(), &fonts, &by_name("Night Circuit").unwrap(), None);
        assert!(a.ok && b.ok);
        assert_ne!(a.sha256, b.sha256);
        assert_ne!(a.crc32, b.crc32);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_file_is_written_once_under_a_not_for_flash_name_and_never_overwritten() {
        let d = temp("write");
        let fonts = ensure_fonts(&d.join("fonts")).unwrap();
        let out = d.join("out");
        let sk = by_name("Gaming 3D").unwrap();
        let r = build_with_profile(synthetic::image(), synthetic::profile(), &fonts, &sk, Some(&out));
        assert!(r.ok, "{:#?}", r.lines);
        let p = r.image.clone().expect("written");
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("OFFLINE_ONLY_STATUSBAR_Gaming_3D_") && name.ends_with("_NOT_FOR_FLASH.bin"), "{}", name);
        assert_eq!(std::fs::read(&p).unwrap().len(), synthetic::LEN);
        assert_eq!(sha256_hex(&std::fs::read(&p).unwrap()), r.sha256);
        // the same second again: create_new refuses, the existing file stays as it is
        let before = std::fs::read(&p).unwrap();
        let again = build_with_profile(synthetic::image(), synthetic::profile(), &fonts, &sk, Some(&out));
        if let Some(p2) = again.image.as_ref() {
            assert!(p2 != &p || std::fs::read(&p).unwrap() == before);
        }
        assert_eq!(std::fs::read(&p).unwrap(), before);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_that_is_not_the_trusted_original_is_refused() {
        let d = temp("notstock");
        let fonts = ensure_fonts(&d.join("fonts")).unwrap();
        let sk = by_name("Preset 3").unwrap();
        let f = d.join("x.bin");
        std::fs::write(&f, vec![0u8; 1000]).unwrap();
        let r = build_trusted(&f, &fonts, &sk, Some(&d.join("out")));
        assert!(!r.ok);
        assert!(r.lines.iter().any(|l| l.starts_with("BLOCKED")), "{:#?}", r.lines);
        assert!(!d.join("out").exists(), "nothing is written for a refused file");
        let missing = build_trusted(&d.join("missing.bin"), &fonts, &sk, None);
        assert!(!missing.ok && missing.lines[0].contains("cannot read"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_synthetic_image_with_a_changed_icon_size_is_blocked_before_anything_is_written() {
        let d = temp("size");
        let fonts = ensure_fonts(&d.join("fonts")).unwrap();
        let sk = by_name("Preset 3").unwrap();
        let mut bytes = synthetic::image();
        // icon 14 is 36 x 18 in the image; make its width 40 so that the sprite no longer fits the descriptor
        let o = 0x600 + 14 * 12 + 4;
        bytes[o] = 40;
        bytes[0x600 + (569 + 14) * 12 + 4] = 40;
        let r = build_with_profile(bytes, synthetic::profile(), &fonts, &sk, Some(&d.join("out")));
        assert!(!r.ok);
        assert!(r.lines.iter().any(|l| l.contains("The records fix the size")), "{:#?}", r.lines);
        assert!(!d.join("out").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn names_are_made_safe_for_a_file_name() {
        assert_eq!(safe_name("Gaming 3D"), "Gaming_3D");
        assert_eq!(safe_name("a/b\\c:d"), "a_b_c_d");
    }
}
