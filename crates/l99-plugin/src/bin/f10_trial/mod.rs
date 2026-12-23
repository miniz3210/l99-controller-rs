//! Unified Firmware tab. No subprocess performs the flash.
use super::{designer_error, designer_handle_stream, designer_json, DesignerResponse};
use l99_fw::{flash::{self, FlashLink, FlashReport, IdentityVerdict, Phase, VerifyOutcome}, flash_wire::{self, CAPTURED_IDENTITY_RAW}, hash::{crc32_screen, sha256_hex}};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::{atomic::AtomicBool, Mutex, OnceLock}};

const SIZE: usize = 127_599_044;
struct Session { installed: bool, token: String, image: PathBuf, sha: String, crc: u32, out: PathBuf, exe: String, hardware: bool, state: Mutex<State> }
#[derive(Clone)]
struct Candidate { image: PathBuf, sha: String, crc: u32, skin: String, fp: String }
#[derive(Default)]
struct State { candidate: Option<Candidate>, busy: bool, sim_ok: bool, attempted: bool, pending: Option<std::sync::mpsc::SyncSender<bool>>, status: Value }
static SESSION: OnceLock<Session> = OnceLock::new();
pub(super) fn active() -> bool { SESSION.get().is_some() }
pub(super) fn html(s: &str) -> Vec<u8> {
    match SESSION.get() { Some(c) => s.replace("__L99_F10_TOKEN__", &c.token).into_bytes(), None => s.as_bytes().to_vec() }
}
fn verified(r: &FlashReport) -> bool { r.phase == Phase::Done && !r.needs_reflash && r.verify == Some(VerifyOutcome::Match) }
fn check(id: &flash::Identity) -> IdentityVerdict {
    if id.raw.as_slice() == &CAPTURED_IDENTITY_RAW[..] { IdentityVerdict::Accept }
    else { IdentityVerdict::Refuse("Not the captured 18-byte profile; no override in this trial".into()) }
}
fn engine(link: &mut dyn FlashLink, image: &[u8], clock: &dyn flash::Clock, obs: &mut dyn FnMut(&flash::Progress), gate: &dyn Fn(&flash::Identity)->IdentityVerdict) -> FlashReport {
    let mut plan = flash_wire::plan_for(image, "L99 Rust Gaming 3D");
    plan.max_retries = 0;
    flash::run(link, &plan, clock, gate, &AtomicBool::new(false), obs)
}
fn simulate() -> Result<(), String> {
    use l99_fw::flash_sim::{SimClock, SimLink};
    let clock = SimClock::new();
    let image = [0xA5; 4096];
    for (trusted, mismatch) in [(true,false),(false,false),(true,true)] {
        let mut link = SimLink::new(clock.clone());
        if trusted { link.identity = Ok(flash::Identity { raw: CAPTURED_IDENTITY_RAW.to_vec(), label: "simulation".into() }); }
        if mismatch { link.verify_result = Ok(VerifyOutcome::Mismatch); }
        let r = engine(&mut link, &image, &clock, &mut |_| {}, &check);
        if verified(&r) != (trusted && !mismatch) || (!trusted && (r.began || !link.writes.is_empty())) || (trusted && link.written.as_slice()!=&image[..]) {
            return Err("Simulated identity/transfer/verify contract failed".into());
        }
    }
    Ok(())
}
fn pinned_image(c: &Candidate) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let f = std::fs::File::open(&c.image).map_err(|e| e.to_string())?;
    let mut b = Vec::new();
    f.take(SIZE as u64 + 1).read_to_end(&mut b).map_err(|e| e.to_string())?;
    if b.len()!=SIZE || !sha256_hex(&b).eq_ignore_ascii_case(&c.sha) || crc32_screen(&b)!=c.crc { return Err("Candidate size, SHA-256 or screen CRC mismatch".into()); }
    Ok(b)
}
#[cfg(all(windows, feature="device"))]
fn port() -> Result<String, String> {
    use l99_plugin::flash_port::{cable_keyboard_present, discover, flash_target};
    #[link(name="cfgmgr32")]
    extern "system" { fn CM_Locate_DevNodeW(node: *mut u32, id: *mut u16, flags: u32) -> u32; }
    let mut id: Vec<u16> = r"USB\VID_EEEF&PID_268A\TEST_1.0".encode_utf16().chain(Some(0)).collect();
    let mut node=0;
    if !cable_keyboard_present()? || unsafe { CM_Locate_DevNodeW(&mut node,id.as_mut_ptr(),0) } != 0 {
        return Err("Select USB cable mode, press Fn+X+0+6, and wait for the black screen (TEST_1.0)".into());
    }
    flash_target(&discover()?)
}
#[cfg(not(all(windows, feature="device")))]
fn port() -> Result<String,String> { Err("Windows device build required".into()) }

#[cfg(all(windows, feature="device"))]
fn real(c: &Session, candidate: &Candidate, selected: &str, tx: std::sync::mpsc::SyncSender<bool>, rx: std::sync::mpsc::Receiver<bool>) -> Result<Value,String> {
    use l99_fw::flash_wire::{WireLink, WireTransport};
    use l99_plugin::flash_port::{SerialPort, restart_request, wait_for_normal_mode};
    let image=pinned_image(candidate)?;
    let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
    let evidence=if c.installed {let p=c.out.join(format!("flash-{stamp}"));std::fs::create_dir(&p).map_err(|e|e.to_string())?;p} else {c.out.clone()};
    if port()?!=selected { return Err("Target changed after preflight; nothing sent".into()); }
    let nonce=(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos() as u32)|1;
    let mut link=WireLink::new(SerialPort::open(selected)?,nonce);
    let mut obs=|p: &flash::Progress| {
        c.state.lock().unwrap().status=json!({"phase":p.phase.name(),"sent":p.sent,"total":p.total,"percent":p.percent,"verify_percent":p.verify_percent,"message":p.message});
    };
    let path=l99_plugin::flash_profiles::default_path().ok_or("APPDATA missing")?;
    let learned=l99_plugin::flash_profiles::load(&path)?;
    let gate=|id: &flash::Identity| {
        let trust=l99_plugin::flash_profiles::classify(&id.raw,&learned);
        if c.installed && id.raw.as_slice()!=&CAPTURED_IDENTITY_RAW[..] {
            return IdentityVerdict::Refuse("Installed release requires the hardware-verified captured profile".into());
        }
        if matches!(&trust,l99_plugin::flash_profiles::Trust::Learned(p) if p.observed_verify_lag>flash_wire::VERIFY_LAG) {
            return IdentityVerdict::Refuse("Learned profile exceeds the validated verify lag".into());
        }
        approval(c,candidate,selected,id,trust.name(),&tx,&rx)
    };
    let r=engine(&mut link,&image,&flash::SystemClock::new(),&mut obs,&gate);
    let ok=verified(&r);
    let mut restart="NOT_SENT".to_string();
    let mut normal=None;
    if ok {
        c.state.lock().unwrap().status=json!({"phase":"Exit bootloader","message":"CRC matched; sending 4F on the same connection"});
        let mut t=link.into_transport();
        t.pause_ms(60);
        match t.send(&restart_request()) {
            Ok(())=>{restart="SENT".into(); drop(t); normal=Some(wait_for_normal_mode(std::time::Duration::from_secs(15)).unwrap_or_else(|e|format!("NOT_SEEN: {e}")));},
            Err(e)=>restart=format!("SEND_FAILED: {e:?}"),
        }
    }
    let mut result=json!({"phase":if ok {"Verified"} else {"Failed"},"verified":ok,"restart":restart,"normal_port":normal,"port":selected,"target":"0x32","image_sha256":candidate.sha,"skin":candidate.skin,"screen_crc32":format!("{:08X}",candidate.crc),"exe_sha256":c.exe,"sent":r.bytes_sent,"total":r.bytes_total,"verify":format!("{:?}",r.verify),"flash_error":format!("{:?}",r.error),"needs_reflash":r.needs_reflash,"message":if ok {"Transfer verified. Unplug USB for 5 seconds and reconnect to restore the display."} else {"No 4F was sent. Review the flash error before retrying."}});
    result["evidence"]=json!(evidence);
    if let Some(record)=r.record_text(&chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),None) {
        if let Err(e)=std::fs::write(evidence.join("flash_record.json"),record) { result["record_error"]=json!(e.to_string()); }
    }
    if let Err(e)=std::fs::write(evidence.join("flash_report.json"),serde_json::to_vec_pretty(&result).unwrap()) { result["report_error"]=json!(e.to_string()); }
    Ok(result)
}
#[cfg(not(all(windows, feature="device")))]
fn real(_: &Session, _: &Candidate, _: &str, _: std::sync::mpsc::SyncSender<bool>, _: std::sync::mpsc::Receiver<bool>) -> Result<Value,String> { Err("Windows device build required".into()) }

fn approval(c:&Session, candidate:&Candidate, port:&str, id:&flash::Identity, trust:&str, tx:&std::sync::mpsc::SyncSender<bool>, rx:&std::sync::mpsc::Receiver<bool>) -> IdentityVerdict {
    if id.raw.len()!=18 {return IdentityVerdict::Refuse("Invalid identity length".into());}
    let info=id.raw[..4].iter().map(|b|format!("{b:02X}")).collect::<Vec<_>>().join(" ");
    let identity=l99_plugin::flash_profiles::hex(&id.raw);
    if trust!="trusted" && trust!="learned" {
        return IdentityVerdict::Refuse(format!("Unknown profile {identity} (bytes 9-12: {info}); nothing written"));
    }
    let word="L99";
    {
        let mut s=c.state.lock().unwrap();
        static NEXT: std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(1);
        let confirmation_id=NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed).to_string();
        s.status=json!({"phase":"Awaiting confirmation","phrase":word,"port":port,"info":info,"identity":identity,"trust":trust,"confirmation_id":confirmation_id,"image_sha256":candidate.sha,"exe_sha256":c.exe});
        s.pending=Some(tx.clone());
    }
    if rx.recv_timeout(std::time::Duration::from_secs(120))==Ok(true) {IdentityVerdict::Accept}
    else {IdentityVerdict::Refuse("Cancelled or confirmation expired; nothing written".into())}
}
fn simulated(c:&Session, candidate:&Candidate, scenario:&str, tx:std::sync::mpsc::SyncSender<bool>, rx:std::sync::mpsc::Receiver<bool>) -> Result<Value,String> {
    use l99_fw::flash_sim::{SimClock,SimLink};
    let clock=SimClock::new(); let mut link=SimLink::new(clock.clone());
    let mut raw=CAPTURED_IDENTITY_RAW.to_vec();
    if scenario=="unknown" {raw[17]^=1;}
    link.identity=Ok(flash::Identity{raw,label:"simulation".into()});
    if scenario=="mismatch" {link.verify_result=Ok(VerifyOutcome::Mismatch);}
    let gate=|id:&flash::Identity| approval(c,candidate,"SIMULATED",id,l99_plugin::flash_profiles::classify(&id.raw,&[]).name(),&tx,&rx);
    let r=engine(&mut link,&[0xA5;4096],&clock,&mut |p| {
        c.state.lock().unwrap().status=json!({"phase":p.phase.name(),"sent":p.sent,"total":p.total,"percent":p.percent,"verify_percent":p.verify_percent,"message":p.message});
    },&gate);
    let ok=verified(&r);
    let result=json!({"phase":if ok {"Verified"} else {"Failed"},"verified":ok,"sent":r.bytes_sent,"total":r.bytes_total,"restart":if !ok {"NOT_SENT"} else if scenario=="restart" {"SIMULATED_SEND_FAILED"} else {"SIMULATED_SENT"},"message":format!("No hardware accessed. {:?}",r.error)});
    Ok(result)
}
struct Inputs<'a> { dir: &'a std::path::Path, assets: &'a std::path::Path, repo: &'a std::path::Path }
fn build(c:&Session, skin:&str, inp:&Inputs)->Result<(Value,Option<Candidate>),String>{
    let exe=std::env::current_exe().map_err(|e|e.to_string())?;
    let mut cmd=std::process::Command::new(if c.installed {exe} else {exe.with_file_name("l99build.exe")});
    if c.installed {cmd.arg("--l99-offline-build");}
    for (flag,key) in [("--base","BASE"),("--fonts","FONTS"),("--layout22","LAYOUT"),("--home-layout","HOME_LAYOUT"),("--assets","ASSETS")] {
        cmd.arg(flag).arg(recipe(c,key,inp)?);
    }
    let id=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
    if !c.installed {
        let dir=c.out.join(format!("offline-{id}"));
        let baseline=recipe(c,"BASELINE",inp)?;
        if std::env::var("L99_F10_HID_EXPERIMENT").as_deref()==Ok("s3") {cmd.args(["--hid-experiment","s3","--s3-baseline"]).arg(&baseline);}
        else {cmd.arg("--b0-baseline").arg(&baseline);}
        let out=cmd.args(["--base-sha256",BASE_SHA,"--base-crc32","1B424778","--skin",skin,"--glass","on","--out"]).arg(&dir).output().map_err(|e|e.to_string())?;
        let text=format!("{}\n{}",String::from_utf8_lossy(&out.stdout),String::from_utf8_lossy(&out.stderr));
        let log=c.out.join(format!("offline-{id}.log"));
        std::fs::write(&log,&text).map_err(|e|e.to_string())?;
        if !out.status.success(){return Err(format!("Rust builder refused: {}",log.display()));}
        return Ok((json!({"message":"Staged offline build complete. The trial image is unchanged.","lines":text.lines().collect::<Vec<_>>()}),None));
    }
    let fp=fingerprint(inp)?;
    let glass=l99_plugin::glass::global_or_default(inp.dir);
    let root=out_root(inp.dir);
    std::fs::create_dir_all(&root).map_err(|e|e.to_string())?;
    let pending=root.join(format!(".pending-{id}"));
    std::fs::create_dir(&pending).map_err(|e|e.to_string())?;
    let out=cmd.args(["--base-sha256",BASE_SHA,"--base-crc32","1B424778","--skin",skin,"--glass",if glass {"on"} else {"off"},"--out"]).arg(&pending).output().map_err(|e|e.to_string())?;
    let text=format!("{}\n{}",String::from_utf8_lossy(&out.stdout),String::from_utf8_lossy(&out.stderr));
    std::fs::write(pending.join("build_report.txt"),&text).map_err(|e|e.to_string())?;
    let fail=|e:String| -> String { let _=std::fs::rename(&pending,root.join(format!(".failed-{id}"))); e };
    if !out.status.success(){return Err(fail(format!("Rust builder refused; report in {}",root.join(format!(".failed-{id}")).display())));}
    let lines:Vec<_>=text.lines().collect();
    let canonical=l99_render::skins::find(skin).ok_or("Unknown build skin")?;
    if !lines.iter().any(|l|l.starts_with(&format!("SKIN={} TEXT_ENGINE=",canonical.name)) && l.ends_with(&format!("GLASS={glass}"))) {return Err(fail("Rust build report did not confirm the saved skin and Glass".into()));}
    let name=format!("OFFLINE_ONLY_RUST_{}_P3B_NOT_FOR_FLASH.bin",canonical.name.replace(' ',"_").to_uppercase());
    let bytes=std::fs::read(pending.join(&name)).map_err(|e|fail(e.to_string()))?;
    if bytes.len()!=SIZE {return Err(fail("Unexpected candidate size".into()));}
    let sha=sha256_hex(&bytes).to_ascii_uppercase();
    let crc=crc32_screen(&bytes);
    let expected=format!("SIZE={SIZE} SHA-256 {sha} SCREEN_CRC32 0x{crc:08X}");
    if !lines.iter().any(|l|l.eq_ignore_ascii_case(&expected)) {return Err(fail("Candidate does not match Rust build report".into()));}
    // No extra page allowlist here: l99build already gates display/touch/background/icon bytes against its pinned base
    // (R1B/R1C showed a hand-written allowlist was wrong twice). Re-open the image on the verified base as a structure check.
    use l99_fw::interface::InterfaceFile;
    let _base=runtime_base(inp.dir)?;
    InterfaceFile::open_on_base(bytes,&sha,crc).map_err(|e|fail(e.to_string()))?;
    let manifest=json!({"schema":1,"build_id":id.to_string(),"skin":canonical.name,"glass":glass,"inputs":fp.1.clone(),"fingerprint":fp.0.clone(),
        "base_sha256":BASE_SHA,"base_crc32":"1B424778","image":name,"size":SIZE,"sha256":sha,"screen_crc32":format!("{crc:08X}"),
        "exe_sha256":c.exe,"s3":false,"validation":["l99build gates","report SHA/CRC","image opens on base"]});
    std::fs::write(pending.join("candidate.json"),serde_json::to_vec_pretty(&manifest).map_err(|e|e.to_string())?).map_err(|e|fail(e.to_string()))?;
    let dir=root.join(id.to_string());
    std::fs::rename(&pending,&dir).map_err(|e|fail(e.to_string()))?;
    let candidate=Candidate{image:dir.join(&name),sha,crc,skin:canonical.name.to_string(),fp:fp.0};
    Ok((json!({"message":format!("Built and selected {} (Glass {}). Saved Home and Page 22 layouts applied; S3 is off.",canonical.name,if glass {"on"} else {"off"}),"lines":lines,"candidate_dir":dir}),Some(candidate)))
}
const BASE_SHA:&str="77C3FAA688F17B769DD8A37F078BA7A9F03372F2BF16F6C3E7D0BC562451417B";
const BASE_CRC:u32=0x1B424778;
fn out_root(dir:&std::path::Path)->PathBuf { dir.join("firmware").join("out") }
fn runtime_base(dir:&std::path::Path)->Result<PathBuf,String> {
    let b=dir.join("firmware").join("base");
    let m=super::designer_read_json(&b.join("base_manifest.json")).ok_or("Runtime base is not provisioned (firmware\\base\\base_manifest.json). Run the runtime migration.")?;
    if m["base_sha256"].as_str()!=Some(BASE_SHA) {return Err("Runtime base manifest names an unsupported base".into());}
    let p=b.join("screen_base.bin");
    if std::fs::metadata(&p).map(|x|x.len()).ok()!=Some(SIZE as u64) {return Err("Runtime base image is missing or has the wrong size".into());}
    if file_sha(&p)?!=BASE_SHA {return Err("Runtime base image SHA-256 does not match the manifest".into());}
    Ok(p)
}
fn file_sha(p:&std::path::Path)->Result<String,String> {
    std::fs::read(p).map(|b|sha256_hex(&b).to_ascii_uppercase()).map_err(|e|format!("{}: {}",p.display(),e))
}
fn fingerprint(inp:&Inputs)->Result<(String,Value),String> {
    let v=json!({"layout_sha256":file_sha(&inp.dir.join("layout.json"))?,"home_layout_sha256":file_sha(&inp.dir.join("home_layout.json"))?,
        "skin_sha256":file_sha(&super::designer_skin_file(inp.repo))?,"glass":l99_plugin::glass::global_or_default(inp.dir),"base_sha256":BASE_SHA});
    Ok((sha256_hex(v.to_string().as_bytes()).to_ascii_uppercase(),v))
}
/// Newest stored candidate for the current saved settings; every stored candidate is checked by size and manifest only (hash at Check/Flash).
fn restore(dir:&std::path::Path, fp:&str, skin:&str)->Option<Candidate> {
    let mut best:Option<(u128,Candidate)>=None;
    for e in std::fs::read_dir(out_root(dir)).ok()?.flatten() {
        let name=e.file_name().to_string_lossy().to_string();
        let Ok(id)=name.parse::<u128>() else {continue};
        let Some(m)=super::designer_read_json(&e.path().join("candidate.json")) else {continue};
        if m["schema"]!=1 || m["fingerprint"].as_str()!=Some(fp) || m["skin"].as_str()!=Some(skin) || m["s3"]!=false {continue;}
        let (Some(img),Some(sha),Some(crc))=(m["image"].as_str(),m["sha256"].as_str(),m["screen_crc32"].as_str().and_then(|x|u32::from_str_radix(x,16).ok())) else {continue};
        if img.contains(['/','\\']) || sha.len()!=64 {continue;}
        let image=e.path().join(img);
        if std::fs::metadata(&image).map(|x|x.len()).ok()!=Some(SIZE as u64) {continue;}
        if best.as_ref().map_or(true,|(b,_)|id>*b) {best=Some((id,Candidate{image,sha:sha.into(),crc,skin:skin.into(),fp:fp.into()}));}
    }
    best.map(|x|x.1)
}
fn saved_skin(repo:&std::path::Path)->Result<String,String> {
    let v=super::designer_read_json(&super::designer_skin_file(repo)).ok_or("Save global skin in the Skin tab first")?;
    let skin=v["active_skin"].as_str().ok_or("No saved global skin")?;
    if !super::DESIGNER_SKINS.contains(&skin) || l99_render::skins::find(skin).is_none() {
        return Err(format!("The Rust firmware builder does not support saved skin {skin}"));
    }
    if (0..30).any(|p|v["pages"].get(p.to_string().as_str()).and_then(Value::as_str)!=Some(skin)) {
        return Err("Save global skin so all 30 pages use the same skin".into());
    }
    Ok(skin.into())
}
fn confirmation_matches(v:&Value,status:&Value,candidate:&Candidate,exe:&str)->bool {
    v["agree"].as_bool()==Some(true) && v["word"].as_str()==Some("L99")
        && status["phase"].as_str()==Some("Awaiting confirmation")
        && v["confirmation_id"].as_str().is_some_and(|x| !x.is_empty() && Some(x)==status["confirmation_id"].as_str())
        && status["image_sha256"].as_str()==Some(candidate.sha.as_str())
        && v["sha"].as_str()==Some(candidate.sha.as_str())
        && status["exe_sha256"].as_str()==Some(exe)
        && v["exe_sha256"].as_str()==Some(exe)
}

pub(super) fn route(method: &str, path: &str, is_json: bool, body: &[u8], dir: &std::path::Path, fonts: &std::path::Path, repo: &std::path::Path, assets: &std::path::Path) -> DesignerResponse {
    let inp=Inputs{dir,assets,repo};
    let Some(c)=SESSION.get() else { return designer_error("404 Not Found","F10_DISABLED"); };
    if method!="POST" || !is_json { return designer_error("400 Bad Request","F10_JSON_REQUIRED"); }
    if body.len()>f10_body_limit(path) { return designer_error("413 Payload Too Large","F10_BODY_TOO_LARGE"); }
    let v: Value=match serde_json::from_slice(body) {Ok(v)=>v,Err(_)=>return designer_error("400 Bad Request","BAD_JSON")};
    if v["token"].as_str()!=Some(c.token.as_str()) { return designer_error("403 Forbidden","BAD_SESSION"); }
    let mut s=c.state.lock().unwrap();
    let ok=|v:Value| designer_json("200 OK",&v);
    let blocked=|e:String| ok(json!({"error":e}));
    if path == "/api/f10/skin-import" { return skin_import_route(&v, l99_render::skins::user_dir()); }
    if path == "/api/f10/skin-user-list" || path == "/api/f10/skin-delete" || path == "/api/f10/skin-restore" { let saved: Option<String> = if c.installed { saved_skin(repo).ok().map(|x| x.to_string()) } else { None }; return skin_manage_route(path, &v, l99_render::skins::user_dir(), saved); }
    if path.starts_with("/api/f10/dev-") { return dev_route(c,s,path,&v,dir,fonts); }
    let skin=if c.installed {saved_skin(repo).ok()} else {Some("Gaming 3D".into())};
    let fp=if c.installed {fingerprint(&inp).ok().map(|x|x.0)} else {None};
    let selected=if c.installed {
        let live=s.candidate.as_ref().filter(|x|Some(x.skin.as_str())==skin.as_deref() && Some(&x.fp)==fp.as_ref()).cloned();
        let found=live.or_else(|| match (&fp,&skin) {(Some(f),Some(k))=>restore(dir,f,k),_=>None});
        if found.is_some() && !s.busy {s.candidate=found.clone();}
        found
    } else {Some(Candidate{image:c.image.clone(),sha:c.sha.clone(),crc:c.crc,skin:"Gaming 3D".into(),fp:String::new()})};
    let stale=c.installed && selected.is_none() && s.candidate.is_some();
    if path=="/api/f10/status" {
        return ok(json!({"busy":s.busy,"attempted":s.attempted,"status":s.status,"hardware":c.hardware,"installed":c.installed,"saved_skin":skin,
            "image_name":selected.as_ref().and_then(|x|x.image.file_name().and_then(|n|n.to_str())),"image_path":selected.as_ref().map(|x|&x.image),
            "image_skin":selected.as_ref().map(|x|&x.skin),"image_sha256":selected.as_ref().map(|x|&x.sha),"exe_sha256":c.exe,"crc":selected.as_ref().map(|x|format!("{:08X}",x.crc)),"stale_candidate":stale,"settings_fingerprint":fp}));
    }
    let require_candidate=|| -> Result<Candidate,String> {
        let x=selected.clone().ok_or("Build a candidate for the saved skin first")?;
        if c.installed && v["sha"].as_str()!=Some(x.sha.as_str()) {return Err("Candidate changed; reopen Firmware and check the selected SHA-256".into());}
        Ok(x)
    };
    if path=="/api/f10/start" || path=="/api/f10/cancel" {
        let start=path.ends_with("/start");
        if s.pending.is_none(){return blocked("No active confirmation".into());}
        if start && (v["agree"].as_bool()!=Some(true) || v["word"].as_str()!=s.status["phrase"].as_str()) {return blocked("Confirmation did not match; no write started".into());}
        if start && c.installed {
            let Some(x)=selected.as_ref() else {return blocked("Saved skin changed; cancel and rebuild".into());};
            if !confirmation_matches(&v,&s.status,x,&c.exe) {return blocked("Confirmation does not match the pending image and EXE".into());}
            if let Err(e)=pinned_image(x) {return blocked(e);}
            let exe=match std::env::current_exe().and_then(std::fs::read) {Ok(b)=>b,Err(e)=>return blocked(e.to_string())};
            if !sha256_hex(&exe).eq_ignore_ascii_case(&c.exe) {return blocked("Running EXE hash changed; restart Designer".into());}
        }
        let tx=s.pending.take().unwrap();
        if tx.try_send(start).is_err(){return blocked("Confirmation expired".into());}
        if start && c.hardware {s.attempted=true;}
        s.status=json!({"phase":if start {"Connecting"} else {"Cancelled"}});
        return ok(json!({"message":if start {"Confirmed"} else {"Cancelled"}}));
    }
    if s.busy || s.attempted { return blocked("Session busy or already used".into()); }
    if matches!(path,"/api/f10/build"|"/api/f10/preflight") {
        let stock=l99_plugin::flash_ui::route("GET","/api/flash/state",false,&[],dir,fonts);
        if !stock.is_some_and(|(_,v)|v["stock"]["verified"].as_bool()==Some(true)) {return blocked("Verify stock firmware in step 1 first".into());}
    }
    match path {
        "/api/f10/check"=>match require_candidate().and_then(|x|pinned_image(&x).map(|_|x)) {
            Ok(x)=>ok(json!({"message":format!("{}: SHA-256 {} and screen CRC {:08X} match. No COM port opened.",x.skin,x.sha,x.crc)})),Err(e)=>blocked(e)
        },
        "/api/f10/build"=>{
            if c.installed {s.candidate=None;}
            let skin=if c.installed {match saved_skin(repo){Ok(x)=>x,Err(e)=>return blocked(e)}} else {"Gaming 3D".into()};
            match build(c,&skin,&inp) {Ok((v,x))=>{s.candidate=x;ok(v)},Err(e)=>blocked(e)}
        },
        "/api/f10/preflight"=>{
            let candidate=match require_candidate(){Ok(x)=>x,Err(e)=>return blocked(e)};
            if c.installed && c.hardware {
                let x=l99_plugin::designer_extra::Extra{dir,fonts};
                let live=l99_plugin::designer_extra::route("GET","/api/live",false,&[],&x);
                if !live.is_some_and(|(_,v)| v["config"]["enabled"].as_bool()==Some(false)
                      && v["state"]["running"].as_bool()==Some(false)) {
                    return blocked("Stop Live sending before flash preflight".into());
                }
            }
            let scenario=v["scenario"].as_str().unwrap_or("ok").to_string();
            if !["ok","unknown","mismatch","restart"].contains(&scenario.as_str()) || (c.hardware && scenario!="ok"){return blocked("Invalid scenario".into());}
            s.busy=true; s.status=json!({"phase":"Preflight"}); drop(s);
            let (tx,rx)=std::sync::mpsc::sync_channel(1);
            let spawned=std::thread::Builder::new().name("l99-f10-worker".into()).spawn(move || {
                let result=std::panic::catch_unwind(move || {
                    if c.hardware { pinned_image(&candidate)?; let p=port()?; real(c,&candidate,&p,tx,rx) }
                    else { pinned_image(&candidate)?; simulated(c,&candidate,&scenario,tx,rx) }
                });
                let mut s=c.state.lock().unwrap_or_else(|e|e.into_inner());
                s.pending=None; s.busy=false;
                s.status=match result {Ok(Ok(v))=>v,Ok(Err(e))=>json!({"phase":"Blocked","error":e}),Err(_)=>json!({"phase":"Worker failed","error":"Do not retry blindly"})};
            });
            if let Err(e)=spawned {c.state.lock().unwrap().busy=false;return blocked(e.to_string());}
            ok(json!({"message":"Preflight started"}))
        }
        _=>designer_error("404 Not Found","NOT_FOUND"),
    }
}
pub(super) fn serve() -> Result<(),String> {
    simulate()?;
    let token=std::env::var("L99_F10_TOKEN").map_err(|e|e.to_string())?;
    if token.len()!=64 || !token.bytes().all(|b|b.is_ascii_hexdigit()) {return Err("Invalid launch token".into());}
    let image=PathBuf::from(std::env::var_os("L99_F10_IMAGE").ok_or("Missing image path")?);
    let sha=std::env::var("L99_F10_IMAGE_SHA").map_err(|_|"Missing approved image SHA-256")?.to_ascii_uppercase();
    if sha.len()!=64 || !sha.bytes().all(|b|b.is_ascii_hexdigit()) {return Err("Invalid approved image SHA-256".into());}
    let crc=u32::from_str_radix(std::env::var("L99_F10_IMAGE_CRC").map_err(|_|"Missing approved image CRC")?.trim_start_matches("0x"),16).map_err(|_|"Invalid approved image CRC")?;
    let out=PathBuf::from(std::env::var_os("L99_F10_OUT").ok_or("Missing evidence path")?);
    if !out.is_dir() {return Err("Missing evidence directory".into());}
    let exe=std::env::current_exe().and_then(std::fs::read).map_err(|e|e.to_string())?;
    let exe=sha256_hex(&exe).to_ascii_uppercase();
    SESSION.set(Session {installed:false,token,image,sha,crc,out:out.clone(),exe,hardware:cfg!(all(windows,feature="device")) && matches!(std::env::var("L99_F10_HARDWARE").as_deref(),Ok("OWNER_ENABLED")),state:Mutex::new(State::default())}).map_err(|_|"Already started")?;
    let listener=std::net::TcpListener::bind(("127.0.0.1",0)).map_err(|e|e.to_string())?;
    let port=listener.local_addr().map_err(|e|e.to_string())?.port();
    std::fs::write(out.join("designer.url.txt"),format!("http://127.0.0.1:{port}/#firmware")).map_err(|e|e.to_string())?;
    for stream in listener.incoming().flatten() { std::thread::spawn(move || designer_handle_stream(stream,port)); }
    Ok(())
}
pub(super) fn selftest() -> Result<(),String> { simulate() }


pub(super) static ROUTE_LOCK: Mutex<()> = Mutex::new(());
pub(super) fn installed()->bool { SESSION.get().is_some_and(|c|c.installed) }
pub(super) fn busy()->bool { SESSION.get().is_some_and(|c|c.state.lock().map_or(true,|s|s.busy)) }
fn recipe(c:&Session,key:&str,inp:&Inputs)->Result<PathBuf,String> {
    if !c.installed {return std::env::var_os(format!("L99_F10_{key}")).map(PathBuf::from).ok_or_else(||format!("Missing {key}"));}
    let need=|p:PathBuf| if p.exists() {Ok(p)} else {Err(format!("Missing runtime input: {}",p.display()))};
    match key {
        "BASE"=>runtime_base(inp.dir),
        "FONTS"=>need(l99_plugin::designer_render::runtime_fonts_dir()),
        "LAYOUT"=>need(inp.dir.join("layout.json")),
        "HOME_LAYOUT"=>need(inp.dir.join("home_layout.json")),
        "ASSETS"=>need(inp.assets.to_path_buf()),
        _=>Err(format!("Unknown build input {key}")),
    }
}
#[cfg(windows)]
fn installed_token()->Result<String,String> {
    #[link(name="bcrypt")]
    extern "system" {fn BCryptGenRandom(h:*mut std::ffi::c_void,buf:*mut u8,len:u32,flags:u32)->i32;}
    let mut bytes=[0u8;32];
    if unsafe { BCryptGenRandom(std::ptr::null_mut(),bytes.as_mut_ptr(),32,2) }!=0 {return Err("Cannot generate firmware session token".into());}
    Ok(l99_plugin::flash_profiles::hex(&bytes))
}
#[cfg(not(windows))]
fn installed_token()->Result<String,String> {Err("Installed firmware requires Windows".into())}
pub(super) fn init_installed(hardware:bool)->Result<(),String> {
    let token=installed_token()?;
    let out=super::l99live_dir().join("firmware").join("history");
    std::fs::create_dir_all(&out).map_err(|e|e.to_string())?;
    let exe=std::env::current_exe().and_then(std::fs::read).map_err(|e|e.to_string())?;
    SESSION.set(Session {installed:true,token,image:PathBuf::new(),sha:String::new(),crc:0,out,exe:sha256_hex(&exe).to_ascii_uppercase(),hardware:hardware && cfg!(all(windows,feature="device")),state:Mutex::new(State::default())}).map_err(|_|"Already started".into())
}
pub(super) fn installed_smoke()->Result<(),String> {
    simulate()?;
    init_installed(false)?;
    let c=SESSION.get().ok_or("No installed session")?;
    let ctx=super::DesignerCtx::live(47099);
    let call=|op:&str,v:Value| super::designer_route("POST",&format!("/api/f10/{op}"),Some("127.0.0.1:47099"),Some("application/json"),&serde_json::to_vec(&v).unwrap(),&ctx);
    let status=call("status",json!({"token":c.token}));
    let st:Value=serde_json::from_slice(&status.body).map_err(|e|e.to_string())?;
    if st["hardware"].as_bool()!=Some(false) || !st["image_sha256"].is_null() {return Err("Installed status contract failed".into());}
    if call("status",json!({"token":"bad"})).status!="403 Forbidden" {return Err("Token guard failed".into());}
    let no=call("start",json!({"token":c.token,"word":"L99","agree":true}));
    let no:Value=serde_json::from_slice(&no.body).map_err(|e|e.to_string())?;
    if no["error"].as_str()!=Some("No active confirmation") {return Err("Unprepared write was not refused".into());}
    let page=super::designer_route("GET","/",Some("127.0.0.1:47099"),None,&[],&ctx);
    let html=String::from_utf8(page.body).map_err(|e|e.to_string())?;
    if !html.contains(&c.token) || html.contains("(Chinese 1.0.1.4)") {return Err("Installed HTML contract failed".into());}
    let skin=saved_skin(&ctx.repo)?;
    let built=call("build",json!({"token":c.token}));
    let built:Value=serde_json::from_slice(&built.body).map_err(|e|e.to_string())?;
    if built.get("error").is_some() {return Err(format!("Saved-skin build failed: {built}"));}
    let candidate=c.state.lock().unwrap().candidate.clone().ok_or("No selected build")?;
    if candidate.skin!=l99_render::skins::find(&skin).map(|x|x.name.to_string()).unwrap_or_default() || candidate.sha=="83FC11A84B55AC5CF382CF7FAC6A8C8AC88BB76308B93F8D4C02C819A05B61F6" {return Err("Wrong skin or inherited S3 candidate".into());}
    let root=std::env::var("APPDATA").map_err(|e|e.to_string())?;
    if !candidate.image.starts_with(PathBuf::from(&root).join("L99Live").join("firmware").join("out")) {return Err("Candidate is not in the runtime firmware\\out folder".into());}
    c.state.lock().unwrap().candidate=None;
    let st=call("status",json!({"token":c.token}));
    let st:Value=serde_json::from_slice(&st.body).map_err(|e|e.to_string())?;
    if st["image_sha256"].as_str()!=Some(candidate.sha.as_str()) {return Err(format!("Candidate was not restored from disk: {st}"));}
    println!("INSTALLED_CANDIDATE_RESTORE=PASS dir={}",candidate.image.parent().map(|p|p.display().to_string()).unwrap_or_default());
    let good=call("check",json!({"token":c.token,"sha":candidate.sha}));
    let good:Value=serde_json::from_slice(&good.body).map_err(|e|e.to_string())?;
    if !good["message"].as_str().is_some_and(|x|x.contains("No COM port opened")) {return Err("Check only did not verify selected image".into());}
    let stale=call("preflight",json!({"token":c.token,"sha":"83FC11A84B55AC5CF382CF7FAC6A8C8AC88BB76308B93F8D4C02C819A05B61F6"}));
    let stale:Value=serde_json::from_slice(&stale.body).map_err(|e|e.to_string())?;
    if !stale["error"].as_str().is_some_and(|x|x.starts_with("Candidate changed")) {
        return Err("Stale selection or approval was accepted".into());
    }
    let prep=call("preflight",json!({"token":c.token,"sha":candidate.sha,"scenario":"ok"}));
    let prep:Value=serde_json::from_slice(&prep.body).map_err(|e|e.to_string())?;
    if prep["message"]!="Preflight started" {return Err(format!("Preflight failed: {prep}"));}
    let mut pending=Value::Null;
    for _ in 0..200 {let s=c.state.lock().unwrap().status.clone(); if s["phase"]=="Awaiting confirmation" {pending=s;break;} std::thread::sleep(std::time::Duration::from_millis(50));}
    if pending.is_null() {return Err("No confirmation reached".into());}
    let good=json!({"token":c.token,"word":"L99","agree":true,"sha":candidate.sha,"exe_sha256":c.exe,"confirmation_id":pending["confirmation_id"]});
    for (key,value) in [("sha",json!("stale")),("exe_sha256",json!("stale")),("confirmation_id",json!("stale")),("agree",json!(false)),("word",json!("wrong"))] {
        let mut bad=good.clone();bad[key]=value;
        let result=call("start",bad);let result:Value=serde_json::from_slice(&result.body).map_err(|e|e.to_string())?;
        if result.get("error").is_none() {return Err(format!("Invalid confirmation accepted: {key}"));}
    }
    let result=call("start",good.clone());let result:Value=serde_json::from_slice(&result.body).map_err(|e|e.to_string())?;
    if result["message"]!="Confirmed" {return Err(format!("Valid UX confirmation refused: {result}"));}
    let mut done=false;
    for _ in 0..200 { {let s=c.state.lock().unwrap();if !s.busy {done=s.status["verified"]==true && s.status["restart"]=="SIMULATED_SENT";break;}} std::thread::sleep(std::time::Duration::from_millis(50));}
    if !done {return Err("Simulated flash did not finish verified".into());}
    let replay=call("start",good);let replay:Value=serde_json::from_slice(&replay.body).map_err(|e|e.to_string())?;
    if replay.get("error").is_none() {return Err("Confirmation replay accepted".into());}
    println!("UX_APPROVAL_SMOKE=PASS (wrong/stale/replay refused; Agree+L99 accepted in simulation)");
    println!("INSTALLED_ROUTE_SMOKE=PASS (no COM, no write)");
    println!("INSTALLED_RUST_BUILD=PASS skin={} sha256={} crc={:08X} S3=OFF",candidate.skin,candidate.sha,candidate.crc);
    Ok(())
}

// ---- Develop flow (R1): S3 / HID experiments with two pinned images only. ----
// Reached only through /api/f10/dev-* (the Designer opens it with #develop). The saved-skin flow above is not changed:
// the develop selection lives in its own slot and never replaces or restores the normal candidate.
struct DevPin { id: &'static str, file: &'static str, label: &'static str, sha: &'static str, crc: u32, s3: bool }
static DEV_PINS: [DevPin; 2] = [
    DevPin { id: "s3", file: "DEV_S3_83FC11A8.bin", label: "DEVELOP S3 experiment (Gaming 3D, Flash 2 plus 4 S3 records)", sha: "83FC11A84B55AC5CF382CF7FAC6A8C8AC88BB76308B93F8D4C02C819A05B61F6", crc: 0x285F0C24, s3: true },
    DevPin { id: "b0", file: "DEV_B0_31B3E8C3.bin", label: "DEVELOP rollback to the Flash 2 image (B0)", sha: "31B3E8C3E0AA3510FE3380C65FDDC55739671EF7F59AC9DC33F2C5D743C35BEC", crc: 0x6AC8BF83, s3: false },
];
static DEV_SELECTED: Mutex<Option<Candidate>> = Mutex::new(None);
fn dev_dir() -> PathBuf { super::l99live_dir().join("firmware").join("develop") }
fn dev_candidate(id: &str) -> Result<Candidate, String> {
    let pin = DEV_PINS.iter().find(|p| p.id == id).ok_or("Unknown develop image")?;
    let image = dev_dir().join(pin.file);
    let len = std::fs::metadata(&image).map(|m| m.len()).map_err(|_| format!("Develop image is not provisioned: {}", image.display()))?;
    if len != SIZE as u64 { return Err("Develop image has the wrong size".into()); }
    Ok(Candidate { image, sha: pin.sha.into(), crc: pin.crc, skin: pin.label.into(), fp: "DEVELOP".into() })
}
fn dev_status(c: &Session, s: &State) -> Value {
    let sel = DEV_SELECTED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let pins: Vec<Value> = DEV_PINS.iter().map(|p| {
        let path = dev_dir().join(p.file);
        let present = std::fs::metadata(&path).map(|m| m.len()).ok() == Some(SIZE as u64);
        json!({"id": p.id, "label": p.label, "file": p.file, "sha256": p.sha, "crc": format!("{:08X}", p.crc), "s3": p.s3, "present": present, "path": path})
    }).collect();
    json!({"develop": true, "busy": s.busy, "attempted": s.attempted, "status": s.status, "hardware": c.hardware, "installed": c.installed,
        "saved_skin": "develop (pinned images)",
        "image_name": sel.as_ref().and_then(|x| x.image.file_name().and_then(|n| n.to_str())), "image_path": sel.as_ref().map(|x| &x.image),
        "image_skin": sel.as_ref().map(|x| &x.skin), "image_sha256": sel.as_ref().map(|x| &x.sha), "exe_sha256": c.exe,
        "crc": sel.as_ref().map(|x| format!("{:08X}", x.crc)), "stale_candidate": false, "settings_fingerprint": Value::Null, "pins": pins})
}
fn dev_route(c: &'static Session, mut s: std::sync::MutexGuard<'static, State>, path: &str, v: &Value, dir: &std::path::Path, fonts: &std::path::Path) -> DesignerResponse {
    let ok = |v: Value| designer_json("200 OK", &v);
    let blocked = |e: String| ok(json!({"error": e}));
    if !c.installed { return blocked("The develop flow needs the installed Designer".into()); }
    let sel = DEV_SELECTED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    match path {
        "/api/f10/dev-status" => ok(dev_status(c, &s)),
        "/api/f10/dev-select" => {
            if s.busy || s.attempted { return blocked("Session busy or already used".into()); }
            match dev_candidate(v["id"].as_str().unwrap_or("")) {
                Ok(x) => { *DEV_SELECTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(x); ok(dev_status(c, &s)) }
                Err(e) => blocked(e),
            }
        }
        "/api/f10/dev-build" => blocked("The develop flow does not build. Select one of the pinned images.".into()),
        "/api/f10/dev-check" => {
            let Some(x) = sel else { return blocked("Select a develop image first".into()); };
            if v["sha"].as_str() != Some(x.sha.as_str()) { return blocked("Candidate changed; reopen Firmware and check the selected SHA-256".into()); }
            match pinned_image(&x) {
                Ok(_) => ok(json!({"message": format!("{}: SHA-256 {} and screen CRC {:08X} match. No COM port opened.", x.skin, x.sha, x.crc)})),
                Err(e) => blocked(e),
            }
        }
        "/api/f10/dev-preflight" => {
            if s.busy || s.attempted { return blocked("Session busy or already used".into()); }
            let Some(candidate) = sel else { return blocked("Select a develop image first".into()); };
            if v["sha"].as_str() != Some(candidate.sha.as_str()) { return blocked("Candidate changed; reopen Firmware and check the selected SHA-256".into()); }
            let stock = l99_plugin::flash_ui::route("GET", "/api/flash/state", false, &[], dir, fonts);
            if !stock.is_some_and(|(_, w)| w["stock"]["verified"].as_bool() == Some(true)) { return blocked("Verify stock firmware in step 1 first".into()); }
            if c.hardware {
                let x = l99_plugin::designer_extra::Extra { dir, fonts };
                let live = l99_plugin::designer_extra::route("GET", "/api/live", false, &[], &x);
                if !live.is_some_and(|(_, w)| w["config"]["enabled"].as_bool() == Some(false) && w["state"]["running"].as_bool() == Some(false)) {
                    return blocked("Stop Live sending before flash preflight".into());
                }
            }
            let scenario = v["scenario"].as_str().unwrap_or("ok").to_string();
            if !["ok", "unknown", "mismatch", "restart"].contains(&scenario.as_str()) || (c.hardware && scenario != "ok") { return blocked("Invalid scenario".into()); }
            s.busy = true; s.status = json!({"phase": "Preflight"}); drop(s);
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let spawned = std::thread::Builder::new().name("l99-dev-worker".into()).spawn(move || {
                let result = std::panic::catch_unwind(move || {
                    if c.hardware { pinned_image(&candidate)?; let p = port()?; real(c, &candidate, &p, tx, rx) }
                    else { pinned_image(&candidate)?; simulated(c, &candidate, &scenario, tx, rx) }
                });
                let mut s = c.state.lock().unwrap_or_else(|e| e.into_inner());
                s.pending = None; s.busy = false;
                s.status = match result { Ok(Ok(v)) => v, Ok(Err(e)) => json!({"phase": "Blocked", "error": e}), Err(_) => json!({"phase": "Worker failed", "error": "Do not retry blindly"}) };
            });
            if let Err(e) = spawned { c.state.lock().unwrap().busy = false; return blocked(e.to_string()); }
            ok(json!({"message": "Preflight started"}))
        }
        "/api/f10/dev-start" | "/api/f10/dev-cancel" => {
            let start = path.ends_with("-start");
            if s.pending.is_none() { return blocked("No active confirmation".into()); }
            if start && (v["agree"].as_bool() != Some(true) || v["word"].as_str() != s.status["phrase"].as_str()) { return blocked("Confirmation did not match; no write started".into()); }
            if start {
                let Some(x) = sel.as_ref() else { return blocked("Develop image changed; cancel and select again".into()); };
                if !confirmation_matches(v, &s.status, x, &c.exe) { return blocked("Confirmation does not match the pending image and EXE".into()); }
                if let Err(e) = pinned_image(x) { return blocked(e); }
                let exe = match std::env::current_exe().and_then(std::fs::read) { Ok(b) => b, Err(e) => return blocked(e.to_string()) };
                if !sha256_hex(&exe).eq_ignore_ascii_case(&c.exe) { return blocked("Running EXE hash changed; restart Designer".into()); }
            }
            let tx = s.pending.take().unwrap();
            if tx.try_send(start).is_err() { return blocked("Confirmation expired".into()); }
            if start && c.hardware { s.attempted = true; }
            s.status = json!({"phase": if start {"Connecting"} else {"Cancelled"}});
            ok(json!({"message": if start {"Confirmed"} else {"Cancelled"}}))
        }
        _ => designer_error("404 Not Found", "NOT_FOUND"),
    }
}
/// Offline acceptance of the develop flow in simulation: no COM port, no write, the normal candidate stays as it was.
pub(super) fn develop_smoke() -> Result<(), String> {
    simulate()?;
    init_installed(false)?;
    let c = SESSION.get().ok_or("No installed session")?;
    let ctx = super::DesignerCtx::live(47099);
    let raw = |op: &str, v: Value| super::designer_route("POST", &format!("/api/f10/{op}"), Some("127.0.0.1:47099"), Some("application/json"), &serde_json::to_vec(&v).unwrap(), &ctx);
    let call = |op: &str, v: Value| -> Result<Value, String> { serde_json::from_slice(&raw(op, v).body).map_err(|e| e.to_string()) };
    let tok = c.token.clone();
    let st = call("dev-status", json!({"token": tok}))?;
    if st["develop"].as_bool() != Some(true) || st["installed"].as_bool() != Some(true) || st["hardware"].as_bool() != Some(false) || st["pins"].as_array().map(|a| a.len()) != Some(2) {
        return Err(format!("Develop status contract failed: {st}"));
    }
    for p in st["pins"].as_array().unwrap() {
        if p["present"].as_bool() != Some(true) { return Err(format!("Develop image is not provisioned: {}", p["path"])); }
    }
    if raw("dev-status", json!({"token": "bad"})).status != "403 Forbidden" { return Err("Token guard failed for the develop routes".into()); }
    let normal0 = call("status", json!({"token": tok}))?["image_sha256"].clone();
    if call("dev-select", json!({"token": tok, "id": "night"}))?.get("error").is_none() { return Err("Unknown develop image was accepted".into()); }
    let sel = call("dev-select", json!({"token": tok, "id": "s3"}))?;
    if sel["image_sha256"].as_str() != Some(DEV_PINS[0].sha) || sel["crc"].as_str() != Some("285F0C24") { return Err(format!("S3 pin was not selected: {sel}")); }
    if call("status", json!({"token": tok}))?["image_sha256"] != normal0 { return Err("Develop selection changed the normal candidate".into()); }
    let sha = DEV_PINS[0].sha;
    let wrong = call("dev-check", json!({"token": tok, "sha": "stale"}))?;
    if !wrong["error"].as_str().is_some_and(|x| x.starts_with("Candidate changed")) { return Err("Stale develop check was accepted".into()); }
    let good = call("dev-check", json!({"token": tok, "sha": sha}))?;
    if !good["message"].as_str().is_some_and(|x| x.contains("No COM port opened")) { return Err(format!("Develop check failed: {good}")); }
    let stale = call("dev-preflight", json!({"token": tok, "sha": "stale"}))?;
    if !stale["error"].as_str().is_some_and(|x| x.starts_with("Candidate changed")) { return Err("Stale develop preflight was accepted".into()); }
    let idle = || { for _ in 0..600 { if !c.state.lock().unwrap().busy { return true; } std::thread::sleep(std::time::Duration::from_millis(50)); } false };
    let unknown = call("dev-preflight", json!({"token": tok, "sha": sha, "scenario": "unknown"}))?;
    if unknown["message"] != "Preflight started" { return Err(format!("Unknown-profile preflight failed: {unknown}")); }
    if !idle() { return Err("Unknown-profile run did not finish".into()); }
    let us = c.state.lock().unwrap().status.clone();
    if us["verified"].as_bool() != Some(false) || !us["message"].as_str().is_some_and(|x| x.contains("Unknown profile")) { return Err(format!("Unknown profile was not refused: {us}")); }
    let prep = call("dev-preflight", json!({"token": tok, "sha": sha, "scenario": "ok"}))?;
    if prep["message"] != "Preflight started" { return Err(format!("Develop preflight failed: {prep}")); }
    let mut pending = Value::Null;
    for _ in 0..600 { let s = c.state.lock().unwrap().status.clone(); if s["phase"] == "Awaiting confirmation" { pending = s; break; } std::thread::sleep(std::time::Duration::from_millis(50)); }
    if pending.is_null() { return Err("No develop confirmation reached".into()); }
    let good = json!({"token": tok, "word": "L99", "agree": true, "sha": sha, "exe_sha256": c.exe, "confirmation_id": pending["confirmation_id"]});
    for (key, value) in [("sha", json!("stale")), ("exe_sha256", json!("stale")), ("confirmation_id", json!("stale")), ("agree", json!(false)), ("word", json!("wrong"))] {
        let mut bad = good.clone(); bad[key] = value;
        if call("dev-start", bad)?.get("error").is_none() { return Err(format!("Invalid develop confirmation accepted: {key}")); }
    }
    let started = call("dev-start", good.clone())?;
    if started["message"] != "Confirmed" { return Err(format!("Valid develop confirmation refused: {started}")); }
    if !idle() { return Err("Simulated develop flash did not finish".into()); }
    let fs = c.state.lock().unwrap().status.clone();
    if !(fs["verified"] == true && fs["restart"] == "SIMULATED_SENT") { return Err(format!("Simulated develop flash did not verify: {fs}")); }
    if call("dev-start", good)?.get("error").is_none() { return Err("Develop confirmation replay accepted".into()); }
    println!("DEVELOP_PINS=S3 {} B0 {}", &DEV_PINS[0].sha[..8], &DEV_PINS[1].sha[..8]);
    println!("DEVELOP_ROUTE_SMOKE=PASS (no COM, no write; unknown profile refused; wrong/stale/replay refused; Agree+L99 accepted in simulation; normal candidate unchanged)");
    Ok(())
}
#[cfg(test)]
mod develop_tests {
    use super::*;
    #[test]
    fn pins_are_full_uppercase_sha256_and_distinct() {
        for p in DEV_PINS.iter() {
            assert_eq!(p.sha.len(), 64);
            assert!(p.sha.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b)));
            assert!(!p.file.contains(['/', '\\']));
        }
        assert_ne!(DEV_PINS[0].sha, DEV_PINS[1].sha);
        assert_ne!(DEV_PINS[0].file, DEV_PINS[1].file);
        assert_ne!(DEV_PINS[0].id, DEV_PINS[1].id);
    }
    #[test]
    fn pins_name_the_approved_images() {
        assert!(DEV_PINS[0].sha.starts_with("83FC11A8") && DEV_PINS[0].crc == 0x285F0C24 && DEV_PINS[0].s3);
        assert!(DEV_PINS[1].sha.starts_with("31B3E8C3") && DEV_PINS[1].crc == 0x6AC8BF83 && !DEV_PINS[1].s3);
    }
    #[test]
    fn unknown_develop_id_is_refused_before_any_file_is_touched() {
        for id in ["", "night", "S3", "../s3", "83FC11A8"] { assert!(dev_candidate(id).is_err()); }
    }
}

// ---- Skin import (R6): check and install ONE Skin Pack file pasted in the Skin tab ---------------------------------------------------------------
// The check is the plug-in's own: the text is written to a temporary folder and read back with l99_render::skins::load_dir (which uses parse_skin_pack),
// so a skin is accepted here exactly when the Designer would list it. Nothing is overwritten; no firmware, device or setting is touched.
static SKIN_IMPORT_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn skin_import_install_in(text: &str, dir: &std::path::Path) -> Result<(String, String), (String, Vec<String>)> {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Err(("The skin text is empty".to_string(), Vec::new()));
    }
    if text.len() as u64 > l99_render::skins::MAX_FILE_BYTES {
        return Err((format!("The skin text is larger than {} bytes", l99_render::skins::MAX_FILE_BYTES), Vec::new()));
    }
    let tmp = std::env::temp_dir().join(format!("l99_skin_import_{}_{}", std::process::id(), SKIN_IMPORT_N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| (format!("Cannot use a temporary folder: {}", e), Vec::new()))?;
    let checked = match std::fs::write(tmp.join("candidate.json"), text.as_bytes()) {
        Ok(()) => Ok(l99_render::skins::load_dir(&tmp)),
        Err(e) => Err(e.to_string()),
    };
    let _ = std::fs::remove_dir_all(&tmp);
    let (skins, problems) = checked.map_err(|e| (format!("Cannot write a temporary file: {}", e), Vec::new()))?;
    if !problems.is_empty() {
        let list: Vec<String> = problems.iter().map(|p| p.strip_prefix("candidate.json: ").unwrap_or(p.as_str()).to_string()).collect();
        let n = list.len();
        return Err((format!("The skin was refused ({} problem{})", n, if n == 1 { "" } else { "s" }), list));
    }
    let name = match skins.as_slice() {
        [one] => one.name.to_string(),
        _ => return Err(("The text is not one Skin Pack".to_string(), Vec::new())),
    };
    if l99_render::skins::find_in(&name, Some(dir)).is_some() {
        return Err((format!("A skin named \"{}\" already exists (built-in or installed). Choose another name.", name), Vec::new()));
    }
    std::fs::create_dir_all(dir).map_err(|e| (format!("Cannot create the skins folder: {}", e), Vec::new()))?;
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect();
    let path = dir.join(format!("{}.json", safe));
    let mut file = match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err((format!("A file named {}.json already exists in the skins folder; it was not overwritten", safe), Vec::new()));
        }
        Err(e) => return Err((format!("Cannot create the skin file: {}", e), Vec::new())),
    };
    use std::io::Write;
    file.write_all(text.as_bytes()).map_err(|e| (format!("Cannot write the skin file: {}", e), Vec::new()))?;
    Ok((name, path.display().to_string()))
}

fn skin_import_route(v: &Value, dir: Option<std::path::PathBuf>) -> DesignerResponse {
    let ok = |v: Value| designer_json("200 OK", &v);
    let text = match v["json"].as_str() {
        Some(t) => t,
        None => return ok(json!({"error": "No skin text was sent", "problems": Vec::<String>::new()})),
    };
    let dir = match dir {
        Some(d) => d,
        None => return ok(json!({"error": "The skins folder is not known (APPDATA is not set)", "problems": Vec::<String>::new()})),
    };
    match skin_import_install_in(text, &dir) {
        Ok((name, file)) => {
            super::designer_skin_cache_clear();
            ok(json!({"message": format!("Installed skin \"{}\"", name), "name": name, "file": file}))
        }
        Err((error, problems)) => ok(json!({"error": error, "problems": problems})),
    }
}

const SKIN_IMPORT_GOOD: &str = r##"{"schema":"l99-skin-pack-v2","name":"Smoke Deck","mode":"flat","bg":"#0b0f14","panel":"#1a2029","rim":"#7b8aa0","accent":"#3ddc97","secondary":"#7cc4ff","text":"#f2f5f9","sub":"#9aa7b8","tile":{"shape":"rounded","corner":12,"border":2,"aspect":"square","fill":"gradient","shadow":"none","inset":2},"gauge":{"cpu":"hud","gpu":"square"}}"##;

/// The checks of the skin import against a temporary skins folder. Writes nothing outside that folder.
fn skin_import_checks(dir: &std::path::Path) -> Result<(), String> {
    let call = |text: &str| -> Result<Value, String> {
        let r = skin_import_route(&json!({"json": text}), Some(dir.to_path_buf()));
        serde_json::from_slice(&r.body).map_err(|e| e.to_string())
    };
    let refused = |v: &Value, part: &str| -> bool { v.get("error").is_some() && (v["error"].as_str().map_or(false, |e| e.contains(part)) || v["problems"].as_array().map_or(false, |a| a.iter().any(|x| x.as_str().map_or(false, |s| s.contains(part))))) };
    let first = call(SKIN_IMPORT_GOOD)?;
    if first["name"] != "Smoke Deck" || !first["message"].as_str().map_or(false, |m| m.starts_with("Installed skin")) {
        return Err(format!("A valid skin was not installed: {}", first));
    }
    let file = dir.join("Smoke_Deck.json");
    if std::fs::read_to_string(&file).map_err(|e| e.to_string())? != SKIN_IMPORT_GOOD {
        return Err("The installed file is not the pasted text".to_string());
    }
    if l99_render::skins::find_in("Smoke Deck", Some(dir)).is_none() {
        return Err("The installed skin is not found by the skin list".to_string());
    }
    let again = call(SKIN_IMPORT_GOOD)?;
    if !refused(&again, "already exists") {
        return Err(format!("A second install of the same name was accepted: {}", again));
    }
    let builtin = call(&SKIN_IMPORT_GOOD.replace("Smoke Deck", "Factory"))?;
    if builtin.get("error").is_none() {
        return Err("A built-in skin name was accepted".to_string());
    }
    let corner = call(&SKIN_IMPORT_GOOD.replace("Smoke Deck", "Smoke Two").replace("\"corner\":12", "\"corner\":99"))?;
    if !refused(&corner, "tile.corner") {
        return Err(format!("A bad tile.corner was not named: {}", corner));
    }
    let old = call(&SKIN_IMPORT_GOOD.replace("Smoke Deck", "Smoke Three").replace("l99-skin-pack-v2", "l99-skin-pack-v1"))?;
    if !refused(&old, "unknown field 'tile'") {
        return Err(format!("Version 1 with version 2 fields was not refused: {}", old));
    }
    let dim = call(&SKIN_IMPORT_GOOD.replace("Smoke Deck", "Smoke Four").replace("#f2f5f9", "#6b7d8a"))?;
    if !refused(&dim, "text on panel") {
        return Err(format!("A low contrast skin was not refused: {}", dim));
    }
    if !refused(&call("")?, "empty") {
        return Err("Empty text was not refused".to_string());
    }
    if !refused(&call(&"x".repeat(170_000))?, "larger than") {
        return Err("Oversize text was not refused".to_string());
    }
    if call("hello")?.get("error").is_none() {
        return Err("Text that is not JSON was accepted".to_string());
    }
    let n = std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().filter(|e| e.path().extension().map_or(false, |x| x == "json")).count();
    if n != 1 {
        return Err(format!("Expected exactly one installed skin file, found {}", n));
    }
    Ok(())
}

/// Offline acceptance of the skin import: the checks above against a temporary folder, and the route of the installed Designer reached with an empty text
/// (so that nothing is written to the real skins folder).
pub(super) fn skin_import_smoke() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("l99_skin_import_smoke_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let result = skin_import_checks(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    result?;
    simulate()?;
    init_installed(false)?;
    let c = SESSION.get().ok_or("No installed session")?;
    let ctx = super::DesignerCtx::live(47099);
    let raw = |op: &str, v: Value| super::designer_route("POST", &format!("/api/f10/{op}"), Some("127.0.0.1:47099"), Some("application/json"), &serde_json::to_vec(&v).unwrap(), &ctx);
    let reply: Value = serde_json::from_slice(&raw("skin-import", json!({"token": c.token.clone(), "json": ""})).body).map_err(|e| e.to_string())?;
    if !reply["error"].as_str().map_or(false, |e| e.contains("empty")) {
        return Err(format!("The Designer route did not answer an empty skin text: {}", reply));
    }
    if raw("skin-import", json!({"token": "bad", "json": SKIN_IMPORT_GOOD})).status != "403 Forbidden" {
        return Err("The skin import route does not check the session token".to_string());
    }
    // a skin text longer than 4096 bytes must reach the skin import (the route used to refuse it as F10_JSON_REQUIRED); the text is not a skin, so nothing is written
    let big = raw("skin-import", json!({"token": c.token.clone(), "json": "x".repeat(6000)}));
    if big.status != "200 OK" {
        return Err(format!("A skin text of 6000 characters did not reach the skin import: {} {}", big.status, String::from_utf8_lossy(&big.body)));
    }
    let big_reply: Value = serde_json::from_slice(&big.body).map_err(|e| e.to_string())?;
    if big_reply["error"].as_str().map_or(true, |e| e.starts_with("F10_")) {
        return Err(format!("A skin text of 6000 characters was refused by the route and not by the skin check: {}", big_reply));
    }
    let huge = raw("skin-import", json!({"token": c.token.clone(), "json": "x".repeat(450_000)}));
    if huge.status != "413 Payload Too Large" {
        return Err(format!("A skin text of 450000 characters was not refused as too large: {}", huge.status));
    }
    let other = raw("status", json!({"token": c.token.clone(), "pad": "x".repeat(6000)}));
    if other.status != "413 Payload Too Large" {
        return Err(format!("Another f10 route accepted a body of 6000 characters: {}", other.status));
    }
    println!("SKIN_IMPORT_SMOKE=PASS (one valid skin installed into a temporary folder; duplicate, built-in name, bad value, old schema with new fields, low contrast, empty, oversize and not-JSON refused; the Designer route answers and checks the token; nothing written outside the temporary folder)");
    Ok(())
}

#[cfg(test)]
mod skin_import_tests {
    use super::*;

    fn temp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("l99_skin_import_t_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_valid_skin_is_installed_once_and_found_by_name() {
        let d = temp("valid");
        let (name, file) = skin_import_install_in(SKIN_IMPORT_GOOD, &d).expect("installed");
        assert_eq!(name, "Smoke Deck");
        assert!(file.ends_with("Smoke_Deck.json"), "{}", file);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), SKIN_IMPORT_GOOD);
        assert!(l99_render::skins::find_in("smoke deck", Some(&d)).is_some());
        let again = skin_import_install_in(SKIN_IMPORT_GOOD, &d).expect_err("a second install is refused");
        assert!(again.0.contains("already exists"), "{:?}", again);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_refused_skin_names_every_problem_and_writes_nothing() {
        let d = temp("refused");
        let bad = SKIN_IMPORT_GOOD.replace("\"corner\":12", "\"corner\":99").replace("\"border\":2", "\"border\":0").replace("#f2f5f9", "#6b7d8a");
        let (msg, problems) = skin_import_install_in(&bad, &d).expect_err("refused");
        assert!(msg.starts_with("The skin was refused"), "{}", msg);
        for part in ["tile.corner", "tile.border", "text on panel"].iter() {
            assert!(problems.iter().any(|p| p.contains(part)), "{}: {:?}", part, problems);
        }
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_route_answers_a_missing_text_and_a_missing_folder_with_an_error() {
        let a: Value = serde_json::from_slice(&skin_import_route(&json!({}), Some(temp("route").clone())).body).unwrap();
        assert!(a["error"].as_str().unwrap().contains("No skin text"), "{}", a);
        let b: Value = serde_json::from_slice(&skin_import_route(&json!({"json": SKIN_IMPORT_GOOD}), None).body).unwrap();
        assert!(b["error"].as_str().unwrap().contains("skins folder"), "{}", b);
    }
}

// ---- Skin management (R10): list, delete (to a trash folder) and restore the skins of the user ------------------------------------------------------
// Only files of the user's own skins folder are ever touched. A built-in skin is not a file and cannot be listed. The skin that is saved as the global skin is
// refused. A delete is a move to the folder `skins_trash` next to the skins folder, never a removal; a restore moves the file back and never overwrites.

fn norm_skin_name(s: &str) -> String {
    s.trim().to_lowercase()
}

/// A plain file name of a skin file: no folder part, no drive, ends with .json.
fn skin_file_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= 120 && !name.contains(['/', '\\', ':']) && !name.contains("..") && name.to_lowercase().ends_with(".json")
}

/// The name of the skin in one file, read with the plug-in's own skin checker; None when the file is not a valid skin.
fn skin_name_of_file(path: &std::path::Path) -> Option<String> {
    let len = std::fs::metadata(path).ok()?.len();
    if len > l99_render::skins::MAX_FILE_BYTES {
        return None;
    }
    let tmp = std::env::temp_dir().join(format!("l99_skin_name_{}_{}", std::process::id(), SKIN_IMPORT_N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).ok()?;
    let copied = std::fs::copy(path, tmp.join("candidate.json")).is_ok();
    let result = if copied { Some(l99_render::skins::load_dir(&tmp)) } else { None };
    let _ = std::fs::remove_dir_all(&tmp);
    let (skins, problems) = result?;
    if problems.is_empty() && skins.len() == 1 {
        Some(skins[0].name.to_string())
    } else {
        None
    }
}

/// The valid skin files of a folder as (skin name, file name), sorted by name. Files that are not valid skins are not listed and not touched.
fn user_skin_files(dir: &std::path::Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return out,
    };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() || p.extension().map_or(true, |x| !x.eq_ignore_ascii_case("json")) {
            continue;
        }
        let fname = match p.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        if let Some(name) = skin_name_of_file(&p) {
            out.push((name, fname));
        }
    }
    out.sort_by(|a, b| norm_skin_name(&a.0).cmp(&norm_skin_name(&b.0)));
    out
}

fn skin_trash_dir(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    dir.parent().map(|p| p.join("skins_trash"))
}

fn move_file(from: &std::path::Path, to: &std::path::Path) -> Result<(), String> {
    if to.exists() {
        return Err("The target file already exists".to_string());
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to).map_err(|e| format!("Cannot copy the file: {}", e))?;
    std::fs::remove_file(from).map_err(|e| format!("Cannot remove the original file: {}", e))
}

/// Moves one skin file to the trash. `file` must be a file of the list and its skin name must be `name`. Returns (skin name, trash file name).
fn skin_delete_in(dir: &std::path::Path, name: &str, file: &str, saved: Option<&str>) -> Result<(String, String), String> {
    if !skin_file_ok(file) {
        return Err("That is not the name of a skin file".to_string());
    }
    let list = user_skin_files(dir);
    let hit = match list.iter().find(|(n, f)| f == file && norm_skin_name(n) == norm_skin_name(name)) {
        Some(h) => h.clone(),
        None => return Err("That skin is not one of your own skins (built-in skins cannot be deleted)".to_string()),
    };
    if saved.map(norm_skin_name) == Some(norm_skin_name(&hit.0)) {
        return Err(format!("\"{}\" is the saved global skin. Save another skin as global first, then delete it", hit.0));
    }
    let trash = skin_trash_dir(dir).ok_or("The trash folder is not known")?;
    std::fs::create_dir_all(&trash).map_err(|e| format!("Cannot create the trash folder: {}", e))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let tname = format!("{}_{}", stamp, hit.1);
    let src = dir.join(&hit.1);
    let dest = trash.join(&tname);
    move_file(&src, &dest)?;
    if src.exists() || !dest.is_file() {
        return Err("The skin file was not moved as expected; check the skins folder".to_string());
    }
    Ok((hit.0, tname))
}

/// Moves a file of the trash back into the skins folder. Never overwrites, never creates a second skin of the same name. Returns (skin name, file name).
fn skin_restore_in(dir: &std::path::Path, trash_name: &str) -> Result<(String, String), String> {
    if !skin_file_ok(trash_name) {
        return Err("That is not the name of a trashed skin".to_string());
    }
    let (stamp, orig) = trash_name.split_once('_').ok_or("That is not the name of a trashed skin")?;
    if stamp.is_empty() || !stamp.chars().all(|c| c.is_ascii_digit()) || !skin_file_ok(orig) {
        return Err("That is not the name of a trashed skin".to_string());
    }
    let trash = skin_trash_dir(dir).ok_or("The trash folder is not known")?;
    let src = trash.join(trash_name);
    if !src.is_file() {
        return Err("Nothing to restore: the trashed file was not found".to_string());
    }
    let dest = dir.join(orig);
    if dest.exists() {
        return Err(format!("A file named {} already exists in the skins folder; nothing was restored", orig));
    }
    let name = skin_name_of_file(&src).ok_or("The trashed file is not a valid skin any more")?;
    if user_skin_files(dir).iter().any(|(n, _)| norm_skin_name(n) == norm_skin_name(&name)) {
        return Err(format!("A skin named \"{}\" exists already; nothing was restored", name));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create the skins folder: {}", e))?;
    move_file(&src, &dest)?;
    Ok((name, orig.to_string()))
}

fn skin_manage_route(path: &str, v: &Value, dir: Option<std::path::PathBuf>, saved: Option<String>) -> DesignerResponse {
    let ok = |v: Value| designer_json("200 OK", &v);
    let dir = match dir {
        Some(d) => d,
        None => return ok(json!({"error": "The skins folder is not known (APPDATA is not set)"})),
    };
    match path {
        "/api/f10/skin-user-list" => {
            let list: Vec<Value> = user_skin_files(&dir).into_iter().map(|(n, f)| json!({"name": n, "file": f})).collect();
            ok(json!({"skins": list, "saved": saved, "builtin": 5}))
        }
        "/api/f10/skin-delete" => {
            let name = v["name"].as_str().unwrap_or("");
            let file = v["file"].as_str().unwrap_or("");
            match skin_delete_in(&dir, name, file, saved.as_deref()) {
                Ok((n, t)) => {
                super::designer_skin_cache_clear();
                ok(json!({"message": format!("Moved \"{}\" to the trash", n), "name": n, "trash": t}))
            }
                Err(e) => ok(json!({"error": e})),
            }
        }
        "/api/f10/skin-restore" => {
            let trash = v["trash"].as_str().unwrap_or("");
            match skin_restore_in(&dir, trash) {
                Ok((n, f)) => {
                super::designer_skin_cache_clear();
                ok(json!({"message": format!("Restored \"{}\"", n), "name": n, "file": f}))
            }
                Err(e) => ok(json!({"error": e})),
            }
        }
        _ => designer_error("404 Not Found", "NOT_FOUND"),
    }
}

/// Offline acceptance of the skin management: a temporary skins folder with two valid skins, one invalid file and one text file; the real folder is only read.
pub(super) fn skin_delete_smoke() -> Result<(), String> {
    let base = std::env::temp_dir().join(format!("l99_skin_delete_smoke_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let skins = base.join("skins");
    std::fs::create_dir_all(&skins).map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        let two = SKIN_IMPORT_GOOD.replace("Smoke Deck", "Smoke Two");
        std::fs::write(skins.join("Smoke_Deck.json"), SKIN_IMPORT_GOOD).map_err(|e| e.to_string())?;
        std::fs::write(skins.join("Smoke_Two.json"), &two).map_err(|e| e.to_string())?;
        std::fs::write(skins.join("broken.json"), "{ not a skin").map_err(|e| e.to_string())?;
        std::fs::write(skins.join("notes.txt"), "keep me").map_err(|e| e.to_string())?;
        let call = |path: &str, v: Value, saved: Option<&str>| -> Result<Value, String> {
            let r = skin_manage_route(path, &v, Some(skins.clone()), saved.map(|s| s.to_string()));
            serde_json::from_slice(&r.body).map_err(|e| e.to_string())
        };
        let names = |v: &Value| -> Vec<String> { v["skins"].as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str().map(|s| s.to_string())).collect()).unwrap_or_default() };
        let first = call("/api/f10/skin-user-list", json!({}), Some("Smoke Two"))?;
        if names(&first) != vec!["Smoke Deck".to_string(), "Smoke Two".to_string()] || first["saved"] != "Smoke Two" {
            return Err(format!("The list is wrong: {}", first));
        }
        let refused = call("/api/f10/skin-delete", json!({"name": "Smoke Two", "file": "Smoke_Two.json"}), Some("smoke two"))?;
        if !refused["error"].as_str().map_or(false, |e| e.contains("saved global skin")) || !skins.join("Smoke_Two.json").is_file() {
            return Err(format!("The saved global skin was not protected: {}", refused));
        }
        for (n, f) in [("Smoke Deck", "..\\x.json"), ("Smoke Deck", "Smoke_Two.json"), ("Factory", "Factory.json"), ("Smoke Deck", "broken.json"), ("Smoke Deck", "notes.txt")].iter() {
            let r = call("/api/f10/skin-delete", json!({"name": n, "file": f}), None)?;
            if r.get("error").is_none() {
                return Err(format!("A wrong delete request was accepted: {} {}", n, f));
            }
        }
        let del = call("/api/f10/skin-delete", json!({"name": "Smoke Deck", "file": "Smoke_Deck.json"}), Some("Smoke Two"))?;
        let trash = del["trash"].as_str().ok_or_else(|| format!("No trash name: {}", del))?.to_string();
        if skins.join("Smoke_Deck.json").exists() || !base.join("skins_trash").join(&trash).is_file() {
            return Err("The skin file was not moved to the trash".to_string());
        }
        if names(&call("/api/f10/skin-user-list", json!({}), None)?) != vec!["Smoke Two".to_string()] {
            return Err("The list still shows the deleted skin".to_string());
        }
        for bad in ["../x.json", "x.json", "123_nothing.json", "abc_Smoke_Deck.json"].iter() {
            if call("/api/f10/skin-restore", json!({"trash": bad}), None)?.get("error").is_none() {
                return Err(format!("A wrong restore request was accepted: {}", bad));
            }
        }
        let back = call("/api/f10/skin-restore", json!({"trash": trash}), None)?;
        if back["name"] != "Smoke Deck" || !skins.join("Smoke_Deck.json").is_file() || std::fs::read_to_string(skins.join("Smoke_Deck.json")).map_err(|e| e.to_string())? != SKIN_IMPORT_GOOD {
            return Err(format!("The restore did not bring the skin back: {}", back));
        }
        if call("/api/f10/skin-restore", json!({"trash": trash}), None)?.get("error").is_none() {
            return Err("A second restore of the same trash file was accepted".to_string());
        }
        if std::fs::read_to_string(skins.join("notes.txt")).map_err(|e| e.to_string())? != "keep me" || !skins.join("broken.json").is_file() {
            return Err("A file that is not a listed skin was touched".to_string());
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&base);
    result?;
    simulate()?;
    init_installed(false)?;
    let c = SESSION.get().ok_or("No installed session")?;
    let ctx = super::DesignerCtx::live(47099);
    let raw = |op: &str, v: Value| super::designer_route("POST", &format!("/api/f10/{op}"), Some("127.0.0.1:47099"), Some("application/json"), &serde_json::to_vec(&v).unwrap(), &ctx);
    let reply: Value = serde_json::from_slice(&raw("skin-user-list", json!({"token": c.token.clone()})).body).map_err(|e| e.to_string())?;
    if !reply["skins"].is_array() && reply.get("error").is_none() {
        return Err(format!("The Designer route answered nothing useful: {}", reply));
    }
    if raw("skin-delete", json!({"token": "bad", "name": "x", "file": "x.json"})).status != "403 Forbidden" {
        return Err("The delete route does not check the session token".to_string());
    }
    println!("SKIN_DELETE_SMOKE=PASS (list, delete to the trash, restore, saved global skin protected, wrong names and paths refused, other files untouched, all in a temporary folder; the Designer route answers and checks the token; the real skins folder was only read)");
    Ok(())
}

#[cfg(test)]
mod skin_delete_tests {
    use super::*;

    fn fixture(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let base = std::env::temp_dir().join(format!("l99_skin_del_t_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&base);
        let skins = base.join("skins");
        std::fs::create_dir_all(&skins).unwrap();
        std::fs::write(skins.join("Smoke_Deck.json"), SKIN_IMPORT_GOOD).unwrap();
        std::fs::write(skins.join("Smoke_Two.json"), SKIN_IMPORT_GOOD.replace("Smoke Deck", "Smoke Two")).unwrap();
        (base, skins)
    }

    #[test]
    fn only_valid_skin_files_are_listed_and_sorted_by_name() {
        let (base, skins) = fixture("list");
        std::fs::write(skins.join("broken.json"), "{ nope").unwrap();
        std::fs::write(skins.join("notes.txt"), "x").unwrap();
        std::fs::write(skins.join("big.json"), "x".repeat(170_000)).unwrap();
        std::fs::write(skins.join("Factory.json"), SKIN_IMPORT_GOOD.replace("Smoke Deck", "Factory")).unwrap();
        let l = user_skin_files(&skins);
        assert_eq!(l, vec![("Smoke Deck".to_string(), "Smoke_Deck.json".to_string()), ("Smoke Two".to_string(), "Smoke_Two.json".to_string())]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_delete_moves_the_file_to_the_trash_and_touches_nothing_else() {
        let (base, skins) = fixture("move");
        std::fs::write(skins.join("notes.txt"), "keep").unwrap();
        let (name, trash) = skin_delete_in(&skins, "smoke deck", "Smoke_Deck.json", None).expect("deleted");
        assert_eq!(name, "Smoke Deck");
        assert!(!skins.join("Smoke_Deck.json").exists());
        assert_eq!(std::fs::read_to_string(base.join("skins_trash").join(&trash)).unwrap(), SKIN_IMPORT_GOOD);
        assert!(trash.ends_with("_Smoke_Deck.json"));
        assert!(skins.join("Smoke_Two.json").is_file() && skins.join("notes.txt").is_file());
        assert_eq!(user_skin_files(&skins).len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_saved_global_skin_and_wrong_requests_are_refused_and_nothing_moves() {
        let (base, skins) = fixture("refuse");
        let e = skin_delete_in(&skins, "Smoke Two", "Smoke_Two.json", Some("Smoke Two")).expect_err("refused");
        assert!(e.contains("saved global skin"), "{}", e);
        assert!(skin_delete_in(&skins, "Smoke Deck", "Smoke_Two.json", None).is_err(), "name and file must match");
        assert!(skin_delete_in(&skins, "Smoke Deck", "..\\Smoke_Deck.json", None).is_err());
        assert!(skin_delete_in(&skins, "Smoke Deck", "../Smoke_Deck.json", None).is_err());
        assert!(skin_delete_in(&skins, "Smoke Deck", "C:Smoke_Deck.json", None).is_err());
        assert!(skin_delete_in(&skins, "Factory", "Factory.json", None).is_err());
        assert!(skin_delete_in(&skins, "Smoke Deck", "Smoke_Deck.txt", None).is_err());
        assert_eq!(user_skin_files(&skins).len(), 2);
        assert!(!base.join("skins_trash").exists() || std::fs::read_dir(base.join("skins_trash")).unwrap().count() == 0);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_restore_brings_the_file_back_once_and_never_overwrites() {
        let (base, skins) = fixture("restore");
        let (_, trash) = skin_delete_in(&skins, "Smoke Deck", "Smoke_Deck.json", None).expect("deleted");
        for bad in ["../x.json", "x.json", "123_none.json", "abc_Smoke_Deck.json", "_Smoke_Deck.json", "1\\2_x.json"].iter() {
            assert!(skin_restore_in(&skins, bad).is_err(), "{}", bad);
        }
        std::fs::write(skins.join("Smoke_Deck.json"), "in the way").unwrap();
        let e = skin_restore_in(&skins, &trash).expect_err("a file is in the way");
        assert!(e.contains("already exists"), "{}", e);
        std::fs::remove_file(skins.join("Smoke_Deck.json")).unwrap();
        let (name, file) = skin_restore_in(&skins, &trash).expect("restored");
        assert_eq!((name.as_str(), file.as_str()), ("Smoke Deck", "Smoke_Deck.json"));
        assert_eq!(std::fs::read_to_string(skins.join("Smoke_Deck.json")).unwrap(), SKIN_IMPORT_GOOD);
        assert!(skin_restore_in(&skins, &trash).is_err(), "the trash file is gone");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_restore_does_not_create_a_second_skin_with_the_same_name() {
        let (base, skins) = fixture("dup");
        let (_, trash) = skin_delete_in(&skins, "Smoke Deck", "Smoke_Deck.json", None).expect("deleted");
        std::fs::write(skins.join("Other_File.json"), SKIN_IMPORT_GOOD).unwrap();
        let e = skin_restore_in(&skins, &trash).expect_err("same name exists");
        assert!(e.contains("exists already"), "{}", e);
        assert!(base.join("skins_trash").join(&trash).is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_route_lists_deletes_and_restores_and_reports_a_missing_folder() {
        let (base, skins) = fixture("route");
        let l: Value = serde_json::from_slice(&skin_manage_route("/api/f10/skin-user-list", &json!({}), Some(skins.clone()), Some("Smoke Two".to_string())).body).unwrap();
        assert_eq!(l["skins"].as_array().unwrap().len(), 2);
        assert_eq!(l["saved"], "Smoke Two");
        let d: Value = serde_json::from_slice(&skin_manage_route("/api/f10/skin-delete", &json!({"name": "Smoke Deck", "file": "Smoke_Deck.json"}), Some(skins.clone()), None).body).unwrap();
        assert!(d["message"].as_str().unwrap().starts_with("Moved"), "{}", d);
        let r: Value = serde_json::from_slice(&skin_manage_route("/api/f10/skin-restore", &json!({"trash": d["trash"]}), Some(skins.clone()), None).body).unwrap();
        assert_eq!(r["name"], "Smoke Deck");
        let none: Value = serde_json::from_slice(&skin_manage_route("/api/f10/skin-user-list", &json!({}), None, None).body).unwrap();
        assert!(none["error"].as_str().unwrap().contains("skins folder"), "{}", none);
        let _ = std::fs::remove_dir_all(&base);
    }
}

// ---- Skin list cache (R16): the install, delete and restore routes empty the Designer's 30 second list of accepted skins -------------------------------------
/// Offline acceptance of the cache clearing, in a temporary folder (the real skins folder is not touched; the list of skins is only read).
pub(super) fn skin_cache_smoke() -> Result<(), String> {
    let fill = || -> Result<(), String> {
        let l = super::designer_skin_lists();
        if l.0.is_empty() {
            return Err("The skin list is empty".to_string());
        }
        if !super::designer_skin_cache_filled() {
            return Err("A read of the skin list did not fill the cache".to_string());
        }
        Ok(())
    };
    fill()?;
    super::designer_skin_cache_clear();
    if super::designer_skin_cache_filled() {
        return Err("designer_skin_cache_clear did not empty the cache".to_string());
    }
    fill()?;
    let base = std::env::temp_dir().join(format!("l99_skin_cache_smoke_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let skins = base.join("skins");
    std::fs::create_dir_all(&skins).map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        fill()?;
        let r = skin_import_route(&json!({"json": SKIN_IMPORT_GOOD}), Some(skins.clone()));
        let v: Value = serde_json::from_slice(&r.body).map_err(|e| e.to_string())?;
        if v["name"] != "Smoke Deck" {
            return Err(format!("The install did not work: {}", v));
        }
        if super::designer_skin_cache_filled() {
            return Err("A successful install did not empty the skin list cache".to_string());
        }
        fill()?;
        let d = skin_manage_route("/api/f10/skin-delete", &json!({"name": "Smoke Deck", "file": "Smoke_Deck.json"}), Some(skins.clone()), None);
        let dv: Value = serde_json::from_slice(&d.body).map_err(|e| e.to_string())?;
        let trash = dv["trash"].as_str().ok_or_else(|| format!("The delete did not work: {}", dv))?.to_string();
        if super::designer_skin_cache_filled() {
            return Err("A successful delete did not empty the skin list cache".to_string());
        }
        fill()?;
        let b = skin_manage_route("/api/f10/skin-restore", &json!({"trash": trash}), Some(skins.clone()), None);
        let bv: Value = serde_json::from_slice(&b.body).map_err(|e| e.to_string())?;
        if bv["name"] != "Smoke Deck" {
            return Err(format!("The restore did not work: {}", bv));
        }
        if super::designer_skin_cache_filled() {
            return Err("A successful restore did not empty the skin list cache".to_string());
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&base);
    result?;
    println!("SKIN_CACHE_SMOKE=PASS (the cache is filled by a read; clear empties it; a successful install, delete and restore each empty it; a read fills it again; all in a temporary folder)");
    Ok(())
}

// ---- round PIC-R2B: ONE limit for the size of the body of a request to /api/f10/ (the outer check of designer_handle_stream and the check in `route` both use it) -------
/// Largest body of a POST to `path`. The skin import may carry a whole skin file inside its JSON text: a skin with a picture is up to 160 KB, and the text is escaped
/// inside the request (a quote becomes two characters), so the limit leaves room for twice that. Every other route of the firmware trial stays at 4096 bytes.
pub(super) fn f10_body_limit(path: &str) -> usize {
    if path == "/api/f10/skin-import" {
        400 * 1024
    } else {
        4096
    }
}

#[cfg(test)]
mod f10_limit_tests {
    use super::*;

    #[test]
    fn only_the_skin_import_may_carry_a_big_body() {
        assert_eq!(f10_body_limit("/api/f10/skin-import"), 400 * 1024);
        for p in ["/api/f10/status", "/api/f10/start", "/api/f10/cancel", "/api/f10/skin-delete", "/api/f10/skin-restore", "/api/f10/skin-user-list", "/api/f10/dev-build", ""] {
            assert_eq!(f10_body_limit(p), 4096, "{}", p);
        }
    }

    #[test]
    fn the_limit_of_the_skin_import_leaves_room_for_the_biggest_skin_file() {
        let biggest = l99_render::skins::MAX_FILE_BYTES as usize;
        assert!(f10_body_limit("/api/f10/skin-import") >= 2 * biggest + 1024, "a text of {} bytes with every character escaped, and the token", biggest);
    }
}
