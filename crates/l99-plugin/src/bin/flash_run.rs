//! flash_run: the real flash, and a read-only identify, from the command line. OWNER-RUN ONLY; no script runs it.
//!
//! flash_run --identify-only
//!     Opens the flash-mode port and sends only the hello (0x30, 0x32) and flash-id requests, prints what the screen answers, closes.
//!     Nothing is written. The screen stays in flash mode: unplug and plug the cable afterwards.
//! flash_run --restart-only
//!     Restart test: opens the flash-mode port, identifies the screen (hello and flash id; refused unless it is the captured profile),
//!     then sends only `4F 08008000` (run the firmware), as the reference project does after a flash. The owner TYPES the confirmation.
//!     Nothing is written to the flash. Then it watches the registry for 15 s: the flash-mode instance should go and the normal one return.
//! flash_run --image <file> --sha256 <64 hex> --out <folder> [--allow-unknown]
//!     Checks the image (SHA-256, size), finds the flash-mode port, then runs l99_fw::flash::run. After the identify the screen's
//!     profile is looked up (flash_profiles: trusted, learned or unknown) and the owner TYPES the confirmation: `WRITE <image8> TO <port>`
//!     for a trusted or learned profile. An unknown profile is refused, unless --allow-unknown is given: then the sentence is
//!     `UNKNOWN <identity8> WRITE <image8> TO <port>`, the verify-progress lag is not checked (the final CRC still must match), and after
//!     a verified success the profile is added to flash_profiles.json. The blocks are sent as the installer does (up to two repeats).
//!     A report is written to <folder>; a flash record (for flash_state.json) only after a verified success.
//!     After a verified success it sends `4F 08008000` on the same connection, 60 ms after the verify, as the reference project does
//!     (BootloaderPort.install, restartWhenDone; the Windows capture also ends with 4F): it tells the bootloader that the install is
//!     finished and leaves bootloader mode. Owner's hardware test 2026-12-18: the screen leaves bootloader mode (COM4 goes, COM6 returns)
//!     but stays black until a power cycle. Unlike the reference, nothing is sent after a failed or mismatched verify: the screen then
//!     stays in bootloader mode so that the image can be written again.
//!
//! Built only with the Cargo feature `device` on Windows; otherwise it prints BLOCKED and does nothing.

#[cfg(not(all(windows, feature = "device")))]
fn main() {
    println!("RESULT=BLOCKED flash_run was built without the device feature (cargo run --features device --bin flash_run ...); nothing was done");
    std::process::exit(3);
}

#[cfg(all(windows, feature = "device"))]
fn main() {
    std::process::exit(real::run());
}

#[cfg(all(windows, feature = "device"))]
mod real {
    use l99_fw::flash::{run as flash, FlashLink, Identity, IdentityVerdict, Progress, SystemClock};
    use l99_fw::flash_wire::{WireLink, WireTransport, CAPTURED_IDENTITY_RAW};
    use l99_fw::hash::{crc32_screen, sha256_hex};
    use l99_plugin::flash_port::{discover, flash_target, restart_request, wait_for_normal_mode, SerialPort};
    use l99_plugin::flash_profiles::{self as profiles, Trust};
    use std::cell::RefCell;
    use std::io::{BufRead, Write};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    const IMAGE_SIZE: usize = 127_599_044;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{:02X}", x)).collect::<Vec<_>>().join(" ")
    }

    fn nonce() -> u32 {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
        (t as u32) | 1
    }

    fn port_now() -> Result<String, String> {
        let ports = discover()?;
        flash_target(&ports)
    }

    pub fn run() -> i32 {
        let argv: Vec<String> = std::env::args().skip(1).collect();
        let r = if argv.len() == 1 && argv[0] == "--identify-only" {
            identify_only()
        } else if argv.len() == 1 && argv[0] == "--restart-only" {
            restart_only()
        } else {
            flash_cmd(&argv)
        };
        match r {
            Ok(c) => c,
            Err(e) => {
                println!("RESULT=FAIL {}", e);
                2
            }
        }
    }

    fn identify_only() -> Result<i32, String> {
        let port = port_now()?;
        println!("PORT={} (flash mode)", port);
        let sp = SerialPort::open(&port)?;
        let mut link = WireLink::new(sp, nonce());
        match link.identify() {
            Ok(id) => {
                let same = id.raw[..] == CAPTURED_IDENTITY_RAW[..];
                println!("IDENTITY {} [{}]", id.label, hex(&id.raw));
                println!("CAPTURED_PROFILE={}", if same { "YES" } else { "NO" });
                println!("WRITTEN=NOTHING. Unplug and plug the cable to leave flash mode.");
                println!("RESULT={}", if same { "PASS" } else { "BLOCKED (unknown profile; a flash would be refused)" });
                Ok(if same { 0 } else { 3 })
            }
            Err(e) => {
                println!("IDENTIFY_FAILED {:?}", e);
                println!("WRITTEN=NOTHING. Unplug and plug the cable to leave flash mode.");
                println!("RESULT=FAIL");
                Ok(2)
            }
        }
    }

    fn restart_only() -> Result<i32, String> {
        let port = port_now()?;
        println!("PORT={} (flash mode)", port);
        let req = restart_request();
        println!("WILL SEND after the identify: {}", hex(&req[..16]));
        let expected = format!("RESTART {}", port);
        println!("Type exactly the next line and press Enter, anything else stops:");
        println!("    {}", expected);
        print!("> ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
        if line.trim() != expected {
            println!("NOT CONFIRMED: nothing was sent.");
            println!("RESULT=CANCELLED");
            return Ok(3);
        }
        let sp = SerialPort::open(&port)?;
        let mut link = WireLink::new(sp, nonce());
        let id = match link.identify() {
            Ok(i) => i,
            Err(e) => {
                println!("IDENTIFY_FAILED {:?}", e);
                println!("RESTART=NOT_SENT");
                println!("RESULT=FAIL");
                return Ok(2);
            }
        };
        println!("IDENTITY {} [{}]", id.label, hex(&id.raw));
        if id.raw[..] != CAPTURED_IDENTITY_RAW[..] {
            println!("CAPTURED_PROFILE=NO RESTART=NOT_SENT");
            println!("RESULT=BLOCKED");
            return Ok(3);
        }
        let mut t = link.into_transport();
        t.pause_ms(60);
        t.send(&req).map_err(|e| format!("send failed: {:?}", e))?;
        println!("RESTART=SENT (no reply is expected)");
        drop(t);
        match wait_for_normal_mode(std::time::Duration::from_secs(15)) {
            Ok(p) => {
                println!("NORMAL_MODE=YES PORT={}", p);
                println!("WRITTEN=NOTHING");
                println!("RESULT=PASS_USB_ONLY (bootloader left; the screen stays black until a power cycle: unplug 5 s, plug back in)");
                Ok(0)
            }
            Err(e) => {
                println!("NORMAL_MODE=NOT_SEEN {}", e);
                println!("WRITTEN=NOTHING. If the screen stays black, unplug the cable for 5 s and plug it back in.");
                println!("RESULT=FAIL");
                Ok(2)
            }
        }
    }

    fn flash_cmd(argv: &[String]) -> Result<i32, String> {
        let mut image: Option<PathBuf> = None;
        let mut want: Option<String> = None;
        let mut out: Option<PathBuf> = None;
        let mut allow_unknown = false;
        let mut i = 0;
        while i < argv.len() {
            if argv[i] == "--allow-unknown" {
                allow_unknown = true;
                i += 1;
                continue;
            }
            let v = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", argv[i]))?;
            match argv[i].as_str() {
                "--image" => image = Some(PathBuf::from(v)),
                "--sha256" => want = Some(v),
                "--out" => out = Some(PathBuf::from(v)),
                o => return Err(format!("unknown argument {} (usage: --identify-only | --restart-only | --image <file> --sha256 <hex> --out <folder> [--allow-unknown])", o)),
            }
            i += 2;
        }
        let image = image.ok_or("--image is required")?;
        let want = want.ok_or("--sha256 is required")?;
        let out = out.ok_or("--out is required")?;
        std::fs::create_dir_all(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
        let img = std::fs::read(&image).map_err(|e| format!("{}: {}", image.display(), e))?;
        let sha = sha256_hex(&img);
        if !sha.eq_ignore_ascii_case(&want) {
            return Err(format!("the image SHA-256 is {}, not {}", sha, want));
        }
        if img.len() != IMAGE_SIZE {
            return Err(format!("the image is {} bytes, not {}", img.len(), IMAGE_SIZE));
        }
        let crc = crc32_screen(&img);
        let port = port_now()?;
        let name = image.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        println!("IMAGE {}", name);
        println!("SHA-256 {}", sha);
        println!("SCREEN CRC32 0x{:08X} (the verify answer must carry this)", crc);
        println!("PORT {} (flash mode)", port);
        let ppath = profiles::default_path().ok_or("APPDATA is not set")?;
        let learned = profiles::load(&ppath)?;
        println!("PROFILES {} ({} learned)", ppath.display(), learned.len());
        if allow_unknown {
            println!("OVERRIDE --allow-unknown: an unknown screen may be flashed; the verify-progress lag is not checked, the final CRC must match");
        }
        let sp = SerialPort::open(&port)?;
        let mut link = WireLink::new(sp, nonce());
        if allow_unknown {
            link.set_verify_lag(u64::MAX);
        }
        let plan = l99_fw::flash_wire::plan_for(&img, &name);
        let seen: RefCell<Option<(Trust, String)>> = RefCell::new(None);
        let check = |id: &Identity| -> IdentityVerdict {
            let idhex = profiles::hex(&id.raw);
            let trust = profiles::classify(&id.raw, &learned);
            println!("IDENTITY {} [{}]", idhex, trust.name());
            *seen.borrow_mut() = Some((trust.clone(), idhex.clone()));
            let expected = match profiles::confirmation(&trust, &idhex, &sha, &port, allow_unknown) {
                Some(e) => e,
                None => return IdentityVerdict::Refuse(format!("unknown device profile {} (run with --allow-unknown to override)", idhex)),
            };
            if trust == Trust::Unknown {
                println!("WARNING: this screen has never been flashed with this program. If the flash fails the screen stays in bootloader mode and must be flashed again.");
            }
            println!();
            println!("Type exactly the next line and press Enter to flash, anything else stops:");
            println!("    {}", expected);
            print!("> ");
            let _ = std::io::stdout().flush();
            let mut line = String::new();
            if std::io::stdin().lock().read_line(&mut line).is_err() || line.trim() != expected {
                return IdentityVerdict::Refuse("NOT CONFIRMED by the owner; nothing was written".to_string());
            }
            IdentityVerdict::Accept
        };
        let cancel = AtomicBool::new(false);
        let mut last_step = -1i64;
        let mut obs = |p: &Progress| {
            let step = (p.percent / 2.0) as i64;
            let v = p.verify_percent.map(|x| (x / 5.0) as i64 + 1000).unwrap_or(step);
            if v != last_step {
                last_step = v;
                match p.verify_percent {
                    Some(vp) => println!("{:<8} verify {:5.1}%  {}", p.phase.name(), vp, p.message),
                    None => println!("{:<8} {:5.1}%  {} / {} bytes  {}", p.phase.name(), p.percent, p.sent, p.total, p.message),
                }
            }
        };
        let clock = SystemClock::new();
        let rep = flash(&mut link, &plan, &clock, &check, &cancel, &mut obs);
        let verified = rep.phase.name() == "Done" && !rep.needs_reflash && rep.verify == Some(l99_fw::flash::VerifyOutcome::Match);
        let observed_lag = link.observed_lag();
        let mut learn_line = String::new();
        if verified {
            if let Some((Trust::Unknown, idhex)) = seen.borrow().clone() {
                let lp = profiles::LearnedProfile {
                    identity: idhex,
                    observed_verify_lag: observed_lag,
                    learned_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                    image_sha256: sha.clone(),
                    image_crc32: format!("0x{:08X}", crc),
                };
                learn_line = match profiles::add(&ppath, lp) {
                    Ok(true) => format!("PROFILE_LEARNED {} (observed verify lag 0x{:X})", ppath.display(), observed_lag),
                    Ok(false) => "PROFILE_ALREADY_LEARNED".to_string(),
                    Err(e) => format!("PROFILE_NOT_SAVED {}", e),
                };
            }
        }
        let mut restart_line = "RESTART=NOT_SENT (no verified success; the screen stays in bootloader mode so the image can be written again)".to_string();
        let mut normal_line = String::new();
        if verified {
            let mut t = link.into_transport();
            t.pause_ms(60);
            match t.send(&restart_request()) {
                Ok(()) => {
                    restart_line = "RESTART=SENT 4F 08008000 (end of install, as the reference project)".to_string();
                    drop(t);
                    normal_line = match wait_for_normal_mode(std::time::Duration::from_secs(15)) {
                        Ok(p) => format!("NORMAL_MODE=YES PORT={}", p),
                        Err(e) => format!("NORMAL_MODE=NOT_SEEN {}", e),
                    };
                }
                Err(e) => restart_line = format!("RESTART=SEND_FAILED {:?} (the image is verified; power cycle)", e),
            }
        }
        let mut lines: Vec<String> = Vec::new();
        lines.push(format!("PHASE={}", rep.phase.name()));
        lines.push(format!("VERIFY={:?}", rep.verify));
        lines.push(format!("ERROR={:?}", rep.error));
        lines.push(format!("IDENTITY={:?}", rep.identity.as_ref().map(|i| i.label.clone())));
        lines.push(format!("WARNINGS={:?}", rep.warnings));
        lines.push(format!("BYTES_SENT={} OF {}", rep.bytes_sent, rep.bytes_total));
        lines.push(format!("TRANSFER_S={:.1} VERIFY_S={:.1} TOTAL_S={:.1}", rep.transfer_s, rep.verify_s, rep.duration_s));
        lines.push(format!("NEEDS_REFLASH={}", rep.needs_reflash));
        lines.push(format!("IMAGE={} SHA256={} CRC32=0x{:08X} PORT={}", name, sha, crc, port));
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        if let Some(rec) = rep.record_text(&now, None) {
            let p = out.join("flash_record.json");
            std::fs::write(&p, rec).map_err(|e| e.to_string())?;
            lines.push(format!("RECORD={} (copy it to flash_state.json after review)", p.display()));
        }
        lines.push(format!("TRUST={} OBSERVED_VERIFY_LAG=0x{:X}", seen.borrow().as_ref().map(|s| s.0.name()).unwrap_or("not identified"), observed_lag));
        if !learn_line.is_empty() {
            lines.push(learn_line);
        }
        lines.push(restart_line);
        if !normal_line.is_empty() {
            lines.push(normal_line);
        }
        lines.push("Unplug the cable for 5 s and plug it back in (power cycle): the screen stays black until then.".to_string());
        for l in lines.iter() {
            println!("{}", l);
        }
        std::fs::write(out.join("flash_report.txt"), lines.join("\n") + "\n").map_err(|e| e.to_string())?;
        let ok = rep.phase.name() == "Done" && !rep.needs_reflash;
        println!("RESULT={}", if ok { "PASS" } else { "FAIL" });
        Ok(if ok { 0 } else { 2 })
    }
}
