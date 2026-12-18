//! Unified Firmware tab. No subprocess performs the flash.
use super::{designer_error, designer_handle_stream, designer_json, DesignerResponse};
use l99_fw::{flash::{self, FlashLink, FlashReport, IdentityVerdict, Phase, VerifyOutcome}, flash_wire::{self, CAPTURED_IDENTITY_RAW}, hash::{crc32_screen, sha256_hex}};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::{atomic::AtomicBool, Mutex, OnceLock}};

const SIZE: usize = 127_599_044;
struct Session { token: String, image: PathBuf, sha: String, crc: u32, out: PathBuf, exe: String, hardware: bool, state: Mutex<State> }
#[derive(Default)]
struct State { busy: bool, sim_ok: bool, attempted: bool, pending: Option<std::sync::mpsc::SyncSender<bool>>, status: Value }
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
fn pinned_image(c: &Session) -> Result<Vec<u8>, String> {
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
fn real(c: &Session, selected: &str, tx: std::sync::mpsc::SyncSender<bool>, rx: std::sync::mpsc::Receiver<bool>) -> Result<Value,String> {
    use l99_fw::flash_wire::{WireLink, WireTransport};
    use l99_plugin::flash_port::{SerialPort, restart_request, wait_for_normal_mode};
    let image=pinned_image(c)?;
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
        if matches!(&trust,l99_plugin::flash_profiles::Trust::Learned(p) if p.observed_verify_lag>flash_wire::VERIFY_LAG) {
            return IdentityVerdict::Refuse("Learned profile exceeds the validated verify lag".into());
        }
        approval(c,selected,id,trust.name(),&tx,&rx)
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
    let mut result=json!({"phase":if ok {"Verified"} else {"Failed"},"verified":ok,"restart":restart,"normal_port":normal,"port":selected,"target":"0x32","image_sha256":c.sha,"screen_crc32":format!("{:08X}",c.crc),"exe_sha256":c.exe,"sent":r.bytes_sent,"total":r.bytes_total,"verify":format!("{:?}",r.verify),"flash_error":format!("{:?}",r.error),"needs_reflash":r.needs_reflash,"message":if ok {"Transfer verified. Unplug USB for 5 seconds and reconnect to restore the display."} else {"No 4F was sent. Review the flash error before retrying."}});
    if let Some(record)=r.record_text(&chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),None) {
        if let Err(e)=std::fs::write(c.out.join("flash_record.json"),record) { result["record_error"]=json!(e.to_string()); }
    }
    if let Err(e)=std::fs::write(c.out.join("flash_report.json"),serde_json::to_vec_pretty(&result).unwrap()) { result["report_error"]=json!(e.to_string()); }
    Ok(result)
}
#[cfg(not(all(windows, feature="device")))]
fn real(_: &Session, _: &str, _: std::sync::mpsc::SyncSender<bool>, _: std::sync::mpsc::Receiver<bool>) -> Result<Value,String> { Err("Windows device build required".into()) }

fn approval(c:&Session, port:&str, id:&flash::Identity, trust:&str, tx:&std::sync::mpsc::SyncSender<bool>, rx:&std::sync::mpsc::Receiver<bool>) -> IdentityVerdict {
    if id.raw.len()!=18 {return IdentityVerdict::Refuse("Invalid identity length".into());}
    let info=id.raw[..4].iter().map(|b|format!("{b:02X}")).collect::<Vec<_>>().join(" ");
    let identity=l99_plugin::flash_profiles::hex(&id.raw);
    if trust!="trusted" && trust!="learned" {
        return IdentityVerdict::Refuse(format!("Unknown profile {identity} (bytes 9-12: {info}); nothing written"));
    }
    let word="L99";
    {
        let mut s=c.state.lock().unwrap();
        s.status=json!({"phase":"Awaiting confirmation","phrase":word,"port":port,"info":info,"identity":identity,"trust":trust});
        s.pending=Some(tx.clone());
    }
    if rx.recv_timeout(std::time::Duration::from_secs(120))==Ok(true) {IdentityVerdict::Accept}
    else {IdentityVerdict::Refuse("Cancelled or confirmation expired; nothing written".into())}
}
fn simulated(c:&Session, scenario:&str, tx:std::sync::mpsc::SyncSender<bool>, rx:std::sync::mpsc::Receiver<bool>) -> Result<Value,String> {
    use l99_fw::flash_sim::{SimClock,SimLink};
    let clock=SimClock::new(); let mut link=SimLink::new(clock.clone());
    let mut raw=CAPTURED_IDENTITY_RAW.to_vec();
    if scenario=="unknown" {raw[17]^=1;}
    link.identity=Ok(flash::Identity{raw,label:"simulation".into()});
    if scenario=="mismatch" {link.verify_result=Ok(VerifyOutcome::Mismatch);}
    let gate=|id:&flash::Identity| approval(c,"SIMULATED",id,l99_plugin::flash_profiles::classify(&id.raw,&[]).name(),&tx,&rx);
    let r=engine(&mut link,&[0xA5;4096],&clock,&mut |p| {
        c.state.lock().unwrap().status=json!({"phase":p.phase.name(),"sent":p.sent,"total":p.total,"percent":p.percent,"verify_percent":p.verify_percent,"message":p.message});
    },&gate);
    let ok=verified(&r);
    let result=json!({"phase":if ok {"Verified"} else {"Failed"},"verified":ok,"sent":r.bytes_sent,"total":r.bytes_total,"restart":if !ok {"NOT_SENT"} else if scenario=="restart" {"SIMULATED_SEND_FAILED"} else {"SIMULATED_SENT"},"message":format!("No hardware accessed. {:?}",r.error)});
    Ok(result)
}
fn build(c:&Session)->Result<Value,String>{
    let exe=std::env::current_exe().map_err(|e|e.to_string())?.with_file_name("l99build.exe");
    let mut cmd=std::process::Command::new(exe);
    for (flag,key) in [("--base","BASE"),("--fonts","FONTS"),("--layout22","LAYOUT"),("--home-layout","HOME_LAYOUT"),("--assets","ASSETS")] {
        cmd.arg(flag).arg(std::env::var_os(format!("L99_F10_{key}")).ok_or_else(||format!("Missing {key}"))?);
    }
    let id=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
    let dir=c.out.join(format!("offline-{id}"));
    let baseline=std::env::var_os("L99_F10_BASELINE").ok_or("Missing BASELINE")?;
    if std::env::var("L99_F10_HID_EXPERIMENT").as_deref()==Ok("s3") { cmd.args(["--hid-experiment","s3","--s3-baseline"]).arg(&baseline); }
    else { cmd.arg("--b0-baseline").arg(&baseline); }
    let out=cmd.args(["--base-sha256","77C3FAA688F17B769DD8A37F078BA7A9F03372F2BF16F6C3E7D0BC562451417B","--base-crc32","1B424778","--skin","Gaming 3D","--glass","on","--out"]).arg(&dir).output().map_err(|e|e.to_string())?;
    let text=format!("{}\n{}",String::from_utf8_lossy(&out.stdout),String::from_utf8_lossy(&out.stderr));
    let log=c.out.join(format!("offline-{id}.log"));
    std::fs::write(&log,&text).map_err(|e|e.to_string())?;
    if !out.status.success(){return Err(format!("Rust builder refused: {}",log.display()));}
    let same=text.lines().any(|l| l.starts_with("SIZE=") && l.to_ascii_uppercase().contains(&format!("SHA-256 {}",c.sha.to_ascii_uppercase())));
    let msg=if same {"Offline build complete. The new image is identical to the approved image (same SHA-256)."} else {"Offline build complete, but it differs from the approved image. The approved flash image has not changed."};
    Ok(json!({"message":msg,"identical":same,"lines":text.lines().collect::<Vec<_>>()}))
}
pub(super) fn route(method: &str, path: &str, is_json: bool, body: &[u8], dir: &std::path::Path, fonts: &std::path::Path) -> DesignerResponse {
    let Some(c)=SESSION.get() else { return designer_error("404 Not Found","F10_DISABLED"); };
    if method!="POST" || !is_json || body.len()>4096 { return designer_error("400 Bad Request","F10_JSON_REQUIRED"); }
    let v: Value=match serde_json::from_slice(body) {Ok(v)=>v,Err(_)=>return designer_error("400 Bad Request","BAD_JSON")};
    if v["token"].as_str()!=Some(c.token.as_str()) { return designer_error("403 Forbidden","BAD_SESSION"); }
    let mut s=c.state.lock().unwrap();
    let ok=|v:Value| designer_json("200 OK",&v);
    let blocked=|e:String| ok(json!({"error":e}));
    if path=="/api/f10/status" { return ok(json!({"busy":s.busy,"attempted":s.attempted,"status":s.status,"hardware":c.hardware,"image_name":c.image.file_name().and_then(|x|x.to_str()),"image_path":c.image,"image_sha256":c.sha,"exe_sha256":c.exe,"crc":format!("{:08X}",c.crc)})); }
    if path=="/api/f10/start" || path=="/api/f10/cancel" {
        let start=path.ends_with("/start");
        if s.pending.is_none(){return blocked("No active confirmation".into());}
        if start && (v["agree"].as_bool()!=Some(true) || v["word"].as_str()!=s.status["phrase"].as_str()) {return blocked("Confirmation did not match; no write started".into());}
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
        "/api/f10/check"=>match pinned_image(c){Ok(_)=>ok(json!({"message":"Approved image size, SHA-256 and screen CRC match. No COM port opened."})),Err(e)=>blocked(e)},
        "/api/f10/build"=>match build(c){Ok(v)=>ok(v),Err(e)=>blocked(e)},
        "/api/f10/preflight"=>{
            let scenario=v["scenario"].as_str().unwrap_or("ok").to_string();
            if !["ok","unknown","mismatch","restart"].contains(&scenario.as_str()) || (c.hardware && scenario!="ok"){return blocked("Invalid scenario".into());}
            s.busy=true; s.status=json!({"phase":"Preflight"}); drop(s);
            let (tx,rx)=std::sync::mpsc::sync_channel(1);
            let spawned=std::thread::Builder::new().name("l99-f10-worker".into()).spawn(move || {
                let result=std::panic::catch_unwind(move || {
                    if c.hardware { let p=port()?; real(c,&p,tx,rx) }
                    else { pinned_image(c)?; simulated(c,&scenario,tx,rx) }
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
    SESSION.set(Session {token,image,sha,crc,out:out.clone(),exe,hardware:cfg!(all(windows,feature="device")) && matches!(std::env::var("L99_F10_HARDWARE").as_deref(),Ok("OWNER_ENABLED")),state:Mutex::new(State::default())}).map_err(|_|"Already started")?;
    let listener=std::net::TcpListener::bind(("127.0.0.1",0)).map_err(|e|e.to_string())?;
    let port=listener.local_addr().map_err(|e|e.to_string())?.port();
    std::fs::write(out.join("designer.url.txt"),format!("http://127.0.0.1:{port}/#firmware")).map_err(|e|e.to_string())?;
    for stream in listener.incoming().flatten() { std::thread::spawn(move || designer_handle_stream(stream,port)); }
    Ok(())
}
pub(super) fn selftest() -> Result<(),String> { simulate() }
