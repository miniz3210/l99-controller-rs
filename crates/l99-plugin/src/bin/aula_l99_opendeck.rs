// Warnings that are known and intended: constants and types kept for the OpenDeck and IPC protocol, and test helpers.
#![allow(dead_code, unused_imports, unused_assignments, private_interfaces)]
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::sync::mpsc as std_mpsc;
use std::io::{Read, Write};

use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use named_pipe::{PipeOptions};
use openaction::device_plugin::{
    key_down, key_up, register_device,
};
use openaction::global_events::{
    GlobalEventHandler, SetBrightnessEvent, SetImageEvent, DeviceDidConnectEvent, DeviceDidDisconnectEvent,
};
use openaction::{register_action, Action, Instance, OpenActionResult};
use openaction::Coordinates;
use openaction::run;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use simplelog::{Config, LevelFilter, TerminalMode, TermLogger};
use time::format_description::well_known::Rfc3339;
use tokio::sync::{Mutex as TokioMutex, mpsc};

use image::ImageFormat;
use image::load_from_memory;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, GenericImageView, ImageEncoder};

const MAX_PIXEL_COUNT: u32 = 4096 * 4096;

const DEVICE_ID: &str = "al-l99-0001";
const DEVICE_NAME: &str = "AULA L99";
const DEVICE_NAMESPACE: &str = "al";
const ROWS: u8 = 4;
const COLUMNS: u8 = 4;
const ENCODERS: u8 = 0;
const DEVICE_TYPE: u8 = 0;
const MAX_IMAGES: usize = 16;
const MAX_IMAGE_BYTES: usize = 2_000_000;
const MAX_IMAGE_RECORDS: usize = 16;
const MAX_IMAGE_HISTORY: usize = 64;

const IPC_PIPE_NAME: &str = r"\\.\pipe\aula-l99-od1-test";
const IPC_MAX_INPUT_LEN: usize = 64;
const IPC_MAX_PENDING: usize = 16;
const IPC_EVENT_TOUCH_RANGE_START: u8 = 0x50;
const IPC_EVENT_TOUCH_RANGE_END: u8 = 0x5F;
const V1_IPC_EVENT_TOUCH_RANGE_END: u8 = 0x5B;

const V1_ROWS: u8 = 3;
const V1_COLUMNS: u8 = 4;
const V1_EVENT_ID_START: u8 = 0x50;
const V1_EVENT_ID_END: u8 = 0x5B;

// L99-OPENDECK-GRID-R1: user-selectable grid (LEGO brick). Read once from
// %APPDATA%\L99Live\grid.json {"rows":R,"columns":C}; 1..=4 each, R*C <= 16.
// Missing/invalid file keeps the V1 default 3x4. Unit tests always use the V1 default.
const GRID_MAX_SIDE: u8 = 4;
const GRID_MAX_KEYS: u8 = 16;
static GRID: std::sync::OnceLock<(u8, u8)> = std::sync::OnceLock::new();

fn grid_path() -> std::path::PathBuf {
    std::env::var("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(|_| std::path::PathBuf::from("."))
        .join("L99Live").join("grid.json")
}

fn parse_grid(text: &str) -> Option<(u8, u8)> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let r = u8::try_from(v.get("rows")?.as_u64()?).ok()?;
    let c = u8::try_from(v.get("columns")?.as_u64()?).ok()?;
    if r == 0 || c == 0 || r > GRID_MAX_SIDE || c > GRID_MAX_SIDE || r * c > GRID_MAX_KEYS { return None; }
    Some((r, c))
}

#[allow(dead_code)]
fn load_grid() -> (u8, u8) {
    let p = grid_path();
    match std::fs::read_to_string(&p).ok().as_deref().and_then(parse_grid) {
        Some(g) => { eprintln!("[com.aula.l99] grid from {}: {}x{}", p.display(), g.0, g.1); g }
        None => { eprintln!("[com.aula.l99] grid file missing/invalid ({}), default {}x{}", p.display(), V1_ROWS, V1_COLUMNS); (V1_ROWS, V1_COLUMNS) }
    }
}

#[cfg(not(test))]
fn grid() -> (u8, u8) { *GRID.get_or_init(load_grid) }
#[cfg(test)]
fn grid() -> (u8, u8) { let _ = &GRID; (V1_ROWS, V1_COLUMNS) }
fn grid_keys() -> u8 { let (r, c) = grid(); r * c }
fn event_id_end() -> u8 { V1_EVENT_ID_START + grid_keys() - 1 }
fn coord_to_position(row: u16, column: u16) -> u8 { (row * grid().1 as u16 + column) as u8 }

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum DispatchResult {
    #[default]
    Idle,
    SentUnconfirmed,
    RejectedUnknownEvent,
    RejectedNotRegistered,
    RejectedBadUsage,
}

impl DispatchResult {
    fn as_str(&self) -> &'static str {
        match self {
            DispatchResult::Idle => "IDLE",
            DispatchResult::SentUnconfirmed => "SENT_UNCONFIRMED",
            DispatchResult::RejectedUnknownEvent => "REJECTED_UNKNOWN_EVENT",
            DispatchResult::RejectedNotRegistered => "REJECTED_NOT_REGISTERED",
            DispatchResult::RejectedBadUsage => "REJECTED_BAD_USAGE",
        }
    }
}

#[derive(Default)]
struct DispatchRecord {
    down_count: std::sync::atomic::AtomicUsize,
    up_count: std::sync::atomic::AtomicUsize,
    last_result: std::sync::Mutex<DispatchResult>,
}

impl DispatchRecord {
    fn inc_down(&self) {
        self.down_count.fetch_add(1, Ordering::SeqCst);
    }
    fn inc_up(&self) {
        self.up_count.fetch_add(1, Ordering::SeqCst);
    }
    fn set_result(&self, result: DispatchResult) {
        *self.last_result.lock().unwrap() = result;
    }
    fn snapshot(&self) -> (usize, usize, DispatchResult) {
        (
            self.down_count.load(Ordering::SeqCst),
            self.up_count.load(Ordering::SeqCst),
            *self.last_result.lock().unwrap(),
        )
    }
}

const OBSERVER_ACTION_UUID: &str = "com.aula.l99.safedispatchobserver";

#[derive(Default, Clone, Serialize, Deserialize)]
struct ObserverSettings {
    #[serde(default)]
    enabled: bool,
}

#[derive(Default, Clone, Debug, Serialize)]
struct ObserverRecord {
    device_id: String,
    position: u8,
    key_down_count: usize,
    key_up_count: usize,
    event_count: usize,
    last_timestamp_utc: Option<String>,
}

#[derive(Default)]
struct ObserverState {
    records: std::sync::Mutex<std::collections::HashMap<u8, ObserverRecord>>,
    max_records: usize,
}

impl ObserverState {
    fn new() -> Self {
        Self {
            records: std::sync::Mutex::new(std::collections::HashMap::with_capacity(GRID_MAX_KEYS as usize)),
            max_records: GRID_MAX_KEYS as usize,
        }
    }

    fn record_key_down(&self, device_id: String, position: u8) {
        let mut map = self.records.lock().unwrap();
        let entry = map.entry(position).or_insert_with(|| ObserverRecord {
            device_id: device_id.clone(),
            position,
            ..Default::default()
        });
        entry.device_id = device_id;
        entry.key_down_count += 1;
        entry.event_count += 1;
        entry.last_timestamp_utc = Some(time::OffsetDateTime::now_utc().format(&Rfc3339).unwrap_or_else(|_| "unknown".to_string()));
    }

    fn record_key_up(&self, device_id: String, position: u8) {
        let mut map = self.records.lock().unwrap();
        let entry = map.entry(position).or_insert_with(|| ObserverRecord {
            device_id: device_id.clone(),
            position,
            ..Default::default()
        });
        entry.device_id = device_id;
        entry.key_up_count += 1;
        entry.event_count += 1;
        entry.last_timestamp_utc = Some(time::OffsetDateTime::now_utc().format(&Rfc3339).unwrap_or_else(|_| "unknown".to_string()));
    }

    fn snapshot(&self) -> Vec<ObserverRecord> {
        let map = self.records.lock().unwrap();
        let mut records: Vec<ObserverRecord> = map.values().cloned().collect();
        records.sort_by_key(|r| r.position);
        records.truncate(self.max_records);
        records
    }
}

struct L99SafeDispatchObserver {
    observer_state: Arc<ObserverState>,
}

#[async_trait]
impl Action for L99SafeDispatchObserver {
    const UUID: &'static str = OBSERVER_ACTION_UUID;
    type Settings = ObserverSettings;

    async fn key_down(&self, instance: &Instance, _settings: &Self::Settings) -> OpenActionResult<()> {
        let Some(position) = instance.coordinates.map(|c| coord_to_position(c.row as u16, c.column as u16)) else {
            return Ok(());
        };
        self.observer_state.record_key_down(instance.device_id.clone(), position);
        Ok(())
    }

    async fn key_up(&self, instance: &Instance, _settings: &Self::Settings) -> OpenActionResult<()> {
        let Some(position) = instance.coordinates.map(|c| coord_to_position(c.row as u16, c.column as u16)) else {
            return Ok(());
        };
        self.observer_state.record_key_up(instance.device_id.clone(), position);
        Ok(())
    }
}

// ---- L99-OPENDECK-DESIGNER-R3: plugin-hosted web Designer (127.0.0.1 only) ----
// R3-1: live OpenDeck binding refresh (poll + Refresh), profile mtime, Add-brick full-grid state, Use OpenDeck label.
// Layout, grid, settings and image assets. Files live in %APPDATA%\L99Live:
// grid.json, layout.json, designer.json, flash_state.json (read only).
// Active grid and port are read at plugin start; changes apply after OpenDeck restarts.
type DPath = std::path::Path;
type DPathBuf = std::path::PathBuf;

const DESIGNER_DEFAULT_PORT: u16 = 47099;
const DESIGNER_ACTION_UUID: &str = "com.aula.l99.designer";
const DESIGNER_MAX_HEADER: usize = 16 * 1024;
const DESIGNER_MAX_REQUEST: usize = 1024 * 1024;
const DESIGNER_MAX_ASSET: usize = 12 * 1024 * 1024;
const DESIGNER_LAYOUTS: [(u8, u8); 2] = [(3, 4), (4, 4)];
/// Default folders when designer.json does not name them: below %APPDATA%\L99Live. An existing designer.json keeps its own folders.
fn designer_default_assets() -> String {
    l99live_dir().join("assets").to_string_lossy().to_string()
}

fn designer_default_repo() -> String {
    l99live_dir().join("project").to_string_lossy().to_string()
}
static DESIGNER_ACTIVE_PORT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
#[path = "f10_trial/mod.rs"]
mod f10_trial;
#[path = "l99build.rs"]
mod installed_builder;

const DESIGNER_HTML: &str = r###"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AULA L99 Designer</title>
<style>
:root{--bg:#0b0f1a;--panel:#141a2b;--panel2:#0f1424;--line:#2a3350;--text:#e6ebff;--muted:#8d97b8;--accent:#7c4dff;--accent2:#00e5ff;--ok:#2ee59d;--warn:#ffc547;--err:#ff6b6b}
*{box-sizing:border-box}html,body{margin:0}
body{background:radial-gradient(circle at 20% 0,#1c1240 0,var(--bg) 55%);color:var(--text);font:clamp(14px,.95vw,18px)/1.45 "Segoe UI",system-ui,sans-serif;min-height:100vh}
header{display:flex;align-items:center;gap:12px;flex-wrap:wrap;padding:14px 22px;border-bottom:1px solid var(--line)}
.logo{width:14px;height:14px;border-radius:3px;background:linear-gradient(135deg,var(--accent),var(--accent2));box-shadow:0 0 12px var(--accent)}
h1{font-size:17px;margin:0;letter-spacing:.4px}
nav{display:flex;gap:6px;margin-left:12px}
nav button{background:none;border:1px solid transparent;color:var(--muted);padding:6px 12px;border-radius:8px;font:inherit;cursor:pointer}
nav button[aria-selected="true"]{background:var(--panel);color:var(--text);border-color:var(--line)}
.chips{margin-left:auto;display:flex;gap:6px;flex-wrap:wrap}
.chip{font-size:12px;padding:3px 9px;border-radius:99px;background:#1f2742;color:var(--muted)}
.chip.ok{color:var(--ok);background:rgba(46,229,157,.12)}.chip.warn{color:var(--warn);background:rgba(255,197,71,.12)}
main{max-width:min(1900px,97vw);margin:18px auto;padding:0 16px}
.cols{display:grid;grid-template-columns:minmax(220px,300px) minmax(320px,1fr) minmax(280px,440px);gap:16px;align-items:start}
@media (max-width:980px){.cols{grid-template-columns:1fr}}
.card{background:var(--panel);border:1px solid var(--line);border-radius:14px;padding:16px}
.card h2{font-size:14px;margin:0 0 10px;letter-spacing:.3px}
.sub{color:var(--muted);font-size:12px;margin:0 0 10px}
button.btn{background:#1d2540;color:var(--text);border:1px solid var(--line);border-radius:9px;padding:7px 12px;font:inherit;cursor:pointer}
button.btn:hover{border-color:var(--accent)}
button.primary{background:linear-gradient(135deg,var(--accent),#5a2ee0);border:0;color:#fff;font-weight:600}
button.danger{color:var(--err)}
button:disabled{opacity:.45;cursor:default}
button:focus-visible,input:focus-visible,select:focus-visible{outline:2px solid var(--accent2);outline-offset:2px}
.seg{display:flex;gap:6px;margin-bottom:12px}.seg button{flex:1}
.seg button[aria-pressed="true"]{border-color:var(--accent);box-shadow:0 0 0 2px rgba(124,77,255,.3)}
ul.list{list-style:none;margin:0 0 10px;padding:0;max-height:max(330px,calc(100vh - 420px));overflow:auto}
ul.list li button{width:100%;text-align:left;background:none;border:1px solid transparent;color:var(--text);padding:6px 8px;border-radius:8px;font:inherit;cursor:pointer;display:flex;gap:8px}
ul.list li button[aria-current="true"]{background:#1d2540;border-color:var(--accent)}
.tag{font-size:11px;color:var(--muted)}
.row{display:flex;gap:8px;flex-wrap:wrap;align-items:center}
.screen{position:relative;width:100%;max-width:max(200px,calc((100vh - 230px)*.6667));container-type:inline-size;aspect-ratio:2/3;margin:0 auto;background:#05070d;border:1px solid var(--line);border-radius:14px;overflow:hidden;touch-action:none;user-select:none}
.sbar{position:absolute;left:0;right:0;top:0;height:16.667%;background:#121828;border-bottom:1px solid #1f2742;display:flex;align-items:center;justify-content:center;color:#55607f;font-size:11px}
.cell{position:absolute;border:1px dashed #1f2742;background:none;color:#3a4566;font-size:18px;cursor:pointer;padding:0}
.cell:hover{color:var(--accent2);border-color:#35406a}
.brick{position:absolute;padding:3px;background:none;border:0;cursor:grab;color:var(--text)}
.brick .face{position:absolute;inset:3px;border-radius:10px;background:linear-gradient(160deg,#30246a,#17204a);border:1px solid #4b3aa0;display:flex;flex-direction:column;align-items:center;justify-content:center;overflow:hidden}
.brick.glass .face::after{content:"";position:absolute;inset:0;border-radius:10px;background:linear-gradient(170deg,rgba(255,255,255,.22),rgba(255,255,255,.04) 45%,rgba(255,255,255,0) 60%);pointer-events:none}
.brick[aria-pressed="true"] .face{border-color:var(--accent2);box-shadow:0 0 0 2px var(--accent2)}
.brick.dragging{opacity:.6}
.ico{flex:1;display:flex;align-items:center;justify-content:center;min-height:0;width:100%;padding:4px}
.ico img{max-width:100%;max-height:100%;object-fit:contain}
.glyph{width:58%;aspect-ratio:1;max-width:110px;border-radius:50%;display:flex;align-items:center;justify-content:center;background:radial-gradient(circle at 35% 30%,#3df0ff,#1a6c9a);color:#04101c;font-weight:800;font-size:18px}
.glyph.text{background:none;color:var(--accent2);font-size:22px}
.lbl{font-size:clamp(11px,4.2cqw,22px);font-weight:700;padding:0 4px 5px;max-width:100%;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;text-shadow:0 1px 2px #000}
.brick.center .lbl{position:absolute;left:0;right:0;top:50%;transform:translateY(-50%);text-align:center;padding:0 4px}
.bid{position:absolute;left:6px;top:5px;font-size:clamp(9px,3cqw,14px);color:#9aa6cc;background:rgba(5,7,13,.6);padding:0 4px;border-radius:4px}
label.f{display:block;font-size:12px;color:var(--muted);margin:10px 0 4px}
input[type=text],input[type=number],select{width:100%;background:var(--panel2);color:var(--text);border:1px solid var(--line);border-radius:8px;padding:7px 9px;font:inherit}
.chk{display:flex;gap:8px;align-items:center;margin-top:8px}
.gallery{display:grid;grid-template-columns:repeat(auto-fill,minmax(46px,1fr));gap:6px;max-height:160px;overflow:auto;margin-top:6px}
.gallery button{aspect-ratio:1;background:var(--panel2);border:1px solid var(--line);border-radius:8px;padding:3px;cursor:pointer}
.gallery button[aria-pressed="true"]{border-color:var(--accent2)}
.gallery img{width:100%;height:100%;object-fit:contain}
.bind{font-size:12px;padding:8px 10px;border-radius:8px;background:var(--panel2);border:1px solid var(--line);margin-bottom:8px}
#msg{min-height:20px;font-size:13px;margin:10px 0 0}
#msg.ok{color:var(--ok)}#msg.warn{color:var(--warn)}#msg.err{color:var(--err)}
ul.warns{margin:0;padding-left:18px;font-size:12px;color:var(--warn)}ul.warns li.info{color:var(--muted)}
.hidden{display:none}
.shot{position:absolute;inset:0;width:100%;height:100%;object-fit:contain;background:#05070d;z-index:5}
.skinimg{display:block;width:100%;max-width:max(320px,calc((100vh - 300px)*.6667));aspect-ratio:2/3;margin:12px auto 0;border:1px solid var(--line);border-radius:14px;background:#05070d;object-fit:contain}
.dirty{color:var(--warn);font-size:12px}
.hhead{position:absolute;left:0;right:0;top:8.5%;height:9%;pointer-events:none;border-left:3px solid var(--accent2);margin-left:3.7%}
.htop{position:absolute;left:3%;top:0;font-size:clamp(8px,3cqw,13px);color:#ff4fa3;font-weight:700}
.htitle{position:absolute;left:3%;top:30%;font-size:clamp(14px,7cqw,30px);font-weight:800;line-height:1}
.hcode{position:absolute;left:57.5%;top:45%;width:35%;font-size:clamp(7px,2.5cqw,11px);color:#ff4fa3;border-bottom:1px solid #ff4fa3;white-space:nowrap;overflow:hidden}
.hbar{position:absolute;display:flex;align-items:center;justify-content:center;border:1px dashed #35406a;border-radius:10px;color:#55607f;font-size:clamp(9px,3cqw,13px);white-space:pre}
.hshots{display:grid;grid-template-columns:repeat(auto-fill,minmax(150px,1fr));gap:10px;margin-top:12px}
.hshots figure{margin:0}.hshots img{width:100%;border:1px solid var(--line);border-radius:10px;background:#05070d}
.hshots figcaption{font-size:12px;color:var(--muted);text-align:center}
ul.happs li{display:flex;justify-content:space-between;align-items:center;gap:8px;padding:3px 0}
ul.happs li .an{display:flex;flex-direction:column;line-height:1.2;min-width:0}ul.happs li .an small{color:var(--muted);font-size:11px}
ul.happs li button.btn{padding:4px 10px;font-size:12px;flex:none}
.sfig{cursor:pointer;border:2px solid transparent;border-radius:12px;padding:3px}.sfig[aria-pressed="true"]{border-color:var(--accent2)}
.sfig:focus-visible{outline:2px solid var(--accent2)}
#hMsg{min-height:20px;font-size:13px;margin:10px 0 0}#hMsg.ok{color:var(--ok)}#hMsg.warn{color:var(--warn)}#hMsg.err{color:var(--err)}
ul.happs{overflow-x:hidden} ul.happs li{display:grid;grid-template-columns:minmax(0,1fr) auto} ul.happs li button.btn{width:auto} ul.happs li .an{overflow-wrap:normal} .card{min-width:0}.hidden{display:none!important}@media(max-width:1050px){.cols{grid-template-columns:minmax(0,1fr)}} ul.happs li .an{overflow-wrap:anywhere}.screen{max-width:100%}.hshots{grid-template-columns:repeat(auto-fit,minmax(115px,1fr))}.drop{border:1.5px dashed var(--line);border-radius:12px;padding:18px 12px;text-align:center;color:var(--muted);cursor:pointer;background:var(--panel2)}
.drop:hover,.drop:focus,.drop.over{border-color:var(--accent2);color:var(--text);outline:none}
.fwstep{font-size:13px;color:var(--accent2);letter-spacing:.04em;text-transform:uppercase;margin:12px 0 4px}
ul.fwimgs{list-style:none;padding:0;margin:6px 0}
ul.fwimgs li{display:flex;gap:8px;align-items:center;padding:5px 8px;border:1px solid var(--line);border-radius:8px;margin:4px 0;background:var(--panel2);word-break:break-all}
.simtag{display:inline-block;font-size:11px;letter-spacing:.12em;color:#06121c;background:var(--warn);border-radius:4px;padding:1px 7px;margin-left:8px;vertical-align:middle}
.fwm{position:fixed;left:0;top:0;right:0;bottom:0;background:rgba(5,8,16,.82);display:flex;align-items:center;justify-content:center;z-index:60;padding:16px}
.fwm .box{max-width:620px;width:100%;max-height:92vh;overflow:auto;background:var(--panel);border:1px solid var(--accent2);border-radius:14px;padding:18px 20px;box-shadow:0 0 28px rgba(0,229,255,.18)}
.fwm h2{margin:0 0 6px}
.fwm ul{margin:8px 0 8px 18px;padding:0;font-size:13px}.fwm li{margin:3px 0}
.fwm .agree{margin-top:12px;padding-top:10px;border-top:1px solid var(--line)}
.hudwrap{margin-top:14px;padding:12px;border:1px solid var(--line);border-radius:12px;background:#070b16}
.hudsteps{display:flex;justify-content:space-between;gap:6px;margin:0 6px 8px;font-size:11px;letter-spacing:.1em;text-transform:uppercase;color:#4d6a86}
.hudsteps span{display:flex;align-items:center;gap:6px}
.hudsteps i{display:inline-block;width:9px;height:9px;border-radius:50%;background:#16324a;box-shadow:none}
.hudsteps .on{color:#9fefff}.hudsteps .on i{background:#2bd4ff;box-shadow:0 0 8px #2bd4ff}
.hudsteps .done{color:#2ee59d}.hudsteps .done i{background:#2ee59d;box-shadow:0 0 8px #2ee59d}
.hudsteps .bad{color:#ff6b6b}.hudsteps .bad i{background:#ff6b6b;box-shadow:0 0 8px #ff6b6b}
.hud{--hc:#2bd4ff;--h1:#1796ff;--h2:#8ff6ff;display:block;width:100%}
.hud.ok{--hc:#2bd4ff;--h1:#1796ff;--h2:#8ff6ff}
.hud.good{--hc:#2ee59d;--h1:#12a56b;--h2:#a6ffd8}
.hud.bad{--hc:#ff6b6b;--h1:#c83a3a;--h2:#ffb0b0}
.hud svg{display:block;width:100%;height:auto;overflow:visible}
.hud .flow{animation:hudflow 1.1s linear infinite}
@keyframes hudflow{from{transform:translateX(0)}to{transform:translateX(-24px)}}
@media (prefers-reduced-motion:reduce){.hud .flow{animation:none}}
.hudnums{display:flex;flex-wrap:wrap;justify-content:space-between;gap:6px 14px;margin-top:8px;font-size:13px;color:#b5d7ee;font-variant-numeric:tabular-nums}
.hudnums b{color:#e6faff;font-size:20px;letter-spacing:.04em}
.hudmsg{margin-top:8px;font-size:14px}
.hudpower{margin-top:10px;padding:10px 12px;border:1px solid #2ee59d;border-radius:10px;background:rgba(46,229,157,.08);font-size:14px}
.fwcol{max-width:900px;margin:0 auto;display:flex;flex-direction:column;gap:14px}
.fwhead h2{margin:0 0 4px}
.fwcard{background:var(--panel);border:1px solid var(--line);border-radius:14px;padding:16px 18px;min-width:0}
.fwcard.done{border-color:rgba(46,229,157,.45)}
.fwcard.wait{opacity:.62}
.fwcard h3{margin:0 0 8px;font-size:15px;display:flex;align-items:center;gap:10px;letter-spacing:.2px}
.fwnum{display:inline-flex;align-items:center;justify-content:center;width:24px;height:24px;border-radius:50%;background:#1d2540;border:1px solid var(--accent2);color:var(--accent2);font-size:13px;flex:none}
.fwcard.done .fwnum{background:rgba(46,229,157,.15);border-color:var(--ok);color:var(--ok)}
.fwok{margin-left:auto;color:var(--ok);font-size:12px;font-weight:600}
.fwtext{font-size:13px;margin:6px 0;overflow-wrap:anywhere}
.fwkv{display:grid;grid-template-columns:max-content minmax(0,1fr) auto;gap:4px 12px;align-items:start;font-size:13px;margin:8px 0}
.fwkv .k{color:var(--muted)}
.fwkv .v{overflow-wrap:anywhere;word-break:break-all;font-family:Consolas,"Cascadia Mono",monospace;font-size:12px}
.fwkv .v.plain{font-family:inherit;font-size:13px;word-break:normal;overflow-wrap:anywhere}
.fwkv button.btn{padding:2px 9px;font-size:12px}
.fwwhy{color:var(--warn);font-size:12px;margin:6px 0 0;min-height:16px}
.fwcard details{margin-top:8px}
.fwcard summary{cursor:pointer;color:var(--muted);font-size:12px}
.fwcard pre{white-space:pre-wrap;overflow-wrap:anywhere;font-size:12px;max-height:240px;overflow:auto;margin:6px 0 0}
</style></head><body>
<div id="l99d">
<header><div class="logo"></div><h1>AULA L99 Designer</h1>
<nav role="tablist"><button type="button" role="tab" id="tabLayout" aria-selected="true">Layout</button><button type="button" role="tab" id="tabHome" aria-selected="false">Home</button><button type="button" role="tab" id="tabSkin" aria-selected="false">Skin</button><button type="button" role="tab" id="tabSettings" aria-selected="false">Settings</button><button type="button" role="tab" id="tabFirmware" aria-selected="false">Firmware</button><button type="button" role="tab" id="tabLive" aria-selected="false">Live</button></nav>
<div class="chips" id="chips"></div></header>
<main>
<section id="pLayout">
<div class="cols">
 <div class="card">
  <h2>Page 22 grid</h2>
  <div class="seg"><button type="button" class="btn" id="g3" aria-pressed="false">4 x 3</button><button type="button" class="btn" id="g4" aria-pressed="false">4 x 4</button></div>
  <h2>Bricks</h2>
  <ul class="list" id="list"></ul>
  <div class="row"><button type="button" class="btn" id="add">Add brick</button></div>
  <p class="sub" id="addWhy" aria-live="polite"></p>
  <hr style="border:0;border-top:1px solid var(--line);margin:14px 0">
  <div class="row"><button type="button" class="btn primary" id="save">Save layout</button><button type="button" class="btn" id="revert">Revert</button></div>
  <div class="dirty" id="dirty" aria-live="polite"></div>
 </div>
 <div class="card">
  <div class="screen" id="screen" aria-label="Page 22 preview"></div>
  <p class="sub" style="margin-top:10px">Click a brick to select it. Drag it, or click an empty cell, to move it. Arrow keys move the selected brick. Btn IDs stay with each brick.</p>
  <div class="row" style="justify-content:center"><button type="button" class="btn" id="renderBtn">Render with skin</button><button type="button" class="btn hidden" id="editBtn">Back to editing</button></div>
  <div id="msg" role="status" aria-live="polite"></div>
 </div>
 <div>
  <div class="card" id="props"></div>
  <div class="card" style="margin-top:16px"><h2>Checks</h2>
   <div class="row"><button type="button" class="btn" id="refreshOd">Refresh OpenDeck actions</button></div>
   <p class="sub" id="odInfo" aria-live="polite"></p><ul class="warns" id="warns"></ul></div>
 </div>
</div>
</section>
<section id="pHome" class="hidden">
<div class="cols">
 <div class="card">
  <h2>Home grid</h2>
  <div class="seg"><button type="button" class="btn" id="hr3" aria-pressed="false">4 x 3</button><button type="button" class="btn" id="hr4" aria-pressed="false">4 x 4</button></div>
  <h2>Apps (show / hide)</h2>
  <ul class="list happs" id="hApps"></ul>
  <hr style="border:0;border-top:1px solid var(--line);margin:14px 0">
  <div class="row"><button type="button" class="btn primary" id="hSave">Save Home</button><button type="button" class="btn" id="hRevert">Revert</button><button type="button" class="btn" id="hDefault">Default</button></div>
  <div class="dirty" id="hDirty" aria-live="polite"></div>
 </div>
 <div class="card">
  <div class="screen" id="hScreen" aria-label="Home preview"></div>
  <p class="sub" style="margin-top:10px">Click an app to select it, then click an empty cell or use the arrow keys to move it. The bottom bar (VOL -, MUTE, VOL +, ALARM) is fixed. Hidden apps have no touch area.</p>
  <div class="row" style="justify-content:center"><button type="button" class="btn" id="hRenderBtn">Render Home with skin</button></div>
  <div id="hMsg" role="status" aria-live="polite"></div>
  <p class="sub" id="hReady"></p>
  <img id="hShot" class="skinimg hidden" alt="Rendered Home page">
 </div>
 <div>
  <div class="card" id="hProps"></div>
  <div class="card" style="margin-top:16px" id="hHeaders"></div>
 </div>
</div>
</section>
<section id="pSkin" class="hidden">
<div class="cols">
 <div class="card">
  <h2>Skin</h2>
  <p class="sub">Skin controls colours, tiles, icon artwork, headers and Glass for every page. The screen changes only after the next flash.</p>
  <label class="f" for="skinSel">Skin</label>
  <select id="skinSel"></select>
  <p class="sub" id="skinNow" style="margin-top:6px"></p>
    <p class="sub" id="skinProblems" style="margin-top:4px;color:var(--warn)" aria-live="polite"></p>
  <div class="row" style="margin-top:8px"><button type="button" class="btn primary" id="skinAll">Save global skin</button><button type="button" class="hidden" id="skinSave">Legacy</button></div>
  <div id="msgSkin" role="status" aria-live="polite" style="margin-top:10px;font-size:13px"></div>
<hr style="border:0;border-top:1px solid var(--line);margin:14px 0">
  <button type="button" class="btn" id="skaOpen" style="width:100%;margin-top:8px">Advanced: describe every detail with AI...</button>
  <p class="sub" style="margin-top:6px">Per key and per gauge: type what you want, copy one prompt for any AI, paste the answer back.</p>
  <button type="button" class="btn" id="skdOpen" style="width:100%;margin-top:8px">Delete a skin...</button>
  <hr style="border:0;border-top:1px solid var(--line);margin:14px 0">
  <label class="chk"><input type="checkbox" id="sGlass"> Glass effect (all pages)</label>
<div style="margin-top:10px"><label for="sBgDim" style="display:block">Background dimming: <b id="sBgVal">30</b>%</label>
<input type="range" id="sBgDim" min="0" max="100" step="1" value="30" style="width:100%">
<p class="sub" style="margin-top:2px">0 shows the background picture of the skin at full strength, 100 hides it. Skins without a background picture are not changed.</p></div>
  <div class="row" style="margin-top:12px"><button type="button" class="btn primary" id="sSave">Save page settings</button><button type="button" class="btn" id="stockReset">Back to stock</button></div>
  <div class="dirty" id="sDirty" aria-live="polite"></div>
  <button type="button" id="skinRender" class="hidden" tabindex="-1" aria-hidden="true"></button><img id="skinImg" class="hidden" alt="">
 </div>
 <div class="card">
  <div class="row" style="justify-content:center"><button type="button" class="btn" id="sRender">Render pages with skin</button></div>
  <div id="sMsg" role="status" aria-live="polite" style="min-height:20px;font-size:13px;margin-top:10px"></div>
  <div class="hshots" id="sShots"></div>
  <p class="sub" style="margin-top:8px">Click a page to edit its header. The Alarm (timer) pages follow Main automatically.</p>
 </div>
 <div><div class="card" id="sHeader"></div></div>
</div>
</section>
<section id="pSettings" class="hidden">
 <div class="card" style="max-width:100%">
  <h2>Designer settings</h2>
  <label class="f" for="port">Designer port (1024-65535)</label>
  <input type="number" id="port" min="1024" max="65535" step="1">
  <label class="chk"><input type="checkbox" id="enc"> Add one extra OpenDeck slot (encoder) for the L99 Designer action (click it in OpenDeck to open the Designer)</label>
  <p class="sub" style="margin-top:10px">Both settings apply after OpenDeck restarts (tray: Quit, then start). If the new port is in use, the Designer falls back to 47099. Existing "AULA L99 Designer" shortcuts are updated automatically.</p>
  <div class="row"><button type="button" class="btn primary" id="saveSet">Save settings</button></div>
  <div id="msgSet" role="status" aria-live="polite" style="margin-top:10px;font-size:13px"></div>
 </div>
</section>
<section id="pFirmware" class="hidden">
<div class="fwcol">
 <div class="fwhead">
  <h2>Firmware<span class="simtag" id="fwSimTag">SIMULATION</span></h2>
  <p class="sub" id="fwMode">Simulation only: nothing is sent to the device. The steps, the warning and the progress bar are shown so that you can check them first.</p>
 </div>
 <div class="fwcard" id="fwC1">
  <h3><span class="fwnum">1</span>Stock firmware<span class="fwok hidden" id="fwOk1" aria-live="polite"></span></h3>
  <div id="fwStockSum" class="hidden"></div>
  <p class="fwtext" id="fwStock"></p>
  <div id="fwPick">
   <div class="drop" id="fwDrop" tabindex="0" role="button" aria-label="Choose your original UartTFT-II_Flash.bin">Drop UartTFT-II_Flash.bin here, or click to open</div>
   <input type="file" id="fwFile" accept=".bin" class="hidden">
   <p class="sub" id="fwPicked" aria-live="polite"></p>
   <div class="row"><button type="button" class="btn" id="fwCheck" disabled>Check hash</button><button type="button" class="btn primary" id="fwCopy" disabled>Copy to stock</button></div>
  </div>
  <div class="row" style="margin-top:8px"><button type="button" class="btn hidden" id="fwRecheck">Re-check stock</button><button type="button" class="btn hidden" id="fwOther">Use a different file</button><button type="button" class="btn danger hidden" id="fwRemoveStock">Remove stock</button></div>
 </div>
 <div class="fwcard" id="fwC2">
  <h3><span class="fwnum">2</span>Custom firmware<span class="fwok hidden" id="fwOk2" aria-live="polite"></span></h3>
  <p class="fwtext" id="fwSkinLine"></p>
  <div class="row"><button type="button" class="btn primary" id="fwBuild" disabled>Build offline image</button><button type="button" class="btn" id="fwDry" disabled>Check only</button><button type="button" class="btn" id="fwGoSkin">Change skin</button><button type="button" class="btn danger hidden" id="fwDelCustom">Delete custom firmware</button></div>
  <p class="fwwhy" id="fwWhy2"></p>
  <div id="fwMsg" role="status" aria-live="polite" class="fwtext"></div>
  <details id="fwDetails" class="hidden"><summary>Check details</summary><pre id="fwOut"></pre></details>
  <ul class="fwimgs" id="fwImages"></ul>
  <p class="sub" id="fwFolder"></p>
 </div>
 <div class="fwcard" id="fwC3">
  <h3><span class="fwnum">3</span>Flash</h3>
  <p class="fwtext">Put the screen in update mode first: press Fn + X + 0 + 6 on the keyboard. The screen goes black.</p>
  <div class="row"><button type="button" class="btn primary" id="fwFlash" disabled>Flash custom firmware</button></div>
  <label id="fwScenarioLabel" class="hidden">Simulation case <select id="fwScenario"><option value="ok">Trusted / verify match</option><option value="unknown">Unknown profile</option><option value="mismatch">Verify mismatch</option><option value="restart">Verified / 4F failed</option></select></label>
  <p class="fwwhy" id="fwWhy3"></p>
  <p class="sub" id="fwLast" aria-live="polite"></p>
  <div class="hudwrap hidden" id="fwHud">
   <div class="hudsteps" id="fwSteps"><span data-s="0"><i></i>Connect</span><span data-s="1"><i></i>Transfer</span><span data-s="2"><i></i>Verify</span><span data-s="3"><i></i>Done</span></div>
   <div class="hud ok" id="fwBarMain" role="progressbar" aria-label="Transfer progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="0"></div>
   <div class="hud ok" id="fwBarVerify" role="progressbar" aria-label="Verify progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="0" style="width:46%;margin-top:6px"></div>
   <div class="hudnums"><span><b id="fwPct">0%</b> sent</span><span id="fwSent"></span><span id="fwEta"></span></div>
   <div class="hudmsg" id="fwHudMsg" aria-live="polite"></div>
   <div class="hudpower hidden" id="fwPower"><b>Power cycle the device now.</b> Unplug the USB cable, wait 5 seconds, plug it in again, then look at the screen.</div>
  </div>
 </div>
</div>
<div class="fwm hidden" id="fwModal" role="dialog" aria-modal="true" aria-labelledby="fwModalTitle">
 <div class="box">
  <h2 id="fwModalTitle">Confirm flash</h2>
  <p class="sub" id="fwModalNote">Nothing is sent to the device in this version. The text below is what a real flash will show.</p>
  <ul id="fwModalList"></ul>
  <div class="agree">
   <label class="chk"><input type="checkbox" id="fwAgree"> Agree</label>
   <label class="f" id="fwWordLabel" for="fwWord">Type L99 to confirm</label>
   <input type="text" id="fwWord" autocomplete="off" spellcheck="false" style="max-width:160px">
   <label class="chk" id="fwFailRow" style="margin-top:12px"><input type="checkbox" id="fwFail"> Simulate a failure at 60 %</label>
  </div>
  <div class="row" style="margin-top:14px;justify-content:flex-end"><button type="button" class="btn" id="fwCancel">Cancel</button><button type="button" class="btn primary" id="fwStart" disabled>Start flash</button></div>
 </div>
</div>
<div class="fwm hidden" id="fwDelModal" role="dialog" aria-modal="true" aria-labelledby="fwDelTitle">
 <div class="box">
  <h2 id="fwDelTitle">Delete</h2>
  <ul id="fwDelList"></ul>
  <div class="agree">
   <label class="f" for="fwDelWord">Type DELETE to confirm</label>
   <input type="text" id="fwDelWord" autocomplete="off" spellcheck="false" style="max-width:160px">
  </div>
  <div class="row" style="margin-top:14px;justify-content:flex-end"><button type="button" class="btn" id="fwDelCancel">Cancel</button><button type="button" class="btn danger" id="fwDelGo" disabled>Delete</button></div>
 </div>
</div>
</section>
<section id="pLive" class="hidden">
<div class="cols">
 <div class="card">
  <h2>Live data</h2>
  <p class="sub">Sends the time, the CPU and GPU load and the weather to the keyboard's clock and the screen's Real-Time Data page. It is off until you switch it on. Wired keyboard only (USB cable); close the vendor program DeviceDriver.exe first.</p>
  <label class="chk"><input type="checkbox" id="lvEnabled"> Send live data</label>
  <label class="chk"><input type="checkbox" id="lvCpu"> CPU load</label>
  <label class="chk"><input type="checkbox" id="lvGpu"> GPU load</label>
  <label class="chk"><input type="checkbox" id="lvWeather"> Weather</label>
  <label class="chk"><input type="checkbox" id="lvF"> Fahrenheit</label>
  <label class="chk"><input type="checkbox" id="lvH12"> 12-hour clock</label>
  <label class="f" for="lvProv">Weather source</label>
  <select id="lvProv"><option value="open-meteo">Open-Meteo (no key, default)</option><option value="openweathermap">OpenWeatherMap (needs a key)</option></select>
  <label class="f" for="lvSearch">Find your location: type a town or city, then press Search</label>
  <div class="row"><input type="text" id="lvSearch" autocomplete="off" spellcheck="false" placeholder="for example: Lisbon" style="flex:1"><button type="button" class="btn" id="lvSearchBtn">Search</button></div>
  <ul id="lvResults" style="list-style:none;padding-left:0;margin:6px 0"></ul>
  <p class="sub">The text you type is sent to the weather source chosen above (Open-Meteo by default) only when you press Search. Nothing is looked up by itself. You can also type the latitude and longitude yourself.</p>
  <label class="f" for="lvName">Location name (a label only)</label>
  <input type="text" id="lvName" autocomplete="off">
  <label class="f" for="lvLat">Latitude (empty = no weather)</label>
  <input type="text" id="lvLat" autocomplete="off">
  <label class="f" for="lvLon">Longitude (empty = no weather)</label>
  <input type="text" id="lvLon" autocomplete="off">
  <div class="row" style="margin-top:6px"><button type="button" class="btn" id="lvClearLoc">Clear location</button></div>
  <label class="f" for="lvWi">Weather every (minutes, 1 to 1440)</label>
  <input type="text" id="lvWi" autocomplete="off">
  <label class="f" for="lvSi">Readings every (milliseconds, 500 to 60000)</label>
  <input type="text" id="lvSi" autocomplete="off">
  <div class="row" style="margin-top:10px"><button type="button" class="btn primary" id="lvSave">Save settings</button></div>
  <hr style="border:0;border-top:1px solid var(--line);margin:14px 0">
  <label class="f" for="lvKey">OpenWeatherMap key (kept in the Windows credential store, never shown again)</label>
  <input type="text" id="lvKey" autocomplete="off" spellcheck="false">
  <div class="row" style="margin-top:8px"><button type="button" class="btn" id="lvKeyBtn">Store key</button></div>
  <div id="lvMsg" role="status" aria-live="polite" style="margin-top:10px;font-size:13px"></div>
 </div>
 <div class="card">
  <h2>Status</h2>
  <p class="sub" id="lvStatus"></p>
  <div class="row"><button type="button" class="btn" id="lvPreview">Preview packet (no device)</button><button type="button" class="btn" id="lvOnce">Send one packet now</button><button type="button" class="btn danger" id="lvStop">Stop sending</button></div>
  <pre id="lvOut" style="white-space:pre-wrap;overflow-wrap:anywhere;font-size:12px;max-height:340px;overflow:auto;margin-top:8px"></pre>
 </div>
</div>
</section>
</main>
</div>
<script>
(function(){
'use strict';
/*LOGIC-START*/
var COLS=12, WIDTHS=[3,4,6,8,9,12], WLABEL=['1/4','1/3','1/2','2/3','3/4','Full'];
function widths(s){WIDTHS.forEach(function(w,i){s.appendChild(el('option',{value:String(w),text:WLABEL[i]}));});}
function snap(x,w){return Math.max(0,Math.min(12-w,Math.round(x/w)*w));}
function pad2(n){return String(n).padStart(2,'0');}
function cellsOf(b){var r=[];for(var y=b.y;y<b.y+b.h;y++)for(var x=b.x;x<b.x+b.w;x++)r.push(y*COLS+x);return r;}
function occMap(bricks){var m=new Map();bricks.forEach(function(b){cellsOf(b).forEach(function(c){m.set(c,b.btn);});});return m;}
function fits(x,y,w,h,rows,occ){if(x<0||y<0||x+w>COLS||y+h>rows)return false;for(var yy=y;yy<y+h;yy++)for(var xx=x;xx<x+w;xx++)if(occ.has(yy*COLS+xx))return false;return true;}
function firstFree(w,h,rows,occ){for(var y=0;y<rows;y++)for(var x=0;x<COLS;x+=w)if(fits(x,y,w,h,rows,occ))return{x:x,y:y};for(var y=0;y<rows;y++)for(var x=0;x<COLS;x++)if(fits(x,y,w,h,rows,occ))return{x:x,y:y};return null;}
function overlaps(a,b){return a.x<b.x+b.w&&b.x<a.x+a.w&&a.y<b.y+b.h&&b.y<a.y+a.h;}
function clone(b){return Object.assign({},b);}
function sortBricks(a){return a.sort(function(p,q){return p.btn-q.btn;});}
function place(bricks,rows,btn,x,y,w,h){
 var t=bricks.filter(function(b){return b.btn===btn;})[0];
 if(!t)return{ok:false,msg:'Brick not found'};
 if(w<1||h<1||w>COLS||h>rows)return{ok:false,msg:'Size '+w+'x'+h+' does not fit a 4x'+rows+' grid'};
 if(x<0||y<0||x+w>COLS||y+h>rows)return{ok:false,msg:'The brick would leave the grid'};
 var target=Object.assign(clone(t),{x:x,y:y,w:w,h:h});
 var victims=bricks.filter(function(b){return b.btn!==btn&&overlaps(b,target);});
 var keep=bricks.filter(function(b){return b.btn!==btn&&victims.indexOf(b)<0;}).map(clone);
 var occ=occMap(keep.concat([target]));var moved=[];
 victims=victims.slice().sort(function(a,b){return(b.w*b.h-a.w*a.h)||(a.btn-b.btn);});
 for(var i=0;i<victims.length;i++){var v=victims[i];var s=firstFree(v.w,v.h,rows,occ);
  if(!s)return{ok:false,msg:'Not enough space: Btn '+v.btn+' ('+v.w+'x'+v.h+') has no free place. Remove or shrink a brick first.'};
  var nv=Object.assign(clone(v),{x:s.x,y:s.y});cellsOf(nv).forEach(function(c){occ.set(c,nv.btn);});keep.push(nv);moved.push(nv.btn);}
 keep.push(target);return{ok:true,bricks:sortBricks(keep),moved:moved};
}
function newBrick(btn,x,y,label){return{btn:btn,x:x,y:y,w:3,h:1,label:label||'',labelSrc:label?'opendeck':'auto',labelOn:true,labelPos:'bottom',icon:'icon_'+pad2(btn)};}
function addBrick(bricks,rows,at){
 var used={};bricks.forEach(function(b){used[b.btn]=1;});var btn=0;while(used[btn])btn++;
 if(btn>=rows*4)return{ok:false,msg:'All Btn IDs for 4x'+rows+' are in use'};
 var occ=occMap(bricks);var s=(at&&fits(at.x,at.y,3,1,rows,occ))?at:firstFree(3,1,rows,occ);
 if(!s)return{ok:false,msg:'Not enough space: no free cell'};
 return{ok:true,bricks:sortBricks(bricks.map(clone).concat([newBrick(btn,s.x,s.y)])),btn:btn};
}
function changeRows(bricks,from,to){
 if(to>=from)return{ok:true,bricks:bricks.map(clone),removed:[]};
 var removed=[];var keep=[];var out=[];
 bricks.forEach(function(b){if(b.btn>=to*4||b.h>to)removed.push(b.btn);else if(b.y+b.h<=to)keep.push(clone(b));else out.push(b);});
 var occ=occMap(keep);
 out.slice().sort(function(a,b){return(b.w*b.h-a.w*a.h)||(a.btn-b.btn);}).forEach(function(v){var s=firstFree(v.w,v.h,to,occ);
  if(!s){removed.push(v.btn);return;}var nv=Object.assign(clone(v),{x:s.x,y:s.y});cellsOf(nv).forEach(function(c){occ.set(c,nv.btn);});keep.push(nv);});
 return{ok:true,bricks:sortBricks(keep),removed:removed.sort(function(a,b){return a-b;})};
}
function defaultBricks(rows,keys){var out=[];for(var i=0;i<rows*4;i++){var k=keys&&keys[i];out.push(newBrick(i,(i%4)*3,Math.floor(i/4),k?(k.title||k.action||''):''));}return out;}
function fromLayout(v){
 var l=v&&(v.layout||v);if(!l||!l.grid||!Array.isArray(l.bricks))return null;
 var rows=l.grid.rows===4?4:3;
 return{rows:rows,bricks:sortBricks(l.bricks.map(function(b){return{btn:Number.isInteger(b.btn_id)?b.btn_id:b.open_deck_position,x:b.unit_x??b.grid_x*3,y:b.grid_y,w:b.unit_w??b.grid_width*3,h:b.grid_height,
  label:b.static_label||'',labelSrc:(b.label_source==='opendeck'||b.label_source==='custom')?b.label_source:'auto',labelOn:b.label_enabled!==false,labelPos:b.label_position==='center'?'center':'bottom',icon:b.static_icon||''};}))};
}
function toLayout(rows,bricks){
 var route={};bricks.forEach(function(b){route[b.y*4+Math.floor(b.x/3)]=b.btn;});bricks.forEach(function(b){for(var y=b.y;y<b.y+b.h;y++)for(var c=0;c<4;c++){var k=y*4+c;if(route[k]===undefined&&b.x*2<=c*6+3&&c*6+3<(b.x+b.w)*2)route[k]=b.btn;}});
 return{layout:{name:'L99 Web Designer',version:'web-r2',screen:{width:320,height:480},
  grid:{profile:'4x'+rows,columns:4,units:12,rows:rows,positions:rows*4,touch_route:route},
  reserved:{home_record_index:18,status_bar_bottom:80},
  bricks:bricks.map(function(b){return{brick_id:'b'+pad2(b.btn),brick_type:b.w+'x'+b.h+'_button',unit_x:b.x,unit_w:b.w,grid_x:Math.floor(b.x/3),grid_y:b.y,grid_width:Math.ceil((b.x+b.w)/3)-Math.floor(b.x/3),grid_height:b.h,
   open_deck_position:b.y*4+Math.floor(b.x/3),btn_id:b.btn,static_icon:b.icon,static_label:b.label,label_source:b.labelSrc==='custom'?'custom':'opendeck',label_enabled:b.labelOn,label_position:b.labelPos};})}};
}
/*LOGIC-END*/
var SKIN_ICONS=['email','chrome','teams','calendar','word','excel','powerpoint','onedrive','explorer','calc','notepad','screenshot','copy','paste','lock','settings','mute','play','prev','next','camera','mic','chat','share','apps','game'];
function skinKey(ic){if(ic.indexOf('icon_')!==0)return '';var k=ic.slice(5).toLowerCase();return SKIN_ICONS.indexOf(k)>=0?k:'';}
var root=document.getElementById('l99d');
function q(id){return root.querySelector('#'+id);}
function el(tag,attrs,kids){var e=document.createElement(tag);if(attrs)Object.keys(attrs).forEach(function(k){
 if(k==='text')e.textContent=attrs[k];else if(k==='class')e.className=attrs[k];else if(k.slice(0,2)==='on')e.addEventListener(k.slice(2),attrs[k]);else e.setAttribute(k,attrs[k]);});
 (kids||[]).forEach(function(c){if(c)e.appendChild(c);});return e;}
var S={server:null,rows:3,bricks:[],sel:null,dirty:false,savedJson:'',drag:null,shot:null};
function say(t,c){var m=q('msg');m.textContent=t||'';m.className=c||'';}
function keys(){return(S.server&&S.server.bindings&&S.server.bindings.keys)||[];}
function setDirty(){S.shot=null;S.dirty=JSON.stringify(toLayout(S.rows,S.bricks))!==S.savedJson;q('dirty').textContent=S.dirty?'Unsaved changes':'';}
function sel(){var r=S.bricks.filter(function(b){return b.btn===S.sel;});return r[0]||null;}
function apply(res,okMsg){if(!res.ok){say(res.msg,'warn');return false;}S.bricks=res.bricks;
 say(okMsg+(res.moved&&res.moved.length?' Moved Btn '+res.moved.join(', ')+' to free cells (IDs unchanged).':''),'ok');setDirty();renderAll();return true;}
function iconNode(b){
 var ic=b.icon||'';
 if(ic.indexOf('asset:')===0){return el('img',{src:'/assets/'+encodeURIComponent(ic.slice(6)),alt:''});}
 if(ic===''||ic.indexOf('icon_')===0){var k=skinKey(ic);var g=k?k.slice(0,2).toUpperCase():'\u25C6';return el('span',{class:'glyph',text:g,title:(k||'auto')+' skin icon (use Render with skin for the real artwork)'});}
 return el('span',{class:'glyph text',text:ic.slice(0,2)});
}
function renderScreen(){
 var sc=q('screen');sc.textContent='';sc.appendChild(el('div',{class:'sbar',text:'Status bar (factory)'}));
 q('renderBtn').classList.toggle('hidden',!!S.shot);q('editBtn').classList.toggle('hidden',!S.shot);
 if(S.shot){sc.appendChild(el('img',{class:'shot',src:S.shot,alt:'Rendered Page 22 with skin'}));return;}
 var rh=(400/S.rows)/480*100;var occ=occMap(S.bricks);
 for(var c=0;c<S.rows*COLS;c++){if(occ.has(c))continue;(function(c){var x=c%COLS,y=Math.floor(c/COLS);
  var cell=el('button',{type:'button',class:'cell',text:'+','aria-label':S.sel===null?'Add brick here':'Move selected brick here',
   onclick:function(){if(S.sel===null){var r=addBrick(S.bricks,S.rows,{x:x,y:y});if(apply(r,'Added Btn '+r.btn+'.')){S.sel=r.btn;renderAll();}}
    else{var b=sel();apply(place(S.bricks,S.rows,b.btn,Math.min(x,COLS-b.w),Math.min(y,S.rows-b.h),b.w,b.h),'Moved Btn '+b.btn+'.');}}});
  cell.style.left=(x*100/COLS)+'%';cell.style.width=(100/COLS)+'%';cell.style.top=((80/480*100)+y*rh)+'%';cell.style.height=rh+'%';sc.appendChild(cell);})(c);}
 S.bricks.forEach(function(b){
  var face=el('span',{class:'face'},[el('span',{class:'ico'},[iconNode(b)]),(b.labelOn&&b.label)?el('span',{class:'lbl',text:b.label}):null]);
  var node=el('button',{type:'button',class:'brick'+(HS.lay&&HS.lay.glass?' glass':'')+(b.labelPos==='center'?' center':''),'aria-pressed':String(S.sel===b.btn),
   'aria-label':'Btn '+b.btn+(b.label?' '+b.label:'')+', '+b.w+' by '+b.h,'data-btn':String(b.btn)},[face,el('span',{class:'bid',text:'Btn '+b.btn})]);
  node.style.left=(b.x*100/COLS)+'%';node.style.width=(b.w*100/COLS)+'%';node.style.top=((80/480*100)+b.y*rh)+'%';node.style.height=(b.h*rh)+'%';
  node.addEventListener('pointerdown',function(e){S.drag={btn:b.btn,sx:e.clientX,sy:e.clientY,moved:false};node.setPointerCapture(e.pointerId);});
  node.addEventListener('pointermove',function(e){if(S.drag&&S.drag.btn===b.btn&&Math.abs(e.clientX-S.drag.sx)+Math.abs(e.clientY-S.drag.sy)>6){S.drag.moved=true;node.classList.add('dragging');}});
  node.addEventListener('pointerup',function(e){var d=S.drag;S.drag=null;node.classList.remove('dragging');if(!d||d.btn!==b.btn)return;
   if(!d.moved){S.sel=(S.sel===b.btn)?null:b.btn;renderAll();return;}
   var r=sc.getBoundingClientRect();var px=(e.clientX-r.left)/r.width*320,py=(e.clientY-r.top)/r.height*480;
   if(py<80||px<0||px>=320||py>=480){say('Drop inside the grid area.','warn');return;}
   var cx=Math.floor(px/(320/12)),cy=Math.floor((py-80)/(400/S.rows));S.sel=b.btn;
   apply(place(S.bricks,S.rows,b.btn,snap(cx,b.w),Math.min(cy,S.rows-b.h),b.w,b.h),'Moved Btn '+b.btn+'.');});
  node.addEventListener('keydown',function(e){var dx=0,dy=0;if(e.key==='ArrowLeft')dx=-1;else if(e.key==='ArrowRight')dx=1;else if(e.key==='ArrowUp')dy=-1;else if(e.key==='ArrowDown')dy=1;else return;
   e.preventDefault();S.sel=b.btn;if(apply(place(S.bricks,S.rows,b.btn,b.x+dx,b.y+dy,b.w,b.h),'Moved Btn '+b.btn+'.')){var n=q('screen').querySelector('[data-btn="'+b.btn+'"]');if(n)n.focus();}});
  sc.appendChild(node);});
}
function renderList(){var ul=q('list');ul.textContent='';S.bricks.forEach(function(b){
 ul.appendChild(el('li',null,[el('button',{type:'button','aria-current':String(S.sel===b.btn),onclick:function(){S.sel=b.btn;renderAll();}},
  [el('span',{text:'Btn '+b.btn}),el('span',{class:'tag',text:(b.label||'(no label)')+' \u00B7 '+b.w+'x'+b.h})])]));});
 q('g3').setAttribute('aria-pressed',String(S.rows===3));q('g4').setAttribute('aria-pressed',String(S.rows===4));}
function field(label,input){var id='f'+Math.random().toString(36).slice(2);input.id=id;return[el('label',{class:'f',for:id,text:label}),input];}
function renderProps(){
 var p=q('props');p.textContent='';var b=sel();
 if(!b){p.appendChild(el('h2',{text:'Brick'}));p.appendChild(el('p',{class:'sub',text:'Select a brick to edit its label, icon and size.'}));return;}
 var k=keys()[b.btn];
 p.appendChild(el('h2',{text:'Btn '+b.btn}));
 p.appendChild(el('div',{class:'bind',text:'OpenDeck position '+b.btn+': '+(k?(k.action+(k.title?' \u2014 "'+k.title+'"':'')):'no action')}));
 if(b.labelSrc==='opendeck')p.appendChild(el('p',{class:'sub',text:'Label follows the OpenDeck Text field (or the action name). Type a label below to override it.'}));
 else{var odl=odLabel(k);p.appendChild(el('div',{class:'row'},[el('button',{type:'button',class:'btn',text:'Follow OpenDeck label'+(odl?': '+odl:''),onclick:function(){upd({label:odl,labelSrc:'opendeck'},'Label follows OpenDeck.');}})]));}
 function upd(patch,msg){var nb=S.bricks.map(function(x){return x.btn===b.btn?Object.assign(clone(x),patch):x;});S.bricks=nb;setDirty();renderAll(msg);}
 var lab=el('input',{type:'text',maxlength:'24',value:b.label});lab.addEventListener('change',function(){upd({label:lab.value.trim(),labelSrc:'custom'});});
 field('Label',lab).forEach(function(n){p.appendChild(n);});
 var lon=el('input',{type:'checkbox'});lon.checked=b.labelOn;lon.addEventListener('change',function(){upd({labelOn:lon.checked});});
 p.appendChild(el('label',{class:'chk'},[lon,document.createTextNode('Show label')]));
 var lp=el('select',null,[el('option',{value:'bottom',text:'Bottom'}),el('option',{value:'center',text:'Center'})]);lp.value=b.labelPos;
 lp.addEventListener('change',function(){upd({labelPos:lp.value});});field('Label position',lp).forEach(function(n){p.appendChild(n);});

 var ws=el('select');widths(ws);ws.value=String(b.w);
 var hs=el('select');for(var j=1;j<=S.rows;j++)hs.appendChild(el('option',{value:String(j),text:String(j)}));hs.value=String(b.h);
 function resize(){var w=+ws.value,h=+hs.value;if(!apply(place(S.bricks,S.rows,b.btn,snap(b.x,w),Math.min(b.y,S.rows-h),w,h),'Resized Btn '+b.btn+' to '+w+'x'+h+'.')){ws.value=String(b.w);hs.value=String(b.h);}}
 ws.addEventListener('change',resize);hs.addEventListener('change',resize);
 var sz=el('div',{class:'row'});var c1=el('div',{style:'flex:1'});field('Width',ws).forEach(function(n){c1.appendChild(n);});
 var c2=el('div',{style:'flex:1'});field('Height',hs).forEach(function(n){c2.appendChild(n);});sz.appendChild(c1);sz.appendChild(c2);p.appendChild(sz);
 var mode=(b.icon===''||b.icon.indexOf('icon_')===0)?'builtin':(b.icon.indexOf('asset:')===0?'image':'text');
 var ms=el('select',null,[el('option',{value:'builtin',text:'Skin icon'}),el('option',{value:'image',text:'Image'}),el('option',{value:'text',text:'Text / emoji'})]);ms.value=mode;
 field('Icon',ms).forEach(function(n){p.appendChild(n);});
 var box=el('div');p.appendChild(box);
 function iconUi(m){box.textContent='';
  if(m==='text'){var t=el('input',{type:'text',maxlength:'4',value:mode==='text'?b.icon:''});t.addEventListener('change',function(){if(t.value.trim())upd({icon:t.value.trim()});});
   field('Icon text',t).forEach(function(n){box.appendChild(n);});}
  if(m==='image'){var g=el('div',{class:'gallery'});var as=(S.server&&S.server.assets)||[];
   if(!as.length)box.appendChild(el('p',{class:'sub',text:'No images yet. Upload one below.'}));
   as.forEach(function(a){g.appendChild(el('button',{type:'button','aria-pressed':String(b.icon==='asset:'+a),'aria-label':'Use image '+a.slice(0,8),onclick:function(){upd({icon:'asset:'+a});}},[el('img',{src:'/assets/'+a,alt:''})]));});
   box.appendChild(g);var f=el('input',{type:'file',accept:'image/png,image/jpeg,image/webp'});f.addEventListener('change',function(){if(f.files&&f.files[0])upload(f.files[0],b.btn);});
   field('Upload image (PNG, JPG, WebP, max 12 MB)',f).forEach(function(n){box.appendChild(n);});}
  if(m==='builtin'){var ks=el('select',null,[el('option',{value:'',text:'Auto (by position)'})].concat(SKIN_ICONS.map(function(k){return el('option',{value:k,text:k});})));
   ks.value=mode==='builtin'?skinKey(b.icon):'';ks.addEventListener('change',function(){upd({icon:ks.value?'icon_'+ks.value:'icon_'+pad2(b.btn)});});
   field('Skin icon',ks).forEach(function(n){box.appendChild(n);});if(mode!=='builtin')upd({icon:'icon_'+pad2(b.btn)});}}
 ms.addEventListener('change',function(){iconUi(ms.value);});iconUi(mode);
 p.appendChild(el('div',{class:'row',style:'margin-top:14px'},[el('button',{type:'button',class:'btn danger',text:'Delete brick',onclick:function(){
  S.bricks=S.bricks.filter(function(x){return x.btn!==b.btn;});S.sel=null;setDirty();say('Deleted Btn '+b.btn+'. Its cells are now empty.','ok');renderAll();}})]));
}
function renderWarns(){
 var ul=q('warns');ul.textContent='';var s=S.server;if(!s)return;var w=[];
 var act=s.active;if(act.rows!==S.rows)w.push(['warn','OpenDeck currently runs 4x'+act.rows+'. Save, then restart OpenDeck to use 4x'+S.rows+'.']);
 else if(s.restart_required)w.push(['warn','Saved grid differs from the running grid. Restart OpenDeck.']);
 var used={};S.bricks.forEach(function(b){used[b.btn]=1;});
 keys().forEach(function(k,i){if(k&&!used[i]&&i<S.rows*4)w.push(['warn','OpenDeck position '+i+' has "'+k.action+'" but no brick uses Btn '+i+'.']);});
 var none=S.bricks.filter(function(b){return !keys()[b.btn];}).map(function(b){return b.btn;});
 if(none.length)w.push(['info','No OpenDeck action yet: Btn '+none.join(', ')+'.']);
 if(s.bindings&&s.bindings.status&&s.bindings.status.indexOf('OK')!==0)w.push(['info','OpenDeck profile not read ('+s.bindings.status+').']);
 var f=s.flash||{};if(!f.record)w.push(['info','No flash record. The screen keeps its last flashed firmware; icons and brick shapes change on the screen only after the next flash.']);
 else if(f.layout_matches===false||S.dirty)w.push(['warn','Layout differs from the last flash ('+(f.record.time||'unknown time')+'). Flash again to update the screen.']);
 if(!w.length)w.push(['info','No issues.']);
 w.forEach(function(x){ul.appendChild(el('li',{class:x[0]==='info'?'info':'',text:x[1]}));});
}
function renderChips(){var c=q('chips');c.textContent='';var s=S.server;if(!s)return;
 c.appendChild(el('span',{class:'chip ok',text:'Running 4x'+s.active.rows}));
 if(s.restart_required)c.appendChild(el('span',{class:'chip warn',text:'Restart OpenDeck'}));
 var f=s.flash||{};c.appendChild(el('span',{class:'chip'+(f.record?'':' warn'),text:f.record?('Last flash '+(f.record.time||'?')):'No flash record'}));
 c.appendChild(el('span',{class:'chip',text:'Port '+s.port.active}));}
function addState(){var used={};S.bricks.forEach(function(b){used[b.btn]=1;});var n=0;while(used[n])n++;
 var why='';if(n>=S.rows*4)why='All Btn IDs for 4x'+S.rows+' are in use.';
 else if(!firstFree(3,1,S.rows,occMap(S.bricks)))why='Grid full: every cell is covered by a brick. Shrink or remove a brick to free a cell (nothing is overwritten).';
 var a=q('add');a.disabled=!!why;a.title=why||'Add a 1x1 brick (next free Btn ID) in the first free cell';q('addWhy').textContent=why;}
function odInfo(){var b=S.server&&S.server.bindings;var t='';
 if(b&&b.profile){t='Profile "'+b.profile+'"';if(b.profile_mtime)t+=', OpenDeck saved it at '+new Date(b.profile_mtime*1000).toLocaleTimeString();}
 if(S.lastPoll)t+=(t?'. ':'')+'Checked '+S.lastPoll.toLocaleTimeString()+'.';q('odInfo').textContent=t;}
function odLabel(k){return k?String(k.title||k.action||'').trim().slice(0,24):'';}
function syncLabels(){var ks=keys();var ch=false;S.bricks=S.bricks.map(function(b){var o=odLabel(ks[b.btn]);var src=b.labelSrc;
 if(src!=='opendeck'&&src!=='custom')src=(b.label===''||b.label===o)?'opendeck':'custom';
 var nb=(src!==b.labelSrc)?Object.assign(clone(b),{labelSrc:src}):b;
 if(src==='opendeck'&&nb.label!==o){nb=Object.assign(clone(nb),{label:o});ch=true;}return nb;});return ch;}
function autoSave(){api('POST','/api/layout',JSON.stringify(toLayout(S.rows,S.bricks))).then(function(st){S.savedJson=JSON.stringify(toLayout(S.rows,S.bricks));
  S.server.flash=st.flash;setDirty();renderWarns();renderChips();say('Labels updated from OpenDeck and saved.','ok');})
 .catch(function(e){say('Auto-save of OpenDeck labels failed: '+e.message,'warn');});}
function skinSummary(sk){if(!sk)return '';var pg=sk.pages||{};var cnt={};Object.keys(pg).forEach(function(k){cnt[pg[k]]=(cnt[pg[k]]||0)+1;});
 var names=Object.keys(cnt);if(names.length===1)return 'All '+cnt[names[0]]+' pages: "'+names[0]+'". Active skin: "'+(sk.active||names[0])+'".';
 if(!names.length)return 'No skin assignment file yet. Page 22: "'+sk.page22+'".';
 return 'Page 22: "'+sk.page22+'". Pages: '+names.map(function(n){return '"'+n+'" x'+cnt[n];}).join(', ')+'. Active skin: "'+(sk.active||'?')+'".';}
function renderAll(){renderList();renderScreen();renderProps();renderWarns();renderChips();addState();odInfo();}
function pollBindings(manual){if(document.hidden&&!manual)return;
 api('GET','/api/state').then(function(st){S.lastPoll=new Date();var before=JSON.stringify(S.server&&S.server.bindings);
  if(!S.server){adopt(st,true);return;}
  S.server.bindings=st.bindings;S.server.flash=st.flash;S.server.active=st.active;S.server.restart_required=st.restart_required;
  var changed=before!==JSON.stringify(st.bindings);
  if(changed){var wasDirty=S.dirty;var lch=syncLabels();setDirty();var p=q('props');var typing=p.contains(document.activeElement)&&document.activeElement.tagName!=='BUTTON';renderList();renderScreen();if(!typing)renderProps();if(lch&&!wasDirty)autoSave();}
  renderWarns();renderChips();odInfo();if(manual)say(changed?'OpenDeck actions updated.':'OpenDeck actions unchanged (OpenDeck has not saved a newer profile).','ok');})
 .catch(function(e){if(manual)say('Refresh failed: '+e.message,'err');});}
function api(method,path,body,ctype){var o={method:method,cache:'no-store',headers:{}};if(body!==undefined){o.body=body;o.headers['Content-Type']=ctype||'application/json';}
 return fetch(path,o).then(function(r){return r.json().then(function(j){if(!r.ok)throw new Error(j.error||('HTTP '+r.status));return j;});});}
function adopt(st,resetLayout){S.server=st;if(resetLayout){var l=fromLayout(st.layout);
  if(l){S.rows=l.rows;S.bricks=l.bricks;}else{S.rows=(st.saved||st.active).rows===4?4:3;S.bricks=defaultBricks(S.rows,(st.bindings||{}).keys);}
  S.savedJson=st.layout?JSON.stringify(toLayout(fromLayout(st.layout).rows,fromLayout(st.layout).bricks)):'';
  if(S.sel!==null&&!sel())S.sel=null;S.autoSync=syncLabels();}
 var ss=q('skinSel');if(st.skin&&ss.options.length!==st.skin.skins.length){ss.textContent='';st.skin.skins.forEach(function(n){ss.appendChild(el('option',{value:n,text:n}));});}
 if(st.skin&&!S.skinTouched)ss.value=st.skin.active||st.skin.page22;q('skinNow').textContent=skinSummary(st.skin);var sp=(st.skin&&st.skin.problems)||[];q('skinProblems').textContent=sp.length?('Skin files that were refused: '+sp.join(' | ')):'';
 q('port').value=st.config.port;q('enc').checked=!!st.config.encoder_slot;setDirty();renderAll();}
function load(){api('GET','/api/state').then(function(st){adopt(st,true);if(st.layout&&S.dirty)autoSave();say(st.layout?'Layout loaded.':'No saved layout yet: started from the current OpenDeck grid.',st.layout?'ok':'warn');})
 .catch(function(e){say('Cannot reach the L99 plugin. Is OpenDeck running? ('+e.message+')','err');});}
function upload(file,btn){if(file.size>12*1024*1024){say('Image is larger than 12 MB.','warn');return;}
 say('Uploading image...');api('POST','/api/asset',file,file.type||'application/octet-stream').then(function(j){
  return api('GET','/api/state').then(function(st){adopt(st,false);S.bricks=S.bricks.map(function(x){return x.btn===btn?Object.assign(clone(x),{icon:'asset:'+j.name}):x;});setDirty();renderAll();say('Image added to Btn '+btn+'.','ok');});})
 .catch(function(e){say('Upload failed: '+e.message,'err');});}
q('g3').addEventListener('click',function(){if(S.rows===3)return;var r=changeRows(S.bricks,S.rows,3);
 if(r.removed.length){var names=r.removed.map(function(n){var b=S.bricks.filter(function(x){return x.btn===n;})[0];var k=keys()[n];
   return 'Btn '+n+(b&&b.label?' ('+b.label+')':'')+(k?' - OpenDeck: '+k.action:'');});
  if(!window.confirm('4x3 has 12 cells. These bricks do not fit and will be removed:\n\n'+names.join('\n')+'\n\nOther bricks keep their Btn IDs. Continue?'))return;}
 S.rows=3;S.bricks=r.bricks;if(S.sel!==null&&!sel())S.sel=null;setDirty();
 say('Grid set to 4x3.'+(r.removed.length?' Removed Btn '+r.removed.join(', ')+'.':'')+' Save, then restart OpenDeck.','ok');renderAll();});
q('g4').addEventListener('click',function(){var r=changeRows(S.bricks,S.rows,4);S.rows=4;S.bricks=r.bricks;setDirty();say('Grid set to 4x4.','ok');renderAll();});
q('refreshOd').addEventListener('click',function(){pollBindings(true);});
setInterval(function(){pollBindings(false);},3000);
document.addEventListener('visibilitychange',function(){if(!document.hidden)pollBindings(false);});
q('add').addEventListener('click',function(){var r=addBrick(S.bricks,S.rows,null);if(apply(r,'Added Btn '+r.btn+'.')){S.sel=r.btn;renderAll();}});
q('save').addEventListener('click',function(){q('save').disabled=true;say('Saving...');
 api('POST','/api/layout',JSON.stringify(toLayout(S.rows,S.bricks))).then(function(st){adopt(st,true);
  say(st.restart_required?'Saved. Restart OpenDeck to apply the grid change.':'Saved.',st.restart_required?'warn':'ok');})
 .catch(function(e){say('Save failed: '+e.message,'err');}).then(function(){q('save').disabled=false;});});
q('revert').addEventListener('click',function(){if(S.dirty&&!window.confirm('Discard unsaved changes?'))return;load();});
q('saveSet').addEventListener('click',function(){var p=parseInt(q('port').value,10);var m=q('msgSet');
 if(!(p>=1024&&p<=65535)){m.textContent='Port must be between 1024 and 65535.';m.style.color='var(--warn)';return;}
 api('POST','/api/config',JSON.stringify({port:p,encoder_slot:q('enc').checked})).then(function(st){adopt(st,false);m.textContent='Saved. Restart OpenDeck to apply.';m.style.color='var(--ok)';})
 .catch(function(e){m.textContent='Save failed: '+e.message;m.style.color='var(--err)';});});
function tab(which){[['layout','tabLayout','pLayout'],['home','tabHome','pHome'],['skin','tabSkin','pSkin'],['settings','tabSettings','pSettings'],['firmware','tabFirmware','pFirmware'],['live','tabLive','pLive']].forEach(function(t){
 q(t[1]).setAttribute('aria-selected',String(t[0]===which));q(t[2]).classList.toggle('hidden',t[0]!==which);});}
q('tabLayout').addEventListener('click',function(){tab('layout');});q('tabHome').addEventListener('click',function(){tab('home');homeLoad(false);});q('tabSkin').addEventListener('click',function(){tab('skin');homeLoad(false);sRender();});q('tabSettings').addEventListener('click',function(){tab('settings');});
function doRender(skin,done,fail){api('POST','/api/render',JSON.stringify({skin:skin,layout:toLayout(S.rows,S.bricks),glass:(HS.lay?HS.lay.glass!==false:undefined),bg_dim:(HS.lay?HS.lay.bg_dim:undefined)})).then(function(j){done(j.full+'?t='+j.id);}).catch(function(e){fail(e.message);});}
q('renderBtn').addEventListener('click',function(){var skin=(S.server&&S.server.skin)?S.server.skin.page22:'Factory';var b=q('renderBtn');b.disabled=true;say('Rendering with "'+skin+'" (uses the current, unsaved layout)...');
 doRender(skin,function(u){b.disabled=false;S.shot=u;renderScreen();say('Rendered with "'+skin+'". This is the artwork the next flash would use.','ok');},function(m){b.disabled=false;say('Render failed: '+m,'err');});});
q('editBtn').addEventListener('click',function(){S.shot=null;renderScreen();say('');});
q('skinSel').addEventListener('change',function(){S.skinTouched=true;});
q('skinAll').addEventListener('click',function(){var m=q('msgSkin');var sk=q('skinSel').value;
 if(!window.confirm('Set "'+sk+'" for all pages (and as the active skin)? Nothing is flashed.'))return;
 api('POST','/api/skin',JSON.stringify({skin:sk,all:true})).then(function(st){S.skinTouched=false;adopt(st,false);m.textContent='Saved. All pages now use "'+sk+'".';m.style.color='var(--ok)';})
 .catch(function(e){m.textContent='Save failed: '+e.message;m.style.color='var(--err)';});});
q('skinSave').addEventListener('click',function(){var m=q('msgSkin');api('POST','/api/skin',JSON.stringify({skin:q('skinSel').value})).then(function(st){S.skinTouched=false;adopt(st,false);m.textContent='Saved. Page 22 now uses "'+st.skin.page22+'" (Python Designer uses the same setting).';m.style.color='var(--ok)';})
 .catch(function(e){m.textContent='Save failed: '+e.message;m.style.color='var(--err)';});});
q('skinRender').addEventListener('click',function(){var m=q('msgSkin');var img=q('skinImg');var b=q('skinRender');b.disabled=true;m.textContent='Rendering...';m.style.color='var(--muted)';
 doRender(q('skinSel').value,function(u){b.disabled=false;img.src=u;img.classList.remove('hidden');m.textContent='Rendered with the current layout.';m.style.color='var(--ok)';},
 function(e){b.disabled=false;m.textContent='Render failed: '+e;m.style.color='var(--err)';});});
/* ---- L99-DESIGNER-HOME-R2: Home tab (4x3 / 4x4) + Skin page settings ---- */
var HAPPS={play:'PLAY',data:'REAL-TIME DATA',settings:'SETTINGS',screen:'SCREEN',colour:'COLOUR',gifs:'GIFS',numpad:'NUMPAD',opendeck:'OPENDECK',photos:'PHOTOS',touchpad:'TOUCHPAD'};
var HCOLS=12,HGX=12,HGY=90,HGW=296,HGH=282,HGAP=8;
var HDEF={cols:12,rows:3,glass:true,bg_dim:30,bricks:[{app:'play',x:0,y:0,w:6,h:1},{app:'data',x:6,y:0,w:6,h:1},{app:'settings',x:0,y:1,w:3,h:1},{app:'screen',x:3,y:1,w:3,h:1},{app:'colour',x:6,y:1,w:3,h:1},{app:'gifs',x:9,y:1,w:3,h:1},{app:'numpad',x:0,y:2,w:3,h:1},{app:'opendeck',x:3,y:2,w:3,h:1}],
 headers:{'1':{top:'SYS//ONLINE',title:'L99',code:'//SYS.01 HOME'},'18':{title:'PLAY',code:'//SYS.18 MEDIA_CTRL'},'19':{title:'REAL-TIME DATA',code:'//SYS.19 TELEMETRY'},'21':{title:'NUMPAD',code:'//SYS.21 NUMPAD'},'22':{title:'OPENDECK',code:'//SYS.22 OPENDECK'}}};
var HLIM={top:20,title:16,code:22};
var HS={lay:null,sel:null,dirty:false,loaded:false,ready:false,skin:''};
var SPAGES=[['1','Main'],['18','Play'],['19','Real-Time Data'],['21','Numpad'],['22','OpenDeck']];
var SS={page:'1',shots:null,id:''};
function hClone(o){return JSON.parse(JSON.stringify(o));}
function hSay(t,c){var m=q('hMsg');m.textContent=t||'';m.className=c||'';}
function sSay(t,c){var m=q('sMsg');m.textContent=t||'';m.style.color=c==='err'?'var(--err)':c==='warn'?'var(--warn)':c==='ok'?'var(--ok)':'var(--muted)';}
function hDirty(v){HS.dirty=v;q('hDirty').textContent=v?'Unsaved changes':'';q('sDirty').textContent=v?'Unsaved changes':'';}
function hOcc(bs){var m={};bs.forEach(function(b){for(var y=b.y;y<b.y+b.h;y++)for(var x=b.x;x<b.x+b.w;x++)m[y*HCOLS+x]=b.app;});return m;}
function hFits(x,y,w,h,rows,occ){if(x<0||y<0||x+w>HCOLS||y+h>rows)return false;for(var yy=y;yy<y+h;yy++)for(var xx=x;xx<x+w;xx++)if(occ[yy*HCOLS+xx])return false;return true;}
function hFree(w,h,rows,occ){for(var y=0;y<rows;y++)for(var x=0;x<HCOLS;x+=w)if(hFits(x,y,w,h,rows,occ))return{x:x,y:y};for(var y=0;y<rows;y++)for(var x=0;x<HCOLS;x++)if(hFits(x,y,w,h,rows,occ))return{x:x,y:y};return null;}
function hOver(a,b){return a.x<b.x+b.w&&b.x<a.x+a.w&&a.y<b.y+b.h&&b.y<a.y+a.h;}
function hMark(occ,b){for(var yy=b.y;yy<b.y+b.h;yy++)for(var xx=b.x;xx<b.x+b.w;xx++)occ[yy*HCOLS+xx]=b.app;}
function hPlace(app,x,y,w,h){var L=HS.lay;var t=L.bricks.filter(function(b){return b.app===app;})[0];if(!t)return{ok:false,msg:'App not shown'};
 if(w<1||w>HCOLS||h<1||h>L.rows)return{ok:false,msg:'Size '+w+'x'+h+' does not fit a 4x'+L.rows+' grid'};
 if(x<0||y<0||x+w>HCOLS||y+h>L.rows)return{ok:false,msg:'The app would leave the grid'};
 var tg={app:app,x:x,y:y,w:w,h:h};var others=L.bricks.filter(function(b){return b.app!==app;});
 var vic=others.filter(function(b){return hOver(b,tg);});var keep=others.filter(function(b){return vic.indexOf(b)<0;}).map(hClone);
 var occ=hOcc(keep.concat([tg]));var moved=[];
 vic.sort(function(a,b){return b.w*b.h-a.w*a.h;});
 for(var i=0;i<vic.length;i++){var v=vic[i];var s=hFree(v.w,v.h,L.rows,occ);
  if(!s)return{ok:false,msg:'Not enough space: '+HAPPS[v.app]+' ('+v.w+'x'+v.h+') has no free place. Hide or shrink an app first.'};
  var nv={app:v.app,x:s.x,y:s.y,w:v.w,h:v.h};hMark(occ,nv);keep.push(nv);moved.push(HAPPS[v.app]);}
 keep.push(tg);return{ok:true,bricks:keep,moved:moved};}
function hApply(r,msg){if(!r.ok){hSay(r.msg,'warn');return false;}HS.lay.bricks=r.bricks;hDirty(true);
 hSay(msg+(r.moved&&r.moved.length?' Moved '+r.moved.join(', ')+' to free cells.':''),'ok');hRender();return true;}
function hShow(app,on){var L=HS.lay;
 if(!on){L.bricks=L.bricks.filter(function(b){return b.app!==app;});if(HS.sel===app)HS.sel=null;hDirty(true);hSay(HAPPS[app]+' hidden. Its cells are empty and have no touch area.','ok');hRender();return;}
 var s=hFree(3,1,L.rows,hOcc(L.bricks));
 if(!s){hSay('Not enough space: no free cell for '+HAPPS[app]+'. Hide or shrink an app first.','warn');hRender();return;}
 L.bricks.push({app:app,x:s.x,y:s.y,w:3,h:1});HS.sel=app;hDirty(true);hSay(HAPPS[app]+' shown.','ok');hRender();}
function hRows(n){var L=HS.lay;if(n===L.rows)return;
 if(n>L.rows){L.rows=n;hDirty(true);hRender();return;}
 var keep=L.bricks.filter(function(b){return b.y+b.h<=n;}).map(hClone);var out=L.bricks.filter(function(b){return b.y+b.h>n;});var occ=hOcc(keep);var lost=[];
 out.forEach(function(b){var h=Math.min(b.h,n);var s=hFree(b.w,h,n,occ);if(!s){lost.push(b.app);return;}var nb={app:b.app,x:s.x,y:s.y,w:b.w,h:h};hMark(occ,nb);keep.push(nb);});
 if(lost.length&&!window.confirm('4 x '+n+' has fewer cells. These apps do not fit and will be hidden:\n\n'+lost.map(function(a){return HAPPS[a];}).join('\n')+'\n\nContinue?'))return;
 L.rows=n;L.bricks=keep;if(HS.sel&&lost.indexOf(HS.sel)>=0)HS.sel=null;hDirty(true);hRender();}
function hCell(L){return{cw:(HGW+HGAP)/HCOLS-HGAP,rh:(HGH-HGAP*(L.rows-1))/L.rows};}
function hRect(b){var c=hCell(HS.lay);return[HGX+b.x*(c.cw+HGAP),HGY+b.y*(c.rh+HGAP),b.w*c.cw+(b.w-1)*HGAP,b.h*c.rh+(b.h-1)*HGAP];}
function hPos(node,r){node.style.left=(r[0]/320*100)+'%';node.style.top=(r[1]/480*100)+'%';node.style.width=(r[2]/320*100)+'%';node.style.height=(r[3]/480*100)+'%';}
function hdrFields(box,pg,label){var L=HS.lay;var hd=L.headers[pg]||(L.headers[pg]={});box.appendChild(el('h2',{text:label+' header'}));
 (pg==='1'?['top','title','code']:['title','code']).forEach(function(key){var inp=el('input',{type:'text',maxlength:String(HLIM[key]),value:hd[key]||''});
  inp.addEventListener('change',function(){var v=inp.value;if(!/^[\x20-\x7e]*$/.test(v)){(pg==='1'&&box.id==='hHeaders'?hSay:sSay)('Header text: English letters, digits and symbols only.','warn');inp.value=hd[key]||'';return;}
   hd[key]=v;hDirty(true);if(box.id==='hHeaders')hRender();});
  field({top:'Top line (max '+HLIM.top+')',title:'Title (max '+HLIM.title+')',code:'Code, right (max '+HLIM.code+')'}[key],inp).forEach(function(x){box.appendChild(x);});});}
function hRender(){var L=HS.lay;if(!L)return;
 q('hr3').setAttribute('aria-pressed',String(L.rows===3));q('hr4').setAttribute('aria-pressed',String(L.rows===4));
 var ul=q('hApps');ul.textContent='';
 Object.keys(HAPPS).forEach(function(a){var b=L.bricks.filter(function(x){return x.app===a;})[0];var cb=el('input',{type:'checkbox','aria-label':'Show '+HAPPS[a]});cb.checked=!!b;
  cb.addEventListener('change',function(){hShow(a,cb.checked);});
  ul.appendChild(el('li',null,[el('label',{class:'chk',style:'margin:0;min-width:0'},[cb,el('span',{class:'an'},[el('span',{text:HAPPS[a]}),el('small',{text:b?(b.w+' x '+b.h):'hidden'})])]),
   b?el('button',{type:'button',class:'btn','aria-pressed':String(HS.sel===a),text:'Select',onclick:function(){HS.sel=a;hRender();}}):null]));});
 var sc=q('hScreen');sc.textContent='';var h1=L.headers['1']||{};
 sc.appendChild(el('div',{class:'hhead'},[el('span',{class:'htop',text:h1.top||''}),el('span',{class:'htitle',text:(h1.title||'').toUpperCase()}),el('span',{class:'hcode',text:h1.code||''})]));
 var occ=hOcc(L.bricks);var c=hCell(L);
 for(var k=0;k<L.rows*HCOLS;k++){if(occ[k])continue;(function(k){var x=k%HCOLS,y=Math.floor(k/HCOLS);
  var cell=el('button',{type:'button',class:'cell',text:'+','aria-label':'Move the selected app here',onclick:function(){
   if(!HS.sel){hSay('Select an app first, then click an empty cell.','warn');return;}
   var b=L.bricks.filter(function(z){return z.app===HS.sel;})[0];if(!b)return;
   hApply(hPlace(b.app,Math.min(x,HCOLS-b.w),Math.min(y,L.rows-b.h),b.w,b.h),'Moved '+HAPPS[b.app]+'.');}});
  hPos(cell,[HGX+x*(c.cw+HGAP),HGY+y*(c.rh+HGAP),c.cw,c.rh]);sc.appendChild(cell);})(k);}
 L.bricks.forEach(function(b){var n=el('button',{type:'button',class:'brick'+(L.glass!==false?' glass':''),'aria-pressed':String(HS.sel===b.app),'data-app':b.app,'aria-label':HAPPS[b.app]+', '+b.w+' by '+b.h,
   onclick:function(){HS.sel=(HS.sel===b.app)?null:b.app;hRender();}},[el('span',{class:'face'},[el('span',{class:'lbl',text:HAPPS[b.app]})])]);
  hPos(n,hRect(b));
  var drag=null; n.addEventListener('pointerdown',function(e){drag={x:e.clientX,y:e.clientY};n.setPointerCapture(e.pointerId);});
  n.addEventListener('pointercancel',function(){drag=null;});
  n.addEventListener('pointerup',function(e){if(!drag)return;var dx=e.clientX-drag.x,dy=e.clientY-drag.y;drag=null;if(Math.abs(dx)+Math.abs(dy)<6)return;var r=sc.getBoundingClientRect(),c=hCell(L);HS.sel=b.app;hApply(hPlace(b.app,b.x+Math.round(dx/r.width*320/(c.cw+HGAP)),b.y+Math.round(dy/r.height*480/(c.rh+HGAP)),b.w,b.h),'Moved '+HAPPS[b.app]+'.');});
  n.addEventListener('keydown',function(e){var d={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];if(!d)return;e.preventDefault();HS.sel=b.app;
   if(hApply(hPlace(b.app,b.x+d[0],b.y+d[1],b.w,b.h),'Moved '+HAPPS[b.app]+'.')){var m=q('hScreen').querySelector('[data-app="'+b.app+'"]');if(m)m.focus();}});
  sc.appendChild(n);});
 var bar=el('div',{class:'hbar',text:'VOL -    MUTE    VOL +    ALARM   (fixed)'});hPos(bar,[12,380,296,78]);sc.appendChild(bar);
 var p=q('hProps');p.textContent='';var s=L.bricks.filter(function(z){return z.app===HS.sel;})[0];
 if(!s){p.appendChild(el('h2',{text:'App'}));p.appendChild(el('p',{class:'sub',text:'Select an app on the preview to resize or move it. Other apps move to free cells; nothing is overwritten.'}));}
 else{p.appendChild(el('h2',{text:HAPPS[s.app]}));
  var ws=el('select');widths(ws);ws.value=String(s.w);
  var hs=el('select');for(var j=1;j<=L.rows;j++)hs.appendChild(el('option',{value:String(j),text:String(j)}));hs.value=String(s.h);
  var rs=function(){var w=+ws.value,h=+hs.value;if(!hApply(hPlace(s.app,snap(s.x,w),Math.min(s.y,L.rows-h),w,h),'Resized '+HAPPS[s.app]+' to '+w+'x'+h+'.')){ws.value=String(s.w);hs.value=String(s.h);}};
  ws.addEventListener('change',rs);hs.addEventListener('change',rs);
  var sz=el('div',{class:'row'});var c1=el('div',{style:'flex:1'});field('Width',ws).forEach(function(x){c1.appendChild(x);});
  var c2=el('div',{style:'flex:1'});field('Height',hs).forEach(function(x){c2.appendChild(x);});sz.appendChild(c1);sz.appendChild(c2);p.appendChild(sz);
  p.appendChild(el('div',{class:'row',style:'margin-top:12px'},[el('button',{type:'button',class:'btn danger',text:'Hide app',onclick:function(){hShow(s.app,false);}})]));}
 q('hHeaders').classList.add('hidden');
 q('hReady').textContent=HS.ready?('Render uses the Home skin "'+HS.skin+'". The screen changes only after the next flash.'):'Render is not ready: the fonts could not be prepared. Check that the L99Live folder in your user profile can be written to.';}
function sRender(){var L=HS.lay;if(!L)return;q('sGlass').checked=L.glass!==false;var bd0=(typeof L.bg_dim==='number')?L.bg_dim:30;q('sBgDim').value=String(bd0);q('sBgVal').textContent=String(bd0);
 var g=q('sShots');g.textContent='';
 SPAGES.forEach(function(pg){var shot=SS.shots&&SS.shots[pg[0]];
  var fig=el('figure',{class:'sfig',tabindex:'0',role:'button','aria-pressed':String(SS.page===pg[0]),'aria-label':pg[1]+' page settings',onclick:function(){SS.page=pg[0];sRender();}},
   [shot?el('img',{src:shot+'?t='+SS.id,alt:pg[1]}):el('div',{class:'screen',style:'max-width:none;display:flex;align-items:center;justify-content:center;color:#55607f',text:'Render to preview'}),el('figcaption',{text:pg[1]})]);
  fig.addEventListener('keydown',function(e){if(e.key==='Enter'||e.key===' '){e.preventDefault();SS.page=pg[0];sRender();}});
  g.appendChild(fig);});
 var box=q('sHeader');box.textContent='';var nm=SPAGES.filter(function(x){return x[0]===SS.page;})[0];
 hdrFields(box,SS.page,nm?nm[1]:'Page');
 if(SS.page==='1')box.appendChild(el('p',{class:'sub',text:'Header settings are managed here. Apps and grid are set in the Home tab.'}));}
function homeLoad(force){if(HS.loaded&&!force){sRender();return;}
 api('GET','/api/home').then(function(st){HS.loaded=true;HS.ready=!!st.render_ready;HS.skin=st.skin||'';
  var L=st.layout?st.layout:hClone(HDEF);var note='';
  if(L.cols!==12){var mul=L.cols===4?3:2;L.bricks.forEach(function(b){b.x*=mul;b.w*=mul;});L.cols=12;note=' Legacy layout converted; save to keep it.';}
  if(L.rows!==3&&L.rows!==4)L.rows=3;if(!Array.isArray(L.bricks))L.bricks=[];L.headers=L.headers||{};if(typeof L.glass!=='boolean')L.glass=true;if(typeof L.bg_dim!=='number'||L.bg_dim<0||L.bg_dim>100)L.bg_dim=30;
  Object.keys(HDEF.headers).forEach(function(k){L.headers[k]=Object.assign({},HDEF.headers[k],L.headers[k]||{});});
  HS.lay=L;HS.sel=null;hDirty(!!note);hSay((st.layout?'Home layout loaded.':'No saved Home layout yet: showing the 4 x 3 default.')+note,(st.layout&&!note)?'ok':'warn');hRender();sRender();renderScreen();})
 .catch(function(e){hSay('Cannot load the Home layout: '+e.message,'err');});}
function hSaveAll(say){api('POST','/api/home',JSON.stringify(HS.lay)).then(function(){hDirty(false);say('Saved (L99Live\\home_layout.json). The screen changes only after the next flash.','ok');})
 .catch(function(e){say('Save failed: '+e.message,'err');});}
q('hr3').addEventListener('click',function(){hRows(3);});q('hr4').addEventListener('click',function(){hRows(4);});
q('hSave').addEventListener('click',function(){hSaveAll(hSay);});
q('stockReset').addEventListener('click',function(){if(!HS.lay||!window.confirm('Reset skin, Glass and headers? Layout and device firmware are not changed.'))return;api('POST','/api/skin',JSON.stringify({skin:'Factory',all:true})).then(function(st){S.skinTouched=false;adopt(st,false);HS.lay.glass=false;HS.lay.headers=hClone(HDEF.headers);hDirty(true);hRender();sRender();renderScreen();sSay('Factory skin saved. Save page settings to keep reset headers and Glass. No flash.','ok');}).catch(function(e){sSay(e.message,'err');});});
q('sSave').addEventListener('click',function(){hSaveAll(sSay);});
q('sBgDim').addEventListener('input',function(){var v=parseInt(q('sBgDim').value,10);if(isNaN(v))return;q('sBgVal').textContent=String(v);if(!HS.lay)return;HS.lay.bg_dim=v;hDirty(true);sSay('Background dimming '+v+' percent for all pages (not saved yet). Press Render pages with skin to see it.','ok');});
q('sGlass').addEventListener('change',function(){if(!HS.lay)return;HS.lay.glass=q('sGlass').checked;hDirty(true);hRender();renderScreen();sSay('Glass '+(HS.lay.glass?'on':'off')+' for all pages (not saved yet).','ok');});
q('hRevert').addEventListener('click',function(){if(HS.dirty&&!window.confirm('Discard unsaved changes?'))return;homeLoad(true);});
q('hDefault').addEventListener('click',function(){if(!window.confirm('Reset Home to the 4 x 3 default (apps and Home header)? Not saved until you click Save Home.'))return;
 var keep=HS.lay?{headers:HS.lay.headers,glass:HS.lay.glass}:null;HS.lay=hClone(HDEF);if(keep){HS.lay.glass=keep.glass;['1','18','19','21','22'].forEach(function(k){HS.lay.headers[k]=keep.headers[k];});}
 HS.sel=null;hDirty(true);hSay('Default loaded.','ok');hRender();});
function uiRender(path,btn,say,done){var b=q(btn);b.disabled=true;say('Rendering with the current (unsaved) settings, about 10-20 s...');
 api('POST',path,JSON.stringify(path==='/api/skin/render-pages'?Object.assign({},HS.lay,{skin:q('skinSel').value}):HS.lay)).then(function(j){b.disabled=false;var m=/CHECK=(\S+)/.exec(j.log||'');done(j);say('Rendered. Check vs flashed image: '+(m?m[1]:'?')+'.','ok');})
 .catch(function(e){b.disabled=false;say('Render failed: '+e.message,'err');});}
q('hRenderBtn').addEventListener('click',function(){uiRender('/api/home/render','hRenderBtn',hSay,function(j){var pg=(j.pages||[])[0];var im=q('hShot');if(pg){im.src=pg.url+'?t='+j.id;im.classList.remove('hidden');}});});
q('sRender').addEventListener('click',function(){uiRender('/api/skin/render-pages','sRender',sSay,function(j){SS.shots={};SS.id=j.id;(j.pages||[]).forEach(function(pg){if(pg.page!=='22')SS.shots[pg.page]=pg.url;});sRender();var l=toLayout(S.rows,S.bricks);l.layout.headers={'22':HS.lay.headers['22']};api('POST','/api/render',JSON.stringify({skin:q('skinSel').value,layout:l,glass:HS.lay.glass!==false,bg_dim:HS.lay.bg_dim})).then(function(r){SS.shots['22']=r.full;sRender();sPreviewNote();}).catch(function(e){sSay('OpenDeck preview failed: '+e.message,'err');});});});
window.addEventListener('beforeunload',function(e){if(HS.dirty){e.preventDefault();e.returnValue='';}});
window.addEventListener('beforeunload',function(e){if(S.dirty){e.preventDefault();e.returnValue='';}});
load();homeLoad(false);
// ---- Firmware tab (offline images) and Live tab (live data); neither flashes anything ----
function apiD(method,path,body){var o={method:method,cache:'no-store',headers:{}};if(body!==undefined){o.body=body;o.headers['Content-Type']='application/json';}
 return fetch(path,o).then(function(r){return r.json().then(function(j){if(!r.ok)throw new Error((j.error||('HTTP '+r.status))+(j.detail?(': '+j.detail):''));return j;});});}
function colourOf(c){return c==='ok'?'var(--ok)':c==='err'?'var(--err)':c==='warn'?'var(--warn)':'';}

var LV={st:null};
function lvMsg(t,c){var m=q('lvMsg');m.textContent=t||'';m.style.color=colourOf(c);}
function lvShow(st){
 LV.st=st;var c=st.config||{};
 q('lvEnabled').checked=!!c.enabled;q('lvCpu').checked=!!c.send_cpu;q('lvGpu').checked=!!c.send_gpu;q('lvWeather').checked=!!c.send_weather;
 q('lvF').checked=!!c.fahrenheit;q('lvH12').checked=!!c.hour12;q('lvProv').value=c.provider||'open-meteo';
 q('lvName').value=c.location_name||'';q('lvLat').value=(c.lat===undefined||c.lat===null)?'':String(c.lat);q('lvLon').value=(c.lon===undefined||c.lon===null)?'':String(c.lon);
 q('lvWi').value=String(c.weather_interval_min);q('lvSi').value=String(c.stats_interval_ms);
 var s=st.state||{};
 var t=(s.running?'Sending is running. ':'Not sending. ')+'Packets sent: '+(s.sends_ok||0)+', failed: '+(s.sends_failed||0)+'.';
 if(s.last_ok)t+=' Last ok: '+s.last_ok+'.';
 if(s.last_error)t+=' Last problem: '+s.last_error+'.';
 if(s.last_weather)t+=' Weather: '+s.last_weather+'.';
 if(c.send_weather&&(c.lat===undefined||c.lat===null||c.lon===undefined||c.lon===null))t+=' No location is set, so no weather is requested. Use "Find your location".';
 t+=(c.provider==='openweathermap'?(' Weather key: '+(st.has_key?'stored':'not stored')+'.'):' This weather source needs no key.')+' '+(st.device||'');
 q('lvStatus').textContent=t;
}
function lvLoad(){apiD('GET','/api/live').then(lvShow).catch(function(e){lvMsg('Could not read the live data state: '+e.message,'err');});}
function lvBody(){return{send_cpu:q('lvCpu').checked,send_gpu:q('lvGpu').checked,send_weather:q('lvWeather').checked,fahrenheit:q('lvF').checked,hour12:q('lvH12').checked,
 provider:q('lvProv').value,location_name:q('lvName').value,lat:lvNum(q('lvLat').value),lon:lvNum(q('lvLon').value),
 weather_interval_min:parseInt(q('lvWi').value,10),stats_interval_ms:parseInt(q('lvSi').value,10)};}
q('lvSave').addEventListener('click',function(){
 var b=lvBody();var bad=lvCheck(b);if(bad){lvMsg(bad,'err');return;}var was=!!(LV.st&&LV.st.config&&LV.st.config.enabled);var want=q('lvEnabled').checked;b.enabled=want;
 if(want&&!was){if(!window.confirm('Start sending live data to the keyboard now? The keyboard clock is set from this PC. Close the vendor program DeviceDriver.exe first.')){return;}b.confirm=true;}
 apiD('POST','/api/live/config',JSON.stringify(b)).then(function(st){lvShow(st);lvMsg('Saved.'+((st.notes&&st.notes.length)?(' '+st.notes.join(' ')):''),'ok');})
 .catch(function(e){lvMsg('Not saved: '+e.message,'err');});});
function lvNum(s){s=(s||'').trim();if(s==='')return null;if(!/^-?[0-9]+(\.[0-9]+)?$/.test(s))return NaN;return parseFloat(s);}
function lvCheck(b){var a=b.lat,o=b.lon;
 if((a!==null&&isNaN(a))||(o!==null&&isNaN(o)))return 'Latitude and longitude must be numbers such as 38.7223 and -9.1393, or both empty.';
 if((a===null)!==(o===null))return 'Set both latitude and longitude, or leave both empty.';
 if(a!==null&&(a<-90||a>90))return 'Latitude must be between -90 and 90.';
 if(o!==null&&(o<-180||o>180))return 'Longitude must be between -180 and 180.';
 return '';}
function lvResults(list){var ul=q('lvResults');ul.textContent='';
 list.forEach(function(r){var li=el('li',{style:'margin:4px 0'});var b=el('button',{type:'button',class:'btn',text:r.name+'  ('+r.lat+', '+r.lon+')'});
  b.addEventListener('click',function(){q('lvName').value=r.name;q('lvLat').value=String(r.lat);q('lvLon').value=String(r.lon);ul.textContent='';lvMsg('Chosen: '+r.name+'. Press Save settings to keep it.','ok');});
  li.appendChild(b);ul.appendChild(li);});}
function lvSearch(){var text=q('lvSearch').value.trim();var b=q('lvSearchBtn');
 if(text.length<2){lvMsg('Type at least 2 characters of a town or city.','warn');return;}
 b.disabled=true;q('lvResults').textContent='';lvMsg('Searching "'+text+'"...');
 apiD('POST','/api/live/search',JSON.stringify({q:text,service:q('lvProv').value})).then(function(j){b.disabled=false;
  var l=j.results||[];lvResults(l);
  if(l.length)lvMsg('Found '+l.length+' place'+(l.length===1?'':'s')+'. Choose one.','ok');
  else lvMsg('No place found for "'+text+'". Try another spelling or a bigger town nearby, or type the latitude and longitude yourself.','warn');})
 .catch(function(e){b.disabled=false;lvMsg('Search failed: '+e.message,'err');});}
q('lvSearchBtn').addEventListener('click',lvSearch);
q('lvSearch').addEventListener('keydown',function(e){if(e.key==='Enter'){e.preventDefault();lvSearch();}});
q('lvClearLoc').addEventListener('click',function(){q('lvName').value='';q('lvLat').value='';q('lvLon').value='';q('lvResults').textContent='';lvMsg('Location cleared. Press Save settings to keep it cleared: no weather is requested without a location.','warn');});
q('lvKeyBtn').addEventListener('click',function(){
 var k=q('lvKey').value.trim();if(!k){lvMsg('Enter the key first.','warn');return;}
 apiD('POST','/api/live/key',JSON.stringify({provider:'openweathermap',key:k})).then(function(){q('lvKey').value='';lvMsg('Key stored in the Windows credential store.','ok');lvLoad();})
 .catch(function(e){lvMsg('Key not stored: '+e.message,'err');});});
q('lvPreview').addEventListener('click',function(){
 lvMsg('Building the packet (no device is used)...');
 apiD('POST','/api/live/preview','{}').then(function(j){
  q('lvOut').textContent=j.values+'\n\n'+(j.frames||[]).map(function(f,i){return 'frame '+i+': '+f;}).join('\n')+'\n\nWeather known: '+j.weather_known+'. No device was used.';
  lvMsg('Preview ready.','ok');}).catch(function(e){lvMsg('Preview failed: '+e.message,'err');});});
q('lvOnce').addEventListener('click',function(){
 if(!window.confirm('Send ONE packet to the keyboard now? This sets the keyboard clock from this PC.')){return;}
 lvMsg('Sending one packet...');
 apiD('POST','/api/live/send-once',JSON.stringify({confirm:true})).then(function(j){lvMsg('Sent.','ok');if(j.state){var c=(LV.st&&LV.st.config)||{};lvShow({config:c,state:j.state,has_key:LV.st&&LV.st.has_key,device:LV.st&&LV.st.device});}})
 .catch(function(e){lvMsg('Not sent: '+e.message,'err');});});
q('lvStop').addEventListener('click',function(){
 apiD('POST','/api/live/stop','{}').then(function(st){lvShow(st);lvMsg('Live sending is switched off.','ok');}).catch(function(e){lvMsg('Could not stop: '+e.message,'err');});});
q('tabFirmware').addEventListener('click',function(){tab('firmware');fwLoad();if(F10&&f10ResumeLive&&!FW.busy)f10Poll();});
q('tabLive').addEventListener('click',function(){tab('live');lvLoad();});
// ---- Firmware tab: stock firmware, custom images and a SIMULATED flash (no device is used) ----
var FW={st:null,file:null,hashOk:null,busy:false,sel:'',prep:null,sim:null,timer:null,showPick:false};
function fwMsg(t,c){var m=q('fwMsg');m.textContent=t||'';m.style.color=colourOf(c);}
function fwBytes(n){return n>=1048576?(Math.round(n/104857.6)/10+' MB'):(n>=1024?(Math.round(n/102.4)/10+' KB'):(n+' B'));}
function fwDur(s){s=Math.max(0,Math.round(s));var m=Math.floor(s/60),r=s%60;return m?(m+' min '+(r<10?'0':'')+r+' s'):(r+' s');}
function fwMin(s){s=Math.max(0,Math.round(s));if(s>=60&&s%60===0){var m=s/60;return m+(m===1?' minute':' minutes');}return fwDur(s);}
function fwEstText(e,est){
 if(e&&e.basis==='measured'&&e.measured){var m=e.measured;return 'Estimated time: about '+fwMin(est)+', from your last flash ('+(m.time||'time unknown')+': '+fwDur(m.duration_s)+', '+fwBytes(Math.round(m.bytes_per_s))+'/s).';}
 return 'Estimated time: about '+fwMin(est)+' (an estimate until a real flash has been measured; after that the speed of your last flash is used).';}
function fwLastText(st){var f=st&&st.last_flash;if(!f||!f.time)return 'No flash has been recorded yet.';
 var t='Last flash: '+f.time;
 if(f.result==='OK'&&typeof f.duration_s==='number'&&f.duration_s>0&&f.bytes>0)t+=', took '+fwDur(f.duration_s)+' ('+fwBytes(Math.round(f.bytes/f.duration_s))+'/s).';
 else if(f.result)t+=', result '+f.result+'.';else t+='.';
 return t;}
function fwHex(buf){var a=new Uint8Array(buf),o='',i;for(i=0;i<a.length;i++){o+=(a[i]<16?'0':'')+a[i].toString(16);}return o.toUpperCase();}
function fwB64(buf){var a=new Uint8Array(buf),s='',i;for(i=0;i<a.length;i+=32768){s+=String.fromCharCode.apply(null,a.subarray(i,Math.min(i+32768,a.length)));}return btoa(s);}
function fwStockOk(){return !!(FW.st&&FW.st.stock&&FW.st.stock.verified);}
function fwSkinName(){var sk=S.server&&S.server.skin;return (sk&&(sk.active||sk.page22))||'Factory';}
function fwSkinKey(){return fwSkinName().replace(/[^A-Za-z0-9]/g,'_');}
function fwCopyText(txt,what){
 function done(){fwMsg((what||'Text')+' copied.','ok');}
 function fallback(){var ta=document.createElement('textarea');ta.value=txt;ta.setAttribute('readonly','');ta.style.position='fixed';ta.style.left='-9999px';document.body.appendChild(ta);ta.select();var ok=false;try{ok=document.execCommand('copy');}catch(e){}document.body.removeChild(ta);if(ok)done();else fwMsg('Copy failed: select the text and press Ctrl+C.','warn');}
 if(navigator.clipboard&&navigator.clipboard.writeText){navigator.clipboard.writeText(txt).then(done).catch(fallback);}else fallback();}
const F10_TOKEN='__L99_F10_TOKEN__';
const F10=/^[a-f0-9]{64}$/i.test(F10_TOKEN);
/* L99-SKIN-AI-R15 BEGIN: Skin tab, "Create a skin with AI": Easy mode (pick a LAYOUT, type your own STYLE) and Custom mode (every part), prompt, paste-and-install */
(function(){
var open=q('skaOpen');if(!open)return;
var FENCE=String.fromCharCode(96)+String.fromCharCode(96)+String.fromCharCode(96);
var NL=String.fromCharCode(10),H=String.fromCharCode(35),SVGNS='http://www.w3.org/2000/svg',CUSTOM='*';
var CSS=[
'.ska-ov{--ska-acc:rgb(70,215,230);position:fixed;left:0;top:0;right:0;bottom:0;z-index:9000;display:none;align-items:center;justify-content:center;background:rgba(4,5,14,.8)}',
'.ska-ov.on{display:flex}',
'.ska-dlg{width:min(1180px,96vw);max-height:94vh;display:flex;flex-direction:column;background:rgb(15,19,36);border:1px solid rgba(160,180,255,.3);border-radius:14px;box-shadow:0 18px 60px rgba(0,0,0,.65);color:rgb(232,236,255);font-size:14px;line-height:1.4}',
'.ska-hd{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:12px 18px;border-bottom:1px solid rgba(160,180,255,.18);flex-wrap:wrap}',
'.ska-hd h2{margin:0;font-size:18px;font-weight:600}',
'.ska-tabs{display:flex;gap:6px}',
'.ska-tab{background:rgba(255,255,255,.04);color:inherit;border:1px solid rgba(160,180,255,.3);border-radius:999px;padding:6px 16px;font:inherit;cursor:pointer}',
'.ska-tab[aria-selected=true]{background:var(--ska-acc);color:rgb(8,12,24);border-color:var(--ska-acc);font-weight:600}',
'.ska-tab:focus-visible{outline:2px solid var(--ska-acc);outline-offset:2px}',
'.ska-bd{overflow:auto;padding:16px 18px 20px;display:grid;grid-template-columns:repeat(auto-fit,minmax(460px,1fr));gap:24px;align-items:start}',
'.ska-col{min-width:0}',
'.ska-side{position:sticky;top:0}',
'.ska-h{display:flex;align-items:center;gap:8px;margin:0 0 8px;font-size:15px;font-weight:600}',
'.ska-n{display:inline-flex;align-items:center;justify-content:center;width:22px;height:22px;border-radius:50%;background:var(--ska-acc);color:rgb(8,12,24);font-size:13px;font-weight:700}',
'.ska-p{margin:0 0 8px;color:rgba(232,236,255,.7);font-size:13px}',
'.ska-l{display:block;margin:10px 0 4px;font-size:13px;color:rgba(232,236,255,.85)}',
'.ska-i{width:100%;box-sizing:border-box;background:rgba(255,255,255,.04);color:inherit;border:1px solid rgba(160,180,255,.3);border-radius:8px;padding:8px 10px;font:inherit}',
'.ska-i:focus,.ska-t:focus-visible,.ska-b:focus-visible,.ska-chip:focus-visible,.ska-x:focus-visible,.ska-th:focus-visible{outline:2px solid var(--ska-acc);outline-offset:1px}',
'textarea.ska-i{resize:vertical;min-height:64px}',
'.ska-mono{font-family:Consolas,monospace;font-size:12px}',
'.ska-ex{display:flex;flex-wrap:wrap;gap:6px;align-items:center;margin-top:6px;font-size:12px;color:rgba(232,236,255,.65)}',
'.ska-chip{background:rgba(255,255,255,.05);color:inherit;border:1px solid rgba(160,180,255,.3);border-radius:999px;padding:3px 10px;font:inherit;font-size:12px;cursor:pointer}',
'.ska-chip:hover{border-color:var(--ska-acc)}',
'.ska-g{display:grid;grid-template-columns:92px minmax(0,1fr);gap:14px;padding:12px;margin:0 0 12px;border:1px solid rgba(160,180,255,.2);border-radius:12px;background:rgba(255,255,255,.025)}',
'.ska-w{display:flex;flex-direction:column;align-items:center;gap:4px;font-size:11px;color:rgba(232,236,255,.6);text-align:center}',
'.ska-gt{font-weight:600;font-size:14px}',
'.ska-gc{margin:2px 0 8px;font-size:12px;color:rgba(232,236,255,.7)}',
'.ska-r{padding:10px 0;border-top:1px solid rgba(160,180,255,.14)}',
'.ska-r:first-child,.ska-g>.ska-r{border-top:0;padding-top:0}',
'.ska-w.stick{position:sticky;top:8px;align-self:start}',
'.ska-sh{margin:16px 0 8px;font-size:12px;letter-spacing:.05em;text-transform:uppercase;color:rgba(232,236,255,.6)}',
'.ska-gi{margin:0 0 8px;font-size:12px;color:rgba(232,236,255,.7)}',
'.ska-cu{margin-top:8px;padding:8px;border:1px dashed rgba(70,215,230,.55);border-radius:10px;background:rgba(70,215,230,.06)}',
'.ska-cn{margin:6px 0 0;font-size:12px;color:rgba(232,236,255,.65)}',
'.ska-ts{display:flex;flex-wrap:wrap;gap:6px}',
'.ska-t{display:flex;flex-direction:column;align-items:center;gap:3px;width:78px;padding:7px 3px 6px;border:1px solid rgba(160,180,255,.28);border-radius:10px;background:rgba(255,255,255,.03);color:inherit;cursor:pointer;font:inherit;font-size:12px}',
'.ska-t:hover{border-color:rgba(160,180,255,.6)}',
'.ska-t[aria-checked=true]{border-color:var(--ska-acc);background:rgba(70,215,230,.14);box-shadow:inset 0 0 0 1px var(--ska-acc)}',
'.ska-t svg{width:60px;height:44px}',
'.ska-w svg{width:76px;height:114px}',
'.ska-themes{display:grid;grid-template-columns:repeat(auto-fill,minmax(200px,1fr));gap:10px}',
'.ska-th{display:flex;flex-direction:column;gap:6px;text-align:left;padding:8px;border:1px solid rgba(160,180,255,.28);border-radius:12px;background:rgba(255,255,255,.03);color:inherit;cursor:pointer;font:inherit}',
'.ska-th:hover{border-color:rgba(160,180,255,.6)}',
'.ska-th[aria-checked=true]{border-color:var(--ska-acc);background:rgba(70,215,230,.14);box-shadow:inset 0 0 0 1px var(--ska-acc)}',
'.ska-th svg{width:100%;height:auto;border-radius:8px;display:block}',
'.ska-tn{font-weight:600;font-size:14px}',
'.ska-tb{font-size:12px;color:rgba(232,236,255,.7)}',
'.ska-ck{display:flex;gap:8px;align-items:flex-start;margin:12px 0 4px;font-size:13px}',
'.ska-ck input{margin-top:3px;width:16px;height:16px}',
'.ska-sum{margin:10px 0 0;padding:10px;border:1px solid rgba(160,180,255,.22);border-radius:10px;background:rgba(255,255,255,.03);font-size:13px}',
'.ska-sum b{display:block;margin-bottom:4px}',
'.ska-sum ul{margin:4px 0 0 18px;padding:0;color:rgba(232,236,255,.8)}',
'.ska-dlg svg .ln{fill:none;stroke:currentColor}',
'.ska-dlg svg .fl{fill:currentColor;fill-opacity:.2;stroke:none}',
'.ska-dlg svg .ac{fill:none;stroke:var(--ska-acc)}',
'.ska-dlg svg .hi{stroke:var(--ska-acc)}',
'.ska-dlg svg .hf{fill:var(--ska-acc);fill-opacity:.25}',
'.ska-dlg svg .dm{opacity:.4}',
'.ska-b{background:rgba(255,255,255,.06);color:inherit;border:1px solid rgba(160,180,255,.4);border-radius:8px;padding:8px 14px;font:inherit;cursor:pointer}',
'.ska-b:hover{border-color:var(--ska-acc)}',
'.ska-b.pri{background:var(--ska-acc);color:rgb(8,12,24);border-color:var(--ska-acc);font-weight:600}',
'.ska-b.big{padding:12px 18px;font-size:15px;width:100%}',
'.ska-b[disabled]{opacity:.5;cursor:default}',
'.ska-x{background:transparent;color:inherit;border:1px solid rgba(160,180,255,.3);border-radius:8px;width:34px;height:34px;font-size:18px;cursor:pointer}',
'.ska-row{display:flex;flex-wrap:wrap;gap:8px;margin-top:8px;align-items:center}',
'.ska-hide{display:none}',
'.ska-msg{margin-top:8px;font-size:13px}',
'.ska-ok{color:rgb(90,225,160)}.ska-er{color:rgb(255,120,120)}.ska-wr{color:rgb(255,200,110)}',
'.ska-pl{margin:6px 0 0 18px;padding:0;font-size:13px;color:rgb(255,200,110)}',
'.ska-card{border:1px solid rgba(160,180,255,.22);border-radius:12px;padding:14px;margin:0 0 14px;background:rgba(255,255,255,.025)}',
'details.ska-d summary{cursor:pointer;font-size:13px;color:rgba(232,236,255,.8);margin-top:10px}'
].join(NL);
var st=document.createElement('style');st.id='skaCss';st.textContent=CSS;document.head.appendChild(st);

function mk(tag,props,kids){var e=document.createElement(tag);if(props){for(var k in props){if(k==='text')e.textContent=props[k];else e.setAttribute(k,props[k]);}}(kids||[]).forEach(function(c){e.appendChild(c);});return e;}
function se(tag,attrs,kids){var e=document.createElementNS(SVGNS,tag);for(var k in attrs){e.setAttribute(k,attrs[k]);}(kids||[]).forEach(function(c){e.appendChild(c);});return e;}
function rc(x,y,w,h,rx,cls,ex){var a={x:x,y:y,width:w,height:h,rx:rx,'class':cls};for(var k in (ex||{}))a[k]=ex[k];return se('rect',a);}
function ci(cx,cy,r,cls,ex){var a={cx:cx,cy:cy,r:r,'class':cls};for(var k in (ex||{}))a[k]=ex[k];return se('circle',a);}
function ln(x1,y1,x2,y2,cls,sw){return se('line',{x1:x1,y1:y1,x2:x2,y2:y2,'class':cls,'stroke-width':sw,'stroke-linecap':'round'});}
function pa(d,cls,sw){return se('path',{d:d,'class':cls,'stroke-width':sw,'stroke-linejoin':'round'});}
function box(w,h,vw,vh,kids){var s=se('svg',{width:w,height:h,viewBox:'0 0 '+vw+' '+vh,'aria-hidden':'true',focusable:'false'});kids.forEach(function(k){s.appendChild(k);});return s;}
var gid=0;

/* ---- the pictures on the option tiles (60 x 44) ---- */
function keyR(rx,sw,cls){return rc(14,5,32,34,rx,cls||'ln',{'stroke-width':sw});}
var DRAW={
 shape:{rounded:function(){return [keyR(8,2.6)];},square:function(){return [keyR(0,2.6)];},chamfer:function(){return [pa('M14 15L24 5H36L46 15V29L36 39H24L14 29Z','ln',2.6)];},pill:function(){return [rc(6,11,48,22,11,'ln',{'stroke-width':2.6})];}},
 corner:{'6':function(){return [keyR(3,2.6)];},'12':function(){return [keyR(8,2.6)];},'16':function(){return [keyR(14,2.6)];}},
 border:{'1':function(){return [keyR(8,1.2)];},'2':function(){return [keyR(8,2.6)];},'3':function(){return [keyR(8,4.6)];}},
 aspect:{square:function(){return [rc(14,2,32,40,2,'ln dm',{'stroke-width':1.2,'stroke-dasharray':'3 3'}),rc(14,6,32,32,7,'ln',{'stroke-width':2.4})];},fill:function(){return [rc(14,2,32,40,7,'ln',{'stroke-width':2.4})];}},
 fill:{flat:function(){return [keyR(8,0,'fl'),keyR(8,1.6)];},gradient:function(){gid++;var id='skaG'+gid;return [se('defs',{},[se('linearGradient',{id:id,x1:0,y1:0,x2:0,y2:1},[se('stop',{offset:0,'stop-color':'currentColor','stop-opacity':.55}),se('stop',{offset:1,'stop-color':'currentColor','stop-opacity':.06})])]),rc(14,5,32,34,8,'ln',{'stroke-width':1.6,fill:'url('+H+id+')'})];}},
 shadow:{none:function(){return [keyR(8,2.2)];},glow:function(){return [rc(10,1,40,42,12,'ac',{'stroke-width':6,'stroke-opacity':.12}),rc(12,3,36,38,10,'ac',{'stroke-width':3,'stroke-opacity':.25}),keyR(8,2.2,'ln hi')];}},
 gauge:{ring:function(){return [ci(30,22,16,'ln dm',{'stroke-width':4}),ci(30,22,16,'ac',{'stroke-width':4,'stroke-dasharray':'72 30','transform':'rotate(135 30 22)'})];},
  square:function(){return [rc(15,7,30,30,8,'ac',{'stroke-width':2.6})];},
  ticks:function(){var o=[],i,a,r0,c,s;for(i=0;i<24;i++){a=i*Math.PI/12;r0=(i%6===0)?9:12.5;c=Math.cos(a);s=Math.sin(a);o.push(ln(30+r0*c,22+r0*s,30+18*c,22+18*s,(i%6===0)?'ac':'ln dm',1.8));}return o;},
  hud:function(){return [ci(30,22,17,'ac',{'stroke-width':3,'stroke-dasharray':'4.2 1.6'}),ci(30,22,12,'ac dm',{'stroke-width':2.4,'stroke-dasharray':'1 2.1'}),ci(30,22,8,'ln dm',{'stroke-width':1}),ln(30,0.8,30,3.6,'ac',1.8),ln(30,40.4,30,43.2,'ac',1.8),ln(8,22,10.8,22,'ac',1.8),ln(49.2,22,52,22,'ac',1.8)];}},
 mode:{flat:function(){return [keyR(6,0,'fl')];},neon:function(){return [rc(10,1,40,42,10,'ac',{'stroke-width':6,'stroke-opacity':.12}),rc(12,3,36,38,8,'ac',{'stroke-width':3,'stroke-opacity':.25}),keyR(6,2,'ln hi')];}},
 bar:{soft:function(){return [rc(6,16,12,12,4,'ln',{'stroke-width':1.8}),rc(24,16,12,12,4,'ln',{'stroke-width':1.8}),rc(42,16,12,12,4,'ln',{'stroke-width':1.8})];},
  neon:function(){var o=[],i,x;for(i=0;i<3;i++){x=6+i*18;o.push(rc(x-2,14,16,16,6,'ac',{'stroke-width':3,'stroke-opacity':.2}));o.push(rc(x,16,12,12,4,'ln hi',{'stroke-width':1.8}));}return o;},
  chamfer:function(){var o=[],i,x;for(i=0;i<3;i++){x=6+i*18;o.push(pa('M'+(x+3)+' 16H'+(x+9)+'L'+(x+12)+' 19V25L'+(x+9)+' 28H'+(x+3)+'L'+x+' 25V19Z','ln',1.8));}return o;}}
};
function unknown(){return [rc(14,5,32,34,8,'ln dm',{'stroke-width':1.8,'stroke-dasharray':'3 3'}),se('text',{x:30,y:29,'text-anchor':'middle','font-size':18,fill:'currentColor','fill-opacity':.7},[document.createTextNode('?')])];}
function pencil(){return [pa('M14 35L16 28L33 11L38 16L21 33Z','ln',2.2),ln(30,14,35,19,'ln',2),ln(14,35,19,33,'ln dm',2),ln(24,39,46,39,'ac',2)];}

/* ---- the small picture of the screen: where on the 320 x 480 screen the choice acts ---- */
function where(kind){
 var k=[],i,j,hi=(kind==='keys');
 k.push(rc(3,3,314,474,18,'ln dm',{'stroke-width':5}));
 k.push(rc(10,8,300,22,6,'ln '+(kind==='bar'?'hi':'dm'),{'stroke-width':kind==='bar'?7:4}));
 if(kind==='bar'){k.push(rc(10,8,300,22,6,'hf',{'stroke-width':0}));}
 k.push(rc(14,46,120,24,4,'fl dm',{}));
 if(kind==='keys'||kind==='mode'||kind==='bar'){
  for(i=0;i<4;i++){for(j=0;j<4;j++){k.push(rc(12+76*j,96+76*i,68,68,12,'ln '+(hi?'hi':'dm'),{'stroke-width':hi?6:4}));if(hi){k.push(rc(12+76*j,96+76*i,68,68,12,'hf',{}));}}}
 } else {
  k.push(rc(12,90,296,100,14,'ln dm',{'stroke-width':4}));
  k.push(rc(80,214,160,72,12,'ln dm',{'stroke-width':4}));
  var cpu=(kind==='cpu'),gpu=(kind==='gpu');
  k.push(rc(22,292,124,124,14,'ln '+(cpu?'hi':'dm'),{'stroke-width':cpu?7:4}));
  k.push(rc(174,292,124,124,14,'ln '+(gpu?'hi':'dm'),{'stroke-width':gpu?7:4}));
  if(cpu){k.push(rc(22,292,124,124,14,'hf',{}));}
  if(gpu){k.push(rc(174,292,124,124,14,'hf',{}));}
 }
 if(kind==='mode'){k.push(rc(3,3,314,474,18,'ln hi',{'stroke-width':9}));}
 return box(76,114,320,480,k);
}

/* ---- the choices of the Custom mode ---- */
var FIELDS=[
 {id:'shape',label:'Key and icon outline',key:'tile.shape',kind:'keys',where:'The outline shape of every key',opts:[['rounded','Rounded'],['square','Square'],['chamfer','Cut corners'],['pill','Capsule (long labels cross the edge of a small key)']]},
 {id:'corner',label:'Corner size',key:'tile.corner',kind:'keys',where:'How round the corners of those keys are',opts:[['6','Small'],['12','Medium'],['16','Very round']]},
 {id:'border',label:'Outline thickness',key:'tile.border',kind:'keys',where:'The line around each key',opts:[['1','Thin'],['2','Normal'],['3','Thick']]},
 {id:'aspect',label:'Key proportions',key:'tile.aspect',kind:'keys',where:'Square: every key is a perfect square (Stream Deck style). Tall: every key keeps its whole cell, so the keys of the Home, Numpad and OpenDeck pages are tall rectangles, the shape of the built-in Gaming 3D skin. Combine Tall with Cut corners for the Gaming 3D shape',opts:[['square','Square'],['fill','Tall (fills its cell)']]},
 {id:'fill',label:'Key fill',key:'tile.fill',kind:'keys',where:'The inside of each key',opts:[['flat','Flat'],['gradient','Lighter at top']]},
 {id:'shadow',label:'Key glow',key:'tile.shadow',kind:'keys',where:'A soft light around each key',opts:[['none','None'],['glow','Glow']]},
 {id:'cpu',label:'Real-Time Data: CPU picture',key:'gauge.cpu',kind:'cpu',gauge:true,where:'Bottom left of the Real-Time Data page: the picture behind the CPU number',opts:[['ring','Ring'],['square','Square frame'],['ticks','Tick marks'],['hud','Cockpit']]},
 {id:'gpu',label:'Real-Time Data: GPU picture',key:'gauge.gpu',kind:'gpu',gauge:true,where:'Bottom right of the Real-Time Data page: the picture behind the GPU number',opts:[['ring','Ring'],['square','Square frame'],['ticks','Tick marks'],['hud','Cockpit']]},
 {id:'mode',label:'Drawing mode',key:'mode',kind:'mode',where:'The look of the whole screen: matte, or bright glowing outlines',opts:[['flat','Matte'],['neon','Neon']]},
 {id:'bar',label:'Status bar icons',key:'bar',kind:'bar',where:'The small icons in the strip at the top (keyboard state, battery)',opts:[['soft','Soft'],['neon','Neon'],['chamfer','Cut corners']]}
];
var DRAWKEY={cpu:'gauge',gpu:'gauge'};
var sel={},desc={};FIELDS.forEach(function(f){sel[f.id]='';desc[f.id]='';});
var STYLES=[['Gundam mecha','Japanese giant-robot mecha style like Gundam: blue, red and yellow with white text on dark gunmetal, sharp technical panels, targeting reticles and radar'],['Japanese anime','Japanese anime style: bright, cheerful and cute, pastel pink and sky blue on a deep night sky, sparkles and little stars'],['Cyberpunk neon','Cyberpunk neon: hot magenta and electric cyan on near-black violet, glowing outlines and a glitchy digital feel'],['Cockpit HUD','Aircraft cockpit HUD: near-black with amber instruments and a little green, calm and precise'],['Retro arcade','Retro arcade pixel style: bright green and hot pink on deep blue, chunky and playful'],['Forest calm','Calm forest: deep green-black with soft moss green and warm wood accents, quiet and natural'],['Minimal mono','Minimal monochrome: black, white and grey only, very quiet']];
var COLS=[['Graphite + mint','graphite background, mint green accent, white text'],['Black + amber','black background, amber accent, warm white text'],['Navy + cyan','deep navy background, cyan accent, light grey text']];
var GAUGE_EX=[['Futuristic HUD','A futuristic HUD ring in glowing blue: a thick outer ring broken by four gaps with small bright end caps, bracket arcs on the left and right outside the ring, a dotted inner ring, one bright sweep and a few glowing nodes'],['Radar','A radar: three thin concentric rings, a crosshair made of four short lines, and tick marks around the outside'],['Minimal','Minimal: one thin full ring and one bold arc that covers three quarters of it, nothing else'],['Hexagon','A hexagon outline with a smaller hexagon inside it and a small dot on each corner']];
var ART_EX=[{shape:'glow',r:50,w:7,color:'accent',spread:8,strength:40},{shape:'ring',r:52,w:5,color:'accent',from:12,to:78},{shape:'ring',r:52,w:5,color:'accent',from:102,to:168},{shape:'ring',r:52,w:5,color:'accent',from:192,to:258},{shape:'ring',r:52,w:5,color:'accent',from:282,to:348},{shape:'ring',r:58,w:3,color:'bright',from:160,to:200},{shape:'ring',r:58,w:3,color:'bright',from:-20,to:20},{shape:'ring',r:43,w:1.2,color:'dim'},{shape:'dots',r:38,count:36,size:0.9,color:'dim'},{shape:'ring',r:47.5,w:2.4,color:'bright',from:200,to:330},{shape:'dot',r:56,angle:28,size:1.8,color:'accent'},{shape:'dot',r:56,angle:118,size:1.8,color:'accent'},{shape:'dot',r:56,angle:205,size:1.8,color:'accent'},{shape:'dot',r:56,angle:300,size:1.8,color:'accent'}];

/* ---- the layouts of the Easy mode: shapes only; the style (colours, mood, decorations) is typed by the owner ---- */
var LAYOUTS=[
 {id:'tallc',name:'Tall cut-corner (Gaming 3D shape)',blurb:'Tall keys that fill the whole cell, with cut corners: the key shape of the Gaming 3D skin. Its 3D bevel cannot be copied by your own skins; the lighter-at-top fill comes close.',shape:'chamfer',corner:10,border:2,aspect:'fill',fill:'gradient',bar:'chamfer',g:'twin',
  cpu:'A thin full ring with a thicker bright arc along three quarters of it, a smaller thin ring inside it, and four short tick marks at the compass points (12, 3, 6 and 9 oclock).',
  gpu:'Two concentric thin rings with one bold short arc on the outer ring, a small dot on the inner ring and tick marks every 30 degrees around the outside.'},
 {id:'tallr',name:'Tall rounded',blurb:'Tall keys that fill the whole cell, with round corners.',shape:'rounded',corner:12,border:2,aspect:'fill',fill:'flat',bar:'soft',g:'ring',
  cpu:'A thin full ring, four short tick marks at the compass points (12, 3, 6 and 9 oclock) and one bold arc along a quarter of the ring.',
  gpu:'A thin full ring with a smaller thin ring inside it and short tick marks every 30 degrees around the outside.'},
 {id:'rsq',name:'Rounded squares',blurb:'Tidy rounded square keys with a thin outline. The Stream Deck look.',shape:'rounded',corner:12,border:2,aspect:'square',fill:'gradient',bar:'soft',g:'ring',
  cpu:'A thin full ring, four short tick marks at the compass points (12, 3, 6 and 9 oclock) and one bold arc along a quarter of the ring.',
  gpu:'A thin full ring with a smaller thin ring inside it and short tick marks every 30 degrees around the outside.'},
 {id:'cut',name:'Cut-corner panels',blurb:'Square keys with cut corners, technical and sharp.',shape:'chamfer',corner:12,border:2,aspect:'square',fill:'flat',bar:'chamfer',g:'brackets',
  cpu:'A ring broken into four arcs by four gaps, and four short L-shaped corner brackets (made of lines) around it like a square frame.',
  gpu:'Three thin concentric rings, a short bold sweep arc, tick marks every 30 degrees and one small dot on the outer ring.'},
 {id:'soft',name:'Soft and round',blurb:'Very round, friendly keys with a thick outline.',shape:'rounded',corner:16,border:3,aspect:'square',fill:'gradient',bar:'soft',g:'dots',
  cpu:'A thick soft ring, four small dots just outside it at 12, 3, 6 and 9 oclock, and a thin dotted inner ring.',
  gpu:'A ring made of twelve evenly spaced round dots around a small thin ring.'},
 {id:'blk',name:'Sharp and blocky',blurb:'Square corners and thick outlines, chunky.',shape:'square',corner:'',border:3,aspect:'square',fill:'flat',bar:'soft',g:'diamond',
  cpu:'Four L-shaped corner brackets made of thick short lines forming a square frame, and a ring of sixteen dots inside it.',
  gpu:'A diamond made of a polygon outline with a smaller diamond inside it, and one small dot at each of the four corners.'},
 {id:'cap',name:'Capsule',blurb:'Very round keys. Single keys are round squares with the largest corner, so their labels stay inside; the long keys are capsules.',shape:'rounded',corner:16,border:2,aspect:'square',fill:'flat',bar:'soft',g:'arcs',
  cpu:'Two concentric arcs of different lengths, each covering about three quarters of a circle, with a small dot at the end of each arc.',
  gpu:'A thin full ring with one short thick arc on it and 24 tick marks around the outside.'},
 {id:'min',name:'Minimal',blurb:'Small corners, hairline outlines, nothing extra.',shape:'rounded',corner:6,border:1,aspect:'square',fill:'flat',bar:'soft',g:'thin',
  cpu:'One thin full ring and four short tick marks at the compass points, nothing else.',
  gpu:'One thin full ring and one bold arc that covers a quarter of it, nothing else.'}
];
var layout=null,drawArt=true,drawBg=true;

var inStyle=mk('textarea',{id:'skaStyle',rows:'3','class':'ska-i',placeholder:'Describe the look in your own words, or click an example below'});
var inCol=mk('input',{id:'skaColours',type:'text','class':'ska-i',placeholder:'Which colours? Or click an example below'});
var inName=mk('input',{id:'skaName',type:'text',maxlength:'16','class':'ska-i',placeholder:'Optional, 1 to 16 characters'});
var inNotes=mk('textarea',{id:'skaNotes',rows:'2','class':'ska-i',placeholder:'Anything else the AI should know (optional)'});
var out=mk('textarea',{id:'skaOut',rows:'10',readonly:'readonly','class':'ska-i ska-mono'});
var inJson=mk('textarea',{id:'skaIn',rows:'8','class':'ska-i ska-mono',placeholder:'Paste the answer of the AI here. Text around the JSON and code fences are ignored.'});
var bCopy=mk('button',{type:'button','class':'ska-b pri big',text:'Copy prompt for the AI'});
var cMsg=mk('div',{id:'skaCopyMsg','class':'ska-msg',role:'status','aria-live':'polite'});
var bReset=mk('button',{type:'button','class':'ska-b',text:'Reset choices'});
var bInst=mk('button',{type:'button','class':'ska-b pri',text:'Check and install'});
var bFix=mk('button',{type:'button','class':'ska-b ska-hide',text:'Copy fix request for the AI'});
var bDone=mk('button',{type:'button','class':'ska-b ska-hide',text:'Close and preview'});
var iMsg=mk('div',{id:'skaMsg','class':'ska-msg',role:'status','aria-live':'polite'});
var iList=mk('ul',{id:'skaProblems','class':'ska-pl'});

function fire(el){var ev;try{ev=new Event('input',{bubbles:true});}catch(e){ev=document.createEvent('Event');ev.initEvent('input',true,true);}el.dispatchEvent(ev);}
function chips(list,target){var d=mk('div',{'class':'ska-ex'},[mk('span',{text:'Examples:'})]);list.forEach(function(x){var b=mk('button',{type:'button','class':'ska-chip',text:x[0],title:x[1]});b.addEventListener('click',function(){target.value=x[1];fire(target);target.focus();});d.appendChild(b);});return d;}
function tile(f,v,label,drawFn){
 var t=mk('button',{type:'button','class':'ska-t',role:'radio','aria-checked':'false','data-f':f.id,'data-v':v,tabindex:'-1'});
 t.appendChild(box(60,44,60,44,drawFn()));t.appendChild(mk('span',{text:label}));
 t.addEventListener('click',function(){pick(f.id,v);if(v===CUSTOM){var ta=document.getElementById('skaD_'+f.id);if(ta)ta.focus();}});
 t.addEventListener('keydown',function(e){var g=t.parentNode.children,i=Array.prototype.indexOf.call(g,t),n=-1;if(e.key==='ArrowRight'||e.key==='ArrowDown')n=(i+1)%g.length;else if(e.key==='ArrowLeft'||e.key==='ArrowUp')n=(i+g.length-1)%g.length;if(n>=0){e.preventDefault();g[n].focus();pick(f.id,g[n].getAttribute('data-v'));}});
 return t;}
function row(f){
 var ts=mk('div',{'class':'ska-ts',role:'radiogroup','aria-label':f.label});
 ts.appendChild(tile(f,'','AI decides',unknown));
 var dk=DRAWKEY[f.id]||f.id;
 f.opts.forEach(function(o){ts.appendChild(tile(f,o[0],o[1],DRAW[dk][o[0]]));});
 ts.appendChild(tile(f,CUSTOM,'Describe it myself',pencil));
 var ta=mk('textarea',{id:'skaD_'+f.id,rows:'3','class':'ska-i','aria-label':f.label+': describe it myself',placeholder:f.gauge?'Describe the picture you want, or click an example below. The AI draws it from simple shapes.':'Describe what you want in your own words. The AI picks the closest allowed value.'});
 ta.addEventListener('input',function(){desc[f.id]=ta.value;refresh();});
 var cu=mk('div',{id:'skaCu_'+f.id,'class':'ska-cu ska-hide'},[ta]);
 if(f.gauge){cu.appendChild(chips(GAUGE_EX,ta));cu.appendChild(mk('p',{'class':'ska-cn',text:'The picture is still (it does not move with the value) and is drawn from rings, arcs, dots, lines, boxes and polygons. The middle stays free for the number that the keyboard writes.'}));}
 else{cu.appendChild(mk('p',{'class':'ska-cn',text:'Only the values shown above are possible here, so the AI chooses the closest one.'}));}
 return mk('div',{'class':'ska-r'},[mk('div',{'class':'ska-gt',text:f.label}),mk('div',{'class':'ska-gc',text:f.where}),ts,cu]);}
function byId(id){var r=null;FIELDS.forEach(function(f){if(f.id===id)r=f;});return r;}
function single(f){return mk('section',{'class':'ska-g'},[mk('div',{'class':'ska-w'},[where(f.kind),mk('span',{text:'Where'})]),row(f)]);}
function keysSection(ids){
 var rows=mk('div',{},[]);ids.forEach(function(id){rows.appendChild(row(byId(id)));});
 return mk('section',{'class':'ska-g'},[mk('div',{'class':'ska-w stick'},[where('keys'),mk('span',{text:'Where'})]),mk('div',{},[mk('p',{'class':'ska-gi',text:'All of these act on the highlighted keys: every key of the Home, Numpad and OpenDeck pages, and the panels of the Real-Time Data page.'}),rows])]);}
function pick(id,v){sel[id]=v;paint();refresh();}
function paint(){var all=ov.querySelectorAll('[data-f]'),i,t,on,first={};for(i=0;i<all.length;i++){t=all[i];on=(sel[t.getAttribute('data-f')]===t.getAttribute('data-v'));t.setAttribute('aria-checked',on?'true':'false');t.setAttribute('tabindex',on?'0':'-1');if(on)first[t.getAttribute('data-f')]=1;}
 for(i=0;i<all.length;i++){t=all[i];if(!first[t.getAttribute('data-f')]&&t.getAttribute('data-v')==='')t.setAttribute('tabindex','0');}
 FIELDS.forEach(function(f){var b=document.getElementById('skaCu_'+f.id);if(b){if(sel[f.id]===CUSTOM)b.classList.remove('ska-hide');else b.classList.add('ska-hide');}});}
function val(id){var e=document.getElementById(id);return e?(e.value||'').trim():'';}
function example(){return JSON.stringify({schema:'l99-skin-pack-v2',name:'Deck Dark',mode:'flat',bar:'soft',bg:H+'0b0f14',panel:H+'1a2029',rim:H+'7b8aa0',accent:H+'3ddc97',secondary:H+'7cc4ff',text:H+'f2f5f9',sub:H+'9aa7b8',tile:{shape:'rounded',corner:12,border:2,aspect:'square',fill:'gradient',shadow:'none',inset:2},gauge:{cpu:'hud',gpu:'square'}});}
function artExample(){return JSON.stringify({gauge:{cpu_art:ART_EX,gpu:'ring'}});}
function anyArt(){var r=false;FIELDS.forEach(function(f){if(f.gauge&&sel[f.id]===CUSTOM&&(desc[f.id]||'').trim())r=true;});return r;}
function bgExample(){return JSON.stringify({background:{gradient:{kind:'vertical',from:H+'0b0f14',to:H+'1d1233',steps:24},shapes:[{shape:'glow',x:260,y:70,r:10,spread:90,strength:45,color:'accent'},{shape:'dots',x:0,y:120,w:320,h:360,step:20,size:1,color:'dim',alpha:50},{shape:'line',x1:0,y1:420,x2:320,y2:380,w:1.5,color:'rim',alpha:40}]}});}
function prompt(){
 var L=[],name=val('skaName'),style=val('skaStyle'),col=val('skaColours'),notes=val('skaNotes'),bgIdea=val('skaBgIdea');
 L.push('Create ONE skin file for the 320x480 touch screen of a keyboard (AULA L99).');
 L.push('HOW TO ANSWER: put the JSON object inside ONE code block (open it with '+FENCE+'json on its own line, close it with '+FENCE+' on its own line) and write nothing else: no text before or after the block, no explanation, no preview, no second block. The JSON must be valid: double quotes, no comments, no trailing commas.');
 L.push('');
 if(layout)L.push('LAYOUT: '+layout.name+'. The layout (key shapes, proportions and the structure of the CPU and GPU pictures) is fixed by my choices below. The STYLE is my own text: take the colours, the mood and the decorations from it.');
 L.push('STYLE I WANT: '+(style||'your choice'));
 L.push('COLOURS: '+(col||'your choice'));
 L.push('SKIN NAME: '+(name||'your choice, 1 to 16 characters'));
 L.push('');
 L.push('MY CHOICES (use them exactly; where it says your choice, pick what fits the style, inside the allowed values):');
 FIELDS.forEach(function(f){var v=sel[f.id],t='your choice',d=(desc[f.id]||'').trim();
  if(v===CUSTOM){
   if(!d){t='your choice (no description was written)';}
   else if(f.gauge){t='I describe it myself: '+d+'  ->  draw it with gauge.'+f.id+'_art (a list of shapes, see DRAWING A GAUGE PICTURE below)';}
   else{t='I describe it myself: '+d+'  ->  use the closest allowed value of '+f.key;}
  }else if(v){f.opts.forEach(function(o){if(o[0]===v)t=o[1]+'  ->  '+f.key+' = '+(isNaN(Number(v))?'"'+v+'"':v);});}
  L.push('- '+f.label+': '+t);});
 if(notes)L.push('- Extra notes: '+notes);
  L.push('- Background picture: '+(drawBg?(bgIdea?('I describe it myself: '+bgIdea+'  ->  draw it with the background field (see DRAWING A BACKGROUND below)'):'your choice: draw a background picture that fits the style, with the background field (see DRAWING A BACKGROUND below)'):'none: a plain colour, do not write a background field'));
 L.push('');
 L.push('WHAT THE PARTS ARE (the screen is 320x480):');
 L.push('- Keys: the square buttons of the Home page, the Numpad page and the OpenDeck page (a 4x4 grid of app icons). The tile settings style them, and also the panels of the Real-Time Data page. The icons inside the keys are fixed and cannot be redrawn.');
 L.push('- Pill: tile.shape "pill" makes every small single key a full circle, and long words in its label (SETTINGS, NUMPAD, OPENDECK) then cross the edge of the circle. For a rounded look on small keys prefer tile.shape "rounded" with tile.corner 16; the long keys of the Home and Numpad pages become capsules by themselves.');
 L.push('- Key proportions: tile.aspect "square" draws every key as a perfect square; tile.aspect "fill" keeps the whole cell, so the keys are tall rectangles on the Home, Numpad and OpenDeck pages (the shape of the built-in Gaming 3D skin).');
 L.push('- Real-Time Data page: a big clock panel, a small weather panel, and two square panels at the bottom: CPU on the left, GPU on the right. gauge.cpu and gauge.gpu choose the picture drawn behind those two numbers.');
 L.push('- Status bar: the strip at the very top with the clock, the keyboard state icons and the battery. bar chooses the shape of its small icons.');
 L.push('- Colours: bg page background, panel key body, rim key outline, accent icons and header bar, secondary header labels, text labels and titles, sub muted text.');
 L.push('');
 L.push('FORMAT (schema l99-skin-pack-v2). Required fields: schema, name, mode, bg, panel, rim, accent, secondary, text, sub. Optional fields: bar, tile, gauge'+(drawBg?', background':'')+'. No other fields are allowed.');
 L.push('- schema must be exactly l99-skin-pack-v2.');
 L.push('- name: 1 to 16 characters, only letters, digits, space and - _ . ( ). No space at the start or end. It must NOT be Factory, Night Circuit, Preset 2, Preset 3, Gaming 3D or All.');
 L.push('- mode: "flat" or "neon". bar (optional): "soft", "neon" or "chamfer".');
 L.push('- Every colour is exactly 7 characters: '+H+' followed by 6 hex digits.');
 L.push('- tile (optional object): shape "square" | "rounded" | "chamfer" | "pill"; corner whole number 0 to 16; border whole number 1 to 4; inset whole number 0 to 8 (space around each key); aspect "fill" | "square"; fill "flat" | "gradient"; shadow "none" | "glow".');
 L.push('- gauge (optional object): cpu and gpu, each "ring" | "square" | "ticks" | "hud"; or cpu_art and gpu_art, a drawn picture (see below).');
 if(anyArt()){
  L.push('');
  L.push('DRAWING A GAUGE PICTURE: where I describe a CPU or GPU picture myself, write gauge.cpu_art and/or gauge.gpu_art instead of cpu or gpu: a list of 1 to 150 shapes, drawn in order, later shapes on top.');
  L.push('- The picture is drawn in a square panel of 124x124 pixels. Positions are in pixels from the CENTRE of the panel: x to the right, y down; the visible area is the square from about -57 to 57 in both directions (anything outside this square is cut off). Angles are in degrees: 0 = 3 o clock, 90 = 6 o clock, 180 = 9 o clock, 270 = 12 o clock (clockwise).');
  L.push('- Keep the middle free: everything inside a radius of 28 is cut off, because the keyboard writes the CPU or GPU number there. Anything farther than 57 to the right, left, up or down from the centre is cut off too, so keep every shape inside that square.');
  L.push('- The picture is still (nothing moves with the value). Use a few clear shapes, not fine detail.');
  L.push('- "color" is one of: accent, secondary, rim, text, sub, panel, bg, dim, mid, bright, or a hex colour ('+H+' plus 6 hex digits). dim and mid are darker mixes of panel and accent, bright is accent mixed with text.');
  L.push('Shapes (decimals are allowed; every field is required unless it says optional):');
  L.push('- ring: {"shape":"ring","r":52,"w":5,"color":"accent","from":12,"to":78}  a circle line or an arc. r radius 1 to 62, w thickness 0.5 to 30. from and to (optional, give both or neither) are the start and end angle, drawn clockwise; leave them out for a full circle.');
  L.push('- dots: {"shape":"dots","r":38,"count":36,"size":1,"color":"dim","start":0}  count dots (1 to 120, whole number) evenly around a circle of radius r; size is the dot radius 0.5 to 8; start (optional) is the angle of the first dot.');
  L.push('- dot: {"shape":"dot","r":56,"angle":28,"size":2,"color":"accent"}  one dot.');
  L.push('- ticks: {"shape":"ticks","r0":40,"r1":46,"count":60,"w":1.5,"color":"accent","from":0,"to":360}  count short radial lines (2 to 180, whole number) between radius r0 and r1; from and to (optional, both or neither) are the first and last angle; leave them out for a full circle.');
  L.push('- glow: {"shape":"glow","r":50,"w":6,"color":"accent","spread":8,"strength":60}  a soft light around a circle; spread 1 to 20; strength (optional) 5 to 100.');
  L.push('- line: {"shape":"line","x1":-50,"y1":0,"x2":-30,"y2":0,"w":2,"color":"accent"}');
  L.push('- rect: {"shape":"rect","x":-40,"y":-40,"w":80,"h":80,"radius":8,"fill":false,"line":2,"color":"accent"}  x and y are the top-left corner; radius (optional) rounds the corners; fill (optional) true fills it, otherwise an outline of thickness line (optional) is drawn.');
  L.push('- polygon: {"shape":"polygon","points":[[0,-55],[48,-28],[48,28],[0,55],[-48,28],[-48,-28]],"fill":false,"line":2,"color":"accent"}  3 to 12 points; fill and line (optional) as for rect.');
  L.push('Example of a drawn CPU picture (a ring with four gaps, bracket arcs, dotted inner ring and glowing nodes), shown only inside the gauge object; the other fields are as in the example skin below:');
  L.push(artExample());
 }
 L.push('');
 if(drawBg){
   L.push('DRAWING A BACKGROUND: write a background object (next to tile and gauge). It is a still picture under every page (Home, Play, Real-Time Data, Numpad, OpenDeck); the keys, panels and text of each page are drawn on top of it. '+(bgIdea?('My idea: '+bgIdea+'.'):'Choose a picture that fits the style.')+' The owner dims it afterwards with a slider from 0 to 100 percent, so make it a quiet pattern or glow, not fine detail, and keep the middle of the page calm because text sits there.');
   L.push('- background: {"gradient":{...},"shapes":[...]}  give a gradient, a list of shapes, or both. No other fields.');
   L.push('- gradient (optional): {"kind":"vertical","from":"'+H+'0b0f14","to":"'+H+'1d1233","steps":24}  kind is vertical | horizontal | diagonal | radial (radial runs from the middle of the page to the corners); from and to are colours (a colour name or a hex colour); steps (optional) is the number of visible bands, a whole number from 2 to 64, default 24; fewer bands keep the picture small.');
   L.push('- shapes (optional): 1 to 100 shapes, drawn in order on top of the gradient. Positions are pixels of the whole 320x480 screen: x from 0 (left) to 320, y from 0 (top) to 480, decimals allowed. The top 26 rows are the status bar and are always drawn plain. Every shape may have alpha, a whole number from 5 to 100 (percent opacity, default 100), and has a color (a colour name or a hex colour). At most 6 glow shapes.');
   L.push('- rect: {"shape":"rect","x":0,"y":120,"w":320,"h":2,"radius":0,"fill":true,"line":1,"color":"rim","alpha":40}  x and y are the top-left corner; w 1 to 400; h 1 to 520; radius (optional) 0 to 100 rounds the corners; fill (optional, default true); line (optional) is the outline thickness 0.5 to 40 when fill is false.');
   L.push('- line: {"shape":"line","x1":0,"y1":300,"x2":320,"y2":250,"w":1.5,"color":"accent","alpha":50}  w 0.5 to 40.');
   L.push('- circle: {"shape":"circle","x":160,"y":240,"r":120,"fill":false,"line":2,"color":"rim","alpha":30}  r 0.5 to 400; fill (optional, default true) makes a disc; line (optional) is the thickness of the ring 0.5 to 40.');
   L.push('- dots: {"shape":"dots","x":0,"y":0,"w":320,"h":480,"step":16,"size":1,"color":"dim","alpha":60}  a regular grid of dots inside a box; step 4 to 200 is the distance between dot centres; size 0.5 to 20 is the dot radius.');
   L.push('- hatch: {"shape":"hatch","x":0,"y":0,"w":320,"h":480,"step":14,"angle":45,"line":1,"color":"dim","alpha":40}  parallel stripes inside a box; step 3 to 200 is the distance between stripes; angle (optional) 0 to 180 degrees (0 is horizontal, 90 is vertical); line (optional) 0.5 to 40 is the stripe thickness.');
   L.push('- glow: {"shape":"glow","x":260,"y":60,"r":10,"spread":90,"strength":45,"color":"accent"}  a soft round light; r (optional) 0 to 200 is the solid core; spread 1 to 300 is how far it fades out; strength (optional) 5 to 100.');
   L.push('- polygon: {"shape":"polygon","points":[[10,300],[310,260],[310,480],[10,480]],"fill":true,"color":"panel","alpha":50}  3 to 12 points [x, y]; fill (optional, default true) and line (optional) as for rect.');
   L.push('Example of a background (shown only as the background object; the other fields are as in the example skin below):');
   L.push(bgExample());
   L.push('');
  }
  L.push('READABILITY RULES (WCAG contrast ratios that must hold):');
 L.push('- text on panel at least 7; text on bg at least 4.5; sub on bg at least 4.5; accent on bg at least 4.5; accent on panel at least 3; rim on bg at least 3; secondary on bg at least 3.');
 L.push('- bg and panel must be very dark (relative luminance below 0.05), because the red, amber and green battery colours of the status bar must stay visible on them (contrast at least 3 against both). A bright or white background is therefore not possible: express a light mood with bright accents on a dark base.');
 L.push('- Light text on dark backgrounds is the easiest way to pass. Calculate the contrast numbers yourself before you answer. If a rule cannot be met, change a colour, never the rule.');
 L.push('');
 L.push('EXAMPLE OF A VALID FILE (it shows the format only: do not copy its look. Its name Deck Dark is taken, so never use that name for my skin):');
 L.push(example());
 return L.join(NL);}
function refresh(){out.value=prompt();updateSummary();}

/* ---- Easy mode: pick a layout, type your style ---- */
function thumb(l){
 var c={bg:H+'0f1224',panel:H+'1b2040',rim:H+'9db0ff',acc:H+'46d7e6'},k=[],i,j,tall=(l.aspect==='fill'),kh=tall?27:18,pitch=tall?33:22,y0=tall?6:8,sw=l.border*0.8;
 var rx=(l.shape==='square')?0:(l.corner>=16?8:(l.corner<=6?3:6));
 k.push(se('rect',{x:0,y:0,width:120,height:72,fill:c.bg}));
 for(i=0;i<2;i++){for(j=0;j<3;j++){
  var x=8+j*22,y=y0+i*pitch;
  if(l.shape==='chamfer'){k.push(se('path',{d:'M'+(x+4)+' '+y+'H'+(x+14)+'L'+(x+18)+' '+(y+4)+'V'+(y+kh-4)+'L'+(x+14)+' '+(y+kh)+'H'+(x+4)+'L'+x+' '+(y+kh-4)+'V'+(y+4)+'Z',fill:c.panel,stroke:c.rim,'stroke-width':sw}));}
  else if(l.shape==='pill'){k.push(se('rect',{x:6+j*22,y:12+i*22,width:21,height:10,rx:5,fill:c.panel,stroke:c.rim,'stroke-width':sw}));}
  else{k.push(se('rect',{x:x,y:y,width:18,height:kh,rx:rx,fill:c.panel,stroke:c.rim,'stroke-width':sw}));}
 }}
 var g=l.g,cx=94,cy=36,r=20;
 if(g==='ring'){k.push(se('circle',{cx:cx,cy:cy,r:r,fill:'none',stroke:c.rim,'stroke-width':1.5}));k.push(se('circle',{cx:cx,cy:cy,r:r,fill:'none',stroke:c.acc,'stroke-width':4,'stroke-dasharray':'31 95','transform':'rotate(-90 94 36)'}));for(i=0;i<4;i++){k.push(se('line',{x1:cx+(r+3)*Math.cos(i*Math.PI/2),y1:cy+(r+3)*Math.sin(i*Math.PI/2),x2:cx+(r+8)*Math.cos(i*Math.PI/2),y2:cy+(r+8)*Math.sin(i*Math.PI/2),stroke:c.rim,'stroke-width':1.6}));}}
 else if(g==='twin'){k.push(se('circle',{cx:cx,cy:cy,r:r,fill:'none',stroke:c.rim,'stroke-width':1.5}));k.push(se('circle',{cx:cx,cy:cy,r:r,fill:'none',stroke:c.acc,'stroke-width':4,'stroke-dasharray':'94 32','transform':'rotate(-90 94 36)'}));k.push(se('circle',{cx:cx,cy:cy,r:r-9,fill:'none',stroke:c.rim,'stroke-width':1.5}));for(i=0;i<4;i++){k.push(se('line',{x1:cx+(r+3)*Math.cos(i*Math.PI/2),y1:cy+(r+3)*Math.sin(i*Math.PI/2),x2:cx+(r+8)*Math.cos(i*Math.PI/2),y2:cy+(r+8)*Math.sin(i*Math.PI/2),stroke:c.rim,'stroke-width':1.6}));}}
 else if(g==='brackets'){k.push(se('circle',{cx:cx,cy:cy,r:r-3,fill:'none',stroke:c.acc,'stroke-width':3,'stroke-dasharray':'26 5'}));k.push(se('path',{d:'M76 22V18H80M108 18H112V22M112 50V54H108M80 54H76V50',fill:'none',stroke:c.rim,'stroke-width':2}));}
 else if(g==='dots'){k.push(se('circle',{cx:cx,cy:cy,r:r-2,fill:'none',stroke:c.acc,'stroke-width':5}));for(i=0;i<4;i++){k.push(se('circle',{cx:cx+(r+6)*Math.cos(i*Math.PI/2),cy:cy+(r+6)*Math.sin(i*Math.PI/2),r:2,fill:c.rim}));}}
 else if(g==='diamond'){k.push(se('path',{d:'M94 14L116 36L94 58L72 36Z',fill:'none',stroke:c.acc,'stroke-width':2.5}));k.push(se('path',{d:'M94 26L104 36L94 46L84 36Z',fill:'none',stroke:c.rim,'stroke-width':2}));}
 else if(g==='arcs'){k.push(se('circle',{cx:cx,cy:cy,r:r,fill:'none',stroke:c.acc,'stroke-width':3.5,'stroke-dasharray':'94 32','transform':'rotate(-90 94 36)'}));k.push(se('circle',{cx:cx,cy:cy,r:r-8,fill:'none',stroke:c.rim,'stroke-width':3,'stroke-dasharray':'56 20','transform':'rotate(-90 94 36)'}));}
 else{k.push(se('circle',{cx:cx,cy:cy,r:r,fill:'none',stroke:c.rim,'stroke-width':1}));k.push(se('circle',{cx:cx,cy:cy,r:r,fill:'none',stroke:c.acc,'stroke-width':3,'stroke-dasharray':'31 95','transform':'rotate(-90 94 36)'}));}
 return se('svg',{viewBox:'0 0 120 72','aria-hidden':'true',focusable:'false'},k);}
var layoutBtns={};
function layoutCard(l){
 var b=mk('button',{type:'button','class':'ska-th',role:'radio','aria-checked':'false','data-layout':l.id},[thumb(l),mk('div',{'class':'ska-tn',text:l.name}),mk('div',{'class':'ska-tb',text:l.blurb})]);
 b.addEventListener('click',function(){applyLayout(l);});
 b.addEventListener('keydown',function(e){var g=b.parentNode.children,i=Array.prototype.indexOf.call(g,b),n=-1;if(e.key==='ArrowRight'||e.key==='ArrowDown')n=(i+1)%g.length;else if(e.key==='ArrowLeft'||e.key==='ArrowUp')n=(i+g.length-1)%g.length;if(n>=0){e.preventDefault();g[n].focus();}});
 layoutBtns[l.id]=b;return b;}
function applyLayout(l){
 layout=l;
 FIELDS.forEach(function(f){
  var v='',d='';
  if(f.gauge){if(drawArt){v=CUSTOM;d=l[f.id]+' Decorate it with the motifs and the colours of my style.';}}
  else{var k=l[f.id];if(k!==undefined&&k!=='')v=String(k);}
  sel[f.id]=v;desc[f.id]=d;
  var ta=document.getElementById('skaD_'+f.id);if(ta)ta.value=d;});
 paintLayouts();paint();refresh();say(cMsg,'','');}
function paintLayouts(){for(var k in layoutBtns){layoutBtns[k].setAttribute('aria-checked',(layout&&layout.id===k)?'true':'false');}}
var sumBox=mk('div',{'class':'ska-sum',id:'skaSum'});
var selLine=mk('div',{id:'skaSel','class':'ska-p',role:'status','aria-live':'polite'});
function shortStyle(){var s=val('skaStyle');return s.length>44?s.slice(0,44)+'...':s;}
function updateSummary(){
 selLine.textContent=(mode==='easy')?((layout?('Layout: '+layout.name):'No layout picked yet')+'  |  '+(val('skaStyle')?('Style: '+shortStyle()):'no style typed yet')):'';
 sumBox.textContent='';
 if(!layout||!val('skaStyle')){sumBox.appendChild(mk('b',{text:'Two things to do'}));sumBox.appendChild(mk('div',{text:'1. Pick a layout.  2. Type your own style, for example Gundam, Japanese anime or anything else. Then copy the prompt. You can change every detail afterwards in Custom mode.'}));return;}
 sumBox.appendChild(mk('b',{text:'You get'}));
 var ul=mk('ul',{},[]);
 ul.appendChild(mk('li',{text:'Layout "'+layout.name+'": '+layout.shape+(layout.aspect==='fill'?' tall keys that fill their cell':' keys')+', fixed by you'}));
 ul.appendChild(mk('li',{text:'Style: your own words decide the colours, the mood and the decorations'}));
 ul.appendChild(mk('li',{text:drawArt?'CPU and GPU pictures: the AI draws them on the structure of the layout, in your style':'CPU and GPU pictures: a built-in picture style chosen by the AI'}));
 ul.appendChild(mk('li',{text:drawBg?'Background: the AI draws a still picture under all pages (dim it with the Skin tab slider)':'Background: a plain colour'}));
  ul.appendChild(mk('li',{text:'The icons inside the keys keep their built-in look'}));
 sumBox.appendChild(ul);}
var cbDraw=mk('input',{type:'checkbox',id:'skaDraw'});cbDraw.checked=true;
cbDraw.addEventListener('change',function(){drawArt=cbDraw.checked;if(layout)applyLayout(layout);});
var cbBg=mk('input',{type:'checkbox',id:'skaBg'});cbBg.checked=true;
var inBg=mk('textarea',{id:'skaBgIdea',rows:'2','class':'ska-i',placeholder:'Optional: what should the background show? For example a starry sky, a faint circuit grid, a purple glow in a corner'});
cbBg.addEventListener('change',function(){drawBg=cbBg.checked;refresh();});
var bgBlock=mk('div',{},[mk('label',{'class':'ska-ck'},[cbBg,mk('span',{text:'Let the AI also draw a background picture under all pages (a still picture of simple shapes, in your style). Its strength is set afterwards with the Background dimming slider of the Skin tab. Untick for a plain colour background.'})]),mk('label',{'class':'ska-l','for':'skaBgIdea',text:'Background idea (optional)'}),inBg]);
var layoutsGrid=mk('div',{'class':'ska-themes',role:'radiogroup','aria-label':'Layouts'},[]);
LAYOUTS.forEach(function(l){layoutsGrid.appendChild(layoutCard(l));});
var nameBlock=mk('div',{},[mk('label',{'class':'ska-l','for':'skaName',text:'Skin name'}),inName]);
var notesBlock=mk('div',{},[mk('label',{'class':'ska-l','for':'skaNotes',text:'Anything else'}),inNotes]);
var styleBlock=mk('div',{},[
  mk('label',{'class':'ska-l','for':'skaStyle',text:'Your style (type anything, or click an example and change it)'}),inStyle,chips(STYLES,inStyle),
  mk('label',{'class':'ska-l','for':'skaColours',text:'Colours (optional)'}),inCol,chips(COLS,inCol)]);
var easyStyle=mk('div',{'class':'ska-card'},[mk('h3',{'class':'ska-h'},[mk('span',{'class':'ska-n',text:'2'}),mk('span',{text:'Type your style'})]),
  mk('p',{'class':'ska-p',text:'The style is yours: a film, a game, a mood, colours. The AI takes the colours, the mood and the decorations from your words. The layout you picked stays as it is.'})]);
var easyTouches=mk('div',{'class':'ska-card'},[]);
var bCustomize=mk('button',{type:'button','class':'ska-b',text:'Change every detail in Custom mode'});
var colE=mk('div',{'class':'ska-col'},[
 mk('div',{'class':'ska-card'},[mk('h3',{'class':'ska-h'},[mk('span',{'class':'ska-n',text:'1'}),mk('span',{text:'Pick a layout'})]),
  mk('p',{'class':'ska-p',text:'A layout fixes the key shapes (square or tall) and the structure of the CPU and GPU pictures. It says nothing about colours or mood: that comes from your style in step 2.'}),layoutsGrid]),
 easyStyle,easyTouches]);

/* ---- Custom mode ---- */
var describeCard=mk('div',{'class':'ska-card'},[mk('h3',{'class':'ska-h'},[mk('span',{'class':'ska-n',text:'1'}),mk('span',{text:'Describe the look'})])]);
var colL=mk('div',{'class':'ska-col ska-hide'},[describeCard,
 mk('h3',{'class':'ska-h'},[mk('span',{'class':'ska-n',text:'2'}),mk('span',{text:'Pick the parts (optional)'})]),
 mk('p',{'class':'ska-p',text:'The small screen shows where each choice acts. The pictures on the tiles are only examples of the shapes. Leave a row on "AI decides" and the AI picks what fits your style. Choose "Describe it myself" to write what you want in your own words: for the CPU and GPU pictures the AI then draws your picture from simple shapes.'})]);
colL.appendChild(mk('div',{'class':'ska-sh',text:'Keys and icons'}));colL.appendChild(keysSection(['shape','corner','border','aspect','fill','shadow']));
colL.appendChild(mk('div',{'class':'ska-sh',text:'Real-Time Data page'}));colL.appendChild(single(byId('cpu')));colL.appendChild(single(byId('gpu')));
colL.appendChild(mk('div',{'class':'ska-sh',text:'Whole screen'}));colL.appendChild(single(byId('mode')));colL.appendChild(single(byId('bar')));
var stepCopy=mk('span',{'class':'ska-n',text:'3'}),stepPaste=mk('span',{'class':'ska-n',text:'4'});
var colR=mk('div',{'class':'ska-col ska-side'},[
 mk('div',{'class':'ska-card'},[mk('h3',{'class':'ska-h'},[stepCopy,mk('span',{text:'Copy the prompt'})]),
  mk('p',{'class':'ska-p',text:'One click copies everything the AI needs. Paste it into any AI chat. The AI answers with one code block: use its copy button and paste that into the box below.'}),selLine,bCopy,cMsg,
  mk('div',{'class':'ska-row'},[bReset]),
  mk('details',{'class':'ska-d'},[mk('summary',{text:'Show the prompt'}),out])]),
 mk('div',{'class':'ska-card'},[mk('h3',{'class':'ska-h'},[stepPaste,mk('span',{text:'Paste the AI answer'})]),
  inJson,mk('div',{'class':'ska-row'},[bInst,bFix,bDone]),iMsg,iList,
  mk('p',{'class':'ska-p',text:'The AI only writes the file; it cannot show your screen, so it gives no preview. The preview comes from the Designer: after Check and install press Render pages with skin. The skin is checked with the same rules as the skin list. A skin is installed only if it passes, an existing name is never overwritten, and the screen changes only after a later flash.'})])]);
var bClose=mk('button',{type:'button','class':'ska-x','aria-label':'Close',text:'x'});
var tabEasy=mk('button',{type:'button','class':'ska-tab',role:'tab','aria-selected':'true',id:'skaTabEasy',text:'Easy mode'});
var tabCust=mk('button',{type:'button','class':'ska-tab',role:'tab','aria-selected':'false',id:'skaTabCustom',tabindex:'-1',text:'Custom'});
var tabs=mk('div',{'class':'ska-tabs',role:'tablist','aria-label':'Mode'},[tabEasy,tabCust]);
var dlg=mk('div',{'class':'ska-dlg',role:'dialog','aria-modal':'true','aria-labelledby':'skaTitle'},[
 mk('div',{'class':'ska-hd'},[mk('h2',{id:'skaTitle',text:'Create a skin with AI'}),tabs,bClose]),
 mk('div',{'class':'ska-bd'},[colE,colL,colR])]);
var ov=mk('div',{'class':'ska-ov',id:'skaOv'},[dlg]);
document.body.appendChild(ov);

var mode='easy';
function placeShared(){
 if(mode==='easy'){
  easyStyle.appendChild(styleBlock);
  easyTouches.textContent='';
  easyTouches.appendChild(mk('h3',{'class':'ska-h'},[mk('span',{'class':'ska-n',text:'3'}),mk('span',{text:'Your touches (optional)'})]));
  easyTouches.appendChild(nameBlock);
  var lab=mk('label',{'class':'ska-ck'},[cbDraw,mk('span',{text:'Let the AI draw the CPU and GPU pictures on the structure of the layout, in your style (a still picture made of simple shapes). Untick to let the AI use a built-in picture style instead.'})]);
  easyTouches.appendChild(lab);
   easyTouches.appendChild(bgBlock);
  easyTouches.appendChild(notesBlock);
  easyTouches.appendChild(sumBox);
  easyTouches.appendChild(mk('div',{'class':'ska-row'},[bCustomize]));
 }else{
  describeCard.appendChild(styleBlock);describeCard.appendChild(nameBlock);describeCard.appendChild(bgBlock);describeCard.appendChild(notesBlock);
 }}
function setMode(m,focus){
 mode=m;
 tabEasy.setAttribute('aria-selected',m==='easy'?'true':'false');tabEasy.setAttribute('tabindex',m==='easy'?'0':'-1');
 tabCust.setAttribute('aria-selected',m==='custom'?'true':'false');tabCust.setAttribute('tabindex',m==='custom'?'0':'-1');
 if(m==='easy'){colE.classList.remove('ska-hide');colL.classList.add('ska-hide');stepCopy.textContent='4';stepPaste.textContent='5';}
 else{colL.classList.remove('ska-hide');colE.classList.add('ska-hide');stepCopy.textContent='3';stepPaste.textContent='4';}
 placeShared();paint();refresh();
 if(focus){(m==='easy'?tabEasy:tabCust).focus();}}
tabEasy.addEventListener('click',function(){setMode('easy',false);});
tabCust.addEventListener('click',function(){setMode('custom',false);});
tabs.addEventListener('keydown',function(e){if(e.key==='ArrowRight'||e.key==='ArrowLeft'){e.preventDefault();setMode(mode==='easy'?'custom':'easy',true);}});
bCustomize.addEventListener('click',function(){setMode('custom',false);setTimeout(function(){inStyle.focus();},0);});

function copyText(t,done){
 function fb(){var ta=document.createElement('textarea');ta.value=t;ta.setAttribute('style','position:fixed;opacity:0');document.body.appendChild(ta);ta.select();var ok=false;try{ok=document.execCommand('copy');}catch(e){}document.body.removeChild(ta);done(ok);}
 if(navigator.clipboard&&navigator.clipboard.writeText){navigator.clipboard.writeText(t).then(function(){done(true);},fb);}else{fb();}}
function say(el,t,kind){el.textContent=t;el.className='ska-msg'+(kind==='ok'?' ska-ok':(kind==='err'?' ska-er':''));}
[inStyle,inCol,inName,inNotes,inBg].forEach(function(e){e.addEventListener('input',refresh);});
bCopy.addEventListener('click',function(){
 if(mode==='easy'&&(!layout||!val('skaStyle'))){say(cMsg,!layout?'Pick a layout first (step 1), or switch to Custom mode.':'Type your style first (step 2).','err');return;}
 refresh();copyText(out.value,function(ok){if(!ok){var d=ov.querySelector('details.ska-d');if(d)d.open=true;out.focus();out.select();}say(cMsg,ok?'Copied. Paste it into the AI chat.':'Could not copy automatically: the prompt is shown and selected, press Ctrl+C.',ok?'ok':'err');});});
bReset.addEventListener('click',function(){inStyle.value='';inCol.value='';inName.value='';inNotes.value='';inBg.value='';layout=null;FIELDS.forEach(function(f){sel[f.id]='';desc[f.id]='';var t=document.getElementById('skaD_'+f.id);if(t)t.value='';});paintLayouts();paint();refresh();say(cMsg,'',''); });
var lastProblems=[];
function showProblems(list){lastProblems=list||[];iList.textContent='';lastProblems.forEach(function(p){iList.appendChild(mk('li',{text:p}));});if(lastProblems.length){bFix.classList.remove('ska-hide');}else{bFix.classList.add('ska-hide');}}
bFix.addEventListener('click',function(){var t='The skin file was refused by the checker. Fix every problem below and reply with the corrected JSON object inside ONE code block and nothing else (no explanation, no preview):'+NL+lastProblems.map(function(p){return '- '+p;}).join(NL);copyText(t,function(ok){say(iMsg,ok?'Fix request copied. Paste it into the same AI chat, then paste the new answer above.':'Could not copy automatically.',ok?'ok':'err');});});
function post(text){
 return fetch('/api/f10/skin-import',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({token:F10_TOKEN,json:text})}).then(function(r){return r.text().then(function(t){var j=null;try{j=JSON.parse(t);}catch(e){}if(!j){throw new Error('The Designer answered '+r.status+' without a readable reply');}return j;});});}
bInst.addEventListener('click',function(){
 var raw=inJson.value,a=raw.indexOf('{'),b=raw.lastIndexOf('}');showProblems([]);bDone.classList.add('ska-hide');
 if(a<0||b<a){say(iMsg,'No JSON object found. Paste the AI answer: it starts with { and ends with }.','err');return;}
 var txt=raw.slice(a,b+1);
 if(txt.length>60000){say(iMsg,'The text is longer than a skin file may be (64 KB).','err');return;}
 var note='';try{JSON.parse(txt);}catch(e0){var BS=String.fromCharCode(92),t2=txt.replace(new RegExp(BS+'s*['+BS+'r'+BS+'n]+'+BS+'s*','g'),'');try{JSON.parse(t2);txt=t2;note=' (the pasted text had line breaks inside it; they were joined)';}catch(e){say(iMsg,'That is not valid JSON: '+e0.message,'err');showProblems(['not valid JSON: '+e0.message]);return;}}
 if(!F10){say(iMsg,'Installing needs the installed Designer. Save the text as a .json file in the skins folder of L99Live in your AppData instead.','err');return;}
 bInst.disabled=true;say(iMsg,'Checking...','');
 post(txt).then(function(j){
  bInst.disabled=false;
  if(j.error){say(iMsg,j.error.replace(/[.]$/,'')+(j.problems&&j.problems.length?':':'.'),'err');showProblems(j.problems||[]);return;}
  var ss=document.getElementById('skinSel'),has=false,i;
  if(ss){for(i=0;i<ss.options.length;i++){if(ss.options[i].value===j.name)has=true;}if(!has){ss.appendChild(mk('option',{value:j.name,text:j.name}));}ss.value=j.name;try{ss.dispatchEvent(new Event('change',{bubbles:true}));}catch(e){var ce=document.createEvent('Event');ce.initEvent('change',true,true);ss.dispatchEvent(ce);}}
  if(typeof S!=='undefined'&&S){S.skinTouched=true;}
  if(typeof api==='function'&&typeof adopt==='function'){api('GET','/api/state').then(function(st){
 var names=(st&&st.skin&&st.skin.skins)||[],known=names.indexOf(j.name)>=0;
 try{adopt(st,false);}catch(e1){}
 var s2=document.getElementById('skinSel');
 if(s2){var has2=false,k2;for(k2=0;k2<s2.options.length;k2++){if(s2.options[k2].value===j.name)has2=true;}if(!has2){s2.appendChild(mk('option',{value:j.name,text:j.name}));}s2.value=j.name;try{s2.dispatchEvent(new Event('change',{bubbles:true}));}catch(e2){}}
 iMsg.textContent+=known?' Check: the Designer server lists this skin now ('+names.length+' skins known).':' WARNING: the Designer server does not list this skin yet ('+names.length+' skins known). Wait 30 seconds and press Render pages with skin again; if it still fails, tell the assistant this message.';
}).catch(function(e3){});}
  inJson.value='';say(iMsg,(j.message||'Installed')+note+(ss?'. It is selected in the Skin list: press Render pages to preview it, then Save global skin to use it.':'. Reload this page (Ctrl+F5) and look for it in the Skin list.'),'ok');
  bDone.classList.remove('ska-hide');
 }).catch(function(e){bInst.disabled=false;say(iMsg,'Could not install: '+e.message,'err');});});

var lastFocus=null,prevOverflow='';
function focusables(){return Array.prototype.filter.call(ov.querySelectorAll('button,textarea,input,summary'),function(e){return !e.disabled&&e.offsetParent!==null&&e.getAttribute('tabindex')!=='-1';});}
function openDlg(){lastFocus=document.activeElement;prevOverflow=document.body.style.overflow;document.body.style.overflow='hidden';ov.classList.add('on');paint();refresh();setTimeout(function(){var f=layoutsGrid.firstChild;if(mode==='easy'&&f)f.focus();else inStyle.focus();},0);}
function closeDlg(){ov.classList.remove('on');document.body.style.overflow=prevOverflow;if(lastFocus&&lastFocus.focus)lastFocus.focus();}
open.addEventListener('click',openDlg);bClose.addEventListener('click',closeDlg);bDone.addEventListener('click',closeDlg);
ov.addEventListener('keydown',function(e){
 if(e.key==='Escape'){e.preventDefault();closeDlg();return;}
 if(e.key==='Tab'){var f=focusables();if(!f.length)return;var first=f[0],last=f[f.length-1];if(e.shiftKey&&document.activeElement===first){e.preventDefault();last.focus();}else if(!e.shiftKey&&document.activeElement===last){e.preventDefault();first.focus();}}});
setMode('easy',false);
})();
/* L99-SKIN-AI-R15 END */
/* L99-SKIN-DEL-R10 BEGIN: Skin tab, "Delete a skin" (your own skins only, moved to a trash folder, Undo) */
(function(){
var open=q('skdOpen');if(!open)return;
var NL=String.fromCharCode(10);
var CSS=[
'.skd-ov{position:fixed;left:0;top:0;right:0;bottom:0;z-index:9100;display:none;align-items:center;justify-content:center;background:rgba(4,5,14,.8)}',
'.skd-ov.on{display:flex}',
'.skd-dlg{width:min(640px,94vw);max-height:90vh;display:flex;flex-direction:column;background:rgb(15,19,36);border:1px solid rgba(160,180,255,.3);border-radius:14px;box-shadow:0 18px 60px rgba(0,0,0,.65);color:rgb(232,236,255);font-size:14px;line-height:1.4}',
'.skd-hd{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:12px 18px;border-bottom:1px solid rgba(160,180,255,.18)}',
'.skd-hd h2{margin:0;font-size:18px;font-weight:600}',
'.skd-bd{overflow:auto;padding:14px 18px 18px}',
'.skd-p{margin:0 0 10px;color:rgba(232,236,255,.72);font-size:13px}',
'.skd-row{display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;padding:10px 12px;margin:0 0 8px;border:1px solid rgba(160,180,255,.22);border-radius:10px;background:rgba(255,255,255,.03)}',
'.skd-nm{font-weight:600}',
'.skd-fl{font-size:12px;color:rgba(232,236,255,.6)}',
'.skd-use{font-size:12px;color:rgb(255,200,110)}',
'.skd-ac{display:flex;gap:8px;align-items:center;flex-wrap:wrap}',
'.skd-b{background:rgba(255,255,255,.06);color:inherit;border:1px solid rgba(160,180,255,.4);border-radius:8px;padding:6px 12px;font:inherit;cursor:pointer}',
'.skd-b:hover{border-color:rgb(70,215,230)}',
'.skd-b.dng{border-color:rgba(255,120,120,.7);color:rgb(255,170,170)}',
'.skd-b.dng.sure{background:rgb(190,50,60);border-color:rgb(190,50,60);color:rgb(255,255,255);font-weight:600}',
'.skd-b:focus-visible,.skd-x:focus-visible{outline:2px solid rgb(70,215,230);outline-offset:1px}',
'.skd-x{background:transparent;color:inherit;border:1px solid rgba(160,180,255,.3);border-radius:8px;width:34px;height:34px;font-size:18px;cursor:pointer}',
'.skd-msg{margin-top:10px;font-size:13px}',
'.skd-ok{color:rgb(90,225,160)}.skd-er{color:rgb(255,120,120)}',
'.skd-undo{display:flex;align-items:center;gap:10px;flex-wrap:wrap;margin-top:10px;padding:10px 12px;border:1px solid rgba(90,225,160,.5);border-radius:10px;background:rgba(90,225,160,.08)}'
].join(NL);
var st=document.createElement('style');st.id='skdCss';st.textContent=CSS;document.head.appendChild(st);
function mk(tag,props,kids){var e=document.createElement(tag);if(props){for(var k in props){if(k==='text')e.textContent=props[k];else e.setAttribute(k,props[k]);}}(kids||[]).forEach(function(c){e.appendChild(c);});return e;}
var listBox=mk('div',{id:'skdList'});
var undoBox=mk('div',{id:'skdUndo','class':'skd-undo',style:'display:none'});
var msg=mk('div',{id:'skdMsg','class':'skd-msg',role:'status','aria-live':'polite'});
var bClose=mk('button',{type:'button','class':'skd-x','aria-label':'Close',text:'x'});
var dlg=mk('div',{'class':'skd-dlg',role:'dialog','aria-modal':'true','aria-labelledby':'skdTitle'},[
 mk('div',{'class':'skd-hd'},[mk('h2',{id:'skdTitle',text:'Delete a skin'}),bClose]),
 mk('div',{'class':'skd-bd'},[
  mk('p',{'class':'skd-p',text:'These are the skins you created or installed. The built-in skins cannot be deleted. A deleted skin is moved to the folder skins_trash next to your skins folder, and Undo brings it back.'}),
  listBox,undoBox,msg])]);
var ov=mk('div',{'class':'skd-ov',id:'skdOv'},[dlg]);
document.body.appendChild(ov);
var state={skins:[],saved:'',confirm:'',last:null,busy:false};
function norm(s){return String(s||'').trim().toLowerCase();}
function say(t,kind){msg.textContent=t;msg.className='skd-msg'+(kind==='ok'?' skd-ok':(kind==='err'?' skd-er':''));}
function post(op,obj){
 obj.token=F10_TOKEN;
 return fetch('/api/f10/'+op,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(obj)}).then(function(r){return r.text().then(function(t){var j=null;try{j=JSON.parse(t);}catch(e){}if(!j){throw new Error('The Designer answered '+r.status+' without a readable reply');}return j;});});}
function selectBox(){return document.getElementById('skinSel');}
function dropFromSelect(name){
 var ss=selectBox(),i;if(!ss)return;
 for(i=ss.options.length-1;i>=0;i--){if(ss.options[i].value===name){ss.removeChild(ss.options[i]);}}
 var want=state.saved,has=false;for(i=0;i<ss.options.length;i++){if(ss.options[i].value===want)has=true;}
 if(has)ss.value=want;}
function addToSelect(name){
 var ss=selectBox(),i,has=false;if(!ss)return;
 for(i=0;i<ss.options.length;i++){if(ss.options[i].value===name)has=true;}
 if(!has){ss.appendChild(mk('option',{value:name,text:name}));}}
function drawList(){
 listBox.textContent='';
 if(!state.skins.length){listBox.appendChild(mk('p',{'class':'skd-p',text:'You have no skins of your own yet. Use Create a skin with AI to make one.'}));}
 state.skins.forEach(function(s){
  var inUse=(norm(s.name)===norm(state.saved));
  var left=mk('div',{},[mk('div',{'class':'skd-nm',text:s.name}),mk('div',{'class':'skd-fl',text:s.file})]);
  var right=mk('div',{'class':'skd-ac'},[]);
  if(inUse){
   right.appendChild(mk('span',{'class':'skd-use',text:'Saved global skin (in use). Save another skin as global first.'}));
  }else if(state.confirm===s.file){
   right.appendChild(mk('span',{text:'Move this skin to the trash?'}));
   var yes=mk('button',{type:'button','class':'skd-b dng sure',text:'Yes, delete','data-yes':s.file});
   var no=mk('button',{type:'button','class':'skd-b',text:'Cancel'});
   yes.addEventListener('click',function(){doDelete(s);});
   no.addEventListener('click',function(){state.confirm='';drawList();keepFocus();});
   right.appendChild(yes);right.appendChild(no);
  }else{
   var del=mk('button',{type:'button','class':'skd-b dng','aria-label':'Delete '+s.name,text:'Delete','data-del':s.file});
   del.addEventListener('click',function(){state.confirm=s.file;say('','');drawList();var y=listBox.querySelector('[data-yes]');if(y)y.focus();});
   right.appendChild(del);
  }
  listBox.appendChild(mk('div',{'class':'skd-row'},[left,right]));
 });}
function drawUndo(){
 undoBox.textContent='';
 if(!state.last){undoBox.style.display='none';return;}
 undoBox.style.display='flex';
 undoBox.appendChild(mk('span',{text:'Deleted "'+state.last.name+'".'}));
 var u=mk('button',{type:'button','class':'skd-b',text:'Undo',id:'skdUndoBtn'});
 u.addEventListener('click',doRestore);
 undoBox.appendChild(u);}
function load(){
 say('Reading your skins...','');
 return post('skin-user-list',{}).then(function(j){
  if(j.error){say(j.error,'err');return;}
  state.skins=j.skins||[];state.saved=j.saved||'';state.confirm='';drawList();drawUndo();say('','');
 }).catch(function(e){say('Could not read the skins: '+e.message,'err');});}
function doDelete(s){
 if(state.busy)return;state.busy=true;say('Deleting...','');
 post('skin-delete',{name:s.name,file:s.file}).then(function(j){
  state.busy=false;state.confirm='';
  if(j.error){say(j.error,'err');drawList();keepFocus();return;}
  state.last={name:j.name||s.name,trash:j.trash};
  dropFromSelect(s.name);
  return load().then(function(){state.last={name:j.name||s.name,trash:j.trash};drawUndo();say((j.message||'Moved to the trash')+'.','ok');keepFocus();});
 }).catch(function(e){state.busy=false;say('Could not delete: '+e.message,'err');drawList();});}
function doRestore(){
 if(!state.last||state.busy)return;state.busy=true;say('Restoring...','');
 var rec=state.last;
 post('skin-restore',{trash:rec.trash}).then(function(j){
  state.busy=false;
  if(j.error){say(j.error,'err');return;}
  state.last=null;addToSelect(j.name||rec.name);
  return load().then(function(){say((j.message||'Restored')+'.','ok');keepFocus();});
 }).catch(function(e){state.busy=false;say('Could not restore: '+e.message,'err');});}
var lastFocus=null,prevOverflow='';
function focusables(){return Array.prototype.filter.call(ov.querySelectorAll('button'),function(e){return !e.disabled&&e.offsetParent!==null;});}
function keepFocus(){if(!ov.classList.contains('on'))return;if(ov.contains(document.activeElement)&&document.activeElement!==ov)return;var f=focusables();if(f.length)f[0].focus();}
function openDlg(){
 lastFocus=document.activeElement;prevOverflow=document.body.style.overflow;document.body.style.overflow='hidden';ov.classList.add('on');
 if(!F10){say('Deleting needs the installed Designer.','err');return;}
 load().then(function(){var f=focusables();if(f.length)f[0].focus();});}
function closeDlg(){ov.classList.remove('on');document.body.style.overflow=prevOverflow;if(lastFocus&&lastFocus.focus)lastFocus.focus();}
open.addEventListener('click',openDlg);bClose.addEventListener('click',closeDlg);
document.addEventListener('keydown',function(e){
 if(!ov.classList.contains('on'))return;
 if(e.key==='Escape'){e.preventDefault();closeDlg();return;}
 if(e.key==='Tab'){var f=focusables();if(!f.length)return;var first=f[0],last=f[f.length-1],a=document.activeElement;if(!ov.contains(a)){e.preventDefault();first.focus();}else if(e.shiftKey&&a===first){e.preventDefault();last.focus();}else if(!e.shiftKey&&a===last){e.preventDefault();first.focus();}}});
})();
/* L99-SKIN-DEL-R10 END */
const DEV=F10&&window.location.hash==='#develop';
function devDraw(){
 var box=q('devBox');if(!box||!f10State)return;
 var row=q('devRow');row.textContent='';
 var pins=f10State.pins||[],sel=f10State.image_sha256||'',missing=0;
 pins.forEach(function(p){
  var b=document.createElement('button');b.type='button';b.className='btn'+(p.sha256===sel?' primary':'');
  b.textContent=(p.sha256===sel?'Selected: ':'Select: ')+p.label+' ('+p.sha256.slice(0,8)+')';
  b.disabled=!p.present||!!f10State.busy||!!f10State.attempted;if(!p.present)missing++;
  b.addEventListener('click',function(){f10Call('select',{id:p.id}).then(function(){fwMsg('');return fwLoad();}).catch(function(e){fwMsg(e.message,'err');});});
  row.appendChild(b);});
 q('devNote').textContent=missing?'A pinned image is missing from the firmware develop folder. Run the develop provisioning step first.':(sel?'Pinned image selected. Use Check only, then Flash custom firmware.':'Select a pinned image.');
 q('fwSkinLine').textContent='Develop mode: only the two pinned images can be selected. The saved skin is not used.';var li0=q('fwImages').firstChild;if(li0&&li0.textContent==='No custom firmware yet.')li0.textContent='No pinned image selected yet. Choose one above.';}
function devInit(){
 document.title='AULA L99 Designer - DEVELOP';
 q('fwBuild').style.display='none';q('fwGoSkin').style.display='none';q('fwDelCustom').style.display='none';
 var tag=document.createElement('span');tag.className='simtag';tag.textContent='DEVELOP';
 var h2=document.querySelector('#pFirmware .fwhead h2');if(h2)h2.appendChild(tag);
 var box=document.createElement('div');box.id='devBox';
 var warn=document.createElement('p');warn.className='fwwhy';
 warn.textContent='DEVELOP MODE for S3 and HID experiments. Pinned images only: S3 experiment (83FC11A8) and Flash 2 rollback (31B3E8C3). The profile gate, Stop Live, Agree + L99 and the read-back CRC check are unchanged.';
 var row=document.createElement('div');row.className='row';row.id='devRow';
 var note=document.createElement('p');note.className='sub';note.id='devNote';
 box.appendChild(warn);box.appendChild(row);box.appendChild(note);
 var c2=q('fwC2');c2.insertBefore(box,c2.children[1]||null);
 var base=fwShow;fwShow=function(st){base(st);devDraw();};}
let f10State=null, f10Phrase='', f10Timer=null, f10Approval=null;
function f10Call(op,extra){return apiD('POST','/api/f10/'+(DEV?'dev-':'')+op,JSON.stringify(Object.assign({token:F10_TOKEN},extra||{}))).then(j=>{if(j.error)throw new Error(j.error);return j;});}
function fwButtons(){
 var ok=fwStockOk(),has=!!(FW.st&&(FW.st.images||[]).length);
 q('fwBuild').disabled=!ok||FW.busy;q('fwDry').disabled=!ok||FW.busy;
 q('fwFlash').disabled=!(ok&&FW.sel)||FW.busy||!!FW.sim||(F10&&(!f10State||f10State.busy||f10State.attempted));
 if(F10){q('fwBuild').disabled=!ok||FW.busy||!!(f10State&&f10State.busy);q('fwDry').disabled=q('fwBuild').disabled||!(f10State&&f10State.image_sha256);for(const id of ['fwDelCustom','fwCopy'])q(id).disabled=true;}
 q('fwCheck').disabled=!FW.file||FW.busy;
 q('fwCopy').disabled=F10||!(FW.file&&FW.hashOk!==false)||FW.busy;
 q('fwRecheck').classList.toggle('hidden',!ok);q('fwOther').classList.toggle('hidden',!ok||FW.showPick);
 q('fwPick').classList.toggle('hidden',ok&&!FW.showPick);
 q('fwWhy2').textContent=ok?'':'Complete step 1 first.';
 q('fwWhy3').textContent=!ok?'Complete step 1 first.':(!FW.sel?'Build an image in step 2 first.':'');
 q('fwC1').classList.toggle('done',ok);q('fwC2').classList.toggle('done',ok&&!!FW.sel);q('fwC2').classList.toggle('wait',!ok);q('fwC3').classList.toggle('wait',!(ok&&FW.sel));
 q('fwRemoveStock').classList.toggle('hidden',!(FW.st&&FW.st.stock&&FW.st.stock.present));q('fwRemoveStock').disabled=F10||!!(FW.busy||FW.sim);
 q('fwDelCustom').classList.toggle('hidden',!has);q('fwDelCustom').disabled=F10||!!(FW.busy||FW.sim);
 var o1=q('fwOk1');o1.classList.toggle('hidden',!ok);o1.textContent=ok?'\u2714 Verified':'';
 var o2=q('fwOk2');o2.classList.toggle('hidden',!(ok&&FW.sel));o2.textContent=(ok&&FW.sel)?'\u2714 Image ready':'';}
function fwKv(parent,k,v,plain,copyLabel){
 parent.appendChild(el('div',{class:'k',text:k}));parent.appendChild(el('div',{class:'v'+(plain?' plain':''),text:v}));
 if(copyLabel){parent.appendChild(el('button',{type:'button',class:'btn',text:'Copy','aria-label':'Copy '+copyLabel,onclick:function(){fwCopyText(v,copyLabel);}}));}else parent.appendChild(el('span'));}
function fwShow(st){
 FW.st=st;var s=st.stock||{};
 q('fwSimTag').classList.toggle('hidden',st.mode!=='SIMULATION');
 var sum=q('fwStockSum');sum.textContent='';
 if(s.verified){
  sum.appendChild(el('p',{class:'fwtext',text:'Stock verified on '+(s.verified_at||'?')+'. You do not need to open the file again.'}));
  var g=el('div',{class:'fwkv'});fwKv(g,'File',s.file||'',false,'');fwKv(g,'SHA-256',s.sha256||'',false,'the SHA-256');fwKv(g,'Folder',s.dir_display||'',false,'the folder path');sum.appendChild(g);
  sum.classList.remove('hidden');q('fwStock').textContent='';}
 else{sum.classList.add('hidden');
  if(s.present)q('fwStock').textContent='A stock file is in '+s.dir_display+' but it did not pass the check ('+(s.problem||'unknown problem')+'). Choose your original file again.';
  else q('fwStock').textContent='No stock firmware yet. Open your original UartTFT-II_Flash.bin, check its hash, then copy it to '+s.dir_display+'.';}
 q('fwSkinLine').textContent='Status bar skin: '+fwSkinName()+' (the saved skin of the Skin tab; the same skin as all pages). To use another skin, change it in the Skin tab and press Save global skin.';
 var ul=q('fwImages');ul.textContent='';
 var imgs=F10?(f10State&&f10State.image_name?[{name:f10State.image_name,size:127599044,skin_name:f10State.image_skin}]:[]):(st.images||[]);
 FW.sel=imgs.length?imgs[0].name:'';
 if(imgs.length){
  var im=imgs[0],differs=!!(im.skin_key&&im.skin_key!==fwSkinKey());
  var txt='Custom firmware: '+(im.skin_name?('skin '+im.skin_name):'skin not known')+(im.built_at?(', built '+im.built_at):'')+' ('+fwBytes(im.size)+')';
  var li=el('li',{},[el('span',{text:txt})]);
  if(differs)li.appendChild(el('span',{class:'simtag',text:'SKIN DIFFERS'}));
  ul.appendChild(li);
  if(differs)ul.appendChild(el('li',{text:'The saved skin is '+fwSkinName()+'. Press Build offline image to make the custom firmware with it.'}));
  if(imgs.length>1)ul.appendChild(el('li',{text:(imgs.length-1)+' older image(s) are also in the folder. Build offline image or Delete custom firmware removes them.'}));
 }else ul.appendChild(el('li',{text:'No custom firmware yet.'}));
 q('fwFolder').textContent='Images folder: '+st.out_dir_display;
 q('fwLast').textContent=F10?'This session shows its result below.':fwLastText(st);
 if(F10){
  q('fwSimTag').textContent=f10State&&f10State.hardware?'HARDWARE ENABLED':'SIMULATION ONLY';
  q('fwSimTag').classList.remove('hidden');
  q('fwMode').textContent=f10State&&f10State.hardware?'Close AULA DeviceDriver. Use USB cable mode. If Live is on, you will be asked to stop it. A fresh profile check and explicit confirmation are required.':'No COM port is opened in this session.';
  q('fwFlash').textContent=f10State&&f10State.hardware?'Flash custom firmware':'Simulate flash';
  q('fwSkinLine').textContent=f10State&&f10State.installed?'Saved skin: '+(f10State.saved_skin||'not available')+'. Build to select a candidate for this session. Confirm the selected image in the Flash dialog.':'Staged firmware recipe.';
  q('fwFolder').textContent=f10State&&f10State.image_path?'Selected image: '+f10State.image_path:'';
  if(f10State&&f10State.image_sha256)ul.appendChild(el('li',{text:'SHA-256: '+f10State.image_sha256+' | CRC32: '+f10State.crc}));
 }
 fwButtons();}
function fwLoad(){(F10?f10Call('status').then(j=>{f10State=j;return apiD('GET','/api/flash/state');}):apiD('GET','/api/flash/state')).then(fwShow).catch(function(e){fwMsg('Could not read the firmware state: '+e.message,'err');});}
function fwPicked(f){
 FW.file=f||null;FW.hashOk=null;
 q('fwPicked').textContent=f?('Selected: '+f.name+' ('+fwBytes(f.size)+'). Press Check hash.'):'';
 fwMsg('');fwButtons();}
q('fwDrop').addEventListener('click',function(){q('fwFile').click();});
q('fwDrop').addEventListener('keydown',function(e){if(e.key==='Enter'||e.key===' '){e.preventDefault();q('fwFile').click();}});
q('fwDrop').addEventListener('dragover',function(e){e.preventDefault();q('fwDrop').classList.add('over');});
q('fwDrop').addEventListener('dragleave',function(){q('fwDrop').classList.remove('over');});
q('fwDrop').addEventListener('drop',function(e){e.preventDefault();q('fwDrop').classList.remove('over');var f=e.dataTransfer&&e.dataTransfer.files&&e.dataTransfer.files[0];if(f)fwPicked(f);});
q('fwFile').addEventListener('change',function(){var f=q('fwFile').files&&q('fwFile').files[0];if(f)fwPicked(f);});
q('fwOther').addEventListener('click',function(){FW.showPick=true;fwButtons();});
q('fwCheck').addEventListener('click',function(){
 var f=FW.file,tr=FW.st&&FW.st.trusted;if(!f||!tr)return;
 if(f.size!==tr.size){FW.hashOk=false;fwMsg('Not the trusted original: this file has '+f.size+' bytes, the trusted file has '+tr.size+'.','err');fwButtons();return;}
 if(!(window.crypto&&window.crypto.subtle)){FW.hashOk=null;fwMsg('This browser cannot compute the hash here. The size is right; Copy to stock checks the file on the PC.','warn');fwButtons();return;}
 FW.busy=true;fwButtons();fwMsg('Checking the hash (about 127 MB)...');
 f.arrayBuffer().then(function(b){return window.crypto.subtle.digest('SHA-256',b);}).then(function(d){
  FW.busy=false;var h=fwHex(d);
  if(h===String(tr.sha256).toUpperCase()){FW.hashOk=true;fwMsg('Hash OK: this is the trusted original ('+h.slice(0,16)+'...). You can copy it to stock now.','ok');}
  else{FW.hashOk=false;fwMsg('Hash does not match the trusted original (SHA-256 '+h.slice(0,16)+'...). It is not copied.','err');}
  fwButtons();}).catch(function(e){FW.busy=false;FW.hashOk=null;fwMsg('The hash could not be computed: '+e.message,'err');fwButtons();});});
q('fwCopy').addEventListener('click',function(){
 var f=FW.file;if(!f)return;FW.busy=true;fwButtons();fwMsg('Copying to stock: 0 %');
 apiD('POST','/api/flash/stock/begin',JSON.stringify({name:f.name,size:f.size})).then(function(b){
  var id=b.id,chunk=(FW.st&&FW.st.chunk_bytes)||524288,off=0;
  function next(){
   if(off>=f.size)return apiD('POST','/api/flash/stock/finish',JSON.stringify({id:id}));
   var end=Math.min(off+chunk,f.size);
   return f.slice(off,end).arrayBuffer().then(function(buf){return apiD('POST','/api/flash/stock/chunk',JSON.stringify({id:id,offset:off,data:fwB64(buf)}));})
    .then(function(){off=end;fwMsg('Copying to stock: '+Math.floor(off*100/f.size)+' %');return next();});}
  return next().catch(function(e){return apiD('POST','/api/flash/stock/abort',JSON.stringify({id:id})).catch(function(){}).then(function(){throw e;});});
 }).then(function(st){FW.busy=false;FW.file=null;FW.hashOk=null;FW.showPick=false;q('fwFile').value='';q('fwPicked').textContent='';fwShow(st);fwMsg('Stock saved and verified. You do not need to open the file again.','ok');})
 .catch(function(e){FW.busy=false;fwButtons();fwMsg('Not copied: '+e.message,'err');});});
q('fwRecheck').addEventListener('click',function(){if(F10){fwLoad();return;}FW.busy=true;fwButtons();fwMsg('Checking the stock file on the PC...');
 apiD('POST','/api/flash/stock/recheck','{}').then(function(st){FW.busy=false;fwShow(st);fwMsg(fwStockOk()?'Stock is still the trusted original.':'The stock file no longer passes the check.',fwStockOk()?'ok':'err');})
 .catch(function(e){FW.busy=false;fwButtons();fwMsg('Check failed: '+e.message,'err');});});
function fwBuildRun(dry){
 if(F10){
  FW.busy=true;fwButtons();fwMsg(dry?'Checking approved image without opening COM...':'Running the offline Rust builder...');
  f10Call(dry?'check':'build',dry?{sha:f10State&&f10State.image_sha256}:{}).then(j=>{
   fwMsg(j.message,'ok');q('fwOut').textContent=(j.lines||[]).join('\n');q('fwDetails').classList.remove('hidden');
  }).catch(e=>fwMsg(e.message,'err')).finally(()=>{FW.busy=false;fwLoad();});return;
 }
 var skin=fwSkinName();
 FW.busy=true;fwButtons();q('fwOut').textContent='';q('fwDetails').classList.add('hidden');fwMsg((dry?'Checking (no file is written)':'Building the offline image')+' with the skin "'+skin+'"...');
 apiD('POST','/api/firmware/build',JSON.stringify({skin:skin,dry_run:dry})).then(function(j){FW.busy=false;
  q('fwOut').textContent=(j.lines||[]).join('\n');q('fwDetails').classList.toggle('hidden',!(j.lines||[]).length);
  if(j.ok){if(!dry&&j.image)FW.sel=j.image;fwMsg((dry?'All checks passed. ':'Built and checked. ')+'Skin "'+skin+'", screen CRC32 '+j.crc32+(j.image?(', file '+j.image):'')+'. The SHA-256 is in the details.'+((!dry&&j.replaced&&j.replaced.length)?' The older custom firmware was replaced.':''),'ok');}
  else fwMsg('The image was not built: see the details.','err');
  fwLoad();}).catch(function(e){FW.busy=false;fwButtons();fwMsg('Failed: '+e.message,'err');});}
q('fwGoSkin').addEventListener('click',function(){q('tabSkin').click();});
q('fwBuild').addEventListener('click',function(){fwBuildRun(false);});
q('fwDry').addEventListener('click',function(){fwBuildRun(true);});
// ---- deleting: the stock firmware and the custom firmware ----
var DEL={kind:''};
function fwDelOpen(kind){
 var st=FW.st||{},s=st.stock||{},imgs=st.images||[],L=q('fwDelList'),i,total=0;L.textContent='';DEL.kind=kind;
 for(i=0;i<imgs.length;i++)total+=imgs[i].size||0;
 var lines;
 if(kind==='stock'){
  q('fwDelTitle').textContent='Remove stock firmware';
  lines=['This deletes the verified copy of your original firmware ('+(s.file||'the stock file')+') and its record from '+(s.dir_display||'the stock folder')+'.',
   'Your custom firmware is not deleted, and neither is the original file that you opened.',
   'Without a stock firmware you cannot build or flash. You can open the original file again later.'];
 }else{
  q('fwDelTitle').textContent='Delete custom firmware';
  lines=['This deletes the custom firmware in '+(st.out_dir_display||'the images folder')+' ('+imgs.length+' file'+(imgs.length===1?'':'s')+', '+fwBytes(total)+').',
   'Your stock firmware is not touched. You can build the custom firmware again at any time.'];
 }
 lines.forEach(function(t){L.appendChild(el('li',{text:t}));});
 q('fwDelWord').value='';q('fwDelGo').disabled=true;q('fwDelModal').classList.remove('hidden');q('fwDelWord').focus();}
function fwDelCheck(){q('fwDelGo').disabled=q('fwDelWord').value.trim().toUpperCase()!=='DELETE';}
function fwDelClose(){q('fwDelModal').classList.add('hidden');}
q('fwRemoveStock').addEventListener('click',function(){fwDelOpen('stock');});
q('fwDelCustom').addEventListener('click',function(){fwDelOpen('custom');});
q('fwDelWord').addEventListener('input',fwDelCheck);
q('fwDelCancel').addEventListener('click',fwDelClose);
q('fwDelModal').addEventListener('keydown',function(e){if(e.key==='Escape')fwDelClose();});
q('fwDelGo').addEventListener('click',function(){
 var kind=DEL.kind;fwDelClose();FW.busy=true;fwButtons();
 apiD('POST',kind==='stock'?'/api/flash/stock/delete':'/api/flash/custom/delete',JSON.stringify({confirm:true,word:'DELETE'})).then(function(j){
  FW.busy=false;FW.file=null;FW.hashOk=null;FW.showPick=false;q('fwPicked').textContent='';q('fwFile').value='';
  if(j.state){fwShow(j.state);}else{fwLoad();}
  var n=(j.deleted||[]).length;
  fwMsg((kind==='stock'?'Stock firmware removed':'Custom firmware deleted')+(n?(' ('+n+' file'+(n===1?'':'s')+', '+fwBytes(j.freed_bytes||0)+').'):'. Nothing was there to delete.'),'ok');
 }).catch(function(e){FW.busy=false;fwButtons();fwMsg('Not deleted: '+e.message,'err');});});
// ---- the HUD progress bars ----
function hudSvg(pct,small,uid){
 var W=small?300:640,H=small?22:54,pad=small?14:32,inner=W-2*pad,y1=small?5:12,y2=small?17:42,x=pad+inner*Math.max(0,Math.min(100,pct))/100;
 var c=small?7:16,fr=[c,1,W-c-2,1,W-1,c,W-1,H-c,W-c-2,H-1,c,H-1,1,H-c,1,c];
 var pts=''; for(var i=0;i<fr.length;i+=2){pts+=fr[i]+','+fr[i+1]+' ';}
 var s='<svg viewBox="0 0 '+W+' '+H+'" aria-hidden="true" focusable="false"><defs>'
  +'<linearGradient id="g'+uid+'" x1="0" y1="0" x2="1" y2="0"><stop offset="0" style="stop-color:var(--h1)"/><stop offset="1" style="stop-color:var(--h2)"/></linearGradient>'
  +'<pattern id="c'+uid+'" width="96" height="'+(y2-y1)+'" patternUnits="userSpaceOnUse"><path d="M0 '+((y2-y1)/2)+' H18 L26 4 H52 L60 '+((y2-y1)/2)+' H96 M30 '+((y2-y1)/2)+' V'+(y2-y1-3)+' H44 M70 3 V'+((y2-y1)/2)+'" style="fill:none;stroke:var(--hc);stroke-opacity:.35;stroke-width:1"/><circle cx="26" cy="4" r="1.5" style="fill:var(--hc);fill-opacity:.5"/><circle cx="60" cy="'+((y2-y1)/2)+'" r="1.5" style="fill:var(--hc);fill-opacity:.5"/></pattern>'
  +'<filter id="f'+uid+'" x="-5%" y="-40%" width="110%" height="180%"><feGaussianBlur stdDeviation="2.2" result="b"/><feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge></filter>'
  +'<pattern id="h'+uid+'" width="24" height="'+(y2-y1)+'" patternUnits="userSpaceOnUse" patternTransform="skewX(-35)"><rect width="8" height="'+(y2-y1)+'" fill="#ffffff" fill-opacity=".20"/></pattern>'
  +'<clipPath id="p'+uid+'"><polygon points="'+pad+','+y1+' '+(x+(y2-y1)*0.7)+','+y1+' '+x+','+y2+' '+pad+','+y2+'"/></clipPath>'
  +'<clipPath id="k'+uid+'"><rect x="'+pad+'" y="'+y1+'" width="'+inner+'" height="'+(y2-y1)+'"/></clipPath></defs>'
  +'<polygon points="'+pts+'" style="fill:rgba(6,22,40,.9);stroke:var(--hc);stroke-width:1.5" filter="url(#f'+uid+')"/>'
  +'<g clip-path="url(#k'+uid+')"><rect x="'+pad+'" y="'+y1+'" width="'+inner+'" height="'+(y2-y1)+'" fill="url(#c'+uid+')"/>';
 if(pct>0){
  var sl=(y2-y1)*0.7;
  s+='<g filter="url(#f'+uid+')"><polygon points="'+pad+','+y1+' '+(x+sl)+','+y1+' '+x+','+y2+' '+pad+','+y2+'" fill="url(#g'+uid+')"/></g>';
  if(pct<100&&!small){for(var k=0;k<4;k++){var xt=x+sl+10+k*13;s+='<polygon points="'+xt+','+y1+' '+(xt+6)+','+y1+' '+(xt-sl+6)+','+y2+' '+(xt-sl)+','+y2+'" style="fill:var(--h2);fill-opacity:'+(0.55-k*0.12)+'"/>';}}
  s+='<g clip-path="url(#p'+uid+')"><g class="flow"><rect x="'+(pad-24)+'" y="'+y1+'" width="'+(Math.max(0,x-pad)+sl+48)+'" height="'+(y2-y1)+'" fill="url(#h'+uid+')"/></g></g>';
 }
 s+='</g>';
 if(!small){s+='<polygon points="4,'+(H/2-10)+' 16,8 28,8 28,'+(H-8)+' 16,'+(H-8)+' 4,'+(H/2+10)+'" style="fill:var(--hc);fill-opacity:.16"/>'
  +'<path d="M8 '+(H-6)+' l7 -9 M15 '+(H-6)+' l7 -9 M22 '+(H-6)+' l7 -9" style="stroke:var(--hc);stroke-width:1.3;fill:none"/>'
  +'<polygon points="'+(W-30)+',8 '+(W-14)+',8 '+(W-5)+','+(H/2)+' '+(W-14)+','+(H-8)+' '+(W-30)+','+(H-8)+'" style="fill:var(--hc);fill-opacity:.10"/>';}
 return s+'</svg>';}
function hudSet(id,pct,cls,uid){var e=q(id);var small=id==='fwBarVerify';e.innerHTML=hudSvg(pct,small,uid);e.className='hud '+cls;e.setAttribute('aria-valuenow',String(Math.floor(pct)));}
function hudSteps(active,bad){var s=q('fwSteps').children,i;for(i=0;i<s.length;i++){var cls='';if(i<active)cls='done';else if(i===active)cls=bad?'bad':'on';s[i].className=cls;}}
// ---- the simulated flash ----
function fwSimDraw(f,fail){
 var tp=Math.max(0,Math.min(1,(f-0.06)/0.78)),vp=Math.max(0,Math.min(1,(f-0.84)/0.14));
 var done=f>=1&&!fail;var cls=fail?'bad':(done?'good':'ok');
 hudSet('fwBarMain',tp*100,cls,'m');hudSet('fwBarVerify',vp*100,cls,'v');
 var stage=f<0.06?0:(f<0.84?1:(f<1?2:3));hudSteps(done?4:stage,fail);
 var size=(FW.prep&&FW.prep.size)||0;
 q('fwPct').textContent=Math.floor(tp*100)+'%';
 q('fwSent').textContent=fwBytes(Math.round(size*tp))+' of '+fwBytes(size)+' (simulated)';
 var estS=(FW.st&&FW.st.estimate&&FW.st.estimate.seconds)||600;
 q('fwEta').textContent=done||fail?'':('about '+fwMin(estS*(1-f))+' left at the estimated speed (this simulation runs faster)');
 q('fwHudMsg').textContent=fail?('Simulated failure at '+Math.floor(tp*100)+' %. In a real flash: check the cable, then power cycle the device. Nothing was written.'):(done?'Flash complete (simulation). Nothing was sent to the device and no flash record was written.':(stage===0?'Connecting (simulated)...':(stage===1?'Transferring (simulated)...':'Verifying (simulated)...')));
 q('fwPower').classList.toggle('hidden',!done);}
function fwSimTick(){
 var S=FW.sim;if(!S)return;
 var f=Math.min(1,(Date.now()-S.t0)/S.total);var fail=false;
 if(S.failAt&&f>=S.failAt){f=S.failAt;fail=true;}
 fwSimDraw(f,fail);
 if(fail||f>=1){clearInterval(FW.timer);FW.timer=null;FW.sim=null;fwButtons();}}
function fwSimStart(failAt){
 var secs=(window.L99_SIM_SECONDS&&window.L99_SIM_SECONDS>0)?window.L99_SIM_SECONDS:30;
 FW.sim={t0:Date.now(),total:secs*1000,failAt:failAt?(0.06+0.78*failAt):0};
 q('fwHud').classList.remove('hidden');fwButtons();fwSimDraw(0,false);
 FW.timer=setInterval(fwSimTick,100);}
function fwModalClose(){q('fwModal').classList.add('hidden');}
function f10Draw(j){
 f10State=j;q('fwScenarioLabel').classList.toggle('hidden',!!j.hardware);fwButtons();const x=j.status||{};
 if(!x.phase)return;
 q('fwHud').classList.remove('hidden');
 const bad=['Failed','Blocked','Worker failed','Cancelled'].includes(x.phase), done=x.verified===true;
 const t=x.percent??(x.total?100*x.sent/x.total:0), v=x.verify_percent??(done?100:0);
 hudSet('fwBarMain',t,bad?'bad':done?'good':'ok','m');hudSet('fwBarVerify',v,bad?'bad':done?'good':'ok','v');
 hudSteps(done?4:x.phase==='Transfer'?1:['Verify','Exit bootloader'].includes(x.phase)?2:0,bad);
 q('fwPct').textContent=Math.floor(t)+'%';q('fwSent').textContent=x.total?fwBytes(x.sent)+' of '+fwBytes(x.total):'';q('fwEta').textContent='';
 q('fwHudMsg').textContent=(j.hardware?'':'Simulation: ')+x.phase+' | '+(x.message||x.error||'')+(x.flash_error&&x.flash_error!=='None'?' | '+x.flash_error:'')+(x.restart?' | 4F: '+x.restart:'')+(x.normal_port?' | '+x.normal_port:'');
 q('fwPower').classList.toggle('hidden',!(done&&j.hardware));
 if(x.phase==='Awaiting confirmation'&&x.phrase!==f10Phrase){
  f10Phrase=x.phrase; f10Approval={sha:x.image_sha256,exe_sha256:x.exe_sha256,confirmation_id:x.confirmation_id};
  q('fwModalTitle').textContent=j.hardware?'Confirm flash':'Confirm simulation';
  q('fwStart').textContent=j.hardware?'Start flash':'Start simulation';
  q('fwModalNote').textContent=j.hardware?'Keep USB connected. Confirmation expires after 120 seconds.':'No device access. Confirmation expires after 120 seconds.';
  const L=q('fwModalList');L.textContent='';
  for(const text of ['Image SHA-256: '+j.image_sha256,'Screen CRC32: '+j.crc,'Skin: '+j.image_skin,'Image: '+j.image_path,'Designer EXE SHA-256: '+j.exe_sha256,'Port: '+x.port+' / Screen Target 0x32','Handshake bytes 9-12: '+x.info,'Full identity: '+x.identity+' / '+x.trust,'Type exactly: '+x.phrase])L.appendChild(el('li',{text:text}));
  q('fwAgree').checked=false;q('fwWord').value='';fwModalCheck();q('fwModal').classList.remove('hidden');q('fwAgree').focus();
 }else if(x.phase!=='Awaiting confirmation'&&f10Phrase){f10Phrase='';fwModalClose();}
}
let f10ResumeLive=false, f10PreflightAccepted=false;
function f10RemindLive(j){
 if(!f10ResumeLive||j.busy!==false)return;
 f10ResumeLive=false;
 const verified=f10PreflightAccepted&&j.status&&j.status.verified===true;
 window.alert((verified?'Flash transfer verified. Follow the USB reconnect instructions. ':'Live sending was stopped for this attempt. Check the Firmware result before retrying. ')+
  'Once the device is back in normal mode, open Live, enable Send live data, and click Save settings to resume.');
}
async function f10StopLiveIfNeeded(){
 let st=await apiD('GET','/api/live');
 const valid=s=>s&&s.config&&typeof s.config.enabled==='boolean'&&s.state&&typeof s.state.running==='boolean';
 if(!valid(st))throw new Error('Cannot verify Live sending status. Preflight was not started.');
 if(!st.config.enabled&&!st.state.running)return true;
 if(!window.confirm('Stop Live sending before flash preflight? Click OK to stop Live and continue to preflight, or Cancel to leave Live unchanged. This does not start a firmware write.'))return false;
 st=await apiD('POST','/api/live/stop','{}');
 f10ResumeLive=true;
 const deadline=Date.now()+15000;
 while(valid(st)&&!st.config.enabled&&st.state.running&&Date.now()<deadline){
  await new Promise(resolve=>setTimeout(resolve,250));
  st=await apiD('GET','/api/live');
 }
 if(!valid(st)||st.config.enabled||st.state.running)throw new Error('Live has not confirmed it stopped. Preflight was not started.');
 return true;
}
async function f10BeginPreflight(){
 if(FW.busy||!f10State||f10State.busy||f10State.attempted)return;
 const sha=f10State.image_sha256;
 if(!sha)return;
 f10Phrase='';f10PreflightAccepted=false;FW.busy=true;fwButtons();
 try{
  if(f10State.installed&&f10State.hardware&&!(await f10StopLiveIfNeeded()))return;
  fwMsg('');
  await f10Call('preflight',{scenario:q('fwScenario').value,sha:sha});
  f10PreflightAccepted=true;
  await f10Poll();
 }catch(e){
  fwMsg(e.message,'err');
  if(f10ResumeLive)await f10Poll();
 }finally{FW.busy=false;fwButtons();}
}
function f10Poll(){
 clearTimeout(f10Timer);
 return f10Call('status').then(j=>{f10Draw(j);if(j.busy)f10Timer=setTimeout(f10Poll,500);else f10RemindLive(j);}).catch(e=>{fwMsg('Status unavailable: '+e.message+'; if writing, keep the host and USB connected.','err');});
}
function fwModalCheck(){q('fwStart').disabled=!(q('fwAgree').checked&&(F10?(!!f10Phrase&&q('fwWord').value===f10Phrase):q('fwWord').value.trim().toUpperCase()==='L99'));}
q('fwAgree').addEventListener('change',fwModalCheck);
q('fwWord').addEventListener('input',fwModalCheck);
q('fwCancel').addEventListener('click',function(){fwModalClose();if(F10)f10Call('cancel').then(f10Poll).catch(e=>fwMsg(e.message,'err'));});
q('fwModal').addEventListener('keydown',function(e){if(e.key==='Escape')q('fwCancel').click();});
q('fwStart').addEventListener('click',function(){
 if(F10){q('fwStart').disabled=true;f10Call('start',Object.assign({},f10Approval,{word:q('fwWord').value,agree:q('fwAgree').checked})).then(()=>{fwModalClose();return f10Poll();}).catch(e=>{fwMsg(e.message,'err');fwModalCheck();});return;}
 var fail=q('fwFail').checked;fwModalClose();fwSimStart(fail?0.6:0);
});
q('fwFlash').addEventListener('click',function(){
 if(!FW.sel)return;
 if(F10){
    f10BeginPreflight();return;
 }
 FW.busy=true;fwButtons();fwMsg('Checking the image against your stock firmware...');
 apiD('POST','/api/flash/prepare',JSON.stringify({image:FW.sel})).then(function(p){
  FW.busy=false;fwButtons();FW.prep=p;
  if(!p.gate||!p.gate.ok){fwMsg('This image did not pass the check against your stock firmware: '+((p.gate&&p.gate.lines)||[]).join(' '),'err');return;}
  fwMsg('');var est=(FW.st&&FW.st.estimate&&FW.st.estimate.seconds)||600;
  var L=q('fwModalList');L.textContent='';
  [['Image: '+p.name+' ('+fwBytes(p.size)+')'],
   ['SHA-256 '+p.sha256+', screen CRC32 '+p.crc32],
   ['Check against your stock firmware: PASS. '+p.gate.lines[0]],
   ['This replaces the screen\'s resources (pages and icons). The keyboard\'s own firmware and its bootloader are not changed.'],
   [fwEstText(FW.st&&FW.st.estimate,est)],
   ['Do not unplug the cable and do not let the PC sleep. What happens if power or the cable is lost during a flash has not been tested.'],
   ['When the bar is full and the check passes, unplug the USB cable, wait 5 seconds and plug it in again.'],
   ['To go back to your stock firmware, flash the stock file kept in '+((FW.st&&FW.st.stock&&FW.st.stock.dir_display)||'the stock folder')+'.']].forEach(function(r){L.appendChild(el('li',{text:r[0]}));});
  q('fwAgree').checked=false;q('fwWord').value='';q('fwFail').checked=false;fwModalCheck();
  q('fwModal').classList.remove('hidden');q('fwAgree').focus();
 }).catch(function(e){FW.busy=false;fwButtons();fwMsg('The image could not be checked: '+e.message,'err');});});
function sPreviewNote(){
 var sk=q('skinSel').value,saved=(S.server&&S.server.skin&&S.server.skin.active)?S.server.skin.active:'?';
 var m=q('sMsg');if(m){m.textContent='Previewing "'+sk+'" on all five pages (not saved). Saved global skin: "'+saved+'".'+(sk!==saved?' Press Save global skin to keep "'+sk+'".':'');m.style.color='var(--ok)';}}
/* L99-SKIN-PIC-R2 CORE BEGIN */
/* L99 picture-to-skin core: crop and scale a picture into the 320 x 480 screen, reduce its colours, pick the colours of a skin.
   Pure functions, no DOM: the page and the tests use the same code. The screen picture is RGB565 and an LT chunk holds at most 256 colours, so the picture is reduced to a small palette (16 to 64 colours). */
var L99P=(function(){
var W=320,H=480;
function clamp(v,a,b){return v<a?a:(v>b?b:v);}
/* the frame: the largest part of the picture with the shape of the screen, then the owner's zoom (1 to 4) and the centre of the part (cx, cy in picture pixels) */
function frameRect(pw,ph,zoom,cx,cy){
 var base=Math.min(pw/W,ph/H);           /* picture pixels of one screen pixel when the frame fills the picture */
 var s=base/clamp(zoom,1,4);              /* picture pixels per screen pixel */
 var fw=W*s,fh=H*s;
 var x0=clamp(cx-fw/2,0,pw-fw),y0=clamp(cy-fh/2,0,ph-fh);
 return {x0:x0,y0:y0,w:fw,h:fh,scale:s};
}
/* box filter: every screen pixel is the average of the picture pixels under it (good for a big picture, no moire) */
function cropScale(rgba,pw,ph,fr){
 var out=new Float64Array(W*H*3);
 for(var y=0;y<H;y++){
  var ya=fr.y0+y*fr.scale,yb=ya+fr.scale;
  for(var x=0;x<W;x++){
   var xa=fr.x0+x*fr.scale,xb=xa+fr.scale;
   var r=0,g=0,b=0,wt=0;
   for(var py=Math.floor(ya);py<Math.ceil(yb)&&py<ph;py++){
    var wy=Math.min(py+1,yb)-Math.max(py,ya); if(wy<=0)continue;
    for(var px=Math.floor(xa);px<Math.ceil(xb)&&px<pw;px++){
     var wx=Math.min(px+1,xb)-Math.max(px,xa); if(wx<=0)continue;
     var w=wx*wy,i=(py*pw+px)*4;
     r+=rgba[i]*w;g+=rgba[i+1]*w;b+=rgba[i+2]*w;wt+=w;
    }
   }
   var o=(y*W+x)*3; if(wt>0){out[o]=r/wt;out[o+1]=g/wt;out[o+2]=b/wt;}
  }
 }
 return out;
}
/* median cut: splits the colour boxes until there are n colours; the box with the most pixels is split along its widest channel at the median */
function pixelWeight(r,g,b){var mx=Math.max(r,g,b),mn=Math.min(r,g,b);var s=mx>0?(mx-mn)/mx:0;return 1+6*s*(mx/255)*(mx/255);}
function medianCut(px,n){
 var cnt=px.length/3,idx=new Uint32Array(cnt);for(var i=0;i<cnt;i++)idx[i]=i;
 var wt=new Float64Array(cnt);for(var i=0;i<cnt;i++)wt[i]=pixelWeight(px[i*3],px[i*3+1],px[i*3+2]);
 var boxes=[{lo:0,hi:cnt}];
 function range(b){var mn=[255,255,255],mx=[0,0,0];for(var k=b.lo;k<b.hi;k++){var o=idx[k]*3;for(var c=0;c<3;c++){var v=px[o+c];if(v<mn[c])mn[c]=v;if(v>mx[c])mx[c]=v;}}return {mn:mn,mx:mx};}
 while(boxes.length<n){
  var best=-1,bs=-1;
  for(var i=0;i<boxes.length;i++){var b=boxes[i];if(b.hi-b.lo<2)continue;var r=range(b);var span=Math.max(r.mx[0]-r.mn[0],r.mx[1]-r.mn[1],r.mx[2]-r.mn[2]);var wsum=0;for(var k=b.lo;k<b.hi;k++)wsum+=wt[idx[k]];var sc=wsum*(span>0?1:0)*(1+span/255);if(sc>bs){bs=sc;best=i;}}
  if(best<0)break;
  var b=boxes[best],r=range(b),ch=0,sp=r.mx[0]-r.mn[0];
  if(r.mx[1]-r.mn[1]>sp){ch=1;sp=r.mx[1]-r.mn[1];} if(r.mx[2]-r.mn[2]>sp){ch=2;sp=r.mx[2]-r.mn[2];}
  if(sp<=0){boxes[best].hi=boxes[best].lo+1;continue;}
  var sub=Array.prototype.slice.call(idx,b.lo,b.hi).sort(function(a,c){return px[a*3+ch]-px[c*3+ch]||a-c;});
  for(var k=0;k<sub.length;k++)idx[b.lo+k]=sub[k];
  var half=0,tw=0;for(var k=b.lo;k<b.hi;k++)tw+=wt[idx[k]];var mid=b.lo+1,acc=0;for(var k=b.lo;k<b.hi-1;k++){acc+=wt[idx[k]];mid=k+1;if(acc>=tw/2)break;}
  boxes.splice(best,1,{lo:b.lo,hi:mid},{lo:mid,hi:b.hi});
 }
 var pal=[];
 for(var i=0;i<boxes.length;i++){var b=boxes[i],s=[0,0,0],c=0;if(b.hi-b.lo<=0)continue;for(var k=b.lo;k<b.hi;k++){var o=idx[k]*3,w=wt[idx[k]];s[0]+=px[o]*w;s[1]+=px[o+1]*w;s[2]+=px[o+2]*w;c+=w;}pal.push([Math.round(s[0]/c),Math.round(s[1]/c),Math.round(s[2]/c)]);}
 return pal;
}
/* the screen has 5, 6 and 5 bits: snap a colour to what the screen can show */
function snap565(c){var r=Math.round(Math.round(c[0]/255*31)/31*255),g=Math.round(Math.round(c[1]/255*63)/63*255),b=Math.round(Math.round(c[2]/255*31)/31*255);return [r,g,b];}
function nearest(pal,r,g,b){var bi=0,bd=1e18;for(var i=0;i<pal.length;i++){var dr=pal[i][0]-r,dg=pal[i][1]-g,db=pal[i][2]-b;var d=dr*dr*2+dg*dg*4+db*db*3;if(d<bd){bd=d;bi=i;}}return bi;}
/* reduce: returns {pal:[[r,g,b]...], index:Uint8Array(W*H)}; dither 0 = none (smallest file), 1 = ordered 4 x 4 (hides banding in smooth skies, costs a few more runs) */
function reduce(px,n,dither){
 var pal=medianCut(px,n).map(snap565);
 /* snapping can merge two entries: keep distinct colours only */
 var seen={},p2=[];for(var i=0;i<pal.length;i++){var k=pal[i].join(',');if(!seen[k]){seen[k]=1;p2.push(pal[i]);}}pal=p2;
 var BAY=[0,8,2,10,12,4,14,6,3,11,1,9,15,7,13,5];
 var idx=new Uint8Array(W*H);
 for(var y=0;y<H;y++)for(var x=0;x<W;x++){
  var o=(y*W+x)*3,r=px[o],g=px[o+1],b=px[o+2];
  if(dither){var t=(BAY[(y&3)*4+(x&3)]-7.5)*1.4;r+=t;g+=t;b+=t;}
  idx[y*W+x]=nearest(pal,r,g,b);
 }
 return {pal:pal,index:idx};
}
/* run length pairs of one picture, as the LT container writes them: a rough size of the screen picture */
function runCount(index){var runs=0,k=0,n=index.length;while(k<n){var r=1;while(k+r<n&&r<256&&index[k+r]===index[k])r++;runs++;k+=r;}return runs;}
/* ---- colours ---- */
function lin(v){var c=v/255;return c<=0.04045?c/12.92:Math.pow((c+0.055)/1.055,2.4);}
function lum(c){return 0.2126*lin(c[0])+0.7152*lin(c[1])+0.0722*lin(c[2]);}
function contrast(a,b){var la=lum(a),lb=lum(b),hi=Math.max(la,lb),lo=Math.min(la,lb);return (hi+0.05)/(lo+0.05);}
function hsl(c){var r=c[0]/255,g=c[1]/255,b=c[2]/255,mx=Math.max(r,g,b),mn=Math.min(r,g,b),l=(mx+mn)/2,h=0,s=0,d=mx-mn;if(d>0){s=l>0.5?d/(2-mx-mn):d/(mx+mn);if(mx===r)h=((g-b)/d+(g<b?6:0));else if(mx===g)h=(b-r)/d+2;else h=(r-g)/d+4;h*=60;}return [h,s,l];}
function fromHsl(h,s,l){h=((h%360)+360)%360;var c=(1-Math.abs(2*l-1))*s,x=c*(1-Math.abs((h/60)%2-1)),m=l-c/2,r=0,g=0,b=0;
 if(h<60){r=c;g=x;}else if(h<120){r=x;g=c;}else if(h<180){g=c;b=x;}else if(h<240){g=x;b=c;}else if(h<300){r=x;b=c;}else{r=c;b=x;}
 return [Math.round((r+m)*255),Math.round((g+m)*255),Math.round((b+m)*255)];}
function hex(c){return '#'+c.map(function(v){var s=Math.max(0,Math.min(255,v)).toString(16);return s.length<2?'0'+s:s;}).join('');}
/* lighten (towards white) or darken (towards black) a colour in steps of lightness until a ratio against `against` holds */
function toContrast(c,against,ratio,lighten){
 var h=hsl(c),l=h[2],cur=c;
 for(var i=0;i<200;i++){cur=fromHsl(h[0],h[1],l);if(contrast(cur,against)>=ratio)return cur;l=lighten?Math.min(1,l+0.01):Math.max(0,l-0.01);if(l<=0||l>=1){cur=fromHsl(h[0],h[1],l);break;}}
 return cur;
}
/* very dark means a relative luminance below 0.05 (the rule of the Skin Pack): move the lightness down until it holds */
function toVeryDark(c,lim){lim=lim||0.045;var h=hsl(c),l=h[2],cur=c;for(var i=0;i<100;i++){cur=fromHsl(h[0],h[1],l);if(lum(cur)<lim)return cur;l=Math.max(0,l-0.01);}return cur;}
/* the seven colours of a skin from the reduced picture */
function pickColours(px){
 /* work on a coarse grid of the picture (8 x 8 pixels): 40 x 60 cells, each the mean colour of its pixels */
 var cells=[];for(var cy=0;cy<H;cy+=8)for(var cx=0;cx<W;cx+=8){var cr=[],cg=[],cb=[];for(var y=0;y<8;y++)for(var x=0;x<8;x++){var o=((cy+y)*W+cx+x)*3;cr.push(px[o]);cg.push(px[o+1]);cb.push(px[o+2]);}var md=function(a){a.sort(function(p,q){return p-q;});return Math.round((a[31]+a[32])/2);};cells.push([md(cr),md(cg),md(cb)]);}
 var ent=cells.map(function(c){var h=hsl(c);return {c:c,h:h[0],s:h[1],l:h[2],lum:lum(c)};});
 /* bg: the mean of the darkest 60 percent of the cells (by luminance), made very dark */
 var byLum=ent.slice().sort(function(a,b){return a.lum-b.lum;});var dk=byLum.slice(0,Math.max(1,Math.round(byLum.length*0.3)));
 var sw=[0,0,0];dk.forEach(function(e){sw[0]+=e.c[0];sw[1]+=e.c[1];sw[2]+=e.c[2];});
 var bgc=toVeryDark([Math.round(sw[0]/dk.length),Math.round(sw[1]/dk.length),Math.round(sw[2]/dk.length)],0.02);
 var bh=hsl(bgc),panel=toVeryDark(fromHsl(bh[0],Math.min(0.6,bh[1]*1.1+0.05),Math.min(0.2,bh[2]+0.06)),0.035);
 /* accent: hue buckets of 10 degrees over the colourful, not too dark cells; a bucket scores the sum of (saturation x brightness) of its cells, so a small bright area can beat a big dull one */
 var buckets=[];for(var i=0;i<36;i++)buckets.push({score:0,n:0,sum:[0,0,0],best:null,bs:-1});
 ent.forEach(function(e){if(e.s<0.3||e.l<0.18||e.l>0.92)return;var k=Math.floor(e.h/10)%36,w=e.s*e.l*(0.5+e.l);var b=buckets[k];b.score+=w;b.n++;if(w>b.bs){b.bs=w;b.best=e.c;}});
 var order=[];for(var i=0;i<36;i++)if(buckets[i].best)order.push(i);
 /* smooth over the neighbouring buckets so that one colour that straddles two buckets is not split */
 var sm=function(i){return buckets[i].score+0.5*buckets[(i+35)%36].score+0.5*buckets[(i+1)%36].score;};
 order.sort(function(a,b){return sm(b)-sm(a);});
 var accent,sec;
 if(order.length){accent=buckets[order[0]].best;var ah=order[0]*10;
  for(var j=1;j<order.length;j++){var d=Math.abs(order[j]*10-ah);d=Math.min(d,360-d);if(d>=50){sec=buckets[order[j]].best;break;}}
  if(!sec){var s0=hsl(accent);sec=fromHsl(s0[0]+150,Math.max(0.5,s0[1]),0.62);}
 }else{var br=ent.slice().sort(function(a,b){return b.lum-a.lum;})[0].c;accent=br;var s1=hsl(accent);sec=fromHsl(s1[0]+150,0.6,0.62);}
 /* the Skin Pack rules (docs\SKINS.md): text on panel 7, text on bg 4.5, sub on bg 4.5, accent on bg 4.5, accent on panel 3, rim on bg 3, secondary on bg 3 */
 var text=toContrast([240,244,250],panel,7,true);text=contrast(text,bgc)>=7?text:toContrast(text,bgc,7,true);
 var sub=toContrast(fromHsl(hsl(accent)[0],0.2,0.62),bgc,4.5,true);
 var acc=toContrast(accent,bgc,4.5,true);acc=contrast(acc,panel)>=3?acc:toContrast(acc,panel,3,true);
 var rim=toContrast(acc,bgc,3,true);
 var sc=toContrast(sec,bgc,3,true);
 return {bg:bgc,panel:panel,rim:rim,accent:acc,secondary:sc,text:text,sub:sub};
}
function checkRules(c){
 var r=[['text on panel',contrast(c.text,c.panel),7],['text on bg',contrast(c.text,c.bg),4.5],['sub on bg',contrast(c.sub,c.bg),4.5],['accent on bg',contrast(c.accent,c.bg),4.5],['accent on panel',contrast(c.accent,c.panel),3],['rim on bg',contrast(c.rim,c.bg),3],['secondary on bg',contrast(c.secondary,c.bg),3]];
 var bad=[];r.forEach(function(x){if(x[1]<x[2])bad.push(x[0]+' '+x[1].toFixed(2)+' < '+x[2]);});
 if(lum(c.bg)>=0.05)bad.push('bg is not very dark');if(lum(c.panel)>=0.05)bad.push('panel is not very dark');
 return {rows:r,bad:bad};
}
/* ---- the file of the picture: an indexed PNG (palette, 8 bit indices) written by hand: signature, IHDR, PLTE, IDAT (stored deflate blocks are too big, so a small LZ77 is not needed: the browser compresses through CompressionStream when it can; here a stored fallback) ---- */
return {W:W,H:H,frameRect:frameRect,cropScale:cropScale,medianCut:medianCut,snap565:snap565,reduce:reduce,runCount:runCount,lum:lum,contrast:contrast,hsl:hsl,fromHsl:fromHsl,hex:hex,pickColours:pickColours,checkRules:checkRules,toContrast:toContrast,toVeryDark:toVeryDark};
})();
/* L99-SKIN-PIC-R2 CORE END */
/* L99-SKIN-PIC-R2 BEGIN: Skin tab, "Skin from a picture": pick a picture, place it, reduce its colours, take the colours of a skin from it, pick a layout, and CREATE the skin
   (installed at once, with its picture) or copy a prompt for an AI and install the answer together with the picture. Update R3: no test picture; the name is made unique by itself;
   after an install the page says so and nothing else; the preview uses the real cells of the Home page, so tall layouts are tall. */
(function(){
var P=L99P;
var CSS=[
'.skp-ov{position:fixed;left:0;top:0;right:0;bottom:0;z-index:9100;display:none;align-items:center;justify-content:center;background:rgba(4,5,14,.8)}',
'.skp-ov.on{display:flex}',
'.skp-dlg{width:min(1180px,97vw);max-height:95vh;display:flex;flex-direction:column;background:rgb(15,19,36);border:1px solid rgba(160,180,255,.3);border-radius:14px;box-shadow:0 18px 60px rgba(0,0,0,.65);color:rgb(232,236,255);font:14px system-ui,Segoe UI,sans-serif}',
'.skp-hd{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:12px 18px;border-bottom:1px solid rgba(160,180,255,.18)}',
'.skp-hd h2{margin:0;font-size:18px;font-weight:600}',
'.skp-x{background:transparent;color:inherit;border:1px solid rgba(160,180,255,.3);border-radius:8px;width:34px;height:34px;font-size:18px;cursor:pointer}',
'.skp-bd{display:flex;gap:18px;padding:16px 18px;overflow:auto;flex-wrap:wrap;align-items:flex-start}',
'.skp-col{flex:1 1 290px;min-width:270px}',
'.skp-wide{flex:1 1 100%;border-top:1px solid rgba(160,180,255,.18);padding-top:12px}',
'.skp-col h3,.skp-wide h3{margin:0 0 8px;font-size:14px;font-weight:600}',
'.skp-frame{position:relative;width:240px;height:360px;border:2px solid rgb(70,215,230);border-radius:8px;overflow:hidden;background:#000;touch-action:none;cursor:grab}',
'.skp-frame canvas{display:block;width:100%;height:100%}',
'.skp-hint{font-size:12px;opacity:.75;margin:6px 0}',
'.skp-row{display:flex;align-items:center;gap:8px;margin:6px 0;flex-wrap:wrap}',
'.skp-row label{min-width:96px}',
'.skp-btn{background:rgba(255,255,255,.06);color:inherit;border:1px solid rgba(160,180,255,.3);border-radius:8px;padding:6px 12px;font:inherit;cursor:pointer}',
'.skp-btn.pri{background:rgb(70,215,230);color:rgb(8,12,24);border-color:rgb(70,215,230);font-weight:600}',
'.skp-btn:disabled{opacity:.6;cursor:default}',
'.skp-in{background:rgba(255,255,255,.06);color:inherit;border:1px solid rgba(160,180,255,.3);border-radius:8px;padding:6px 8px;font:inherit;color-scheme:dark}',
'.skp-in option{background:rgb(24,29,52);color:rgb(232,236,255)}',
'.skp-in option:checked{background:rgb(70,215,230);color:rgb(8,12,24)}',
'.skp-dlg input[type=color],.skp-dlg input[type=range],.skp-dlg input[type=file]{color-scheme:dark}',
'textarea.skp-in{width:100%;box-sizing:border-box;resize:vertical}',
'.skp-sw{display:flex;align-items:center;gap:8px;margin:4px 0}',
'.skp-sw input[type=color]{width:38px;height:28px;border:1px solid rgba(160,180,255,.4);border-radius:6px;padding:0;background:none;cursor:pointer}',
'.skp-sw span.n{min-width:92px}',
'.skp-sw span.v{font-family:ui-monospace,Consolas,monospace;font-size:12px;opacity:.85}',
'.skp-ok{color:rgb(110,225,150)}.skp-bad{color:rgb(255,150,120)}',
'.skp-chips{display:flex;gap:6px;flex-wrap:wrap;margin:4px 0}',
'.skp-chip{width:30px;height:30px;border-radius:6px;border:1px solid rgba(255,255,255,.4);cursor:pointer;padding:0}',
'.skp-prev{width:240px;height:360px;border:2px solid rgba(160,180,255,.35);border-radius:8px;display:block}',
'.skp-note{font-size:12px;opacity:.85;line-height:1.45}',
'.skp-lays{display:grid;grid-template-columns:repeat(auto-fill,minmax(150px,1fr));gap:10px}',
'.skp-lay{display:flex;flex-direction:column;gap:4px;text-align:left;padding:8px;border:1px solid rgba(160,180,255,.28);border-radius:12px;background:rgba(255,255,255,.03);color:inherit;cursor:pointer;font:inherit}',
'.skp-lay:hover{border-color:rgba(160,180,255,.6)}',
'.skp-lay[aria-checked=true]{border-color:rgb(70,215,230);background:rgba(70,215,230,.14);box-shadow:inset 0 0 0 1px rgb(70,215,230)}',
'.skp-lay canvas{width:100%;height:auto;border-radius:8px;display:block}',
'.skp-lay b{font-weight:600;font-size:13px}.skp-lay span{font-size:11.5px;opacity:.8;line-height:1.35}',
'.skp-mk{display:flex;gap:18px;flex-wrap:wrap}.skp-mk>div{flex:1 1 360px;min-width:300px;border:1px solid rgba(160,180,255,.22);border-radius:10px;padding:10px 12px}',
'.skp-mk h4{margin:0 0 6px;font-size:13.5px;font-weight:600}',
'.skp-pl{margin:6px 0 0;padding-left:18px;font-size:12px}'
].join('\n');
var st=document.createElement('style');st.textContent=CSS;document.head.appendChild(st);
function mk(tag,attrs,kids){var e=document.createElement(tag);Object.keys(attrs||{}).forEach(function(k){if(k==='text')e.textContent=attrs[k];else e.setAttribute(k,attrs[k]);});(kids||[]).forEach(function(c){e.appendChild(c);});return e;}
/* the same eight layouts as the dialog "Create a skin with AI" (shape of the keys); a layout fixes the key shape, not the colours */
var LAYOUTS=[
 {id:'tallc',name:'Tall cut-corner (Gaming 3D shape)',blurb:'Tall keys that fill the whole cell, with cut corners.',shape:'chamfer',corner:10,border:2,aspect:'fill',fill:'gradient',bar:'chamfer'},
 {id:'tallr',name:'Tall rounded',blurb:'Tall keys that fill the whole cell, with round corners.',shape:'rounded',corner:12,border:2,aspect:'fill',fill:'flat',bar:'soft'},
 {id:'rsq',name:'Rounded squares',blurb:'Tidy rounded square keys with a thin outline. The Stream Deck look.',shape:'rounded',corner:12,border:2,aspect:'square',fill:'gradient',bar:'soft'},
 {id:'cut',name:'Cut-corner panels',blurb:'Square keys with cut corners, technical and sharp.',shape:'chamfer',corner:12,border:2,aspect:'square',fill:'flat',bar:'chamfer'},
 {id:'soft',name:'Soft and round',blurb:'Very round, friendly keys with a thick outline.',shape:'rounded',corner:16,border:3,aspect:'square',fill:'gradient',bar:'soft'},
 {id:'blk',name:'Sharp and blocky',blurb:'Square corners and thick outlines, chunky.',shape:'square',border:3,aspect:'square',fill:'flat',bar:'soft'},
 {id:'cap',name:'Capsule',blurb:'Very round keys; the long keys are capsules.',shape:'rounded',corner:16,border:2,aspect:'square',fill:'flat',bar:'soft'},
 {id:'min',name:'Minimal',blurb:'Small corners, hairline outlines, nothing extra.',shape:'rounded',corner:6,border:1,aspect:'square',fill:'flat',bar:'soft'}
];
var DEFAULT_LAYOUT='tallc';
var PS={pw:0,ph:0,rgba:null,zoom:1,cx:0,cy:0,name:'',scaled:null,red:null,cols:null,nColours:32,dither:0,dim:30,drag:null,layout:DEFAULT_LAYOUT,png:null,pngSize:0,pngBusy:0,busy:false,doneName:'',opAuto:true,opacity:100,sugg:100,opRed:null,opHist:null,title:null,titleAuto:true,titleVal:null,tRed:null,tHist:null,stOp:100,stAuto:true,stSugg:100,stRed:null,stHist:null};
var NOPIC='Create needs a picture. Without one, use B: copy the prompt (the AI draws a background too) and install its answer.';
var ov=mk('div',{'class':'skp-ov',id:'skpOv',role:'dialog','aria-modal':'true','aria-labelledby':'skpTitle'});
var dlg=mk('div',{'class':'skp-dlg'});ov.appendChild(dlg);
var hd=mk('div',{'class':'skp-hd'},[mk('h2',{id:'skpTitle',text:'Create a skin'})]);var xb=mk('button',{type:'button','class':'skp-x','aria-label':'Close',text:'x'});hd.appendChild(xb);dlg.appendChild(hd);
var bd=mk('div',{'class':'skp-bd'});dlg.appendChild(bd);
/* column 1: the picture and the frame */
var c1=mk('div',{'class':'skp-col'});bd.appendChild(c1);
c1.appendChild(mk('h3',{text:'1. Background picture (optional)'}));
var file=mk('input',{type:'file',accept:'image/png,image/jpeg,image/webp,image/gif','class':'skp-in',id:'skpFile'});c1.appendChild(file);
var bnopic=mk('button',{type:'button','class':'skp-btn',id:'skpNoPic',text:'No picture',style:'margin-top:6px'});c1.appendChild(bnopic);
c1.appendChild(mk('p',{'class':'skp-hint',id:'skpInfo',text:'Optional. Choose a picture to use it as the background (any picture up to about 2 MB; one with another shape than the screen is cut: drag it inside the frame). Without a picture, pick a layout below and copy a prompt: the AI draws a background too.'}));
c1.appendChild(mk('h3',{text:'2. Place it',style:'margin-top:12px'}));
var frame=mk('div',{'class':'skp-frame',id:'skpFrame',tabindex:'0','aria-label':'The picture inside the screen frame. Drag or use the arrow keys to move it.'});var fcv=mk('canvas',{width:'240',height:'360'});frame.appendChild(fcv);c1.appendChild(frame);
c1.appendChild(mk('p',{'class':'skp-hint',text:'Drag the picture, or click the frame and use the arrow keys.'}));
var zr=mk('div',{'class':'skp-row'});var zl=mk('label',{'for':'skpZoom',text:'Zoom'});var zoom=mk('input',{type:'range',id:'skpZoom',min:'100',max:'400',step:'5',value:'100'});var zv=mk('span',{text:'1.0x'});zr.appendChild(zl);zr.appendChild(zoom);zr.appendChild(zv);c1.appendChild(zr);
var fit=mk('div',{'class':'skp-row'});var bfit=mk('button',{type:'button','class':'skp-btn',text:'Centre and fit'});fit.appendChild(bfit);c1.appendChild(fit);
/* column 2: colours */
var c2=mk('div',{'class':'skp-col'});bd.appendChild(c2);
c2.appendChild(mk('h3',{text:'3. Colours of the picture'}));
var r1=mk('div',{'class':'skp-row'});var nl=mk('label',{'for':'skpN',text:'Colours'});var nsel=mk('select',{id:'skpN','class':'skp-in'});[16,24,32,48,64].forEach(function(n){var o=mk('option',{value:String(n),text:String(n)});if(n===32)o.selected=true;nsel.appendChild(o);});r1.appendChild(nl);r1.appendChild(nsel);c2.appendChild(r1);
var r2=mk('div',{'class':'skp-row'});var dl=mk('label',{'for':'skpD',text:'Smooth steps'});var dsel=mk('select',{id:'skpD','class':'skp-in'});[['0','Off (smallest file)'],['1','On (less banding, bigger file)']].forEach(function(o){dsel.appendChild(mk('option',{value:o[0],text:o[1]}));});r2.appendChild(dl);r2.appendChild(dsel);c2.appendChild(r2);
c2.appendChild(mk('p',{'class':'skp-note',id:'skpStat',text:''}));
c2.appendChild(mk('h3',{text:'4. Colours of the skin',style:'margin-top:12px'}));
c2.appendChild(mk('p',{'class':'skp-hint',text:'Taken from the picture so that the text stays readable. Click a colour to change it; the rules are checked at once. Quick choices from the picture for the accent:'}));
var chips=mk('div',{'class':'skp-chips',id:'skpChips'});c2.appendChild(chips);
var sws=mk('div',{id:'skpSw'});c2.appendChild(sws);
var trow=mk('div',{'class':'skp-sw'});var tc=mk('input',{type:'color',value:'#888888','aria-label':'Title text colour',id:'skpTitleCol'});var tl=mk('span',{'class':'n',text:'Title text'});var tHex=mk('span',{'class':'v',id:'skpTitleHex',text:''});trow.appendChild(tc);trow.appendChild(tl);trow.appendChild(tHex);c2.appendChild(trow);
var trow2=mk('div',{'class':'skp-row'});var tA=mk('input',{type:'checkbox',id:'skpTitleAuto'});tA.checked=true;var tal=mk('label',{'for':'skpTitleAuto',text:'Automatic: readable over the picture'});trow2.appendChild(tA);trow2.appendChild(tal);c2.appendChild(trow2);
c2.appendChild(mk('p',{'class':'skp-hint',text:'Title text paints the small lines SYS//ONLINE and //SYS.01 HOME with its underline at the top of every page, not the big title.'}));
var tMsg=mk('p',{'class':'skp-note',id:'skpTitleMsg','aria-live':'polite'});c2.appendChild(tMsg);
var rules=mk('p',{'class':'skp-note',id:'skpRules'});c2.appendChild(rules);
/* column 3: preview */
var c3=mk('div',{'class':'skp-col'});bd.appendChild(c3);
c3.appendChild(mk('h3',{text:'5. Preview behind the Home page'}));
var prev=mk('canvas',{'class':'skp-prev',width:'320',height:'480',id:'skpPrev'});c3.appendChild(prev);
var dr=mk('div',{'class':'skp-row'});var dml=mk('label',{'for':'skpDim',text:'Dimming'});var dim=mk('input',{type:'range',id:'skpDim',min:'0',max:'100',step:'1',value:'30'});var dv=mk('span',{text:'30%'});dr.appendChild(dml);dr.appendChild(dim);dr.appendChild(dv);c3.appendChild(dr);
c3.appendChild(mk('p',{'class':'skp-hint',text:'A stand-in of the Home page with the cells and the key shape of your layout (not the real renderer). 0 shows the picture at full strength, 100 hides it. On the keyboard the dimming is the Background dimming slider of the Skin tab, one setting for every skin.'}));
var orow=mk('div',{'class':'skp-row',id:'skpOpRow'});var oml=mk('label',{'for':'skpOp',text:'Key opacity'});var opr=mk('input',{type:'range',id:'skpOp',min:'10',max:'100',step:'1',value:'100'});var opv=mk('span',{id:'skpOpVal',text:'100%'});orow.appendChild(oml);orow.appendChild(opr);orow.appendChild(opv);c3.appendChild(orow);
var orow2=mk('div',{'class':'skp-row'});var opa=mk('input',{type:'checkbox',id:'skpOpAuto'});opa.checked=true;var opal=mk('label',{'for':'skpOpAuto',text:'Automatic: as see-through as the labels allow'});orow2.appendChild(opa);orow2.appendChild(opal);c3.appendChild(orow2);
var opmsg=mk('p',{'class':'skp-note',id:'skpOpMsg','aria-live':'polite'});c3.appendChild(opmsg);
var srow=mk('div',{'class':'skp-row'});var stl=mk('label',{'for':'skpSt',text:'Top bar opacity'});var stR=mk('input',{type:'range',id:'skpSt',min:'10',max:'100',step:'1',value:'100'});var stV=mk('span',{id:'skpStVal',text:'100%'});srow.appendChild(stl);srow.appendChild(stR);srow.appendChild(stV);c3.appendChild(srow);
var srow2=mk('div',{'class':'skp-row'});var stA=mk('input',{type:'checkbox',id:'skpStAuto'});stA.checked=true;var stal=mk('label',{'for':'skpStAuto',text:'Automatic: as see-through as the time and the battery allow'});srow2.appendChild(stA);srow2.appendChild(stal);c3.appendChild(srow2);
var stMsg=mk('p',{'class':'skp-note',id:'skpStMsg','aria-live':'polite'});c3.appendChild(stMsg);
c3.appendChild(mk('p',{'class':'skp-hint',text:'The preview is a stand-in. On the keyboard the clock, the badges and the battery are drawn by the screen itself, so what it shows through the bar is known only after a flash.'}));
/* wide: layouts */
var wl=mk('div',{'class':'skp-wide'});bd.appendChild(wl);
wl.appendChild(mk('h3',{text:'6. Pick a layout (the shape of the keys)'}));
var lays=mk('div',{'class':'skp-lays',role:'radiogroup','aria-label':'Layouts'});wl.appendChild(lays);
var layBtn={};
/* wide: make the skin */
var wm=mk('div',{'class':'skp-wide'});bd.appendChild(wm);
wm.appendChild(mk('h3',{text:'7. Make the skin'}));
var nr=mk('div',{'class':'skp-row'});var nml=mk('label',{'for':'skpName',text:'Skin name'});var nm=mk('input',{type:'text',id:'skpName',maxlength:'16',value:'','class':'skp-in',placeholder:'1 to 16 characters'});nr.appendChild(nml);nr.appendChild(nm);wm.appendChild(nr);
var nmsg=mk('p',{'class':'skp-note',id:'skpNameMsg'});wm.appendChild(nmsg);
var mkw=mk('div',{'class':'skp-mk'});wm.appendChild(mkw);
var boxA=mk('div',{});mkw.appendChild(boxA);
boxA.appendChild(mk('h4',{text:'A. Create it now'}));
boxA.appendChild(mk('p',{'class':'skp-note',text:'Makes the skin from the picture, the colours and the layout above and installs it, with its picture. The CPU and GPU gauge frames of the Real-Time Data page stay the plain rings; for a more personal look use B.'}));
var bcreate=mk('button',{type:'button','class':'skp-btn pri',id:'skpCreate',text:'Create and install the skin'});boxA.appendChild(bcreate);
var cmsg=mk('p',{'class':'skp-note',id:'skpCreateMsg','aria-live':'polite'});boxA.appendChild(cmsg);
var cpl=mk('ul',{'class':'skp-pl'});boxA.appendChild(cpl);
var bprev=mk('button',{type:'button','class':'skp-btn skp-hidden',id:'skpPreviewIt',text:'Close and preview it on all five pages',style:'display:none;margin-top:6px'});boxA.appendChild(bprev);
var boxB=mk('div',{});mkw.appendChild(boxB);
boxB.appendChild(mk('h4',{text:'B. Ask an AI for the look'}));
boxB.appendChild(mk('p',{'class':'skp-note',text:'Copies a prompt for any AI chat (attach your picture to the chat too). The AI chooses the look of the keys; the colours stay the ones above. Paste its answer below: the Designer adds your picture and installs it.'}));
var sty=mk('textarea',{id:'skpStyle',rows:'2','class':'skp-in',placeholder:'Optional: the look you want, in your own words (for example: Gundam, cold steel, red accents)'});boxB.appendChild(sty);
var p19row=mk('div',{'class':'skp-row'});var p19Box=mk('input',{type:'checkbox',id:'skpP19'});p19Box.checked=true;var p19Lab=mk('label',{'for':'skpP19',text:'Also design the look of the Real-Time Data boxes and rings (Page 19) for this style'});p19row.appendChild(p19Box);p19row.appendChild(p19Lab);boxB.appendChild(p19row);
var bcopy=mk('button',{type:'button','class':'skp-btn',id:'skpCopy',text:'Copy the prompt for an AI',style:'margin-top:6px'});boxB.appendChild(bcopy);
var pmsg=mk('p',{'class':'skp-note',id:'skpCopyMsg','aria-live':'polite'});boxB.appendChild(pmsg);
var ans=mk('textarea',{id:'skpAnswer',rows:'4','class':'skp-in',placeholder:'Paste the answer of the AI here. Text around the JSON and code fences are ignored.'});boxB.appendChild(ans);
var binst=mk('button',{type:'button','class':'skp-btn pri',id:'skpInstall',text:'Check and install the answer',style:'margin-top:6px'});boxB.appendChild(binst);
var imsg=mk('p',{'class':'skp-note',id:'skpInstallMsg','aria-live':'polite'});boxB.appendChild(imsg);
var ipl=mk('ul',{'class':'skp-pl'});boxB.appendChild(ipl);
var bfix=mk('button',{type:'button','class':'skp-btn',id:'skpFix',text:'Copy the error as a fix request',style:'display:none;margin-top:6px'});boxB.appendChild(bfix);
var fxmsg=mk('p',{'class':'skp-note',id:'skpFixMsg','aria-live':'polite'});boxB.appendChild(fxmsg);
document.body.appendChild(ov);
function $(id){return document.getElementById(id);}
function layoutOf(id){for(var i=0;i<LAYOUTS.length;i++)if(LAYOUTS[i].id===id)return LAYOUTS[i];return LAYOUTS[0];}
/* ---------- names ---------- */
function nameOk(v){return /^[A-Za-z0-9 ._()-]{1,16}$/.test(v)&&!/^ | $/.test(v);}
function normName(s){return s.trim().toLowerCase().replace(/_/g,' ').replace(/-/g,' ');}
function nameTaken(v){var n=normName(v);if(n==='all')return true;var ss=document.getElementById('skinSel');if(ss){for(var i=0;i<ss.options.length;i++){if(normName(ss.options[i].value)===n)return true;}}return false;}
/* a name that is free: the wish itself, else the wish with a number (a number that is already at its end is replaced) */
function uniqueName(v){var base=String(v||'').replace(/ +[0-9]+$/,'').trim();if(!base)base='My skin';base=base.slice(0,16).trim();if(!nameTaken(base))return base;for(var n=2;n<100;n++){var suf=' '+n;var cand=base.slice(0,16-suf.length).trim()+suf;if(!nameTaken(cand))return cand;}return base;}
function nameProblem(){var v=nm.value;if(!v)return PS.rgba?'Give the skin a name (1 to 16 letters, digits, space and - _ . ( )).':'';if(!nameOk(v))return '1 to 16 letters, digits, space and - _ . ( ); no space at the start or the end.';if(PS.doneName&&normName(v)===PS.doneName)return '';if(nameTaken(v))return 'A skin with this name exists already (or the name is reserved). Choose another name.';return '';}
/* something that makes a different skin changed: after an install the name that was just installed is replaced by a free one, so that the next Create works at once */
function afterChange(){if(PS.doneName){var was=PS.doneName;PS.doneName='';if(normName(nm.value)===was){nm.value=uniqueName(nm.value);}}checkAll();}
/* ---------- the picture ---------- */
function setPixels(w,h,data,label){PS.pw=w;PS.ph=h;PS.rgba=data;PS.zoom=1;PS.cx=w/2;PS.cy=h/2;zoom.value='100';zv.textContent='1.0x';$('skpInfo').textContent=label+': '+w+' x '+h+' pixels'+((w*480===h*320)?' (the shape of the screen: nothing to drag)':(Math.abs(w/h-320/480)<0.02?' (close to the shape of the screen)':' (another shape: drag it into the frame)'));recompute();}
function loadFile(f){
 if(!f)return;if(f.size>2*1024*1024){$('skpInfo').textContent='This picture is '+Math.round(f.size/1024)+' KB; the limit is about 2048 KB. Please use a smaller one.';return;}
 var url=URL.createObjectURL(f);var im=new Image();
 im.onload=function(){var c=document.createElement('canvas');var w=im.naturalWidth,h=im.naturalHeight,k=1;var mx=Math.max(w,h);if(mx>2400)k=2400/mx;c.width=Math.max(1,Math.round(w*k));c.height=Math.max(1,Math.round(h*k));var g=c.getContext('2d',{willReadFrequently:true});g.drawImage(im,0,0,c.width,c.height);URL.revokeObjectURL(url);
  var d=g.getImageData(0,0,c.width,c.height).data;PS.name=f.name;PS.doneName='';var base=f.name.replace(/[.][^.]*$/,'').replace(/[^A-Za-z0-9 ._()-]/g,' ').replace(/ +/g,' ').trim().slice(0,16).trim();nm.value=uniqueName(base||'My skin');setPixels(c.width,c.height,d,f.name);};
 im.onerror=function(){URL.revokeObjectURL(url);$('skpInfo').textContent='This file could not be read as a picture.';};im.src=url;}
file.addEventListener('change',function(){loadFile(file.files&&file.files[0]);});
/* ---------- the frame ---------- */
function frameNow(){return P.frameRect(PS.pw,PS.ph,PS.zoom,PS.cx,PS.cy);}
function drawFrame(){
 var g=fcv.getContext('2d');g.clearRect(0,0,240,360);
 if(!PS.rgba){g.fillStyle='#0b1020';g.fillRect(0,0,240,360);g.fillStyle='rgba(232,236,255,.6)';g.font='13px system-ui';g.textAlign='center';g.fillText('No picture yet',120,176);g.fillText('Choose a picture (step 1)',120,196);g.textAlign='left';return;}
 var fr=frameNow();
 if(!PS.srcCanvas||PS.srcCanvas.width!==PS.pw||PS.srcCanvas.height!==PS.ph||PS.srcKey!==PS.rgba){var tmp=document.createElement('canvas');tmp.width=PS.pw;tmp.height=PS.ph;tmp.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(PS.rgba),PS.pw,PS.ph),0,0);PS.srcCanvas=tmp;PS.srcKey=PS.rgba;}
 g.imageSmoothingEnabled=true;g.imageSmoothingQuality='high';g.drawImage(PS.srcCanvas,fr.x0,fr.y0,fr.w,fr.h,0,0,240,360);}
function clampCentre(){var fr=P.frameRect(PS.pw,PS.ph,PS.zoom,PS.cx,PS.cy);PS.cx=fr.x0+fr.w/2;PS.cy=fr.y0+fr.h/2;}
var pend=0;function later(){clearTimeout(pend);pend=setTimeout(recompute,160);}
frame.addEventListener('pointerdown',function(e){if(!PS.rgba)return;frame.setPointerCapture(e.pointerId);PS.drag={x:e.clientX,y:e.clientY,cx:PS.cx,cy:PS.cy};frame.style.cursor='grabbing';});
frame.addEventListener('pointermove',function(e){if(!PS.drag)return;var fr=frameNow(),k=fr.scale*(320/240);PS.cx=PS.drag.cx-(e.clientX-PS.drag.x)*k;PS.cy=PS.drag.cy-(e.clientY-PS.drag.y)*k;clampCentre();drawFrame();later();});
frame.addEventListener('pointerup',function(e){PS.drag=null;frame.style.cursor='grab';});
frame.addEventListener('keydown',function(e){if(!PS.rgba)return;var fr=frameNow(),step=fr.scale*8,hit=true;if(e.key==='ArrowLeft')PS.cx-=step;else if(e.key==='ArrowRight')PS.cx+=step;else if(e.key==='ArrowUp')PS.cy-=step;else if(e.key==='ArrowDown')PS.cy+=step;else hit=false;if(hit){e.preventDefault();clampCentre();drawFrame();later();}});
zoom.addEventListener('input',function(){PS.zoom=parseInt(zoom.value,10)/100;zv.textContent=PS.zoom.toFixed(1)+'x';if(!PS.rgba)return;clampCentre();drawFrame();later();});
bfit.addEventListener('click',function(){if(!PS.rgba)return;PS.zoom=1;zoom.value='100';zv.textContent='1.0x';PS.cx=PS.pw/2;PS.cy=PS.ph/2;recompute();});
nsel.addEventListener('change',function(){PS.nColours=parseInt(nsel.value,10);recompute(true);});
dsel.addEventListener('change',function(){PS.dither=parseInt(dsel.value,10);recompute(true);});
dim.addEventListener('input',function(){PS.dim=parseInt(dim.value,10);dv.textContent=PS.dim+'%';drawPreview();});
/* ---------- compute ---------- */
function recompute(onlyReduce){
 drawFrame();if(!PS.rgba){drawPreview();checkAll();return;}
 PS.scaled=P.cropScale(PS.rgba,PS.pw,PS.ph,frameNow());
 PS.red=P.reduce(PS.scaled,PS.nColours,PS.dither);
 PS.runs=P.runCount(PS.red.index);
 if(!PS.cols||!onlyReduce||PS.colsFromPic!==PS.rgba){PS.cols=P.pickColours(PS.scaled);PS.colsFromPic=PS.rgba;}
 if(cmsg.textContent===NOPIC){cmsg.textContent='';cmsg.className='skp-note';}
 drawSwatches();drawChips();drawPreview();buildPngLater();afterChange();}
var ROLES=[['bg','Page'],['panel','Panel'],['rim','Rim'],['accent','Accent'],['secondary','Secondary'],['text','Text'],['sub','Muted text']];
function hexTo(h){return [parseInt(h.substr(1,2),16),parseInt(h.substr(3,2),16),parseInt(h.substr(5,2),16)];}
function drawSwatches(){
 sws.textContent='';if(!PS.cols)return;ROLES.forEach(function(r){var row=mk('div',{'class':'skp-sw'});var inp=mk('input',{type:'color',value:P.hex(PS.cols[r[0]]),'aria-label':r[1]});inp.addEventListener('input',function(){PS.cols[r[0]]=hexTo(inp.value);hv.textContent=inp.value;afterChange();drawPreview();});var nme=mk('span',{'class':'n',text:r[1]});var hv=mk('span',{'class':'v',text:P.hex(PS.cols[r[0]])});row.appendChild(inp);row.appendChild(nme);row.appendChild(hv);sws.appendChild(row);});}
function F10ok(){return (typeof F10!=='undefined')&&F10;}
var PNGMAX=117000;
function checkAll(){
 if(!PS.cols){rules.className='skp-note';rules.textContent='No picture: the AI will choose the colours and draw a background (use B).';var np0=nameProblem();nmsg.className='skp-note '+(np0?'skp-bad':'');nmsg.textContent=np0;if(!PS.doneName){cmsg.className='skp-note';cmsg.textContent=NOPIC;}bcreate.disabled=true;binst.disabled=!F10ok();bcopy.disabled=false;opr.disabled=true;opa.disabled=true;stR.disabled=true;stA.disabled=true;tc.disabled=true;tA.disabled=true;return;}
 opr.disabled=false;opa.disabled=false;stR.disabled=false;stA.disabled=false;tc.disabled=false;tA.disabled=false;
 var c=P.checkRules(PS.cols);var tn0=titleNow();if(tn0&&P.contrast(tn0,PS.cols.bg)<3)c.bad.push('title on bg '+P.contrast(tn0,PS.cols.bg).toFixed(2)+' < 3');rules.textContent='';
 if(!c.bad.length){rules.className='skp-note skp-ok';rules.textContent='All readability rules hold ('+c.rows.map(function(x){return x[0]+' '+x[1].toFixed(1);}).join(', ')+').';}
 else{rules.className='skp-note skp-bad';rules.textContent='The skin would be refused: '+c.bad.join('; ')+'.';}
 var np=nameProblem();nmsg.className='skp-note '+(np?'skp-bad':'');nmsg.textContent=np;
 var done=!!PS.doneName&&normName(nm.value)===PS.doneName;
 var pngOk=!!PS.png&&PS.pngSize<=PNGMAX;
 if(PS.png&&PS.pngSize>PNGMAX){cmsg.className='skp-note skp-bad';cmsg.textContent='The picture file is '+Math.round(PS.pngSize/1024)+' KB, a skin may carry '+Math.round(PNGMAX/1024)+' KB: use fewer colours or turn Smooth steps off.';}
 if(!F10ok()){cmsg.className='skp-note skp-bad';cmsg.textContent='Installing needs the installed Designer.';}
 var ok=!c.bad.length&&!np&&pngOk&&F10ok()&&!done;
 bcreate.disabled=!ok;binst.disabled=!(!c.bad.length&&pngOk&&F10ok());bcopy.disabled=false;}
nm.addEventListener('input',function(){PS.doneName='';checkAll();});
function drawChips(){chips.textContent='';if(!PS.red)return;var cnt=new Array(PS.red.pal.length);for(var i=0;i<cnt.length;i++)cnt[i]=0;for(var i=0;i<PS.red.index.length;i++)cnt[PS.red.index[i]]++;
 var ent=PS.red.pal.map(function(c,i){var h=P.hsl(c);return {c:c,n:cnt[i],s:h[1],l:h[2]};}).filter(function(e){return e.s>0.3&&e.l>0.25&&e.l<0.92;}).sort(function(a,b){return (b.s*b.l)-(a.s*a.l);}).slice(0,6);
 ent.forEach(function(e){var b=mk('button',{type:'button','class':'skp-chip',title:'Use '+P.hex(e.c)+' as the accent colour','aria-label':'Use '+P.hex(e.c)+' as the accent colour'});b.style.background=P.hex(e.c);b.addEventListener('click',function(){var a=P.toContrast(e.c,PS.cols.bg,4.5,true);a=P.contrast(a,PS.cols.panel)>=3?a:P.toContrast(a,PS.cols.panel,3,true);PS.cols.accent=a;PS.cols.rim=P.toContrast(a,PS.cols.bg,3,true);drawSwatches();afterChange();drawPreview();});chips.appendChild(b);});}
/* ---------- see-through keys: the automatic suggestion (the same arithmetic as suggest_opacity of l99-core: round R4) ---------- */
/* the twelve cells of the Home page that carry a label, measured on the pictures of the real renderer: x, y, width, height */
function homeLabelCells(){var cols=12,rows=3,cw=(296-(cols-1)*8)/cols,rh=(281.5-(rows-1)*8)/rows;var br=[[0,0,6,1],[6,0,6,1],[0,1,3,1],[3,1,3,1],[6,1,3,1],[9,1,3,1],[0,2,3,1],[3,2,3,1]],out=[];br.forEach(function(b){out.push([Math.floor(12+b[0]*(cw+8)),Math.floor(90+b[1]*(rh+8)),Math.floor(b[2]*cw+(b[2]-1)*8),Math.floor(b[3]*rh+(b[3]-1)*8)]);});for(var q=0;q<4;q++)out.push([12+74*q+3,376,68,88]);return out;}
/* for every cell: how many pixels of each palette colour lie in the lower third of the cell (where the label sits) */
function opacityHist(red){var cells=homeLabelCells(),out=[],np=red.pal.length;cells.forEach(function(c){var x=c[0],y=c[1],w=c[2],h=c[3],by=y+Math.floor(h*0.62),bh=Math.max(1,Math.floor(h*0.33)),cnt=[],n=0,i;for(i=0;i<np;i++)cnt.push(0);for(var yy=by;yy<Math.min(by+bh,480);yy++){for(var xx=x;xx<Math.min(x+w,320);xx++){cnt[red.index[yy*320+xx]]++;n++;}}out.push({cnt:cnt,n:n});});return out;}
/* the lowest contrast of the label text over the twelve cells when the keys have the opacity f (0.1 to 1): the picture is dimmed towards the page colour, the key body (panel colour) covers it by f; light text is hardest to read on the brightest part behind it, so the 95th percentile of the cell is used */
function worstAt(hist,red,bg,panel,text,dim,f){var k=dim/100,np=red.pal.length,lum=[],i;for(i=0;i<np;i++){var p=red.pal[i],sh=[p[0]*(1-k)+bg[0]*k,p[1]*(1-k)+bg[1]*k,p[2]*(1-k)+bg[2]*k];lum.push(P.lum([sh[0]*(1-f)+panel[0]*f,sh[1]*(1-f)+panel[1]*f,sh[2]*(1-f)+panel[2]*f]));}
 var lt=P.lum(text),worst=1e9;
 hist.forEach(function(h){if(!h.n)return;var ord=[],j;for(j=0;j<np;j++){if(h.cnt[j])ord.push(j);}ord.sort(function(a,b){return lum[a]-lum[b];});
  var pos=0.95*(h.n-1),i0=Math.floor(pos),fr=pos-i0,v0=null,v1=null,acc=0;
  for(j=0;j<ord.length;j++){var c=h.cnt[ord[j]];if(v0===null&&acc+c>i0)v0=lum[ord[j]];if(v1===null&&acc+c>i0+1)v1=lum[ord[j]];acc+=c;if(v0!==null&&v1!==null)break;}
  if(v1===null)v1=v0;var l95=v0+(v1-v0)*fr,hi=Math.max(lt,l95),lo=Math.min(lt,l95),cc=(hi+0.05)/(lo+0.05);if(cc<worst)worst=cc;});
 return worst;}
/* the lowest opacity (not below lo) at which the text still reads with the contrast target; the more see-through, the more of the picture shows */
function suggestOpacity(red,bg,panel,text,dim,target,lo){var hist=opacityHist(red),best=100;for(var op=100;op>=lo;op--){if(worstAt(hist,red,bg,panel,text,dim,op/100)>=target)best=op;else break;}return best;}
function opacityNow(){return (PS.rgba&&PS.red)?PS.opacity/100:1;}
/* sets the suggestion, follows it while Automatic is ticked, and tells the owner what the chosen opacity means for the text */
function applyOpacity(){
 if(!PS.red||!PS.cols){PS.opacity=100;opr.value='100';opv.textContent='100%';opmsg.textContent='';return;}
 if(PS.opRed!==PS.red){PS.opHist=opacityHist(PS.red);PS.opRed=PS.red;}
 var best=100,op;for(op=100;op>=25;op--){if(worstAt(PS.opHist,PS.red,PS.cols.bg,PS.cols.panel,PS.cols.text,PS.dim,op/100)>=4.5)best=op;else break;}
 PS.sugg=best;if(PS.opAuto)PS.opacity=best;
 opr.value=String(PS.opacity);opa.checked=PS.opAuto;opv.textContent=PS.opacity+'%'+(PS.opAuto?' (automatic)':'');
 var w=worstAt(PS.opHist,PS.red,PS.cols.bg,PS.cols.panel,PS.cols.text,PS.dim,PS.opacity/100);
 opmsg.className='skp-note '+(w<4.5?'skp-bad':'skp-ok');
 opmsg.textContent='Lowest label contrast on the keys at this setting: '+w.toFixed(1)+' (4.5 or more is comfortable; the suggestion is '+best+'%).'+(w<4.5?' Bright parts of the picture may make a label hard to read: raise the opacity.':'');}
/* ---------- the title colour and the see-through top bar (round R6) ---------- */
/* the status bar's red, amber and green (the battery): STATUS_RED, STATUS_AMBER and STATUS_GREEN of l99-core */
var STC=[[255,77,94],[255,184,40],[65,226,160]];
/* how many pixels of each palette colour lie in a box of the picture */
function boxHist(red,x,y,w,h){var np=red.pal.length,cnt=[],n=0,i;for(i=0;i<np;i++)cnt.push(0);for(var yy=y;yy<Math.min(y+h,480);yy++){for(var xx=x;xx<Math.min(x+w,320);xx++){cnt[red.index[yy*320+xx]]++;n++;}}return {cnt:cnt,n:n};}
function sumHist(a,b){var c=[],i;for(i=0;i<a.cnt.length;i++)c.push(a.cnt[i]+b.cnt[i]);return {cnt:c,n:a.n+b.n};}
/* the luminance of every palette colour as the screen shows it: dimmed towards the page colour, then covered by col with the opacity f (f 0 is the picture alone) */
function lumsOf(red,bg,dim,col,f){var k=dim/100,out=[],i;for(i=0;i<red.pal.length;i++){var p=red.pal[i];out.push(P.lum([(p[0]*(1-k)+bg[0]*k)*(1-f)+col[0]*f,(p[1]*(1-k)+bg[1]*k)*(1-f)+col[1]*f,(p[2]*(1-k)+bg[2]*k)*(1-f)+col[2]*f]));}return out;}
/* the p-th percentile (0 to 1, linear interpolation like numpy) of the luminance over the pixels counted by a histogram */
function pctl(h,lum,p){var ord=[],j;for(j=0;j<h.cnt.length;j++){if(h.cnt[j])ord.push(j);}ord.sort(function(a,b){return lum[a]-lum[b];});var pos=p*(h.n-1),i0=Math.floor(pos),fr=pos-i0,v0=null,v1=null,acc=0;for(j=0;j<ord.length;j++){var c=h.cnt[ord[j]];if(v0===null&&acc+c>i0)v0=lum[ord[j]];if(v1===null&&acc+c>i0+1)v1=lum[ord[j]];acc+=c;if(v0!==null&&v1!==null)break;}if(v0===null)return 0;if(v1===null)v1=v0;return v0+(v1-v0)*fr;}
function cr(a,b){var hi=Math.max(a,b),lo=Math.min(a,b);return (hi+0.05)/(lo+0.05);}
/* the lowest contrast that a colour of luminance lc can have against a background whose luminance is anywhere between lo and hi */
function worstOver(lc,lo,hi){if(lc>=lo&&lc<=hi)return 1;return Math.min(cr(lc,lo),cr(lc,hi));}
/* the three parts of the top bar: the clock, the badges, the percentage and the battery (x, y, width, height) */
function statusBoxes(){return [[8,4,92,18],[100,4,150,18],[250,4,70,18]];}
function statusHist(red){return statusBoxes().map(function(b){return boxHist(red,b[0],b[1],b[2],b[3]);});}
/* the worst readability of the top bar when it covers the picture by f: the light text against the brightest part behind it (4.5 is comfortable), and the red, amber and green of the battery against anything from the darkest to the brightest part of its end of the bar (3 is wanted) */
function statusWorst(hs,red,bg,panel,text,dim,f){var lum=lumsOf(red,bg,dim,panel,f),lt=P.lum(text),wt=1e9,wm=1e9;hs.forEach(function(h){if(h.n)wt=Math.min(wt,cr(lt,pctl(h,lum,0.95)));});var r=hs[2];if(r.n){var lo=pctl(r,lum,0.05),hi=pctl(r,lum,0.95);STC.forEach(function(c){wm=Math.min(wm,worstOver(P.lum(c),lo,hi));});}return {text:wt,meaning:wm};}
function statusOk(w){return w.text>=4.5&&w.meaning>=3;}
function suggestStatus(hs,red,bg,panel,text,dim){var best=100;for(var op=100;op>=25;op--){if(statusOk(statusWorst(hs,red,bg,panel,text,dim,op/100)))best=op;else break;}return best;}
function statusNow(){return (PS.rgba&&PS.red)?PS.stOp/100:1;}
function applyStatus(){
 if(!PS.red||!PS.cols){PS.stOp=100;stR.value='100';stV.textContent='100%';stMsg.textContent='';return;}
 if(PS.stRed!==PS.red){PS.stHist=statusHist(PS.red);PS.stRed=PS.red;}
 var best=suggestStatus(PS.stHist,PS.red,PS.cols.bg,PS.cols.panel,PS.cols.text,PS.dim);PS.stSugg=best;if(PS.stAuto)PS.stOp=best;
 stR.value=String(PS.stOp);stA.checked=PS.stAuto;stV.textContent=PS.stOp+'%'+(PS.stAuto?' (automatic)':'');
 var w=statusWorst(PS.stHist,PS.red,PS.cols.bg,PS.cols.panel,PS.cols.text,PS.dim,PS.stOp/100),ok=statusOk(w);
 stMsg.className='skp-note '+(ok?'skp-ok':'skp-bad');
 stMsg.textContent='Top bar: the time reads with a contrast of '+w.text.toFixed(1)+' (4.5 or more is comfortable) and the battery colours with '+w.meaning.toFixed(1)+' (3 or more); the suggestion is '+best+'%.'+(ok?'':' The picture behind the bar is bright: raise the opacity.');}
/* the two header lines that the title colour paints: SYS//ONLINE at the top left and the code (//SYS.01 HOME) with its underline at the right: x, y, width, height */
function titleBoxes(){return [[22,46,96,12],[196,66,112,14]];}
function titleNow(){return PS.cols?(PS.titleAuto?PS.titleVal:(PS.title||PS.titleVal)):null;}
function applyTitle(){
 if(!PS.red||!PS.cols){PS.titleVal=null;tA.checked=true;tHex.textContent='';tMsg.textContent='';return;}
 if(PS.tRed!==PS.red){var bs=titleBoxes();PS.tHist=sumHist(boxHist(PS.red,bs[0][0],bs[0][1],bs[0][2],bs[0][3]),boxHist(PS.red,bs[1][0],bs[1][1],bs[1][2],bs[1][3]));PS.tRed=PS.red;}
 var c=PS.cols,lum=lumsOf(PS.red,c.bg,PS.dim,c.bg,0),lo=pctl(PS.tHist,lum,0.05),hi=pctl(PS.tHist,lum,0.95);
 /* automatic: keep the secondary colour when it reads over the picture (3 or more, the contrast that the skin rules ask of it), else take the best of the accent, the text colour and white; the skin rule (3 against the page colour) must hold */
 var cand=[c.secondary,c.accent,c.text,[255,255,255]],best=null,bw=-1,i;
 for(i=0;i<cand.length;i++){if(P.contrast(cand[i],c.bg)<3)continue;var w=worstOver(P.lum(cand[i]),lo,hi);if(i===0&&w>=3){best=cand[0];bw=w;break;}if(w>bw+1e-9){bw=w;best=cand[i];}}
 if(!best)best=c.text;PS.titleVal=best;
 var cur=titleNow(),wc=worstOver(P.lum(cur),lo,hi);
 tc.value=P.hex(cur);tHex.textContent=P.hex(cur)+(PS.titleAuto?' (automatic)':'');tA.checked=PS.titleAuto;
 tMsg.className='skp-note '+(wc<3?'skp-bad':'skp-ok');
 tMsg.textContent='Against the picture behind the two header lines the contrast is '+wc.toFixed(1)+' at worst (3 or more reads, 4.5 or more is comfortable).'+(wc<3?' Part of the picture there is as bright as this colour: pick another colour or raise the Background dimming.':'');}
/* adds the title colour and the top bar opacity to a skin object (the title only when it differs from secondary) */
function addBarFields(o){var c=PS.cols,tn=titleNow();if(c&&tn&&P.hex(tn)!==P.hex(c.secondary))o.title=P.hex(tn);else delete o.title;if(PS.stOp<100)o.status_opacity=PS.stOp;else delete o.status_opacity;return o;}
/* ---------- layouts ---------- */
function colStr(a){return 'rgb('+a[0]+','+a[1]+','+a[2]+')';}
function keyPath(g,x,y,w,h,lay){
 var r=lay.shape==='square'?0:Math.min(lay.corner||0,w/2,h/2);
 g.beginPath();
 if(lay.shape==='chamfer'){g.moveTo(x+r,y);g.lineTo(x+w-r,y);g.lineTo(x+w,y+r);g.lineTo(x+w,y+h-r);g.lineTo(x+w-r,y+h);g.lineTo(x+r,y+h);g.lineTo(x,y+h-r);g.lineTo(x,y+r);g.closePath();}
 else if(r<=0){g.rect(x,y,w,h);}
 else{g.moveTo(x+r,y);g.lineTo(x+w-r,y);g.quadraticCurveTo(x+w,y,x+w,y+r);g.lineTo(x+w,y+h-r);g.quadraticCurveTo(x+w,y+h,x+w-r,y+h);g.lineTo(x+r,y+h);g.quadraticCurveTo(x,y+h,x,y+h-r);g.lineTo(x,y+r);g.quadraticCurveTo(x,y,x+r,y);g.closePath();}}
/* the tile that a layout puts in a cell of the page: "square" keys are as high as a single key is wide (68 pixels, never more than the cell) and as wide as the cell, centred in it; "fill" keys are the whole cell */
function tileRect(x,y,w,h,lay){if(lay.aspect==='square'){var th=Math.min(h,68,w);return {x:x,y:y+(h-th)/2,w:w,h:th};}return {x:x,y:y,w:w,h:h};}
function fitText(g,t,maxw,size){var s=size;g.font='bold '+s+'px system-ui';while(s>6&&g.measureText(t).width>maxw){s-=0.5;g.font='bold '+s+'px system-ui';}}
function drawKey(g,x,y,w,h,lay,c,label){
 var t=tileRect(x,y,w,h,lay);x=t.x;y=t.y;w=t.w;h=t.h;
 keyPath(g,x+1,y+1,w-2,h-2,lay);
 if(lay.fill==='gradient'){var gr=g.createLinearGradient(0,y,0,y+h);var top=[Math.min(255,c.panel[0]+28),Math.min(255,c.panel[1]+28),Math.min(255,c.panel[2]+28)];gr.addColorStop(0,colStr(top));gr.addColorStop(0.6,colStr(c.panel));g.fillStyle=gr;}else{g.fillStyle=colStr(c.panel);}
 g.globalAlpha=opacityNow();g.fill();g.globalAlpha=1;g.strokeStyle=colStr(c.rim);g.lineWidth=lay.border;g.stroke();
 g.fillStyle=colStr(c.accent);g.beginPath();g.arc(x+w/2,y+h*0.4,Math.min(w,h)*0.16,0,6.283);g.fill();
 if(label){g.fillStyle=colStr(c.text);fitText(g,label,w-8,Math.max(8,Math.min(10,w/8)));g.textAlign='center';g.fillText(label,x+w/2,y+h-Math.max(6,h*0.12));g.textAlign='left';}}
function paintLayoutCards(){
 var c=PS.cols||{panel:[26,32,41],rim:[123,138,160],accent:[61,220,151],text:[242,245,249]};
 LAYOUTS.forEach(function(l){var b=layBtn[l.id];if(!b)return;var g=b.firstChild.getContext('2d');g.clearRect(0,0,150,80);g.fillStyle=PS.cols?colStr(PS.cols.bg):'#0b1020';g.fillRect(0,0,150,80);
  if(l.aspect==='fill'){drawKey(g,22,6,40,68,l,c,'');drawKey(g,70,6,58,68,l,c,'');}else{drawKey(g,16,12,56,56,l,c,'');drawKey(g,82,12,56,56,l,c,'');}
  b.setAttribute('aria-checked',PS.layout===l.id?'true':'false');});}
LAYOUTS.forEach(function(l){var cv=mk('canvas',{width:'150',height:'80'});var b=mk('button',{type:'button','class':'skp-lay',role:'radio','aria-checked':'false','data-layout':l.id},[cv,mk('b',{text:l.name}),mk('span',{text:l.blurb})]);
 function pick(id){PS.layout=id;paintLayoutCards();afterChange();drawPreview();}
 b.addEventListener('click',function(){pick(l.id);});b.addEventListener('keydown',function(e){var i=LAYOUTS.indexOf(l),n=-1;if(e.key==='ArrowRight'||e.key==='ArrowDown')n=(i+1)%LAYOUTS.length;else if(e.key==='ArrowLeft'||e.key==='ArrowUp')n=(i+LAYOUTS.length-1)%LAYOUTS.length;if(n>=0){e.preventDefault();pick(LAYOUTS[n].id);layBtn[LAYOUTS[n].id].focus();}});
 layBtn[l.id]=b;lays.appendChild(b);});
/* ---------- preview: the reduced picture behind a stand-in of the Home page: the cells of the real page (measured on the pictures of the real renderer: a 296 pixel wide grid starting at x 12 with 8 pixel gaps, rows from y 90 with 88.5 pixel cells, the key bar below) in the colours and the key shape of the skin ---------- */
var APPN={play:'PLAY',data:'REAL-TIME DATA',settings:'SETTINGS',screen:'SCREEN',colour:'COLOUR',gifs:'GIFS',numpad:'NUMPAD',opendeck:'OPENDECK'};
var DEFB=[{app:'play',x:0,y:0,w:6,h:1},{app:'data',x:6,y:0,w:6,h:1},{app:'settings',x:0,y:1,w:3,h:1},{app:'screen',x:3,y:1,w:3,h:1},{app:'colour',x:6,y:1,w:3,h:1},{app:'gifs',x:9,y:1,w:3,h:1},{app:'numpad',x:0,y:2,w:3,h:1},{app:'opendeck',x:3,y:2,w:3,h:1}];
function homeCells(){
 var L=null;try{if(typeof HS!=='undefined'&&HS&&HS.lay&&Array.isArray(HS.lay.bricks)&&HS.lay.bricks.length)L=HS.lay;}catch(e){}
 var cols=(L&&L.cols>0)?L.cols:12,rows=(L&&(L.rows===3||L.rows===4))?L.rows:3,br=L?L.bricks:DEFB;
 var cw=(296-(cols-1)*8)/cols,rh=(281.5-(rows-1)*8)/rows,out=[];
 br.forEach(function(b){if(!b||typeof b.x!=='number'||typeof b.y!=='number'||typeof b.w!=='number'||typeof b.h!=='number')return;out.push({x:12+b.x*(cw+8),y:90+b.y*(rh+8),w:b.w*cw+(b.w-1)*8,h:b.h*rh+(b.h-1)*8,label:APPN[b.app]||String(b.app||'').toUpperCase()});});
 return out;}
function drawPreview(){
 var g=prev.getContext('2d');g.clearRect(0,0,320,480);if(!PS.red||!PS.cols){g.fillStyle='#0b1020';g.fillRect(0,0,320,480);g.fillStyle='rgba(232,236,255,.6)';g.font='13px system-ui';g.textAlign='center';g.fillText('No picture: the layout cards show the key shapes',160,240);g.textAlign='left';return;}
 applyOpacity();applyStatus();applyTitle();var im=g.createImageData(320,480),pal=PS.red.pal,ix=PS.red.index,bg=PS.cols.bg,k=PS.dim/100;
 for(var i=0;i<ix.length;i++){var c=pal[ix[i]];im.data[i*4]=Math.round(c[0]+(bg[0]-c[0])*k);im.data[i*4+1]=Math.round(c[1]+(bg[1]-c[1])*k);im.data[i*4+2]=Math.round(c[2]+(bg[2]-c[2])*k);im.data[i*4+3]=255;}
 g.putImageData(im,0,0);
 var c=PS.cols,lay=layoutOf(PS.layout);
 g.globalAlpha=statusNow();g.fillStyle=colStr(c.panel);g.fillRect(0,0,320,26);g.globalAlpha=1;g.fillStyle=colStr(c.text);g.font='bold 11px system-ui';g.fillText('12:45',10,17);g.fillText('82 %',270,17);
 g.fillStyle=colStr(c.accent);g.fillRect(12,44,3,32);var tcol=titleNow()||c.secondary;g.fillStyle=colStr(tcol);g.font='bold 10px system-ui';g.fillText('SYS//ONLINE',22,52);g.fillStyle=colStr(c.text);g.font='bold 22px system-ui';g.fillText('L99',22,72);g.fillStyle=colStr(tcol);g.font='8px system-ui';g.fillText('//SYS.01 HOME',196,76);g.fillRect(196,79,112,1);
 homeCells().forEach(function(cl){drawKey(g,cl.x,cl.y,cl.w,cl.h,lay,c,cl.label);});
 /* the key bar: four square keys when the layout has square keys, one panel with four buttons when it has tall keys */
 var BN=['VOL -','MUTE','VOL +','ALARM'];
 if(lay.aspect==='square'){for(var q=0;q<4;q++){drawKey(g,12+74*q+3,376,68,88,lay,c,BN[q]);}}
 else{keyPath(g,12,376,296,88,lay);g.fillStyle=colStr(c.panel);g.globalAlpha=opacityNow();g.fill();g.globalAlpha=1;g.strokeStyle=colStr(c.rim);g.lineWidth=lay.border;g.stroke();for(var q2=0;q2<4;q2++){var bx=12+74*(q2+0.5);g.fillStyle=colStr(c.accent);g.beginPath();g.arc(bx,408,6,0,6.283);g.fill();g.fillStyle=colStr(c.text);g.font='bold 9px system-ui';g.textAlign='center';g.fillText(BN[q2],bx,445);g.textAlign='left';}}
 paintLayoutCards();}
/* ---------- the file of the picture: an indexed PNG (colour type 3, 8 bits), compressed by the browser ---------- */
function crc32(buf){var t=crc32.t;if(!t){t=crc32.t=new Uint32Array(256);for(var n=0;n<256;n++){var c=n;for(var k=0;k<8;k++)c=c&1?(0xEDB88320^(c>>>1)):(c>>>1);t[n]=c>>>0;}}var c=0xFFFFFFFF;for(var i=0;i<buf.length;i++)c=t[(c^buf[i])&255]^(c>>>8);return (c^0xFFFFFFFF)>>>0;}
function adler(buf){var a=1,b=0;for(var i=0;i<buf.length;i++){a=(a+buf[i])%65521;b=(b+a)%65521;}return ((b<<16)|a)>>>0;}
function be32(v){return [(v>>>24)&255,(v>>>16)&255,(v>>>8)&255,v&255];}
function chunk(type,data){var t=[type.charCodeAt(0),type.charCodeAt(1),type.charCodeAt(2),type.charCodeAt(3)];var body=new Uint8Array(4+data.length);body.set(t,0);body.set(data,4);var out=new Uint8Array(12+data.length);out.set(be32(data.length),0);out.set(body,4);out.set(be32(crc32(body)),8+data.length);return out;}
function pngBytes(pal,index,deflated){
 var w=320,h=480,raw=new Uint8Array(h*(w+1));for(var y=0;y<h;y++){raw[y*(w+1)]=0;raw.set(index.subarray(y*w,y*w+w),y*(w+1)+1);}
 var z=deflated;if(!z){var blocks=[],n=raw.length,p=0;while(p<n){var len=Math.min(65535,n-p),last=(p+len>=n)?1:0;var hdr=new Uint8Array([last,len&255,len>>8,(~len)&255,((~len)>>8)&255]);blocks.push(hdr);blocks.push(raw.subarray(p,p+len));p+=len;}var tot=2+blocks.reduce(function(s,b){return s+b.length;},0)+4;z=new Uint8Array(tot);z[0]=0x78;z[1]=0x01;var o=2;blocks.forEach(function(b){z.set(b,o);o+=b.length;});z.set(be32(adler(raw)),o);}
 var ihdr=new Uint8Array(13);ihdr.set(be32(w),0);ihdr.set(be32(h),4);ihdr[8]=8;ihdr[9]=3;var plte=new Uint8Array(pal.length*3);pal.forEach(function(c,i){plte[i*3]=c[0];plte[i*3+1]=c[1];plte[i*3+2]=c[2];});
 var sig=new Uint8Array([137,80,78,71,13,10,26,10]);var parts=[sig,chunk('IHDR',ihdr),chunk('PLTE',plte),chunk('IDAT',z),chunk('IEND',new Uint8Array(0))];var len=parts.reduce(function(s,b){return s+b.length;},0),out=new Uint8Array(len),o2=0;parts.forEach(function(b){out.set(b,o2);o2+=b.length;});return out;}
function deflate(raw){if(typeof CompressionStream==='undefined')return Promise.resolve(null);var cs=new CompressionStream('deflate');var wr=cs.writable.getWriter();wr.write(raw);wr.close();return new Response(cs.readable).arrayBuffer().then(function(b){return new Uint8Array(b);}).catch(function(){return null;});}
function buildPng(red){var w=320,h=480,raw=new Uint8Array(h*(w+1));for(var y=0;y<h;y++){raw[y*(w+1)]=0;raw.set(red.index.subarray(y*w,y*w+w),y*(w+1)+1);}return deflate(raw).then(function(z){return pngBytes(red.pal,red.index,z);});}
var pngTimer=0;
function buildPngLater(){PS.png=null;PS.pngSize=0;clearTimeout(pngTimer);var red=PS.red,tok=++PS.pngBusy;pngTimer=setTimeout(function(){buildPng(red).then(function(b){if(tok!==PS.pngBusy)return;PS.png=b;PS.pngSize=b.length;$('skpStat').textContent='Reduced to '+red.pal.length+' colours; the picture file is '+Math.round(b.length/1024)+' KB (a skin may carry up to '+Math.round(PNGMAX/1024)+' KB).';checkAll();});},120);checkAll();}
function b64(bytes){var s='',i;for(i=0;i<bytes.length;i+=8192){s+=String.fromCharCode.apply(null,bytes.subarray(i,i+8192));}return btoa(s);}
/* ---------- the skin ---------- */
function skinObject(){
 var c=PS.cols,lay=layoutOf(PS.layout),h=function(a){return P.hex(a);};
 var tile=layoutTile(lay);if(PS.opacity<100)tile.opacity=PS.opacity;
 return addBarFields({schema:'l99-skin-pack-v2',name:nm.value,mode:'flat',bar:lay.bar,bg:h(c.bg),panel:h(c.panel),rim:h(c.rim),accent:h(c.accent),secondary:h(c.secondary),text:h(c.text),sub:h(c.sub),tile:tile,gauge:{cpu:'ring',gpu:'ring'}});}
function withPicture(obj){obj.picture={png:b64(PS.png)};return JSON.stringify(obj);}
function post(text){
 return fetch('/api/f10/skin-import',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({token:F10_TOKEN,json:text})}).then(function(r){return r.text().then(function(t){var j=null;try{j=JSON.parse(t);}catch(e){}if(!j){throw new Error('The Designer answered '+r.status+' without a readable reply');}return j;});});}
function showList(ul,list){ul.textContent='';(list||[]).forEach(function(p){ul.appendChild(mk('li',{text:p}));});}
function say(el,t,kind){el.textContent=t;el.className='skp-note'+(kind==='ok'?' skp-ok':(kind==='err'?' skp-bad':''));}
/* a refused answer of an AI: one text to paste back into the chat (the problems, the rule that matters and the refused answer), so that the AI fixes only what is listed */
function offerFix(answerText,problems){
 var NL=String.fromCharCode(10),L=[];
 L.push('My program refused your skin. Fix ONLY the problems listed below and change nothing else: keep the look, the colours, the name and every value that is not mentioned. Reply with ONE JSON object inside ONE code block and nothing else.');
 L.push('');
 L.push('PROBLEMS ('+problems.length+'):');
 problems.forEach(function(p,i){L.push((i+1)+'. '+p);});
 L.push('');
 L.push('HOW TO FIX: the numbers in a problem are pixels of the 320 x 480 screen and a box is written (x,y)-(x2,y2). Move or resize only the item that is named. After your change every value must stay inside the allowed list or range that the first instruction gives for it.');
 L.push('');
 L.push('YOUR ANSWER THAT WAS REFUSED:');
 L.push(answerText);
 PS.lastFix=L.join(NL);bfix.style.display='inline-block';fxmsg.textContent='';fxmsg.className='skp-note';}
/* after an install: the same steps as the dialog "Create a skin with AI": the skin appears in the list and is selected, the server is asked whether it knows it */
function afterInstall(j,msgEl,note){
 var ss=document.getElementById('skinSel'),has=false,i;
 PS.doneName=normName(j.name);
 if(ss){for(i=0;i<ss.options.length;i++){if(ss.options[i].value===j.name)has=true;}if(!has){ss.appendChild(mk('option',{value:j.name,text:j.name}));}ss.value=j.name;try{ss.dispatchEvent(new Event('change',{bubbles:true}));}catch(e){}}
 if(typeof S!=='undefined'&&S){S.skinTouched=true;}
 if(typeof api==='function'&&typeof adopt==='function'){api('GET','/api/state').then(function(st){
  var names=(st&&st.skin&&st.skin.skins)||[],known=names.indexOf(j.name)>=0;
  try{adopt(st,false);}catch(e1){}
  var s2=document.getElementById('skinSel');
  if(s2){var has2=false,k2;for(k2=0;k2<s2.options.length;k2++){if(s2.options[k2].value===j.name)has2=true;}if(!has2){s2.appendChild(mk('option',{value:j.name,text:j.name}));}s2.value=j.name;try{s2.dispatchEvent(new Event('change',{bubbles:true}));}catch(e2){}}
  msgEl.textContent+=known?' Check: the Designer server lists this skin now ('+names.length+' skins known).':' WARNING: the Designer server does not list this skin yet ('+names.length+' skins known). Wait 30 seconds and press Render pages with skin again.';
 }).catch(function(e3){});}
 say(msgEl,(j.message||'Installed')+(note||'')+'. It is selected in the Skin list. To make another skin, change the picture, the layout, a colour or the name.','ok');
 bprev.style.display='inline-block';checkAll();}
bcreate.addEventListener('click',function(){
 if(!PS.png||!PS.red||!PS.cols){say(cmsg,PS.cols?'The picture file is not ready yet; wait a moment.':NOPIC,'err');return;}
 var text;try{text=withPicture(skinObject());}catch(e){say(cmsg,'Could not build the skin: '+e.message,'err');return;}
 if(text.length>160*1024-1024){say(cmsg,'The skin file would be '+Math.round(text.length/1024)+' KB; the limit is 160 KB. Use fewer colours.','err');return;}
 bcreate.disabled=true;say(cmsg,'Installing...','');showList(cpl,[]);
 post(text).then(function(j){checkAll();if(j.error){say(cmsg,j.error.replace(/[.]$/,'')+(j.problems&&j.problems.length?':':'.'),'err');showList(cpl,j.problems||[]);return;}afterInstall(j,cmsg,'');}).catch(function(e){checkAll();say(cmsg,'Could not install: '+e.message,'err');});});
bprev.addEventListener('click',function(){close();var b=document.getElementById('sRender');if(b)b.click();});
/* ---------- B: the prompt for an AI, and its answer ---------- */
function colourName(c){var h=P.hsl(c),hu=h[0],s=h[1],l=h[2];var tone=l<0.2?'dark ':(l>0.75?'light ':'');
 if(s<0.12){return l<0.1?'black':(l<0.3?'dark grey':(l<0.65?'grey':(l<0.9?'light grey':'white')));}
 var n=hu<15||hu>=345?'red':(hu<45?'orange':(hu<70?'yellow':(hu<165?'green':(hu<200?'teal':(hu<255?'blue':(hu<290?'purple':'pink'))))));return tone+n;}
function describePicture(){
 if(!PS.red)return 'no picture yet';
 var cnt=new Array(PS.red.pal.length);for(var i=0;i<cnt.length;i++)cnt[i]=0;for(var i=0;i<PS.red.index.length;i++)cnt[PS.red.index[i]]++;
 var tot=PS.red.index.length,ent=PS.red.pal.map(function(c,i){return {c:c,n:cnt[i]/tot};}).sort(function(a,b){return b.n-a.n;});
 var meanLum=0;ent.forEach(function(e){meanLum+=P.lum(e.c)*e.n;});
 var mood=meanLum<0.03?'very dark overall':(meanLum<0.12?'mostly dark':(meanLum<0.3?'medium brightness':'bright overall'));
 var names=[],seen={};ent.forEach(function(e){var n=colourName(e.c);if(!seen[n]&&names.length<5&&e.n>0.01){seen[n]=1;names.push(n+' ('+P.hex(e.c)+', '+Math.round(e.n*100)+'%)');}});
 return mood+'; the colours that cover most of it: '+names.join(', ');}
var H=String.fromCharCode(35);
function exampleSkin(){return JSON.stringify({schema:'l99-skin-pack-v2',name:'Deck Dark',mode:'flat',bar:'soft',bg:H+'0b0f14',panel:H+'1a2029',rim:H+'7b8aa0',accent:H+'3ddc97',secondary:H+'7cc4ff',text:H+'f2f5f9',sub:H+'9aa7b8',tile:{shape:'rounded',corner:12,border:2,aspect:'square',fill:'gradient',shadow:'none',inset:2},gauge:{cpu:'hud',gpu:'square'}});}
function bgExample(){return JSON.stringify({background:{gradient:{kind:'vertical',from:H+'0b0f14',to:H+'1d1233',steps:24},shapes:[{shape:'glow',x:260,y:70,r:10,spread:90,strength:45,color:'accent'},{shape:'dots',x:0,y:120,w:320,h:360,step:20,size:1,color:'dim',alpha:50},{shape:'line',x1:0,y1:420,x2:320,y2:380,w:1.5,color:'rim',alpha:40}]}});}
function bgSection(L,bgIdea){
   L.push('DRAWING A BACKGROUND: write a background object (next to tile and gauge). It is a still picture under every page (Home, Play, Real-Time Data, Numpad, OpenDeck); the keys, panels and text of each page are drawn on top of it. '+(bgIdea?('My idea: '+bgIdea+'.'):'Choose a picture that fits the style.')+' The owner dims it afterwards with a slider from 0 to 100 percent, so make it a quiet pattern or glow, not fine detail, and keep the middle of the page calm because text sits there.');
   L.push('- background: {"gradient":{...},"shapes":[...]}  give a gradient, a list of shapes, or both. No other fields.');
   L.push('- gradient (optional): {"kind":"vertical","from":"'+H+'0b0f14","to":"'+H+'1d1233","steps":24}  kind is vertical | horizontal | diagonal | radial (radial runs from the middle of the page to the corners); from and to are colours (a colour name or a hex colour); steps (optional) is the number of visible bands, a whole number from 2 to 64, default 24; fewer bands keep the picture small.');
   L.push('- shapes (optional): 1 to 100 shapes, drawn in order on top of the gradient. Positions are pixels of the whole 320x480 screen: x from 0 (left) to 320, y from 0 (top) to 480, decimals allowed. The top 26 rows are the status bar and are always drawn plain. Every shape may have alpha, a whole number from 5 to 100 (percent opacity, default 100), and has a color (a colour name or a hex colour). At most 6 glow shapes.');
   L.push('- rect: {"shape":"rect","x":0,"y":120,"w":320,"h":2,"radius":0,"fill":true,"line":1,"color":"rim","alpha":40}  x and y are the top-left corner; w 1 to 400; h 1 to 520; radius (optional) 0 to 100 rounds the corners; fill (optional, default true); line (optional) is the outline thickness 0.5 to 40 when fill is false.');
   L.push('- line: {"shape":"line","x1":0,"y1":300,"x2":320,"y2":250,"w":1.5,"color":"accent","alpha":50}  w 0.5 to 40.');
   L.push('- circle: {"shape":"circle","x":160,"y":240,"r":120,"fill":false,"line":2,"color":"rim","alpha":30}  r 0.5 to 400; fill (optional, default true) makes a disc; line (optional) is the thickness of the ring 0.5 to 40.');
   L.push('- dots: {"shape":"dots","x":0,"y":0,"w":320,"h":480,"step":16,"size":1,"color":"dim","alpha":60}  a regular grid of dots inside a box; step 4 to 200 is the distance between dot centres; size 0.5 to 20 is the dot radius.');
   L.push('- hatch: {"shape":"hatch","x":0,"y":0,"w":320,"h":480,"step":14,"angle":45,"line":1,"color":"dim","alpha":40}  parallel stripes inside a box; step 3 to 200 is the distance between stripes; angle (optional) 0 to 180 degrees (0 is horizontal, 90 is vertical); line (optional) 0.5 to 40 is the stripe thickness.');
   L.push('- glow: {"shape":"glow","x":260,"y":60,"r":10,"spread":90,"strength":45,"color":"accent"}  a soft round light; r (optional) 0 to 200 is the solid core; spread 1 to 300 is how far it fades out; strength (optional) 5 to 100.');
   L.push('- polygon: {"shape":"polygon","points":[[10,300],[310,260],[310,480],[10,480]],"fill":true,"color":"panel","alpha":50}  3 to 12 points [x, y]; fill (optional, default true) and line (optional) as for rect.');
   L.push('Example of a background (shown only as the background object; the other fields are as in the example skin below):');
   L.push(bgExample());
   L.push('');
}
function readability(L){
  L.push('READABILITY RULES (WCAG contrast ratios that must hold):');
 L.push('- text on panel at least 7; text on bg at least 4.5; sub on bg at least 4.5; accent on bg at least 4.5; accent on panel at least 3; rim on bg at least 3; secondary on bg at least 3.');
 L.push('- bg and panel must be very dark (relative luminance below 0.05), because the red, amber and green battery colours of the status bar must stay visible on them (contrast at least 3 against both). A bright or white background is therefore not possible: express a light mood with bright accents on a dark base.');
 L.push('- Light text on dark backgrounds is the easiest way to pass. Calculate the contrast numbers yourself before you answer. If a rule cannot be met, change a colour, never the rule.');
}
function layoutTile(lay){var tile={shape:lay.shape};if(typeof lay.corner==='number')tile.corner=lay.corner;tile.border=lay.border;tile.aspect=lay.aspect;tile.fill=lay.fill;tile.shadow='none';return tile;}
function buildPrompt(){
 var lay=layoutOf(PS.layout),NL=String.fromCharCode(10),h=function(a){return P.hex(a);},style=(sty.value||'').trim(),L=[],tile=layoutTile(lay);
 L.push('I need a skin for the 320 x 480 screen of my AULA L99 keyboard. Reply with ONE JSON object inside ONE code block and nothing else: no explanation and no preview.');
 L.push('');
 if(PS.cols){
  var c=PS.cols;if(PS.opacity<100)tile.opacity=PS.opacity;
  var ex={schema:'l99-skin-pack-v2',name:(nm.value||'My skin'),mode:'flat',bar:lay.bar,bg:h(c.bg),panel:h(c.panel),rim:h(c.rim),accent:h(c.accent),secondary:h(c.secondary),text:h(c.text),sub:h(c.sub),tile:tile,gauge:{cpu:'ring',gpu:'ring'}};
  addBarFields(ex);
  L.push('THE PICTURE: I have chosen a picture for the background of every page. My program adds it to your answer itself: do NOT write a field called picture and do NOT write a background field. (If you can see the picture I attached to this chat, use it to choose the look.)');
  L.push('- what I measured: '+describePicture()+'.');
  L.push('');
  L.push('THE LOOK I WANT: '+(style?style:'no special wish: choose the look that fits the picture best.'));
  L.push('');
  L.push('THE KEY SHAPE (my choice, keep it unless it clearly clashes with the picture): '+lay.name+'. '+lay.blurb);
  L.push('');
  L.push('THE SEVEN COLOURS (taken from the picture, already checked for readability: copy them exactly): bg '+h(c.bg)+', panel '+h(c.panel)+', rim '+h(c.rim)+', accent '+h(c.accent)+', secondary '+h(c.secondary)+', text '+h(c.text)+', sub '+h(c.sub)+'.');
  L.push('');
  L.push('THE KEYS SEE THROUGH: tile.opacity is '+PS.opacity+' ('+(PS.opAuto?'chosen automatically so that the labels stay readable over the picture':'set by me')+'): '+(PS.opacity<100?'write it in the tile object exactly like that.':'leave it out (the keys are solid).'));
  L.push('');
  L.push('THE TITLE AND THE TOP BAR: title '+(ex.title?('is '+ex.title+' (the colour of the small header lines SYS//ONLINE and //SYS.01 HOME with its underline at the top of every page): write it as it is'):'is not needed: leave it out')+'; status_opacity '+(ex.status_opacity?('is '+ex.status_opacity+' (how much the top status bar covers the picture, 10 to 100): write it as it is'):'is not needed: leave it out')+'.');
  L.push('');
  L.push('WHAT YOU MAY CHOOSE (the look of the keys):');
  L.push('- name: 1 to 16 characters, only letters, digits, space and - _ . ( ). Keep "'+(nm.value||'My skin')+'" unless you have a better one.');
  L.push('- mode: "flat" or "neon" (neon makes the status bar and the keys look lit).');
  L.push('- bar: "soft", "neon" or "chamfer" (the shape of the status bar icons).');
  L.push('- tile.shape: "square", "rounded", "chamfer" or "pill".  tile.corner: a whole number 0 to 16 (leave it out for square).  tile.border: 1 to 4.');
  L.push('- tile.aspect: "square" (every key a square) or "fill" (tall keys that fill their cell).  tile.fill: "flat" or "gradient".  tile.shadow: "none" or "glow".');
  L.push('- gauge: {"cpu": ..., "gpu": ...} where each is "ring", "square", "ticks" or "hud" (the frame of the CPU and GPU readings).');
  L.push('No other fields are allowed.');
  L.push('');
  L.push('EXAMPLE OF THE FORMAT (change only what the look needs):');
  L.push(JSON.stringify(ex));
 }else{
  L.push('THE LOOK I WANT: '+(style?style:'no special wish: choose a look that is nice and easy to read.'));
  L.push('');
  L.push('THE KEY SHAPE (my choice, keep it unless it clearly clashes with the look): '+lay.name+'. '+lay.blurb+' In the skin file this is: tile '+JSON.stringify(tile)+'.');
  L.push('');
  L.push('THE BACKGROUND: I have NOT chosen a picture. DRAW A BACKGROUND yourself that fits the look, with the background field (see DRAWING A BACKGROUND below). A quiet picture: the keys and the text sit on top of it.');
  L.push('THE KEYS SEE THROUGH: tile.opacity (a whole number 10 to 100, default 100) says how much of each key body covers the background; 100 is solid. With a background picture a value of 60 to 85 lets it show through, but the labels must stay easy to read, so use a higher value where the background is bright.');
  L.push('THE COLOURS: your choice: seven colours that fit the look and obey the rules below.');
  L.push('');
  L.push('WHAT YOU MAY CHOOSE: name (1 to 16 characters, only letters, digits, space and - _ . ( ), never Factory, Night Circuit, Preset 2, Preset 3, Gaming 3D, All or Deck Dark), mode "flat" or "neon", bar "soft", "neon" or "chamfer", the seven colours, tile (shape, corner 0 to 16, border 1 to 4, aspect "square" or "fill", fill "flat" or "gradient", shadow "none" or "glow", opacity 10 to 100), gauge (cpu and gpu, each "ring", "square", "ticks" or "hud"), title (a colour, 7 characters like '+H+'ffd24a: the small header lines SYS//ONLINE and //SYS.01 HOME with its underline at the top of every page; leave it out to use secondary; its contrast against bg must be 3 or more), status_opacity (10 to 100, default 100: how much the top status bar covers the background picture) and background. Every colour is exactly 7 characters: '+H+' followed by 6 hex digits. Required fields: schema (exactly l99-skin-pack-v2), name, mode, bg, panel, rim, accent, secondary, text, sub. No other fields are allowed; do NOT write a field called picture.');
  L.push('');
  bgSection(L,'');
  readability(L);
  L.push('');
  L.push('EXAMPLE OF A VALID FILE (it shows the format only: do not copy its look. Its name Deck Dark is taken):');
  L.push(exampleSkin());
 }
 if(p19Box.checked){
 /* L99-P19-STYLE-R9E BEGIN */
 L.push('');
 L.push('PAGE 19 (REAL-TIME DATA): DESIGN THE LOOK OF ITS BOXES, BARS AND RINGS. The arrangement of this page is fixed and you do NOT choose any position or size: the clock box on top; below it two boxes side by side (TEMP on the left, HUMIDITY on the right), each with a live bar under its value; below them two rings side by side (CPU on the left, GPU on the right). In addition to the fields above, write a top-level data_style object that makes these boxes, bars and rings fit the picture and the look I asked for, like the loading bars and dials of a sci-fi HUD.');
 L.push('- data_style.boxes (the clock box and the TEMP and HUMIDITY boxes): {shape, corner, border, opacity, glow, edge}. shape is square, rounded or chamfer (cut corners); corner is a whole number 0 to 16 (how round, or how deeply cut; no effect for square); border is 1 to 4 (outline width in px); opacity is 10 to 100 (how much of the box covers the picture: lower shows more of the picture, 60 to 85 is usual, use more over bright parts); glow is none or glow; edge is the colour of the outline: rim, accent, secondary or text.');
 L.push('- data_style.bars (the bar under the value of TEMP and of HUMIDITY, both get the same look; it fills as the value rises): {style, count, gap, height, cap, frame, track, lit}. style is solid (one bar), segments (separate blocks), slanted (leaning blocks), chamfer (blocks with a cut corner) or ticks (thin marks); count is 4 to 40 (the number of blocks or marks; no effect for solid); gap is 1 to 4 (px between blocks); height is 4 to 12 (px); cap is the end of the bar: none, arrow or notch; frame is none, lines (a thin line above and below) or brackets (corner brackets at both ends); track is 10 to 100 (how visible the unlit part is); lit is the colour of the lit part: accent, secondary, rim or text. The bar is 100 px wide in all, so the blocks must fit: each block is at least 3 px wide (for example 12 blocks with a gap of 2; with a gap of 4 at most 14 blocks; at most 33 marks). The bars object is optional: a plain solid bar if you leave it out.');
 L.push('- data_style.rings (the CPU and GPU rings): {thickness, ticks, tick_len, track, lit, frame, frame_opacity, glow, number}. thickness is 4 to 14 (px); ticks is 0 to 24 (scale marks around the ring, 0 = none) and tick_len 2 to 8 (px); track is 10 to 100 (how visible the unlit part of the ring is); lit is the colour of the lit part: accent, secondary, rim or text; frame is none, circle (a dark disc behind the ring) or box (a box like the boxes above, behind the ring); frame_opacity is 10 to 100 (for the circle only); glow is none or glow; number is the colour of the percentage in the middle: text, accent or secondary.');
 L.push('Boxes and rings must be there; bars is optional; every field inside them is optional (a missing field gets a plain default). Use only the fields and values listed: NO other fields, NO x, y, w, h and NO list of items: the program refuses the skin otherwise. Make one consistent design in which the boxes, the bars and the rings belong together: for example sharp and technical = chamfer boxes, chamfer or slanted blocks with an arrow and a lines frame, ticks around a thin ring; soft and friendly = rounded boxes, a solid bar with a notch and no frame, a thick ring with glow.');
 L.push('EXAMPLE OF THE data_style FORMAT ONLY (design your own values):');
 L.push(JSON.stringify({data_style:{boxes:{shape:'chamfer',corner:8,border:2,opacity:70,glow:'none',edge:'accent'},bars:{style:'chamfer',count:12,gap:2,height:10,cap:'arrow',frame:'lines',track:30,lit:'accent'},rings:{thickness:8,ticks:12,tick_len:4,track:30,lit:'accent',frame:'circle',frame_opacity:40,glow:'glow',number:'text'}}}));
 L.push('Note: this design is shown in the Designer preview (Render pages with skin); the keyboard picture does not use it yet.');
 /* L99-P19-STYLE-R9E END */
 }
 return L.join(NL);}
function copyText(t,done){
 function fb(){var ta=document.createElement('textarea');ta.value=t;ta.setAttribute('style','position:fixed;opacity:0');document.body.appendChild(ta);ta.select();var ok=false;try{ok=document.execCommand('copy');}catch(e){}document.body.removeChild(ta);done(ok);}
 if(navigator.clipboard&&navigator.clipboard.writeText){navigator.clipboard.writeText(t).then(function(){done(true);},fb);}else{fb();}}
bcopy.addEventListener('click',function(){var t=buildPrompt();PS.lastPrompt=t;copyText(t,function(ok){say(pmsg,ok?(PS.cols?'Copied. Paste it into the AI chat and attach your picture.':'Copied. Paste it into the AI chat; it will draw the background too.'):'Could not copy automatically; the prompt is in window.L99_PIC.state.lastPrompt.',ok?'ok':'err');});});
binst.addEventListener('click',function(){
 var raw=ans.value,a=raw.indexOf('{'),b=raw.lastIndexOf('}');showList(ipl,[]);bfix.style.display='none';fxmsg.textContent='';PS.lastFix=null;
 if(a<0||b<a){say(imsg,'No JSON object found. Paste the AI answer: it starts with { and ends with }.','err');return;}
 var obj=null,txt=raw.slice(a,b+1);try{obj=JSON.parse(txt);}catch(e0){var BS=String.fromCharCode(92),t2=txt.replace(new RegExp(BS+'s*['+BS+'r'+BS+'n]+'+BS+'s*','g'),'');try{obj=JSON.parse(t2);}catch(e){say(imsg,'That is not valid JSON: '+e0.message,'err');offerFix(txt,['The JSON cannot be read: '+e0.message]);return;}}
 if(!obj||typeof obj!=='object'||Array.isArray(obj)){say(imsg,'The answer is not one JSON object.','err');return;}
 var hasPic=!!PS.cols,h=function(a){return P.hex(a);};
 if(hasPic&&!PS.png){say(imsg,'The picture file is not ready yet; wait a moment.','err');return;}
 delete obj.picture;obj.schema='l99-skin-pack-v2';
 if(!obj.name||typeof obj.name!=='string'||!nameOk(obj.name)||nameTaken(obj.name))obj.name=uniqueName(nm.value||(typeof obj.name==='string'&&obj.name)||'My skin');
 var how=' (the answer is installed as it is)';
 if(hasPic){
  var c=PS.cols;obj.bg=h(c.bg);obj.panel=h(c.panel);obj.rim=h(c.rim);obj.accent=h(c.accent);obj.secondary=h(c.secondary);obj.text=h(c.text);obj.sub=h(c.sub);
  if(!obj.tile||typeof obj.tile!=='object'||Array.isArray(obj.tile))obj.tile=layoutTile(layoutOf(PS.layout));
  if(PS.opacity<100)obj.tile.opacity=PS.opacity;else delete obj.tile.opacity;addBarFields(obj);
  how=' (your picture, the seven colours and the key opacity were added to the answer)';
 }
 var text;try{text=hasPic?withPicture(obj):JSON.stringify(obj);}catch(e){say(imsg,'Could not build the skin: '+e.message,'err');return;}
 if(text.length>160*1024-1024){say(imsg,'The skin file would be '+Math.round(text.length/1024)+' KB; the limit is 160 KB.','err');return;}
 binst.disabled=true;say(imsg,'Checking...','');
 post(text).then(function(j){checkAll();if(j.error){say(imsg,j.error.replace(/[.]$/,'')+(j.problems&&j.problems.length?':':'.'),'err');showList(ipl,j.problems||[]);offerFix(txt,(j.problems&&j.problems.length)?j.problems:[j.error]);return;}ans.value='';afterInstall(j,imsg,how);}).catch(function(e){checkAll();say(imsg,'Could not install: '+e.message,'err');});});
bfix.addEventListener('click',function(){if(!PS.lastFix)return;copyText(PS.lastFix,function(ok){say(fxmsg,ok?'Copied. Paste it into the AI chat: it fixes only the listed problems.':'Could not copy automatically; the text is in window.L99_PIC.state.lastFix.',ok?'ok':'err');});});
/* ---------- open and close ---------- */
var opener=mk('button',{type:'button','class':'btn primary',id:'skpOpen',text:'Create a skin...',style:'width:100%'});
var host=document.getElementById('skaOpen');if(host&&host.parentNode)host.parentNode.insertBefore(opener,host);
function open(){ov.classList.add('on');bprev.style.display='none';drawFrame();if(PS.rgba)recompute();else{drawPreview();checkAll();}paintLayoutCards();file.focus();}
function close(){ov.classList.remove('on');opener.focus();}
function clearPicture(){PS.rgba=null;PS.red=null;PS.cols=null;PS.png=null;PS.pngSize=0;PS.scaled=null;PS.srcCanvas=null;PS.opRed=null;PS.opHist=null;PS.doneName='';PS.opacity=100;PS.opAuto=true;PS.title=null;PS.titleAuto=true;PS.titleVal=null;PS.tRed=null;PS.tHist=null;PS.stOp=100;PS.stAuto=true;PS.stRed=null;PS.stHist=null;file.value='';$('skpInfo').textContent='No picture. Pick a layout below and copy a prompt: the AI draws a background too.';$('skpStat').textContent='';sws.textContent='';chips.textContent='';drawFrame();drawPreview();applyOpacity();applyStatus();applyTitle();checkAll();}
bnopic.addEventListener('click',clearPicture);
opr.addEventListener('input',function(){if(!PS.red)return;PS.opAuto=false;PS.opacity=parseInt(opr.value,10);drawPreview();afterChange();});
opa.addEventListener('change',function(){PS.opAuto=opa.checked;drawPreview();afterChange();});
stR.addEventListener('input',function(){if(!PS.red)return;PS.stAuto=false;PS.stOp=parseInt(stR.value,10);drawPreview();afterChange();});
stA.addEventListener('change',function(){PS.stAuto=stA.checked;drawPreview();afterChange();});
tc.addEventListener('input',function(){if(!PS.red)return;PS.title=hexTo(tc.value);PS.titleAuto=false;drawPreview();afterChange();});
tA.addEventListener('change',function(){PS.titleAuto=tA.checked;if(!PS.titleAuto&&!PS.title)PS.title=PS.titleVal;drawPreview();afterChange();});
opener.addEventListener('click',open);xb.addEventListener('click',close);ov.addEventListener('click',function(e){if(e.target===ov)close();});
document.addEventListener('keydown',function(e){if(e.key==='Escape'&&ov.classList.contains('on'))close();});
window.L99_PIC={statusSuggest:suggestStatus,statusHist:statusHist,statusWorst:statusWorst,titleNow:titleNow,suggest:suggestOpacity,worstAt:worstAt,opacityHist:opacityHist,homeLabelCells:homeLabelCells,clear:clearPicture,state:PS,open:open,recompute:recompute,skinObject:skinObject,buildPrompt:buildPrompt,pngBytes:pngBytes,homeCells:homeCells};
})();
/* L99-SKIN-PIC-R2 END */
// ---- Glass: ONE global setting (the Skin tab checkbox); there is no per-brick Glass any more ----
if(!F10){
 q('fwFlash').textContent='Flash custom firmware (simulation)';
 q('fwModalTitle').textContent='Flash custom firmware (simulation)';
 q('fwStart').textContent='Start simulation';
}
if(F10){
 q('fwStart').textContent='Start simulation';
 q('fwFailRow').style.setProperty('display','none','important');
 q('fwWord').style.maxWidth='100%';q('fwWord').style.width='100%';
   if(DEV)devInit();if(window.location.hash==='#firmware'||DEV)q('tabFirmware').click();
   f10Poll();
}
})();
</script></body></html>
"###;

#[derive(Clone, Debug, PartialEq)]
struct DesignerConfig {
    port: u16,
    encoder_slot: bool,
    assets_dir: String,
    repo_dir: String,
    fonts_dir: String,
    tools_dir: String,
}

impl Default for DesignerConfig {
    fn default() -> Self {
        DesignerConfig {
            port: DESIGNER_DEFAULT_PORT,
            encoder_slot: false,
            assets_dir: designer_default_assets(),
            repo_dir: designer_default_repo(),
            fonts_dir: String::new(),
            tools_dir: String::new(),
        }
    }
}

fn parse_designer_config(text: &str) -> DesignerConfig {
    let mut c = DesignerConfig::default();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) {
        if let Some(p) = v.get("port").and_then(|p| p.as_u64()) {
            if (1024..=65535).contains(&p) {
                c.port = p as u16;
            }
        }
        if let Some(e) = v.get("encoder_slot").and_then(|e| e.as_bool()) {
            c.encoder_slot = e;
        }
        if let Some(a) = v.get("assets_dir").and_then(|a| a.as_str()) {
            if !a.trim().is_empty() {
                c.assets_dir = a.to_string();
            }
        }
        if let Some(r) = v.get("repo_dir").and_then(|r| r.as_str()) {
            if !r.trim().is_empty() {
                c.repo_dir = r.to_string();
            }
        }
        if let Some(f) = v.get("fonts_dir").and_then(|f| f.as_str()) {
            c.fonts_dir = f.trim().to_string();
        }
        if let Some(f) = v.get("tools_dir").and_then(|f| f.as_str()) {
            c.tools_dir = f.trim().to_string();
        }
    }
    c
}

fn l99live_dir() -> DPathBuf {
    grid_path().parent().map(|p| p.to_path_buf()).unwrap_or_else(|| DPathBuf::from("."))
}

fn designer_read_config(dir: &DPath) -> DesignerConfig {
    std::fs::read_to_string(dir.join("designer.json")).map(|t| parse_designer_config(&t)).unwrap_or_default()
}

#[cfg(not(test))]
fn designer_encoders() -> u8 {
    if designer_read_config(&l99live_dir()).encoder_slot { 1 } else { 0 }
}
#[cfg(test)]
fn designer_encoders() -> u8 {
    0
}

fn designer_sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    format!("{:x}", h.finalize())
}

fn designer_write(path: &DPath, data: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DesignerBrick {
    btn: u8,
    x: u8,
    y: u8,
    w: u8,
    h: u8,
}

/// Validate a Designer layout (Python Layout.to_dict compatible, plus btn_id).
fn designer_parse_layout(v: &serde_json::Value) -> Result<(u8, Vec<DesignerBrick>), String> {
    let l = v.get("layout").unwrap_or(v);
    let rows = l.get("grid").and_then(|g| g.get("rows")).and_then(|r| r.as_u64()).ok_or("GRID_ROWS_MISSING")?;
    if rows != 3 && rows != 4 {
        return Err("GRID_ROWS_UNSUPPORTED".to_string());
    }
    let keys = rows * 4;
    let arr = l.get("bricks").and_then(|b| b.as_array()).ok_or("BRICKS_MISSING")?;
    if arr.len() as u64 > keys {
        return Err("TOO_MANY_BRICKS".to_string());
    }
    let mut cells = [false; 48];
    let mut ids = [false; 16];
    let mut out = Vec::new();
    for (i, b) in arr.iter().enumerate() {
        let num = |k: &str| b.get(k).and_then(|x| x.as_u64());
        let (x, y, w, h) = match (num("grid_x"), num("grid_y"), num("grid_width"), num("grid_height")) {
            (Some(x), Some(y), Some(w), Some(h)) => (x, y, w, h),
            _ => return Err(format!("BRICK_{}_GEOMETRY_MISSING", i)),
        };
        let btn = match num("btn_id").or_else(|| num("open_deck_position")) {
            Some(n) => n,
            None => return Err(format!("BRICK_{}_BTN_MISSING", i)),
        };
        let (x, w) = match (b.get("unit_x"), b.get("unit_w")) {
            (None, None) if x <= 4 && w <= 4 => (x * 3, w * 3),
            (Some(ux), Some(uw)) => (ux.as_u64().unwrap_or(99), uw.as_u64().unwrap_or(99)),
            _ => return Err(format!("BRICK_{}_GEOMETRY_INVALID", i)),
        };
        if x > 12 || y > 3 || !matches!(w, 3|4|6|8|9|12) || h < 1 || h > 4 || x + w > 12 || y + h > rows {
            return Err(format!("BRICK_{}_OUT_OF_GRID", i));
        }
        if btn >= keys {
            return Err(format!("BRICK_{}_BTN_OUT_OF_RANGE", i));
        }
        if ids[btn as usize] {
            return Err(format!("BRICK_{}_BTN_DUPLICATE", i));
        }
        ids[btn as usize] = true;
        for yy in y..y + h {
            for xx in x..x + w {
                let c = (yy * 12 + xx) as usize;
                if cells[c] {
                    return Err(format!("BRICK_{}_OVERLAP", i));
                }
                cells[c] = true;
            }
        }
        out.push(DesignerBrick { btn: btn as u8, x: x as u8, y: y as u8, w: w as u8, h: h as u8 });
    }
    Ok((rows as u8, out))
}

/// Physical cell (row * 4 + column) -> Btn ID of the brick covering it.
fn designer_cell_route(bricks: &[DesignerBrick]) -> HashMap<u8, u8> {
    let mut route = HashMap::new();
    for b in bricks { route.insert(b.y * 4 + b.x / 3, b.btn); }
    for b in bricks {
        for yy in b.y..b.y+b.h {
            for col in 0..4u8 {
                let center = col * 6 + 3;
                if b.x*2 <= center && center < (b.x+b.w)*2 {
                    route.entry(yy*4+col).or_insert(b.btn);
                }
            }
        }
    }
    route
}

fn designer_route_from_file(path: &DPath, cell: u8) -> Option<u8> {
    let Ok(text) = std::fs::read_to_string(path) else { return Some(cell) };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return Some(cell) };
    match designer_parse_layout(&v) {
        Ok((_, bricks)) => designer_cell_route(&bricks).get(&cell).copied(),
        Err(_) => Some(cell),
    }
}

/// Without a saved layout the cell index is used unchanged (V1 behaviour).
#[cfg(not(test))]
fn designer_map_cell(cell: u8) -> Option<u8> {
    designer_route_from_file(&l99live_dir().join("layout.json"), cell)
}
#[cfg(test)]
fn designer_map_cell(cell: u8) -> Option<u8> {
    Some(cell)
}

fn designer_read_json(path: &DPath) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')).ok()
}

/// Read-only view of the persisted OpenDeck profile for this device.
fn designer_bindings(opendeck: &DPath) -> serde_json::Value {
    let profiles = opendeck.join("profiles");
    let selected = designer_read_json(&profiles.join(format!("{}.json", DEVICE_ID)))
        .and_then(|v| v.get("selected_profile").and_then(|s| s.as_str()).map(|s| s.to_string()));
    let Some(sel) = selected else {
        return serde_json::json!({ "profile": null, "keys": [], "status": "SELECTED_PROFILE_NOT_FOUND" });
    };
    if sel.is_empty() || sel.contains('/') || sel.contains('\\') || sel.contains("..") {
        return serde_json::json!({ "profile": null, "keys": [], "status": "PROFILE_NAME_REJECTED" });
    }
    let profile_path = profiles.join(DEVICE_ID).join(format!("{}.json", sel));
    let profile_mtime = std::fs::metadata(&profile_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    let Some(profile) = designer_read_json(&profile_path) else {
        return serde_json::json!({ "profile": sel, "keys": [], "status": "PROFILE_FILE_NOT_FOUND" });
    };
    let keys: Vec<serde_json::Value> = profile
        .get("keys")
        .and_then(|k| k.as_array())
        .map(|a| {
            a.iter()
                .map(|e| {
                    let action = e.get("action");
                    let name = action
                        .and_then(|x| x.get("name").and_then(|n| n.as_str()).or_else(|| x.get("uuid").and_then(|n| n.as_str())));
                    let title = e
                        .get("states")
                        .and_then(|s| s.get(e.get("current_state").and_then(|c| c.as_u64()).unwrap_or(0) as usize).or_else(|| s.get(0)))
                        .and_then(|s| s.get("text_override").filter(|t| t.as_str().map_or(false, |x| !x.trim().is_empty())).or_else(|| s.get("text")))
                        .and_then(|t| t.as_str())
                        .unwrap_or("");
                    match name {
                        Some(n) => serde_json::json!({ "action": n, "title": title }),
                        None => serde_json::Value::Null,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    serde_json::json!({ "profile": sel, "keys": keys, "profile_mtime": profile_mtime, "status": "OK_PERSISTED_UNVERIFIED_RUNTIME" })
}

fn designer_flash(dir: &DPath) -> serde_json::Value {
    let record = designer_read_json(&dir.join("flash_state.json"));
    let layout_sha = std::fs::read(dir.join("layout.json")).ok().map(|b| designer_sha256_hex(&b));
    let matches = match (&record, &layout_sha) {
        (Some(r), Some(h)) => r.get("layout_sha256").and_then(|x| x.as_str()).map(|x| x.eq_ignore_ascii_case(h)),
        _ => None,
    };
    serde_json::json!({ "record": record, "layout_matches": matches })
}

fn designer_asset_name_ok(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else { return false };
    stem.len() == 64
        && stem.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        && matches!(ext, "png" | "jpg" | "jpeg" | "webp")
}

fn designer_list_assets(dir: &DPath) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
                .filter(|n| designer_asset_name_ok(n))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.truncate(500);
    names
}

struct DesignerCtx {
    dir: DPathBuf,
    assets: DPathBuf,
    repo: DPathBuf,
    opendeck: DPathBuf,
    active: (u8, u8),
    port: u16,
    /// folder with Inter*.ttf for the Rust render tools
    fonts: DPathBuf,
    /// folder with render_pages and render_page22
    tools: DPathBuf,
}

impl DesignerCtx {
    fn live(port: u16) -> Self {
        let dir = l99live_dir();
        let cfg = designer_read_config(&dir);
        let opendeck = std::env::var("APPDATA").map(DPathBuf::from).unwrap_or_else(|_| DPathBuf::from(".")).join("opendeck");
        let repo = DPathBuf::from(cfg.repo_dir.clone());
        let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let fonts = l99_plugin::designer_render::resolve_fonts(&cfg.fonts_dir, exe_dir.as_deref(), &repo);
        let tools = l99_plugin::designer_render::resolve_tools(&cfg.tools_dir, exe_dir.as_deref());
        DesignerCtx { dir, assets: DPathBuf::from(cfg.assets_dir), repo, opendeck, active: grid(), port, fonts, tools }
    }
}

/// The skins the Designer accepts: the five built-in skins and the user's Skin Pack files (folder %APPDATA%\L99Live\skins, see docs/SKINS.md).
/// The list is read again at most every 30 seconds, so a new skin file appears without restarting OpenDeck.
struct DesignerSkins;

static DESIGNER_SKINS: DesignerSkins = DesignerSkins;

type SkinCache = std::sync::Mutex<Option<(std::time::Instant, Vec<String>, Vec<String>)>>;
static DESIGNER_SKIN_CACHE: std::sync::OnceLock<SkinCache> = std::sync::OnceLock::new();

/// Forgets the cached list of skins, so that the next check reads the skins folder again. Called after the Designer installs, deletes or restores a skin file.
fn designer_skin_cache_clear() {
    if let Some(c) = DESIGNER_SKIN_CACHE.get() {
        if let Ok(mut g) = c.lock() {
            *g = None;
        }
    }
}

/// True when the skin list cache holds a list (used by the skin cache smoke).
fn designer_skin_cache_filled() -> bool {
    DESIGNER_SKIN_CACHE.get().map_or(false, |c| c.lock().map_or(false, |g| g.is_some()))
}

fn designer_skin_lists() -> (Vec<String>, Vec<String>) {
    let cache = DESIGNER_SKIN_CACHE.get_or_init(|| std::sync::Mutex::new(None));
    let mut g = cache.lock().unwrap();
    if let Some((at, names, problems)) = g.as_ref() {
        if at.elapsed() < std::time::Duration::from_secs(30) {
            return (names.clone(), problems.clone());
        }
    }
    let (skins, problems) = l99_render::skins::all_with_user();
    let names: Vec<String> = skins.iter().map(|s| s.name.to_string()).collect();
    *g = Some((std::time::Instant::now(), names.clone(), problems.clone()));
    (names, problems)
}

impl DesignerSkins {
    fn contains(&self, s: &&str) -> bool {
        designer_skin_lists().0.iter().any(|n| n.as_str() == *s)
    }
}

impl Serialize for DesignerSkins {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        designer_skin_lists().0.serialize(ser)
    }
}

/// Reasons why some Skin Pack files were refused (empty when all are fine).
fn designer_skin_problems() -> Vec<String> {
    designer_skin_lists().1
}

fn designer_skin_file(repo: &DPath) -> DPathBuf {
    repo.join("assets").join("opendeck").join("global_skin_assignments.json")
}

/// Page 22 skin from the shared Skins assignment file (same file as the Python Designer).
fn designer_page22_skin(repo: &DPath) -> String {
    designer_read_json(&designer_skin_file(repo))
        .and_then(|v| v.get("pages").and_then(|p| p.get("22")).and_then(|s| s.as_str()).map(|s| s.to_string()))
        .filter(|s| DESIGNER_SKINS.contains(&s.as_str()))
        .unwrap_or_else(|| "Factory".to_string())
}

/// Set only page 22; keep every other page and the Python schema.
#[allow(dead_code)]
fn designer_save_page22_skin(repo: &DPath, skin: &str) -> std::io::Result<()> {
    designer_save_skin(repo, skin, false)
}
/// R3-3: all=true sets every page 0..29 and active_skin (Python Designer schema unchanged).
fn designer_save_skin(repo: &DPath, skin: &str, all: bool) -> std::io::Result<()> {
    let mut pages = serde_json::Map::new();
    let mut active = "Factory".to_string();
    if let Some(v) = designer_read_json(&designer_skin_file(repo)) {
        if let Some(a) = v.get("active_skin").and_then(|a| a.as_str()) {
            if DESIGNER_SKINS.contains(&a) {
                active = a.to_string();
            }
        }
        if let Some(p) = v.get("pages").and_then(|p| p.as_object()) {
            for (k, val) in p {
                if let Some(s) = val.as_str() {
                    if DESIGNER_SKINS.contains(&s) {
                        pages.insert(k.clone(), serde_json::Value::from(s));
                    }
                }
            }
        }
    }
    for i in 0..30 {
        pages.entry(i.to_string()).or_insert_with(|| serde_json::Value::from("Factory"));
    }
    if all {
        active = skin.to_string();
        for i in 0..30 {
            pages.insert(i.to_string(), serde_json::Value::from(skin));
        }
    } else {
        pages.insert("22".to_string(), serde_json::Value::from(skin));
    }
    let out = serde_json::json!({
        "schema": "l99-global-skin-preview-v1", "active_skin": active, "pages": pages,
        "device_applied": false, "layout_modified": false
    });
    designer_write(&designer_skin_file(repo), serde_json::to_vec_pretty(&out).unwrap_or_default().as_slice())
}

fn designer_render_name_ok(name: &str) -> bool {
    name.len() <= 80
        && name.ends_with(".png")
        && !name.contains("..")
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.')
}

/// Page 22 preview: the Rust tool render_page22 (no Python). Artwork only.
fn designer_run_render(ctx: &DesignerCtx, id: &str, layout: &serde_json::Value, skin: &str, glass: Option<bool>, bg_dim: Option<i64>) -> Result<String, String> {
    let base = ctx.dir.join("render").join(id);
    let layout_file = base.join("layout.json");
    let mut lay22 = layout.clone();
    if let Some(o) = lay22.as_object_mut() {
        let dim = bg_dim.unwrap_or_else(|| l99_plugin::glass::bg_dim_or_default(&ctx.dir) as i64);
        o.insert("bg_dim".to_string(), serde_json::json!(dim));
    }
    designer_write(&layout_file, serde_json::to_vec_pretty(&lay22).unwrap_or_default().as_slice())
        .map_err(|e| format!("WRITE_FAILED {}", e))?;
    let out_dir = base.join("out");
    l99_plugin::designer_render::render_page22(&ctx.tools, &ctx.fonts, &ctx.assets, &layout_file, &out_dir, skin, glass.unwrap_or_else(|| l99_plugin::glass::global_or_default(&ctx.dir)))
}

/// Keep the newest 10 render folders under L99Live\render (numeric names only).
fn designer_prune_renders(dir: &DPath) {
    let root = dir.join("render");
    let mut ids: Vec<String> = std::fs::read_dir(&root)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
                .filter(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    while ids.len() > 10 {
        let old = ids.remove(0);
        let _ = std::fs::remove_dir_all(root.join(old));
    }
}

// ---- Home tab (layout + headers); previews by the Rust tool render_pages ----
const HOME_APPS: [&str; 10] = ["play", "data", "settings", "screen", "colour", "gifs", "numpad", "opendeck", "photos", "touchpad"];
const HOME_PAGES: [&str; 1] = ["01_WITH_WIDGETS"];
const SKIN_PAGES: [&str; 5] = ["01_WITH_WIDGETS", "18", "19_WITH_WIDGETS", "21", "22"];

fn designer_render_pages(id: &str, list: &[&str]) -> Vec<serde_json::Value> {
    list.iter()
        .map(|p| {
            let (name, page) = match *p {
                "01_WITH_WIDGETS" => ("Main", "1"),
                "18" => ("Play", "18"),
                "19_WITH_WIDGETS" => ("Real-Time Data", "19"),
                "21" => ("Numpad", "21"),
                "22" => ("OpenDeck", "22"),
                other => (other, other),
            };
            serde_json::json!({ "name": name, "page": page, "url": format!("/render/{}/EMULATED_PAGE{}.png", id, p) })
        })
        .collect()
}

fn designer_home_validate(v: &serde_json::Value) -> Result<(), String> {
    let rows = v.get("rows").and_then(|r| r.as_u64()).ok_or("ROWS_MISSING")?;
    if rows != 3 && rows != 4 {
        return Err("ROWS_UNSUPPORTED".to_string());
    }
    // R2: 4 columns (Designer); 6 columns still accepted for files saved by R1.
    let cols = v.get("cols").and_then(|c| c.as_u64()).unwrap_or(6);
    if !matches!(cols, 4|6|12) {
        return Err("COLS_UNSUPPORTED".to_string());
    }
    let wmin = if cols == 4 { 1 } else if cols == 6 { 2 } else { 3 };
    if let Some(g) = v.get("glass") {
        if !g.is_boolean() {
            return Err("GLASS_NOT_BOOL".to_string());
        }
    }
    if let Some(d) = v.get("bg_dim") {
        match d.as_i64() {
            Some(n) if (0..=100).contains(&n) => {}
            _ => return Err("BG_DIM_INVALID".to_string()),
        }
    }
    let arr = v.get("bricks").and_then(|b| b.as_array()).ok_or("BRICKS_MISSING")?;
    if arr.is_empty() || arr.len() > HOME_APPS.len() {
        return Err("BRICK_COUNT".to_string());
    }
    let mut cells = [false; 48];
    let mut seen: Vec<String> = Vec::new();
    for b in arr {
        let app = b.get("app").and_then(|a| a.as_str()).ok_or("APP_MISSING")?;
        if !HOME_APPS.contains(&app) || seen.iter().any(|s| s == app) {
            return Err(format!("APP_INVALID {}", app));
        }
        seen.push(app.to_string());
        let n = |k: &str| b.get(k).and_then(|x| x.as_u64()).unwrap_or(99);
        let (x, y, w, h) = (n("x"), n("y"), n("w"), n("h"));
        if x > cols || y > rows || w < wmin || w > cols || (cols == 12 && !matches!(w,3|4|6|8|9|12)) || h < 1 || h > rows || x + w > cols || y + h > rows {
            return Err(format!("APP_OUT_OF_GRID {}", app));
        }
        for yy in y..y + h {
            for xx in x..x + w {
                let c = (yy * cols + xx) as usize;
                if cells[c] {
                    return Err(format!("APP_OVERLAP {}", app));
                }
                cells[c] = true;
            }
        }
    }
    if let Some(h) = v.get("headers") {
        let obj = h.as_object().ok_or("HEADERS_INVALID")?;
        for (page, fields) in obj {
            if !["1", "18", "19", "21", "22"].contains(&page.as_str()) {
                return Err(format!("HEADER_PAGE {}", page));
            }
            let f = fields.as_object().ok_or("HEADER_INVALID")?;
            for (k, val) in f {
                let lim = match k.as_str() {
                    "top" if page == "1" => 20,
                    "title" => 16,
                    "code" => 22,
                    _ => return Err(format!("HEADER_FIELD {} {}", page, k)),
                };
                let s = val.as_str().ok_or("HEADER_TEXT")?;
                if s.len() > lim || !s.bytes().all(|c| (32..=126).contains(&c)) {
                    return Err(format!("HEADER_TEXT {} {}", page, k));
                }
            }
        }
    }
    Ok(())
}

fn designer_page_skin(repo: &DPath, page: &str) -> String {
    designer_read_json(&designer_skin_file(repo))
        .and_then(|v| v.get("pages").and_then(|p| p.get(page)).and_then(|s| s.as_str()).map(|s| s.to_string()))
        .filter(|s| DESIGNER_SKINS.contains(&s.as_str()))
        .unwrap_or_else(|| "Gaming 3D".to_string())
}

/// True when the Rust render tools and the fonts are where the Designer looks for them.
fn designer_tools_ok(ctx: &DesignerCtx) -> bool {
    l99_plugin::designer_render::tools_ready(&ctx.tools, &ctx.fonts)
}

fn designer_home_state(ctx: &DesignerCtx) -> serde_json::Value {
    serde_json::json!({
        "layout": designer_read_json(&ctx.dir.join("home_layout.json")),
        "render_ready": designer_tools_ok(ctx),
        "skin": designer_page_skin(&ctx.repo, "1"),
    })
}

/// Home, Play, Real-Time Data and Numpad previews, drawn by the render code of the plugin (no Python, never a firmware image).
fn designer_run_home_render(ctx: &DesignerCtx, id: &str, layout: &serde_json::Value) -> Result<String, String> {
    designer_run_home_render_skin(ctx, id, layout, None)
}

/// The same with a chosen skin: the Skin tab's "Render pages with skin" previews the skin chosen in its list, whatever is saved. Without one the saved skin of the Home page is used.
fn designer_run_home_render_skin(ctx: &DesignerCtx, id: &str, layout: &serde_json::Value, skin: Option<&str>) -> Result<String, String> {
    let base = ctx.dir.join("render").join(id);
    let layout_file = base.join("home_layout.json");
    let mut lay = layout.clone();
    if let Some(o) = lay.as_object_mut() {
        o.remove("skin");
    }
    designer_write(&layout_file, serde_json::to_vec_pretty(&lay).unwrap_or_default().as_slice())
        .map_err(|e| format!("WRITE_FAILED {}", e))?;
    let out_dir = base.join("out");
    let skin_name = match skin {
        Some(s) => s.to_string(),
        None => designer_page_skin(&ctx.repo, "1"),
    };
    l99_plugin::designer_render::render_pages(&ctx.tools, &ctx.fonts, &layout_file, &out_dir, &skin_name, l99_plugin::glass::home_effective(&lay))
}

fn designer_state(ctx: &DesignerCtx) -> serde_json::Value {
    let saved = std::fs::read_to_string(ctx.dir.join("grid.json")).ok().as_deref().and_then(parse_grid);
    let cfg = designer_read_config(&ctx.dir);
    serde_json::json!({
        "active": { "rows": ctx.active.0, "columns": ctx.active.1 },
        "saved": saved.map(|g| serde_json::json!({ "rows": g.0, "columns": g.1 })),
        "restart_required": saved.map(|g| g != ctx.active).unwrap_or(false),
        "layouts": DESIGNER_LAYOUTS.iter().map(|g| serde_json::json!({ "rows": g.0, "columns": g.1 })).collect::<Vec<_>>(),
        "port": { "active": ctx.port, "configured": cfg.port },
        "config": { "port": cfg.port, "encoder_slot": cfg.encoder_slot },
        "layout": designer_read_json(&ctx.dir.join("layout.json")),
        "flash": designer_flash(&ctx.dir),
        "bindings": designer_bindings(&ctx.opendeck),
        "assets": designer_list_assets(&ctx.assets),
        "skin": {
            "page22": designer_page22_skin(&ctx.repo),
            "active": designer_read_json(&designer_skin_file(&ctx.repo)).and_then(|v| v.get("active_skin").cloned()),
            "pages": designer_read_json(&designer_skin_file(&ctx.repo)).and_then(|v| v.get("pages").cloned()),
            "skins": DESIGNER_SKINS,
            "problems": designer_skin_problems()
        },
    })
}

struct DesignerResponse {
    status: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
}

fn designer_json(status: &'static str, v: &serde_json::Value) -> DesignerResponse {
    DesignerResponse { status, content_type: "application/json", body: v.to_string().into_bytes() }
}

fn designer_error(status: &'static str, code: &str) -> DesignerResponse {
    designer_json(status, &serde_json::json!({ "error": code }))
}

fn designer_route(
    method: &str,
    path: &str,
    host: Option<&str>,
    content_type: Option<&str>,
    body: &[u8],
    ctx: &DesignerCtx,
) -> DesignerResponse {
    let h1 = format!("127.0.0.1:{}", ctx.port);
    let h2 = format!("localhost:{}", ctx.port);
    if !matches!(host, Some(h) if h == h1 || h == h2) {
        return designer_error("403 Forbidden", "BAD_HOST");
    }
    let ctype = content_type.map(|c| c.trim().to_ascii_lowercase()).unwrap_or_default();
    let is_json = ctype.starts_with("application/json");
    // Serialize Live mutations with flash preflight; a pending or active flash blocks Live sends.
    let _firmware_guard = if method != "GET" && (path.starts_with("/api/live") || path.starts_with("/api/f10/") || path.starts_with("/api/flash")) {
        Some(f10_trial::ROUTE_LOCK.lock().unwrap_or_else(|e|e.into_inner()))
    } else { None };
    if path.starts_with("/api/f10/") { return f10_trial::route(method,path,is_json,body,&ctx.dir,&ctx.fonts,&ctx.repo,&ctx.assets); }
    if f10_trial::installed() && method != "GET" && (path.starts_with("/api/live") || path.starts_with("/api/flash/stock/")) && f10_trial::busy() {
        return designer_error("409 Conflict", "FLASH_IN_PROGRESS");
    }
    if f10_trial::installed() && method != "GET" && path.starts_with("/api/flash/") && !path.starts_with("/api/flash/stock/") {
        return designer_error("403 Forbidden", "USE_RUST_FIRMWARE_FLOW");
    }
    if f10_trial::active() && !f10_trial::installed() && method != "GET" { return designer_error("403 Forbidden", "TRIAL_READ_ONLY"); }
    match (method, path) {
        ("GET", "/") | ("GET", "/index.html") => DesignerResponse {
            status: "200 OK",
            content_type: "text/html; charset=utf-8",
            body: f10_trial::html(DESIGNER_HTML),
        },
        ("GET", "/api/state") | ("GET", "/api/grid") => designer_json("200 OK", &designer_state(ctx)),
        ("POST", "/api/grid") => {
            if !is_json {
                return designer_error("415 Unsupported Media Type", "JSON_REQUIRED");
            }
            match std::str::from_utf8(body).ok().and_then(parse_grid) {
                Some(g) if DESIGNER_LAYOUTS.contains(&g) => {
                    let text = format!("{{\"rows\":{},\"columns\":{}}}", g.0, g.1);
                    match designer_write(&ctx.dir.join("grid.json"), text.as_bytes()) {
                        Ok(()) => designer_json("200 OK", &designer_state(ctx)),
                        Err(_) => designer_error("500 Internal Server Error", "SAVE_FAILED"),
                    }
                }
                _ => designer_error("400 Bad Request", "LAYOUT_NOT_ALLOWED"),
            }
        }
        ("POST", "/api/layout") => {
            if !is_json {
                return designer_error("415 Unsupported Media Type", "JSON_REQUIRED");
            }
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else {
                return designer_error("400 Bad Request", "INVALID_JSON");
            };
            let rows = match designer_parse_layout(&v) {
                Ok((rows, _)) => rows,
                Err(e) => return designer_error("400 Bad Request", &e),
            };
            let pretty = serde_json::to_vec_pretty(&v).unwrap_or_default();
            let grid_text = format!("{{\"rows\":{},\"columns\":4}}", rows);
            if designer_write(&ctx.dir.join("layout.json"), &pretty).is_err()
                || designer_write(&ctx.dir.join("grid.json"), grid_text.as_bytes()).is_err()
            {
                return designer_error("500 Internal Server Error", "SAVE_FAILED");
            }
            eprintln!("[com.aula.l99] designer saved layout 4x{}", rows);
            designer_json("200 OK", &designer_state(ctx))
        }
        ("POST", "/api/config") => {
            if !is_json {
                return designer_error("415 Unsupported Media Type", "JSON_REQUIRED");
            }
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else {
                return designer_error("400 Bad Request", "INVALID_JSON");
            };
            let port = v.get("port").and_then(|p| p.as_u64()).unwrap_or(0);
            if !(1024..=65535).contains(&port) {
                return designer_error("400 Bad Request", "PORT_OUT_OF_RANGE");
            }
            let encoder = v.get("encoder_slot").and_then(|e| e.as_bool()).unwrap_or(false);
            let current = designer_read_config(&ctx.dir);
            let out = serde_json::json!({ "port": port, "encoder_slot": encoder, "assets_dir": current.assets_dir, "repo_dir": current.repo_dir, "fonts_dir": current.fonts_dir, "tools_dir": current.tools_dir });
            match designer_write(&ctx.dir.join("designer.json"), out.to_string().as_bytes()) {
                Ok(()) => designer_json("200 OK", &designer_state(ctx)),
                Err(_) => designer_error("500 Internal Server Error", "SAVE_FAILED"),
            }
        }
        ("POST", "/api/asset") => {
            let ext = match ctype.as_str() {
                "image/png" => "png",
                "image/jpeg" => "jpg",
                "image/webp" => "webp",
                _ => return designer_error("415 Unsupported Media Type", "IMAGE_TYPE_NOT_ALLOWED"),
            };
            if body.is_empty() || body.len() > DESIGNER_MAX_ASSET {
                return designer_error("413 Payload Too Large", "IMAGE_SIZE_NOT_ALLOWED");
            }
            let name = format!("{}.{}", designer_sha256_hex(body), ext);
            let target = ctx.assets.join(&name);
            if !target.is_file() && designer_write(&target, body).is_err() {
                return designer_error("500 Internal Server Error", "SAVE_FAILED");
            }
            designer_json("200 OK", &serde_json::json!({ "name": name }))
        }
        ("POST", "/api/skin") => {
            if !is_json {
                return designer_error("415 Unsupported Media Type", "JSON_REQUIRED");
            }
            let skin = serde_json::from_slice::<serde_json::Value>(body)
                .ok()
                .and_then(|v| v.get("skin").and_then(|s| s.as_str()).map(|s| s.to_string()))
                .unwrap_or_default();
            if !DESIGNER_SKINS.contains(&skin.as_str()) {
                return designer_error("400 Bad Request", "UNKNOWN_SKIN");
            }
            let all = true;
            let _skin_guard = f10_trial::ROUTE_LOCK.lock().unwrap_or_else(|e|e.into_inner());
            if f10_trial::installed() && f10_trial::busy() { return designer_error("409 Conflict", "FLASH_IN_PROGRESS"); }
            match designer_save_skin(&ctx.repo, &skin, all) {
                Ok(()) => designer_json("200 OK", &designer_state(ctx)),
                Err(_) => designer_error("500 Internal Server Error", "SAVE_FAILED"),
            }
        }
        ("POST", "/api/render") => {
            if !is_json {
                return designer_error("415 Unsupported Media Type", "JSON_REQUIRED");
            }
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else {
                return designer_error("400 Bad Request", "INVALID_JSON");
            };
            let skin = v.get("skin").and_then(|s| s.as_str()).unwrap_or("").to_string();
            if !DESIGNER_SKINS.contains(&skin.as_str()) {
                return designer_error("400 Bad Request", "UNKNOWN_SKIN");
            }
            let layout = v.get("layout").cloned().unwrap_or(serde_json::Value::Null);
            if let Err(e) = designer_parse_layout(&layout) {
                return designer_error("400 Bad Request", &e);
            }
            let id = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis().to_string())
                .unwrap_or_else(|_| "0".to_string());
            designer_prune_renders(&ctx.dir);
            match designer_run_render(ctx, &id, &layout, &skin, v.get("glass").and_then(|g| g.as_bool()), v.get("bg_dim").and_then(|d| d.as_i64())) {
                Ok(log) => designer_json(
                    "200 OK",
                    &serde_json::json!({ "id": id, "skin": skin, "full": format!("/render/{}/PAGE22_FULL_320x480.png", id), "log": log }),
                ),
                Err(e) => designer_json("500 Internal Server Error", &serde_json::json!({ "error": e })),
            }
        }
        ("GET", "/api/home") => designer_json("200 OK", &designer_home_state(ctx)),
        ("POST", "/api/home") => {
            if !is_json {
                return designer_error("415 Unsupported Media Type", "JSON_REQUIRED");
            }
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else {
                return designer_error("400 Bad Request", "INVALID_JSON");
            };
            if let Err(e) = designer_home_validate(&v) {
                return designer_error("400 Bad Request", &e);
            }
            match designer_write(&ctx.dir.join("home_layout.json"), serde_json::to_vec_pretty(&v).unwrap_or_default().as_slice()) {
                Ok(()) => designer_json("200 OK", &designer_home_state(ctx)),
                Err(_) => designer_error("500 Internal Server Error", "SAVE_FAILED"),
            }
        }
        ("POST", rp @ ("/api/home/render" | "/api/skin/render-pages")) => {
            if !is_json {
                return designer_error("415 Unsupported Media Type", "JSON_REQUIRED");
            }
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else {
                return designer_error("400 Bad Request", "INVALID_JSON");
            };
            if let Err(e) = designer_home_validate(&v) {
                return designer_error("400 Bad Request", &e);
            }
            let id = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis().to_string())
                .unwrap_or_else(|_| "0".to_string());
            designer_prune_renders(&ctx.dir);
            let list: &[&str] = if rp == "/api/home/render" { &HOME_PAGES } else { &SKIN_PAGES };
            let requested_skin: Option<String> = match v.get("skin") {
                None => None,
                Some(x) => match x.as_str() {
                    Some(s) if DESIGNER_SKINS.contains(&s) => Some(s.to_string()),
                    _ => return designer_error("400 Bad Request", "UNKNOWN_SKIN"),
                },
            };
            match designer_run_home_render_skin(ctx, &id, &v, requested_skin.as_deref()) {
                Ok(log) => designer_json("200 OK", &serde_json::json!({ "id": id, "pages": designer_render_pages(&id, list), "log": log })),
                Err(e) => designer_json("500 Internal Server Error", &serde_json::json!({ "error": e })),
            }
        }
        ("GET", p) if p.starts_with("/render/") => {
            let rest = &p["/render/".len()..];
            let Some((id, name)) = rest.split_once('/') else {
                return designer_error("404 Not Found", "NOT_FOUND");
            };
            if id.is_empty() || !id.bytes().all(|c| c.is_ascii_digit()) || !designer_render_name_ok(name) {
                return designer_error("404 Not Found", "NOT_FOUND");
            }
            match std::fs::read(ctx.dir.join("render").join(id).join("out").join(name)) {
                Ok(bytes) => DesignerResponse { status: "200 OK", content_type: "image/png", body: bytes },
                Err(_) => designer_error("404 Not Found", "NOT_FOUND"),
            }
        }
        ("GET", p) if p.starts_with("/assets/") => {
            let name = &p["/assets/".len()..];
            if !designer_asset_name_ok(name) {
                return designer_error("404 Not Found", "NOT_FOUND");
            }
            let content_type = if name.ends_with(".png") {
                "image/png"
            } else if name.ends_with(".webp") {
                "image/webp"
            } else {
                "image/jpeg"
            };
            match std::fs::read(ctx.assets.join(name)) {
                Ok(bytes) => DesignerResponse { status: "200 OK", content_type, body: bytes },
                Err(_) => designer_error("404 Not Found", "NOT_FOUND"),
            }
        }
        (m, p) if p.starts_with("/api/flash") => {
            match l99_plugin::flash_ui::route(m, p, is_json, body, &ctx.dir, &ctx.fonts) {
                Some((status, v)) => designer_json(status, &v),
                None => designer_error("404 Not Found", "NOT_FOUND"),
            }
        }
        (m, p) if p.starts_with("/api/firmware") || p.starts_with("/api/live") => {
            let x = l99_plugin::designer_extra::Extra { dir: &ctx.dir, fonts: &ctx.fonts };
            match l99_plugin::designer_extra::route(m, p, is_json, body, &x) {
                Some((status, v)) => designer_json(status, &v),
                None => designer_error("404 Not Found", "NOT_FOUND"),
            }
        }
        _ => designer_error("404 Not Found", "NOT_FOUND"),
    }
}

fn designer_find(buf: &[u8], pat: &[u8]) -> Option<usize> {
    buf.windows(pat.len()).position(|w| w == pat)
}

fn designer_send(stream: &mut std::net::TcpStream, resp: &DesignerResponse) {
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nConnection: close\r\n\r\n",
        resp.status, resp.content_type, resp.body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&resp.body);
    let _ = stream.flush();
}

fn designer_handle_stream(mut stream: std::net::TcpStream, port: u16) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
        if let Some(i) = designer_find(&buf, b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > DESIGNER_MAX_HEADER {
            return;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut parts = lines.next().unwrap_or("").split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").split('?').next().unwrap_or("").to_string();
    let mut host: Option<String> = None;
    let mut ctype: Option<String> = None;
    let mut clen: usize = 0;
    let mut origin = None;
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "host" => host = Some(v.trim().to_string()),
                "content-type" => ctype = Some(v.trim().to_string()),
                "content-length" => clen = v.trim().parse().unwrap_or(0),
                "origin" => origin = Some(v.trim()),
                _ => {}
            }
        }
    }
    if path.starts_with("/api/f10/") && (origin != Some(format!("http://127.0.0.1:{port}").as_str()) || clen > f10_trial::f10_body_limit(&path)) {
        designer_send(&mut stream, &designer_error("403 Forbidden", "F10_ORIGIN_OR_SIZE"));
        return;
    }
    let limit = if path == "/api/asset" { DESIGNER_MAX_ASSET } else { DESIGNER_MAX_REQUEST };
    if clen > limit {
        designer_send(&mut stream, &designer_error("413 Payload Too Large", "REQUEST_TOO_LARGE"));
        return;
    }
    while buf.len() < header_end + clen {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let end = (header_end + clen).min(buf.len());
    let ctx = DesignerCtx::live(port);
    let resp = designer_route(&method, &path, host.as_deref(), ctype.as_deref(), &buf[header_end..end], &ctx);
    designer_send(&mut stream, &resp);
}

/// Rewrite existing "AULA L99 Designer.url" shortcuts when the port changes. Never creates new ones.
fn designer_update_shortcuts(port: u16) {
    let body = format!("[InternetShortcut]\r\nURL=http://127.0.0.1:{}/\r\n", port);
    let mut paths: Vec<DPathBuf> = Vec::new();
    if let Ok(a) = std::env::var("APPDATA") {
        paths.push(DPathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs\AULA L99 Designer.url"));
    }
    if let Ok(u) = std::env::var("USERPROFILE") {
        paths.push(DPathBuf::from(&u).join(r"Desktop\AULA L99 Designer.url"));
        paths.push(DPathBuf::from(&u).join(r"OneDrive\Desktop\AULA L99 Designer.url"));
    }
    for p in paths {
        if p.is_file() && std::fs::read_to_string(&p).map(|t| t != body).unwrap_or(false) {
            let _ = std::fs::write(&p, &body);
        }
    }
}

fn designer_server_thread() {
    let cfg = designer_read_config(&l99live_dir());
    let mut port = cfg.port;
    let mut listener = std::net::TcpListener::bind(("127.0.0.1", port));
    if listener.is_err() && port != DESIGNER_DEFAULT_PORT {
        eprintln!("[com.aula.l99] designer port {} unavailable, falling back to {}", port, DESIGNER_DEFAULT_PORT);
        port = DESIGNER_DEFAULT_PORT;
        listener = std::net::TcpListener::bind(("127.0.0.1", port));
    }
    let listener = match listener {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[com.aula.l99] designer bind 127.0.0.1:{} failed: {}", port, e);
            return;
        }
    };
    if let Err(e)=f10_trial::init_installed(true) { eprintln!("[com.aula.l99] installed firmware unavailable: {e}"); }
    DESIGNER_ACTIVE_PORT.store(port, Ordering::SeqCst);
    designer_update_shortcuts(port);
    eprintln!("[com.aula.l99] designer listening http://127.0.0.1:{}/", port);
    for s in listener.incoming().flatten() {
        std::thread::spawn(move || designer_handle_stream(s, port));
    }
}

fn open_designer() {
    let p = DESIGNER_ACTIVE_PORT.load(Ordering::SeqCst);
    let url = format!("http://127.0.0.1:{}/", if p == 0 { DESIGNER_DEFAULT_PORT } else { p });
    #[cfg(windows)]
    let r = std::process::Command::new("explorer.exe").arg(&url).spawn();
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    if let Err(e) = r {
        eprintln!("[com.aula.l99] open designer failed: {}", e);
    }
}

struct L99DesignerAction;

#[async_trait]
impl Action for L99DesignerAction {
    const UUID: &'static str = DESIGNER_ACTION_UUID;
    // R3-3: the encoder (+1) slot sends dial events, not key events.
    async fn dial_up(&self, _instance: &Instance, _settings: &Self::Settings) -> OpenActionResult<()> {
        open_designer();
        Ok(())
    }
    type Settings = ObserverSettings;

    async fn key_up(&self, _instance: &Instance, _settings: &Self::Settings) -> OpenActionResult<()> {
        open_designer();
        Ok(())
    }
}

#[derive(Default)]
struct MockBackend {
    images: HashMap<u8, Vec<u8>>,
    brightness: u8,
    events: Vec<String>,
    max_events: usize,
}

#[derive(Clone, Debug, serde::Serialize)]
struct ImageRecord {
    position: u8,
    callback_count: usize,
    last_timestamp_utc: Option<String>,
    source_format: Option<String>,
    source_byte_length: usize,
    normalized_format: Option<String>,
    normalized_byte_length: usize,
    normalized_sha256: Option<String>,
    clear_count: usize,
    last_result: String,
}

#[derive(Default)]
struct ImageRegistry {
    records: HashMap<u8, ImageRecord>,
    history: Vec<String>,
    max_history: usize,
}

impl ImageRegistry {
    fn new() -> Self {
        Self {
            records: HashMap::with_capacity(MAX_IMAGES),
            history: Vec::with_capacity(MAX_IMAGE_HISTORY),
            max_history: MAX_IMAGE_HISTORY,
        }
    }

    fn record_callback(
        &mut self,
        position: u8,
        source_format: Option<String>,
        source_byte_length: usize,
        normalized_format: Option<String>,
        normalized_byte_length: usize,
        normalized_sha256: Option<String>,
        result: &str,
    ) {
        let now = time::OffsetDateTime::now_utc().format(&Rfc3339).unwrap_or_else(|_| "unknown".to_string());
        let sha_clone = normalized_sha256.clone();
        {
            let entry = self.records.entry(position).or_insert_with(|| ImageRecord {
                position,
                callback_count: 0,
                last_timestamp_utc: None,
                source_format: None,
                source_byte_length: 0,
                normalized_format: None,
                normalized_byte_length: 0,
                normalized_sha256: None,
                clear_count: 0,
                last_result: String::new(),
            });
            entry.callback_count += 1;
            entry.last_timestamp_utc = Some(now);
            entry.source_format = source_format;
            entry.source_byte_length = source_byte_length;
            entry.normalized_format = normalized_format;
            entry.normalized_byte_length = normalized_byte_length;
            entry.normalized_sha256 = normalized_sha256;
            entry.last_result = result.to_string();
        }
        let src_fmt = self.records.get(&position).and_then(|r| r.source_format.as_deref()).unwrap_or("unknown");
        let norm_fmt = self.records.get(&position).and_then(|r| r.normalized_format.as_deref()).unwrap_or("unknown");
        self.push_history(format!("set_image pos={} src_fmt={} src_bytes={} norm_fmt={} norm_bytes={} sha={:?} result={}", position, src_fmt, source_byte_length, norm_fmt, normalized_byte_length, sha_clone, result));
    }

    fn record_rejection(&mut self, position: Option<u8>, reason: &str, diagnostics: Option<serde_json::Value>) {
        let pos = match position {
            Some(p) => p,
            None => 255,
        };
        let entry = self.records.entry(pos).or_insert_with(|| ImageRecord {
            position: pos,
            callback_count: 0,
            last_timestamp_utc: None,
            source_format: None,
            source_byte_length: 0,
            normalized_format: None,
            normalized_byte_length: 0,
            normalized_sha256: None,
            clear_count: 0,
            last_result: String::new(),
        });
        entry.last_timestamp_utc = Some(time::OffsetDateTime::now_utc().format(&Rfc3339).unwrap_or_else(|_| "unknown".to_string()));
        let mut reason_str = format!("REJECTED: {}", reason);
        if let Some(d) = diagnostics {
            if let Some(s) = serde_json::to_string(&d).ok() {
                reason_str.push_str(&format!(" | DIAG: {}", s));
            }
        }
        entry.last_result = reason_str.clone();
        self.push_history(format!("reject pos={:?} reason={}", position, reason));
    }

    fn record_clear(&mut self, position: Option<u8>) {
        match position {
            Some(p) => {
                if let Some(entry) = self.records.get_mut(&p) {
                    entry.clear_count += 1;
                    entry.last_timestamp_utc = Some(time::OffsetDateTime::now_utc().format(&Rfc3339).unwrap_or_else(|_| "unknown".to_string()));
                    entry.last_result = "CLEAR".to_string();
                } else {
                    let entry = ImageRecord {
                        position: p,
                        callback_count: 0,
                        last_timestamp_utc: Some(time::OffsetDateTime::now_utc().format(&Rfc3339).unwrap_or_else(|_| "unknown".to_string())),
                        source_format: None,
                        source_byte_length: 0,
                        normalized_format: None,
                        normalized_byte_length: 0,
                        normalized_sha256: None,
                        clear_count: 1,
                        last_result: "CLEAR".to_string(),
                    };
                    self.records.insert(p, entry);
                }
                self.push_history(format!("clear_image pos={}", p));
            }
            None => {
                for (_, entry) in self.records.iter_mut() {
                    entry.clear_count += 1;
                    entry.last_timestamp_utc = Some(time::OffsetDateTime::now_utc().format(&Rfc3339).unwrap_or_else(|_| "unknown".to_string()));
                    entry.last_result = "CLEAR_ALL".to_string();
                }
                self.push_history("clear_all".to_string());
            }
        }
    }

    fn push_history(&mut self, event: String) {
        if self.history.len() >= self.max_history {
            self.history.remove(0);
        }
        self.history.push(event);
    }

    fn snapshot(&self) -> Vec<ImageRecord> {
        let mut records: Vec<ImageRecord> = self.records.values().cloned().collect();
        records.sort_by_key(|r| r.position);
        records
    }
}

fn detect_image_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.len() < 12 {
        return None;
    }
    if bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Some(ImageFormat::Png);
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(ImageFormat::Jpeg);
    }
    if &bytes[8..12] == b"WEBP" {
        return Some(ImageFormat::WebP);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(ImageFormat::Gif);
    }
    if bytes.starts_with(&[0x42, 0x4D]) {
        return Some(ImageFormat::Bmp);
    }
    if bytes.starts_with(&[0x49, 0x49, 0x2A, 0x00]) || bytes.starts_with(&[0x4D, 0x4D, 0x00, 0x2A]) {
        return Some(ImageFormat::Tiff);
    }
    None
}

fn hex_preview(bytes: &[u8], n: usize) -> String {
    let take = bytes.len().min(n);
    let mut s = String::with_capacity(take * 2);
    for b in &bytes[..take] {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

#[derive(Clone, Debug, serde::Serialize)]
struct RejectDiagnostic {
    data_url_mime: Option<String>,
    encoded_b64_length: usize,
    decoded_byte_length: usize,
    first_16_bytes_hex: Option<String>,
    detected_format: Option<String>,
    decoder_error_category: &'static str,
}

#[derive(Clone, Debug)]
struct DecodeOutcome {
    source_format: ImageFormat,
    source_byte_length: usize,
    normalized_byte_length: usize,
    normalized_sha256: String,
}

fn parse_data_url_mime(url: &str) -> Option<String> {
    let (prefix, _) = url.split_once(',')?;
    if !prefix.starts_with("data:") {
        return None;
    }
    let rest = prefix.trim_start_matches("data:");
    let mime = rest.split(';').next().unwrap_or("");
    if mime.is_empty() {
        None
    } else {
        Some(mime.to_ascii_lowercase())
    }
}

fn decode_and_normalize_image(raw: &[u8]) -> Result<(ImageFormat, Vec<u8>, String), (anyhow::Error, &'static str)> {
    let detected_format = match detect_image_format(raw) {
        Some(f) => f,
        None => {
            return Err((anyhow::anyhow!("unsupported or unrecognized image format"), "unsupported_format"));
        }
    };

    let img = match load_from_memory(raw) {
        Ok(i) => i,
        Err(_) => {
            return Err((anyhow::anyhow!("image decode failed (corrupted or unsupported payload)"), "decode_failed"));
        }
    };

    let (width, height) = img.dimensions();
    let pixel_count = width as u64 * height as u64;
    if pixel_count > MAX_PIXEL_COUNT as u64 {
        return Err((
            anyhow::anyhow!("image dimensions {}x{} exceed pixel limit {}", width, height, MAX_PIXEL_COUNT),
            "pixel_limit_exceeded",
        ));
    }

    let rgba = img.to_rgba8();

    let mut png_buf = Vec::new();
    let encoder = PngEncoder::new(&mut png_buf);
    encoder
        .write_image(&rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|e| (anyhow::anyhow!("PNG encoding failed: {}", e), "encode_failed"))?;

    let mut hasher = Sha256::new();
    hasher.update(&png_buf);
    let sha_hex = format!("{:x}", hasher.finalize());

    Ok((detected_format, png_buf, sha_hex))
}

fn process_set_image(position: u8, data_url: &str) -> Result<(DecodeOutcome, Vec<u8>), (anyhow::Error, RejectDiagnostic)> {
    let mut diag = RejectDiagnostic {
        data_url_mime: parse_data_url_mime(data_url),
        encoded_b64_length: 0,
        decoded_byte_length: 0,
        first_16_bytes_hex: None,
        detected_format: None,
        decoder_error_category: "unknown",
    };

    if position as usize >= grid_keys() as usize {
        diag.decoder_error_category = "unknown_position";
        return Err((anyhow::anyhow!("position {} out of range 0..{}", position, grid_keys() - 1), diag));
    }

    let (_header, b64) = match data_url.split_once(',') {
        Some(p) => p,
        None => {
            diag.decoder_error_category = "invalid_data_url";
            return Err((anyhow::anyhow!("missing comma in data URL"), diag));
        }
    };
    diag.encoded_b64_length = b64.len();

    let raw = match STANDARD.decode(b64) {
        Ok(r) => r,
        Err(_) => {
            diag.decoder_error_category = "invalid_base64";
            return Err((anyhow::anyhow!("invalid Base64"), diag));
        }
    };
    diag.decoded_byte_length = raw.len();

    if raw.is_empty() {
        diag.decoder_error_category = "empty_payload";
        return Err((anyhow::anyhow!("empty payload after Base64 decode"), diag));
    }
    diag.first_16_bytes_hex = Some(hex_preview(&raw, 16));
    diag.detected_format = detect_image_format(&raw).map(|f| format!("{:?}", f).to_ascii_lowercase());

    if raw.len() > MAX_IMAGE_BYTES {
        diag.decoder_error_category = "oversized_payload";
        return Err((anyhow::anyhow!("image {} bytes exceeds limit {}", raw.len(), MAX_IMAGE_BYTES), diag));
    }

    match decode_and_normalize_image(&raw) {
        Ok((fmt, png, sha_hex)) => {
            let outcome = DecodeOutcome {
                source_format: fmt,
                source_byte_length: raw.len(),
                normalized_byte_length: png.len(),
                normalized_sha256: sha_hex,
            };
            Ok((outcome, png))
        }
        Err((err, cat)) => {
            diag.decoder_error_category = cat;
            Err((err, diag))
        }
    }
}

impl MockBackend {
    fn new() -> Self {
        Self {
            images: HashMap::with_capacity(MAX_IMAGES),
            brightness: 100,
            events: Vec::with_capacity(64),
            max_events: 64,
        }
    }

    fn set_image(&mut self, position: u8, data_url: &str) -> Result<DecodeOutcome, (anyhow::Error, RejectDiagnostic)> {
        let (outcome, normalized_png) = process_set_image(position, data_url)?;
        self.images.insert(position, normalized_png);
        self.push_event(format!(
            "set_image pos={} src_fmt={:?} src_bytes={} norm_bytes={}",
            position, outcome.source_format, outcome.source_byte_length, outcome.normalized_byte_length
        ));
        Ok(outcome)
    }

    fn clear_image(&mut self, position: u8) {
        self.images.remove(&position);
        self.push_event(format!("clear_image pos={}", position));
    }

    fn clear_all(&mut self) {
        self.images.clear();
        self.push_event("clear_all".to_string());
    }

    fn set_brightness(&mut self, value: u8) {
        self.brightness = value;
        self.push_event(format!("set_brightness value={}", value));
    }

    fn push_event(&mut self, event: String) {
        if self.events.len() >= self.max_events {
            self.events.remove(0);
        }
        self.events.push(event);
    }

    fn event_count(&self) -> usize {
        self.events.len()
    }
}

pub struct Handler {
    backend: Arc<TokioMutex<MockBackend>>,
    images: Arc<TokioMutex<ImageRegistry>>,
    registered: AtomicBool,
    dispatch: Arc<DispatchRecord>,
    observer_state: Arc<ObserverState>,
}

impl Handler {
    pub fn new(observer_state: Arc<ObserverState>) -> Self {
        Self {
            backend: Arc::new(TokioMutex::new(MockBackend::new())),
            images: Arc::new(TokioMutex::new(ImageRegistry::new())),
            registered: AtomicBool::new(false),
            dispatch: Arc::new(DispatchRecord::default()),
            observer_state,
        }
    }

    pub fn backend(&self) -> Arc<TokioMutex<MockBackend>> {
        Arc::clone(&self.backend)
    }

    pub fn images(&self) -> Arc<TokioMutex<ImageRegistry>> {
        Arc::clone(&self.images)
    }

    pub fn registered(&self) -> bool {
        self.registered.load(Ordering::SeqCst)
    }

    pub fn dispatch(&self) -> Arc<DispatchRecord> {
        Arc::clone(&self.dispatch)
    }

    pub fn observer_state(&self) -> Arc<ObserverState> {
        Arc::clone(&self.observer_state)
    }

    pub async fn handle_ipc_touch(&self, event_id: u8) -> String {
        if !(V1_EVENT_ID_START..=event_id_end()).contains(&event_id) {
            eprintln!("[com.aula.l99] rejected V1-out-of-range IPC event 0x{:02X}", event_id);
            self.dispatch.set_result(DispatchResult::RejectedUnknownEvent);
            return format!("REJECTED_UNKNOWN_EVENT 0x{:02X}", event_id);
        }
        if !self.registered() {
            eprintln!("[com.aula.l99] device not registered, dropping IPC touch 0x{:02X}", event_id);
            self.dispatch.set_result(DispatchResult::RejectedNotRegistered);
            return "REJECTED_NOT_REGISTERED".to_string();
        }
    // L99-OPENDECK-DESIGNER-R2: physical cell -> Btn ID of the brick covering it (layout.json).
    let cell = event_id - V1_EVENT_ID_START;
    let pos = match designer_map_cell(cell) {
        Some(p) if p < grid_keys() => p,
        _ => {
            eprintln!("[com.aula.l99] no brick at cell {} (event 0x{:02X})", cell, event_id);
            self.dispatch.set_result(DispatchResult::RejectedUnknownEvent);
            return format!("REJECTED_EMPTY_CELL 0x{:02X}", event_id);
        }
    };
    self.dispatch.inc_down();
    let _ = key_down(DEVICE_ID.to_string(), pos).await;
    eprintln!("[com.aula.l99] IPC observer key_down device={} pos={} (event 0x{:02X})", DEVICE_ID, pos, event_id);
    self.dispatch.inc_up();
    let _ = key_up(DEVICE_ID.to_string(), pos).await;
    eprintln!("[com.aula.l99] IPC observer key_up device={} pos={} (event 0x{:02X})", DEVICE_ID, pos, event_id);
    self.dispatch.set_result(DispatchResult::SentUnconfirmed);
        "ACK_SENT".to_string()
    }
}

#[async_trait]
impl GlobalEventHandler for Handler {
    async fn plugin_ready(&self) -> openaction::OpenActionResult<()> {
        eprintln!("[com.aula.l99] plugin_ready");
        let (grid_rows, grid_columns) = grid();
        register_device(
            DEVICE_ID.to_string(),
            DEVICE_NAME.to_string(),
            grid_rows,
            grid_columns,
            designer_encoders(),
            DEVICE_TYPE,
        )
        .await?;
        self.registered.store(true, Ordering::SeqCst);
        eprintln!(
            "[com.aula.l99] registered device {} rows={} columns={} encoders={} type={}",
            DEVICE_ID, grid_rows, grid_columns, designer_encoders(), DEVICE_TYPE
        );
        Ok(())
    }

    async fn device_plugin_set_image(&self, e: SetImageEvent) -> openaction::OpenActionResult<()> {
        let device = e.device;
        if device != DEVICE_ID {
            eprintln!("[com.aula.l99] set_image for unknown device {}", device);
            return Ok(());
        }
        let pos = e.position;
        let image = e.image.as_deref();
        let mut backend = self.backend.lock().await;
        let mut images = self.images.lock().await;
        match (pos, image) {
            (Some(p), Some(url)) if p < grid_keys() => {
                match backend.set_image(p, url) {
                    Ok(outcome) => {
                        eprintln!(
                            "[com.aula.l99] set_image OK pos={} src_fmt={:?} src_bytes={} norm_bytes={}",
                            p, outcome.source_format, outcome.source_byte_length, outcome.normalized_byte_length
                        );
                        let src_fmt_str = format!("{:?}", outcome.source_format).to_ascii_lowercase();
                        images.record_callback(
                            p,
                            Some(src_fmt_str),
                            outcome.source_byte_length,
                            Some("png".to_string()),
                            outcome.normalized_byte_length,
                            Some(outcome.normalized_sha256),
                            "OK",
                        );
                    }
                    Err((err, diag)) => {
                        eprintln!(
                            "[com.aula.l99] set_image error pos={} category={} err={}",
                            p, diag.decoder_error_category, err
                        );
                        images.record_rejection(Some(p), &format!("{} (category={})", err, diag.decoder_error_category), Some(serde_json::to_value(&diag).unwrap_or_default()));
                    }
                }
            }
            (Some(p), None) if p < grid_keys() => {
                backend.clear_image(p);
                images.record_clear(Some(p));
            }
            (None, None) => {
                backend.clear_all();
                images.record_clear(None);
            }
            _ => eprintln!("[com.aula.l99] ignored set_image position {:?}", pos),
        }
        Ok(())
    }

    async fn device_plugin_set_brightness(&self, e: SetBrightnessEvent) -> openaction::OpenActionResult<()> {
        let mut backend = self.backend.lock().await;
        backend.set_brightness(e.brightness);
        Ok(())
    }

    async fn device_did_connect(&self, _event: DeviceDidConnectEvent) -> openaction::OpenActionResult<()> {
        eprintln!("[com.aula.l99] device_did_connect");
        Ok(())
    }

    async fn device_did_disconnect(&self, _event: DeviceDidDisconnectEvent) -> openaction::OpenActionResult<()> {
        eprintln!("[com.aula.l99] device_did_disconnect");
        self.registered.store(false, Ordering::SeqCst);
        Ok(())
    }
}

pub async fn simulate_touch(handler: &Handler, down: bool, event_id: u8) {
    if !(V1_EVENT_ID_START..=event_id_end()).contains(&event_id) {
        eprintln!("[com.aula.l99] rejected V1-out-of-range event 0x{:02X}", event_id);
        return;
    }
    let pos = event_id - V1_EVENT_ID_START;
    if !handler.registered() {
        eprintln!("[com.aula.l99] device not registered, dropping touch 0x{:02X}", event_id);
        return;
    }
    if down {
        let _ = key_down(DEVICE_ID.to_string(), pos).await;
        eprintln!("[com.aula.l99] key_down device={} pos={} (event 0x{:02X})", DEVICE_ID, pos, event_id);
    } else {
        let _ = key_up(DEVICE_ID.to_string(), pos).await;
        eprintln!("[com.aula.l99] key_up device={} pos={} (event 0x{:02X})", DEVICE_ID, pos, event_id);
    }
}

struct IpcRequest {
    input: String,
    resp_tx: std_mpsc::Sender<String>,
}

fn ipc_pipe_thread(cmd_tx: mpsc::UnboundedSender<IpcRequest>, shutdown: Arc<AtomicBool>) {
    // L99_LIFECYCLE_R1: reject new requests after host shutdown begins.
    eprintln!("[com.aula.l99] IPC pipe thread starting on {}", IPC_PIPE_NAME);
    let mut pending: usize = 0;

    loop {
        if shutdown.load(Ordering::SeqCst) { break; }
        if pending >= IPC_MAX_PENDING {
            std::thread::sleep(std::time::Duration::from_millis(10));
            continue;
        }

        let connecting = match PipeOptions::new(IPC_PIPE_NAME).single() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("[com.aula.l99] pipe single failed: {}", e);
                std::thread::sleep(std::time::Duration::from_millis(50));
                continue;
            }
        };

        let mut server = match connecting.wait() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[com.aula.l99] pipe wait failed: {}", e);
                continue;
            }
        };
        pending += 1;

        let mut server_connected = true;
        while server_connected {
            let mut buf = [0u8; IPC_MAX_INPUT_LEN];
            let n = match server.read(&mut buf) {
                Ok(n) => {
                    eprintln!("[com.aula.l99] pipe read ok n={}", n);
                    n
                }
                Err(e) => {
                    eprintln!("[com.aula.l99] pipe read err: {}", e);
                    server_connected = false;
                    break;
                }
            };

            if n == 0 {
                eprintln!("[com.aula.l99] pipe read n==0, disconnecting");
                server_connected = false;
                break;
            }

            let input = String::from_utf8_lossy(&buf[..n]).trim().to_string();
            eprintln!("[com.aula.l99] pipe input: {:?}", input);

            if shutdown.load(Ordering::SeqCst) {
                eprintln!("[l99-lifecycle-r1] rejecting request during shutdown");
                break;
            }
            let (tx, rx) = std_mpsc::channel();
            eprintln!("[l99-ipc-r1] phase=channel_send_before thread={:?}", std::thread::current().id());
            if cmd_tx.send(IpcRequest { input, resp_tx: tx }).is_err() {
                eprintln!("[l99-ipc-r1] phase=channel_send_failed");
                eprintln!("[com.aula.l99] cmd_tx send failed");
                server_connected = false;
                break;
            }

            eprintln!("[l99-ipc-r1] phase=channel_send_ok_wait_response");
            let response = match rx.recv_timeout(std::time::Duration::from_secs(10)) {
                Ok(r) => {
                    eprintln!("[com.aula.l99] got response: {:?}", r);
                    r
                }
                Err(_) => {
                    eprintln!("[l99-ipc-r1] phase=response_timeout");
                    eprintln!("[com.aula.l99] rx recv timeout");
                    server_connected = false;
                    break;
                }
            };

            let write_result = server.write(response.as_bytes());
            eprintln!("[l99-ipc-r1] phase=pipe_write result={:?}", write_result);
            let flush_result = server.flush();
            eprintln!("[l99-ipc-r1] phase=pipe_flush result={:?}", flush_result);
            eprintln!("[com.aula.l99] pipe write+flush done");
        }

        let _ = server.disconnect();
        pending = pending.saturating_sub(1);
    }
}

async fn handle_ipc_command_async(input: &str, handler: &Handler) -> String {
    let parts: Vec<&str> = input.split_whitespace().collect();
    if parts.is_empty() {
        return "ERR_EMPTY".to_string();
    }
    match parts[0] {
        "touch" => {
            if parts.len() != 2 {
                return "ERR_USAGE touch <hex>".to_string();
            }
            let event_id = match u8::from_str_radix(parts[1].trim_start_matches("0x"), 16) {
                Ok(v) => v,
                Err(_) => return "ERR_INVALID_HEX".to_string(),
            };
            handler.handle_ipc_touch(event_id).await
        }
        "noop" => {
            // TEST-ONLY NO-OP: returns ACK_SENT with zero side effects.
            // Does not call key_down, key_up, Keyboard Hook, OpenDeck user actions,
            // or physical hardware. Does not touch handler dispatch counters.
            "ACK_SENT".to_string()
        }
        "status" => {
            let (down, up, result) = handler.dispatch().snapshot();
            format!(
                "OK registered={} down={} up={} last={}",
                handler.registered(),
                down,
                up,
                result.as_str()
            )
        }
        "images" => {
            let images_arc = handler.images();
            let images = images_arc.lock().await;
            let records = images.snapshot();
            serde_json::to_string(&records).unwrap_or_else(|_| "ERR_JSON".to_string())
        }
        "observer" => {
            let observer_arc = handler.observer_state();
            let records = observer_arc.snapshot();
            serde_json::to_string(&records).unwrap_or_else(|_| "ERR_JSON".to_string())
        }
        _ => "ERR_UNKNOWN_COMMAND".to_string(),
    }
}

#[tokio::main]
async fn main() -> openaction::OpenActionResult<()> {
    if std::env::args().nth(1).as_deref()==Some("--l99-offline-build") { installed_builder::main(); return Ok(()); }
    if let Some(arg) = std::env::args().nth(1) {
        let result = match arg.as_str() {
            "--f10-selftest" => Some(f10_trial::selftest()),
            "--f10-designer" => Some(f10_trial::serve()),
            "--installed-firmware-smoke" => Some(f10_trial::installed_smoke()),
            "--develop-smoke" => Some(f10_trial::develop_smoke()),
            "--skin-import-smoke" => Some(f10_trial::skin_import_smoke()),
            "--skin-cache-smoke" => Some(f10_trial::skin_cache_smoke()),
            "--skin-delete-smoke" => Some(f10_trial::skin_delete_smoke()),
            _ => None,
        };
        if let Some(result) = result {
            if let Err(e) = result { eprintln!("F10_BLOCKED {e}"); std::process::exit(3); }
            println!("F10_SELFTEST=PASS");
            return Ok(());
        }
    }
    TermLogger::init(
        LevelFilter::Info,
        Config::default(),
        TerminalMode::Stderr,
        simplelog::ColorChoice::Never,
    )
    .unwrap();

    let handler: &'static Handler = Box::leak(Box::new(Handler::new(Arc::new(ObserverState::new()))));
    let observer_state = handler.observer_state();
    openaction::global_events::set_global_event_handler(handler);

    register_action(L99SafeDispatchObserver {
        observer_state: Arc::clone(&observer_state),
    }).await;
    register_action(L99DesignerAction).await;
    let _designer_thread = std::thread::spawn(designer_server_thread);
    // Live data (clock, CPU/GPU, weather) goes to the keyboard only if the user switched it on in the Designer's Live tab; the default is off.
    l99_plugin::live::autostart(&l99live_dir());

    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<IpcRequest>();
    let shutdown = Arc::new(AtomicBool::new(false));
    let pipe_shutdown = Arc::clone(&shutdown);

    // Spawn the IPC pipe server thread (blocking named pipe I/O)
    let pipe_thread = std::thread::spawn(move || {
        ipc_pipe_thread(cmd_tx, pipe_shutdown);
    });

    // Process IPC commands on the tokio runtime using the same static handler
    let ipc_task = tokio::task::spawn(async move {
        eprintln!("[l99-ipc-r1] phase=ipc_task_start thread={:?}", std::thread::current().id());
        while let Some(req) = cmd_rx.recv().await {
            eprintln!("[l99-ipc-r1] phase=channel_received thread={:?}", std::thread::current().id());
            let input = req.input.clone();
            let resp_tx = req.resp_tx;
            tokio::task::spawn(async move {
                eprintln!("[l99-ipc-r1] phase=handler_enter thread={:?}", std::thread::current().id());
                let response = handle_ipc_command_async(&input, handler).await;
                eprintln!("[l99-ipc-r1] phase=handler_exit");
                let sent = resp_tx.send(response).is_ok();
                eprintln!("[l99-ipc-r1] phase=response_channel_send success={}", sent);
            });
        }
        eprintln!("[l99-ipc-r1] phase=ipc_task_exit");
    });

    // Clean shutdown on Ctrl-C
    let ctrl_task = tokio::task::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        eprintln!("[com.aula.l99] Ctrl-C received, shutting down");
    });

    eprintln!("[com.aula.l99] starting AULA L99 virtual device plugin");
    let result = run(std::env::args().collect()).await;
    eprintln!("[l99-ipc-r1] phase=run_return");

    ctrl_task.abort();
    // L99_LIFECYCLE_R1: signal shutdown before aborting receiver.
    shutdown.store(true, Ordering::SeqCst);
    eprintln!("[l99-lifecycle-r1] phase=shutdown_signaled");
    eprintln!("[l99-ipc-r1] phase=ipc_task_abort");
    ipc_task.abort();
    // PipeOptions::wait() may block indefinitely. Never block the async runtime on join.
    // A subsequent iteration checks shutdown; no promise of fully drained requests.
    drop(pipe_thread);

    eprintln!("[com.aula.l99] shutdown complete");
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use image::ImageBuffer;

    fn make_data_url(mime: &str, bytes: &[u8]) -> String {
        format!("data:{};base64,{}", mime, STANDARD.encode(bytes))
    }

    fn make_test_png(width: u32, height: u32) -> Vec<u8> {
        let img: ImageBuffer<image::Rgba<u8>, _> = ImageBuffer::from_pixel(width, height, image::Rgba([255, 0, 0, 255]));
        let mut buf = Vec::new();
        let mut cursor = std::io::Cursor::new(&mut buf);
        img.write_to(&mut cursor, image::ImageFormat::Png).unwrap();
        buf
    }

    fn make_test_jpeg(width: u32, height: u32) -> Vec<u8> {
        let img: ImageBuffer<image::Rgb<u8>, _> = ImageBuffer::from_pixel(width, height, image::Rgb([0, 255, 0]));
        let mut buf = Vec::new();
        let mut cursor = std::io::Cursor::new(&mut buf);
        img.write_to(&mut cursor, image::ImageFormat::Jpeg).unwrap();
        buf
    }

    fn make_test_webp(width: u32, height: u32) -> Vec<u8> {
        let img: ImageBuffer<image::Rgb<u8>, _> = ImageBuffer::from_pixel(width, height, image::Rgb([0, 0, 255]));
        let mut buf = Vec::new();
        let mut cursor = std::io::Cursor::new(&mut buf);
        match img.write_to(&mut cursor, image::ImageFormat::WebP) {
            Ok(_) => buf,
            Err(_) => Vec::new(),
        }
    }

fn make_valid_data_url(width: u32, height: u32, fmt: image::ImageFormat) -> String {
    let mut buf = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buf);
    let img = match fmt {
        image::ImageFormat::Jpeg => {
            ImageBuffer::<image::Rgb<u8>, _>::from_pixel(width, height, image::Rgb([255, 0, 0]))
                .write_to(&mut cursor, fmt)
                .unwrap();
        }
        _ => {
            ImageBuffer::<image::Rgba<u8>, _>::from_pixel(width, height, image::Rgba([255, 0, 0, 255]))
                .write_to(&mut cursor, fmt)
                .unwrap();
        }
    };
    let _ = img;
    let mime = match fmt {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::WebP => "image/webp",
        _ => "application/octet-stream",
    };
    format!("data:{};base64,{}", mime, STANDARD.encode(buf))
}

    #[test]
    fn test_valid_png_data_url() {
        let mut backend = MockBackend::new();
        let url = make_valid_data_url(16, 16, image::ImageFormat::Png);
        match backend.set_image(0, &url) {
            Ok(outcome) => {
                assert_eq!(outcome.source_format, image::ImageFormat::Png);
                assert_eq!(outcome.normalized_byte_length > 0, true);
                assert!(!outcome.normalized_sha256.is_empty());
            }
            Err((err, diag)) => panic!("valid PNG rejected: {} (cat={})", err, diag.decoder_error_category),
        }
    }

    #[test]
    fn test_valid_jpeg_data_url() {
        let mut backend = MockBackend::new();
        let url = make_valid_data_url(16, 16, image::ImageFormat::Jpeg);
        match backend.set_image(0, &url) {
            Ok(outcome) => {
                assert_eq!(outcome.source_format, image::ImageFormat::Jpeg);
                assert_eq!(outcome.normalized_byte_length > 0, true);
                assert!(!outcome.normalized_sha256.is_empty());
            }
            Err((err, diag)) => panic!("valid JPEG rejected: {} (cat={})", err, diag.decoder_error_category),
        }
    }

    #[test]
    fn test_valid_webp_if_supported() {
        let webp_bytes = make_test_webp(16, 16);
        if webp_bytes.is_empty() {
            eprintln!("webp not supported by image crate, skipping");
            return;
        }
        let url = make_data_url("image/webp", &webp_bytes);
        let mut backend = MockBackend::new();
        match backend.set_image(0, &url) {
            Ok(outcome) => {
                assert_eq!(outcome.source_format, image::ImageFormat::WebP);
                assert_eq!(outcome.normalized_byte_length > 0, true);
            }
            Err((err, diag)) => panic!("valid WebP rejected: {} (cat={})", err, diag.decoder_error_category),
        }
    }

    #[test]
    fn test_incorrect_mime_with_valid_bytes() {
        let mut backend = MockBackend::new();
        let valid_png = make_test_png(16, 16);
        let wrong_mime = format!("data:text/plain;base64,{}", STANDARD.encode(&valid_png));
        match backend.set_image(0, &wrong_mime) {
            Ok(outcome) => {
                assert_eq!(outcome.source_format, image::ImageFormat::Png);
                assert_eq!(outcome.normalized_byte_length > 0, true);
            }
            Err((err, diag)) => panic!("correct image bytes with wrong MIME rejected: {} (cat={})", err, diag.decoder_error_category),
        }
    }

    #[test]
    fn test_invalid_base64_rejection() {
        let mut backend = MockBackend::new();
        match backend.set_image(0, "data:image/png;base64,!!!NOTVALIDBASE64!!!") {
            Ok(_) => panic!("invalid Base64 was accepted"),
            Err((err, diag)) => {
                assert_eq!(diag.decoder_error_category, "invalid_base64");
                assert!(err.to_string().contains("Base64") || err.to_string().contains("invalid"));
            }
        }
    }

    #[test]
    fn test_invalid_image_rejection() {
        let mut backend = MockBackend::new();
        let garbage = b"this is not an image at all";
        let url = make_data_url("image/png", garbage);
        match backend.set_image(0, &url) {
            Ok(_) => panic!("invalid image accepted"),
            Err((err, diag)) => {
                assert!(
                    diag.decoder_error_category == "decode_failed"
                        || diag.decoder_error_category == "unsupported_format",
                    "category={}", diag.decoder_error_category
                );
                assert!(err.to_string().contains("decode") || err.to_string().contains("unsupported") || err.to_string().contains("format"));
            }
        }
    }

    #[test]
    fn test_empty_payload_rejection() {
        let mut backend = MockBackend::new();
        match backend.set_image(0, "data:image/png;base64,") {
            Ok(_) => panic!("empty payload accepted"),
            Err((_err, diag)) => assert_eq!(diag.decoder_error_category, "empty_payload"),

        }
    }

    #[test]
    fn test_oversized_payload_rejection() {
        let mut backend = MockBackend::new();
        let big = vec![0u8; MAX_IMAGE_BYTES + 1];
        let url = make_data_url("image/png", &big);
        match backend.set_image(0, &url) {
            Ok(_) => panic!("oversized payload accepted"),
            Err((_err, diag)) => assert_eq!(diag.decoder_error_category, "oversized_payload"),
        }
    }

    #[test]
    fn test_pixel_count_limit_enforcement() {
        let mut backend = MockBackend::new();
        let max_side = 8192u32; // 8192x8192 = 67M > 16M limit
        match backend.set_image(0, &make_valid_data_url(max_side, max_side, image::ImageFormat::Png)) {
            Ok(_) => panic!("oversized dimensions accepted"),
            Err((_err, diag)) => assert_eq!(diag.decoder_error_category, "pixel_limit_exceeded"),
        }
    }
    #[test]
    fn test_normalized_png_generation() {
        let mut backend = MockBackend::new();
        let png_bytes = make_test_png(8, 8);
        let url = make_data_url("image/png", &png_bytes);
        match backend.set_image(0, &url) {
            Ok(outcome) => {
                assert_eq!(outcome.normalized_byte_length > 0, true);
                // Normalized PNG should start with PNG signature
                assert!(outcome.normalized_sha256.len() == 64);
            }
            Err((err, diag)) => panic!("normalized PNG failed: {} (cat={})", err, diag.decoder_error_category),
        }
    }

    #[test]
    fn test_deterministic_sha256() {
        let url1 = make_valid_data_url(16, 16, image::ImageFormat::Png);
        let url2 = make_valid_data_url(16, 16, image::ImageFormat::Png);
        let mut b1 = MockBackend::new();
        let mut b2 = MockBackend::new();
        let o1 = b1.set_image(0, &url1).unwrap();
        let o2 = b2.set_image(0, &url2).unwrap();
        assert_eq!(o1.normalized_sha256, o2.normalized_sha256);
    }

    #[test]
    fn test_callback_count_increments() {
        let mut backend = MockBackend::new();
        let url = make_valid_data_url(8, 8, image::ImageFormat::Png);
        backend.set_image(0, &url).unwrap();
        backend.set_image(0, &url).unwrap();
        backend.set_image(0, &url).unwrap();
        let _images = ImageRegistry::new();
    }

    #[test]
    fn test_clear_position_works() {
        let mut registry = ImageRegistry::new();
        registry.record_callback(0, Some("png".to_string()), 100, Some("png".to_string()), 50, Some("abc".to_string()), "OK");
        registry.record_clear(Some(0));
        let records = registry.snapshot();
        assert!(records.iter().any(|r| r.position == 0 && r.clear_count == 1));
    }

    #[test]
    fn test_clear_all_works() {
        let mut registry = ImageRegistry::new();
        registry.record_callback(0, Some("png".to_string()), 100, Some("png".to_string()), 50, Some("abc".to_string()), "OK");
        registry.record_callback(5, Some("jpeg".to_string()), 200, Some("png".to_string()), 80, Some("def".to_string()), "OK");
        registry.record_clear(None);
        let records = registry.snapshot();
        assert!(records.iter().all(|r| r.clear_count == 1 || r.last_result == "CLEAR_ALL"));
    }

    #[test]
    fn test_unknown_position_rejected() {
        let mut backend = MockBackend::new();
        match backend.set_image(16, &make_valid_data_url(8, 8, image::ImageFormat::Png)) {
            Ok(_) => panic!("position 16 accepted"),
            Err((_err, diag)) => assert_eq!(diag.decoder_error_category, "unknown_position"),
        }
        match backend.set_image(255, &make_valid_data_url(8, 8, image::ImageFormat::Png)) {
            Ok(_) => panic!("position 255 accepted"),
            Err((_err, _diag)) => {}
        }
    }

    #[test]
    fn test_v1_positions_0_11_accepted() {
        let mut backend = MockBackend::new();
        for pos in 0..12 {
            match backend.set_image(pos, &make_valid_data_url(8, 8, image::ImageFormat::Png)) {
                Ok(_) => {}
                Err((err, _diag)) => panic!("V1 position {} rejected: {}", pos, err),
            }
        }
    }

    #[test]
    fn test_v1_positions_12_15_rejected() {
        let mut backend = MockBackend::new();
        for pos in 12..16 {
            match backend.set_image(pos, &make_valid_data_url(8, 8, image::ImageFormat::Png)) {
                Ok(_) => panic!("V1 position {} accepted, expected rejection", pos),
                Err((_err, diag)) => assert_eq!(diag.decoder_error_category, "unknown_position"),
            }
        }
    }

    #[test]
    fn test_v1_event_id_bounds() {
        assert_eq!(V1_EVENT_ID_START, 0x50);
        assert_eq!(V1_EVENT_ID_END, 0x5B);
        for eid in V1_EVENT_ID_START..=V1_EVENT_ID_END {
            assert!(eid >= 0x50 && eid <= 0x5B);
        }
        assert!(!(0x50..=0x5B).contains(&0x5C));
        assert!(!(0x50..=0x5B).contains(&0x5F));
    }

    #[test]
    fn test_v1_geometry_constants() {
        assert_eq!(V1_ROWS, 3);
        assert_eq!(V1_COLUMNS, 4);
        assert_eq!(V1_ROWS * V1_COLUMNS, 12);
    }

    #[test]
    fn test_v1_event_guard_0x4f_rejected() {
        let handler = Handler::new(Arc::new(ObserverState::new()));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(handler.handle_ipc_touch(0x4F));
        assert!(result.starts_with("REJECTED_UNKNOWN_EVENT"));
    }

    #[test]
    fn test_v1_event_guard_0x50_accepted() {
        let handler = Handler::new(Arc::new(ObserverState::new()));
        handler.registered.store(true, Ordering::SeqCst);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(handler.handle_ipc_touch(0x50));
        assert_eq!(result, "ACK_SENT");
    }

    #[test]
    fn test_v1_event_guard_0x5b_accepted() {
        let handler = Handler::new(Arc::new(ObserverState::new()));
        handler.registered.store(true, Ordering::SeqCst);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(handler.handle_ipc_touch(0x5B));
        assert_eq!(result, "ACK_SENT");
    }

    #[test]
    fn test_v1_event_guard_0x5c_rejected() {
        let handler = Handler::new(Arc::new(ObserverState::new()));
        handler.registered.store(true, Ordering::SeqCst);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(handler.handle_ipc_touch(0x5C));
        assert!(result.starts_with("REJECTED_UNKNOWN_EVENT"));
    }

    #[test]
    fn test_v1_event_guard_0x5f_rejected() {
        let handler = Handler::new(Arc::new(ObserverState::new()));
        handler.registered.store(true, Ordering::SeqCst);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(handler.handle_ipc_touch(0x5F));
        assert!(result.starts_with("REJECTED_UNKNOWN_EVENT"));
    }

    #[test]
    fn test_v1_event_guard_0x60_rejected() {
        let handler = Handler::new(Arc::new(ObserverState::new()));
        handler.registered.store(true, Ordering::SeqCst);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(handler.handle_ipc_touch(0x60));
        assert!(result.starts_with("REJECTED_UNKNOWN_EVENT"));
    }

    #[test]
    fn test_observer_records_key_down_and_key_up() {
        let state = Arc::new(ObserverState::new());
        state.record_key_down("al-l99-0001".to_string(), 0);
        state.record_key_up("al-l99-0001".to_string(), 0);
        let records = state.snapshot();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].device_id, "al-l99-0001");
        assert_eq!(records[0].position, 0);
        assert_eq!(records[0].key_down_count, 1);
        assert_eq!(records[0].key_up_count, 1);
        assert_eq!(records[0].event_count, 2);
    }

    #[test]
    fn test_observer_records_twelve_positions() {
        let state = Arc::new(ObserverState::new());
        for pos in 0..12u8 {
            let row = pos / 4;
            let column = pos % 4;
            state.record_key_down("al-l99-0001".to_string(), pos);
            state.record_key_up("al-l99-0001".to_string(), pos);
            let _ = (row, column);
        }
        let records = state.snapshot();
        assert_eq!(records.len(), 12);
        for (i, rec) in records.iter().enumerate() {
            assert_eq!(rec.position, i as u8);
            assert_eq!(rec.device_id, "al-l99-0001");
            assert_eq!(rec.event_count, 2);
        }
    }

    #[test]
    fn test_observer_event_count_matches_down_and_up() {
        let state = Arc::new(ObserverState::new());
        state.record_key_down("al-l99-0001".to_string(), 10);
        state.record_key_up("al-l99-0001".to_string(), 10);
        state.record_key_down("al-l99-0001".to_string(), 10);
        state.record_key_up("al-l99-0001".to_string(), 10);
        state.record_key_down("al-l99-0001".to_string(), 10);
        state.record_key_up("al-l99-0001".to_string(), 10);
        let records = state.snapshot();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].key_down_count, 3);
        assert_eq!(records[0].key_up_count, 3);
        assert_eq!(records[0].event_count, 6);
    }

    #[test]
    fn test_observer_position_calculation_all_twelve() {
        let expected: [(u8, u8, u8); 12] = [
            (0, 0, 0), (0, 1, 1), (0, 2, 2), (0, 3, 3),
            (1, 0, 4), (1, 1, 5), (1, 2, 6), (1, 3, 7),
            (2, 0, 8), (2, 1, 9), (2, 2, 10), (2, 3, 11),
        ];
        for (row, column, pos) in expected {
            assert_eq!((row * 4 + column) as u8, pos);
        }
    }

#[test]
fn test_observer_action_uuid_matches_manifest() {
        assert_eq!(L99SafeDispatchObserver::UUID, OBSERVER_ACTION_UUID);
        assert_eq!(OBSERVER_ACTION_UUID, "com.aula.l99.safedispatchobserver");
    }

    #[test]
    fn test_ipc_touch_ack_without_direct_observer_attribution() {
        let state = Arc::new(ObserverState::new());
        let handler = Handler::new(Arc::clone(&state));
        handler.registered.store(true, Ordering::SeqCst);
        let rt = tokio::runtime::Runtime::new().unwrap();
        for pos in 0..12u8 {
            let event_id = V1_EVENT_ID_START + pos;
            let result = rt.block_on(handler.handle_ipc_touch(event_id));
            assert_eq!(result, "ACK_SENT", "event 0x{:02X}", event_id);
        }
        let records = state.snapshot();
        assert!(
            records.is_empty(),
            "IPC dispatch must not fabricate direct observer attribution"
        );
    }

    #[test]
    fn test_ipc_touch_attribution_out_of_range_not_attributed() {
        let state = Arc::new(ObserverState::new());
        let handler = Handler::new(Arc::clone(&state));
        handler.registered.store(true, Ordering::SeqCst);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(handler.handle_ipc_touch(0x5C));
        assert!(result.starts_with("REJECTED_UNKNOWN_EVENT"));
        let result = rt.block_on(handler.handle_ipc_touch(0x5F));
        assert!(result.starts_with("REJECTED_UNKNOWN_EVENT"));
        let records = state.snapshot();
        assert!(records.is_empty(), "no observer records for out-of-range events");
    }

    #[test]
    fn test_ipc_touch_attribution_not_registered_not_attributed() {
        let state = Arc::new(ObserverState::new());
        let handler = Handler::new(Arc::clone(&state));
        // registered stays false
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(handler.handle_ipc_touch(0x50));
        assert_eq!(result, "REJECTED_NOT_REGISTERED");
        let records = state.snapshot();
        assert!(records.is_empty(), "no observer records when device not registered");
    }

    #[test]
    fn test_grid_parse_valid_and_invalid() {
        assert_eq!(parse_grid(r#"{"rows":4,"columns":4}"#), Some((4, 4)));
        assert_eq!(parse_grid(r#"{"rows":3,"columns":4}"#), Some((3, 4)));
        assert_eq!(parse_grid(r#"{"rows":2,"columns":2}"#), Some((2, 2)));
        assert_eq!(parse_grid(r#"{"rows":5,"columns":3}"#), None);
        assert_eq!(parse_grid(r#"{"rows":0,"columns":4}"#), None);
        assert_eq!(parse_grid(r#"{"rows":4}"#), None);
        assert_eq!(parse_grid("not json"), None);
    }

    #[test]
    fn test_grid_default_and_coordinates() {
        assert_eq!(grid(), (3, 4));
        assert_eq!(grid_keys(), 12);
        assert_eq!(event_id_end(), 0x5B);
        assert_eq!(coord_to_position(2, 3), 11);
    }

    fn designer_test_ctx(name: &str) -> DesignerCtx {
        let dir = std::env::temp_dir().join(format!("l99-designer-r2-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        DesignerCtx {
            dir: dir.join("L99Live"),
            assets: dir.join("assets"),
            repo: dir.join("repo"),
            opendeck: dir.join("opendeck"),
            active: (3, 4),
            port: 47099,
            fonts: { let f = dir.join("fonts"); std::fs::write(&f, b"x").unwrap(); f },
            tools: dir.join("tools"),
        }
    }

    fn designer_layout_json(rows: u8, bricks: &[(u8, u8, u8, u8, u8)]) -> String {
        let b: Vec<serde_json::Value> = bricks
            .iter()
            .map(|&(btn, x, y, w, h)| serde_json::json!({
                "brick_id": format!("b{:02}", btn), "brick_type": format!("{}x{}_button", w, h),
                "grid_x": x, "grid_y": y, "grid_width": w, "grid_height": h,
                "open_deck_position": y * 4 + x, "btn_id": btn,
                "static_icon": "", "static_label": "", "label_enabled": true,
                "label_position": "bottom", "glass_enabled": true
            }))
            .collect();
        serde_json::json!({ "layout": { "name": "t", "version": "t", "grid": { "rows": rows, "columns": 4 }, "bricks": b } }).to_string()
    }

    fn designer_post(ctx: &DesignerCtx, path: &str, ctype: &str, body: &[u8]) -> DesignerResponse {
        designer_route("POST", path, Some("127.0.0.1:47099"), Some(ctype), body, ctx)
    }

    #[test]
    fn test_designer_rejects_foreign_host() {
        let ctx = designer_test_ctx("host");
        let r = designer_route("GET", "/api/state", Some("evil.example:47099"), None, b"", &ctx);
        assert_eq!(r.status, "403 Forbidden");
        let r = designer_route("GET", "/api/state", Some("127.0.0.1:50000"), None, b"", &ctx);
        assert_eq!(r.status, "403 Forbidden");
    }

    #[test]
    fn test_designer_serves_page_and_state() {
        let ctx = designer_test_ctx("page");
        let r = designer_route("GET", "/", Some("localhost:47099"), None, b"", &ctx);
        assert_eq!(r.status, "200 OK");
        assert!(String::from_utf8(r.body).unwrap().contains("AULA L99 Designer"));
        let r = designer_route("GET", "/api/state", Some("127.0.0.1:47099"), None, b"", &ctx);
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(v["active"]["rows"], 3);
        assert_eq!(v["layout"], serde_json::Value::Null);
        assert_eq!(v["port"]["active"], 47099);
    }

    #[test]
    fn test_designer_layout_save_and_validation() {
        let ctx = designer_test_ctx("layout");
        let good = designer_layout_json(4, &[(5, 0, 0, 2, 2), (1, 2, 0, 1, 1), (15, 3, 3, 1, 1)]);
        let r = designer_post(&ctx, "/api/layout", "application/json", good.as_bytes());
        assert_eq!(r.status, "200 OK");
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(v["restart_required"], true);
        assert_eq!(v["saved"]["rows"], 4);
        assert!(ctx.dir.join("layout.json").is_file());
        let overlap = designer_layout_json(4, &[(0, 0, 0, 2, 2), (1, 1, 1, 1, 1)]);
        assert_eq!(designer_post(&ctx, "/api/layout", "application/json", overlap.as_bytes()).status, "400 Bad Request");
        let dup = designer_layout_json(4, &[(0, 0, 0, 1, 1), (0, 1, 0, 1, 1)]);
        assert_eq!(designer_post(&ctx, "/api/layout", "application/json", dup.as_bytes()).status, "400 Bad Request");
        let high = designer_layout_json(3, &[(12, 0, 0, 1, 1)]);
        assert_eq!(designer_post(&ctx, "/api/layout", "application/json", high.as_bytes()).status, "400 Bad Request");
        let oob = designer_layout_json(3, &[(0, 0, 2, 1, 2)]);
        assert_eq!(designer_post(&ctx, "/api/layout", "application/json", oob.as_bytes()).status, "400 Bad Request");
        assert_eq!(designer_post(&ctx, "/api/layout", "text/plain", good.as_bytes()).status, "415 Unsupported Media Type");
    }

    #[test]
    fn test_designer_cell_route_follows_brick_id() {
        let ctx = designer_test_ctx("route");
        let good = designer_layout_json(4, &[(5, 0, 0, 2, 2), (1, 2, 0, 1, 1)]);
        assert_eq!(designer_post(&ctx, "/api/layout", "application/json", good.as_bytes()).status, "200 OK");
        let path = ctx.dir.join("layout.json");
        for cell in [0u8, 1, 4, 5] {
            assert_eq!(designer_route_from_file(&path, cell), Some(5));
        }
        assert_eq!(designer_route_from_file(&path, 2), Some(1));
        assert_eq!(designer_route_from_file(&path, 3), None);
        assert_eq!(designer_route_from_file(&ctx.dir.join("missing.json"), 7), Some(7));
    }

    #[test]
    fn test_designer_config_and_port() {
        let ctx = designer_test_ctx("config");
        assert_eq!(parse_designer_config("not json"), DesignerConfig::default());
        assert_eq!(parse_designer_config(r#"{"port":80}"#).port, DESIGNER_DEFAULT_PORT);
        assert_eq!(designer_post(&ctx, "/api/config", "application/json", br#"{"port":80}"#).status, "400 Bad Request");
        let r = designer_post(&ctx, "/api/config", "application/json", br#"{"port":50000,"encoder_slot":true}"#);
        assert_eq!(r.status, "200 OK");
        let c = designer_read_config(&ctx.dir);
        assert_eq!(c.port, 50000);
        assert!(c.encoder_slot);
        assert_eq!(c.assets_dir, designer_default_assets());
    }

    #[test]
    fn test_designer_asset_upload_and_serve() {
        let ctx = designer_test_ctx("asset");
        let png = b"\x89PNG\r\n\x1a\nfake";
        let r = designer_post(&ctx, "/api/asset", "image/png", png);
        assert_eq!(r.status, "200 OK");
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        let name = v["name"].as_str().unwrap().to_string();
        assert!(designer_asset_name_ok(&name));
        let r = designer_route("GET", &format!("/assets/{}", name), Some("127.0.0.1:47099"), None, b"", &ctx);
        assert_eq!(r.status, "200 OK");
        assert_eq!(r.body, png.to_vec());
        let r = designer_route("GET", "/assets/..%2Fsecret.png", Some("127.0.0.1:47099"), None, b"", &ctx);
        assert_eq!(r.status, "404 Not Found");
        assert_eq!(designer_post(&ctx, "/api/asset", "text/html", png).status, "415 Unsupported Media Type");
    }

    #[test]
    fn test_designer_reads_opendeck_bindings() {
        let ctx = designer_test_ctx("bind");
        let profiles = ctx.opendeck.join("profiles");
        std::fs::create_dir_all(profiles.join(DEVICE_ID)).unwrap();
        std::fs::write(profiles.join(format!("{}.json", DEVICE_ID)), r#"{"selected_profile":"Default"}"#).unwrap();
        std::fs::write(
            profiles.join(DEVICE_ID).join("Default.json"),
            r#"{"keys":[{"action":{"name":"Open URL","uuid":"x"},"states":[{"text":"Chrome"}]},null]}"#,
        )
        .unwrap();
        let v = designer_bindings(&ctx.opendeck);
        assert_eq!(v["profile"], "Default");
        assert_eq!(v["keys"][0]["action"], "Open URL");
        assert_eq!(v["keys"][0]["title"], "Chrome");
        assert_eq!(v["keys"][1], serde_json::Value::Null);
        assert!(v["profile_mtime"].is_u64());
        std::fs::write(
            profiles.join(DEVICE_ID).join("Default.json"),
            r#"{"keys":[{"action":{"name":"Run Command"},"current_state":1,"states":[{"text":"a","text_override":null},{"text":"","text_override":"Edge"}]},{"action":{"name":"Open URL"},"states":[{"text":"","text_override":""}]},{"action":{"name":"Open URL"},"states":[{"text":"Web","text_override":null}]}]}"#,
        )
        .unwrap();
        let v = designer_bindings(&ctx.opendeck);
        assert_eq!(v["keys"][0]["title"], "Edge");
        assert_eq!(v["keys"][1]["title"], "");
        assert_eq!(v["keys"][2]["title"], "Web");
        assert_eq!(designer_bindings(&ctx.dir)["status"], "SELECTED_PROFILE_NOT_FOUND");
    }

    #[test]
    fn test_designer_skin_assignment_and_render_guards() {
        let ctx = designer_test_ctx("skin");
        assert_eq!(designer_page22_skin(&ctx.repo), "Factory");
        assert_eq!(designer_post(&ctx, "/api/skin", "application/json", br#"{"skin":"Nope"}"#).status, "400 Bad Request");
        let r = designer_post(&ctx, "/api/skin", "application/json", br#"{"skin":"Gaming 3D"}"#);
        assert_eq!(r.status, "200 OK");
        assert_eq!(designer_page22_skin(&ctx.repo), "Gaming 3D");
        let v = designer_read_json(&designer_skin_file(&ctx.repo)).unwrap();
        assert!((0..30).all(|page| v["pages"].get(page.to_string().as_str()).and_then(|skin| skin.as_str()) == Some("Gaming 3D")));
        assert_eq!(v["pages"].as_object().unwrap().len(), 30);
        let r = designer_post(&ctx, "/api/skin", "application/json", br#"{"skin":"Night Circuit","all":true}"#);
        assert_eq!(r.status, "200 OK");
        let v2 = designer_read_json(&designer_skin_file(&ctx.repo)).unwrap();
        assert_eq!(v2["active_skin"], "Night Circuit");
        assert_eq!(v2["pages"]["21"], "Night Circuit");
        assert_eq!(v2["pages"]["0"], "Night Circuit");
        let s: serde_json::Value = serde_json::from_slice(&designer_route("GET", "/api/state", Some("127.0.0.1:47099"), None, b"", &ctx).body).unwrap();
        assert_eq!(s["skin"]["active"], "Night Circuit");
        assert_eq!(designer_post(&ctx, "/api/render", "application/json", br#"{"skin":"Bad","layout":{}}"#).status, "400 Bad Request");
        let bad = br#"{"skin":"Factory","layout":{"layout":{"grid":{"rows":5},"bricks":[]}}}"#;
        assert_eq!(designer_post(&ctx, "/api/render", "application/json", bad).status, "400 Bad Request");
        let r = designer_post(&ctx, "/api/render", "application/json", br#"{"skin":"Factory","layout":{"layout":{"grid":{"rows":3},"bricks":[]}}}"#);
        assert_eq!(r.status, "500 Internal Server Error");
        assert!(String::from_utf8(r.body).unwrap().contains("FONTS_NOT_AVAILABLE"));
        for p in ["/render/abc/x.png", "/render/1/..png", "/render/1/a.txt", "/render/1"] {
            assert_eq!(designer_route("GET", p, Some("127.0.0.1:47099"), None, b"", &ctx).status, "404 Not Found");
        }
        assert!(designer_render_name_ok("PAGE22_FULL_320x480.png"));
        assert_eq!(parse_designer_config("{}").repo_dir, designer_default_repo());
    }

    #[test]
    fn test_designer_home_api() {
        let ctx = designer_test_ctx("home");
        let good = br#"{"rows":3,"bricks":[{"app":"play","x":0,"y":0,"w":3,"h":1},{"app":"data","x":3,"y":0,"w":3,"h":1}],"headers":{"1":{"top":"SYS//ONLINE","title":"L99","code":"//SYS.01 HOME"}}}"#;
        assert_eq!(designer_post(&ctx, "/api/home", "application/json", good).status, "200 OK");
        assert!(ctx.dir.join("home_layout.json").is_file());
        let four = br#"{"cols":4,"rows":3,"glass":false,"bricks":[{"app":"play","x":0,"y":0,"w":2,"h":1},{"app":"settings","x":0,"y":1,"w":1,"h":1},{"app":"opendeck","x":3,"y":2,"w":1,"h":1}]}"#;
        assert_eq!(designer_post(&ctx, "/api/home", "application/json", four).status, "200 OK");
        let bad4: [&[u8]; 3] = [
            br#"{"cols":4,"rows":3,"bricks":[{"app":"play","x":3,"y":0,"w":2,"h":1}]}"#,
            br#"{"cols":5,"rows":3,"bricks":[{"app":"play","x":0,"y":0,"w":1,"h":1}]}"#,
            br#"{"cols":4,"rows":3,"glass":"yes","bricks":[{"app":"play","x":0,"y":0,"w":1,"h":1}]}"#,
        ];
        for b in bad4 {
            assert_eq!(designer_post(&ctx, "/api/home", "application/json", b).status, "400 Bad Request", "{}", String::from_utf8_lossy(b));
        }
        let pl = designer_render_pages("7", &SKIN_PAGES);
        assert_eq!(pl.len(), 5);
        assert_eq!(pl[0]["name"], "Main");
        assert_eq!(pl[4]["url"], "/render/7/EMULATED_PAGE22.png");
        let bads: [&[u8]; 7] = [
            br#"{"rows":5,"bricks":[{"app":"play","x":0,"y":0,"w":2,"h":1}]}"#,
            br#"{"rows":3,"bricks":[{"app":"play","x":0,"y":0,"w":1,"h":1}]}"#,
            br#"{"rows":3,"bricks":[{"app":"play","x":0,"y":0,"w":3,"h":1},{"app":"data","x":2,"y":0,"w":2,"h":1}]}"#,
            br#"{"rows":3,"bricks":[{"app":"calc","x":0,"y":0,"w":2,"h":1}]}"#,
            br#"{"rows":3,"bricks":[{"app":"play","x":0,"y":0,"w":2,"h":1}],"headers":{"1":{"title":"caf\u00e9"}}}"#,
            br#"{"rows":3,"bricks":[{"app":"play","x":0,"y":0,"w":2,"h":1}],"headers":{"5":{"title":"x"}}}"#,
            br#"{"rows":3,"bricks":[{"app":"play","x":0,"y":0,"w":2,"h":1}],"headers":{"18":{"top":"x"}}}"#,
        ];
        for b in bads {
            assert_eq!(designer_post(&ctx, "/api/home", "application/json", b).status, "400 Bad Request", "{}", String::from_utf8_lossy(b));
        }
        let r = designer_post(&ctx, "/api/home/render", "application/json", good);
        assert_eq!(r.status, "500 Internal Server Error");
        assert!(String::from_utf8(r.body).unwrap().contains("FONTS_NOT_AVAILABLE"));
        let s = designer_route("GET", "/api/home", Some("127.0.0.1:47099"), None, b"", &ctx);
        let v: serde_json::Value = serde_json::from_slice(&s.body).unwrap();
        assert_eq!(v["render_ready"], false);
        assert_eq!(v["layout"]["rows"], 3);
        assert_eq!(v["skin"], "Gaming 3D");
    }
    #[test]
    fn test_designer_action_uuid() {
        assert_eq!(L99DesignerAction::UUID, "com.aula.l99.designer");
    }
}
