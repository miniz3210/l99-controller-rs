//! flash_run: the real flash, and a read-only identify, from the command line. OWNER-RUN ONLY; no script runs it.
//!
//! flash_run --identify-only
//!     Opens the flash-mode port and sends only the hello (0x30, 0x32) and flash-id requests, prints what the screen answers, closes.
//!     Nothing is written. The screen stays in flash mode: unplug and plug the cable afterwards.
//! flash_run --image <file> --sha256 <64 hex> --out <folder>
//!     Checks the image (SHA-256, size), finds the flash-mode port, asks the owner to TYPE the confirmation, then runs
//!     l99_fw::flash::run: identify (refused unless the screen's identity equals the captured one), the blocks, the device's verify.
//!     A report is written to <folder>; a flash record (for flash_state.json) only after a verified success.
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
    use l99_fw::flash::{run as flash, FlashLink, FlashPlan, Identity, IdentityVerdict, Progress, SystemClock};
    use l99_fw::flash_wire::{WireLink, BLOCK_SIZE, CAPTURED_IDENTITY_RAW};
    use l99_fw::hash::{crc32_screen, sha256_hex};
    use l99_plugin::flash_port::{discover, flash_target, SerialPort};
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
        let r = if argv.len() == 1 && argv[0] == "--identify-only" { identify_only() } else { flash_cmd(&argv) };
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

    fn flash_cmd(argv: &[String]) -> Result<i32, String> {
        let mut image: Option<PathBuf> = None;
        let mut want: Option<String> = None;
        let mut out: Option<PathBuf> = None;
        let mut i = 0;
        while i < argv.len() {
            let v = argv.get(i + 1).cloned().ok_or_else(|| format!("missing value after {}", argv[i]))?;
            match argv[i].as_str() {
                "--image" => image = Some(PathBuf::from(v)),
                "--sha256" => want = Some(v),
                "--out" => out = Some(PathBuf::from(v)),
                o => return Err(format!("unknown argument {} (usage: --identify-only | --image <file> --sha256 <hex> --out <folder>)", o)),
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
        let expected = format!("WRITE {} TO {}", &sha[..8], port);
        println!();
        println!("Type exactly the next line and press Enter to flash, anything else stops:");
        println!("    {}", expected);
        print!("> ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
        if line.trim() != expected {
            println!("NOT CONFIRMED: nothing was sent to the screen.");
            println!("RESULT=CANCELLED");
            return Ok(3);
        }
        let sp = SerialPort::open(&port)?;
        let mut link = WireLink::new(sp, nonce());
        let plan = FlashPlan::new(&img, &name, BLOCK_SIZE);
        let check = |id: &Identity| -> IdentityVerdict {
            if id.raw[..] == CAPTURED_IDENTITY_RAW[..] {
                IdentityVerdict::Accept
            } else {
                IdentityVerdict::Refuse(format!("unknown device profile [{}]", hex(&id.raw)))
            }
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
        lines.push("Unplug and plug the cable (power cycle) to leave flash mode.".to_string());
        for l in lines.iter() {
            println!("{}", l);
        }
        std::fs::write(out.join("flash_report.txt"), lines.join("\n") + "\n").map_err(|e| e.to_string())?;
        let ok = rep.phase.name() == "Done" && !rep.needs_reflash;
        println!("RESULT={}", if ok { "PASS" } else { "FAIL" });
        Ok(if ok { 0 } else { 2 })
    }
}
