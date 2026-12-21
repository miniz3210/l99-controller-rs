//! Live data for the keyboard and its screen: the clock, the CPU and GPU load and the weather, sent over the wired keyboard's vendor channel.
//!
//! SAFETY MODEL. Nothing here runs by itself. The plugin starts the sender only when the user's settings say `enabled = true`
//! (default false; the Designer sets it after a confirmation), and a single send happens only when the user asks for it (and confirms).
//! The pure parts (building a packet from the settings, the time and the readings) are tested; the device is only touched in `live_hid`.
//! While the vendor program DeviceDriver.exe is running it holds the device: opening then fails and the sender retries every few seconds.

use crate::live_config::{self, Config};
use crate::live_hid;
use crate::live_protocol::{self as proto, Realtime};
use crate::live_stats::Stats;
use crate::live_weather::{self as weather, Weather};
use chrono::{Datelike, Local, NaiveDateTime, Timelike};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const KEY_SERVICE: &str = "L99Live";

// ---------------------------------------------------------------------------------------------------- the API key (Windows credential store)
pub fn api_key(provider: &str) -> Option<String> {
    keyring::Entry::new(KEY_SERVICE, provider).ok()?.get_password().ok()
}

pub fn has_key(provider: &str) -> bool {
    api_key(provider).is_some()
}

/// Check a key before it is stored: 16 to 64 letters and digits.
pub fn key_problem(provider: &str, key: &str) -> Option<String> {
    if provider != "openweathermap" {
        return Some("only the openweathermap key can be stored".to_string());
    }
    let k = key.trim();
    if k.len() < 16 || k.len() > 64 || !k.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Some("the key must be 16 to 64 letters and digits".to_string());
    }
    None
}

pub fn set_key(provider: &str, key: &str) -> Result<(), String> {
    if let Some(p) = key_problem(provider, key) {
        return Err(p);
    }
    keyring::Entry::new(KEY_SERVICE, provider).and_then(|e| e.set_password(key.trim())).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------------------------------- building a packet (pure)
fn c2f(c: f64, fahrenheit: bool) -> i32 {
    (if fahrenheit { c * 9.0 / 5.0 + 32.0 } else { c }).round() as i32
}

/// The values of one packet. Temperatures of the keyboard's own sensors are not sent (the fields stay 0).
pub fn build_realtime_at(cfg: &Config, now: NaiveDateTime, cpu: i32, gpu: Option<i32>, w: &Option<Weather>) -> Realtime {
    let mut r = Realtime {
        year: now.year(),
        month: now.month(),
        day: now.day(),
        hour: now.hour(),
        minute: now.minute(),
        second: now.second(),
        weekday: now.weekday().num_days_from_sunday(),
        ..Default::default()
    };
    if cfg.hour12 {
        r.hour = if r.hour % 12 == 0 { 12 } else { r.hour % 12 };
    }
    if cfg.send_cpu {
        r.cpu_load = cpu;
    }
    if cfg.send_gpu {
        r.gpu_load = gpu.unwrap_or(0);
    }
    if cfg.send_weather {
        if let Some(w) = w {
            r.air_temp = c2f(w.temp_c, cfg.fahrenheit);
            r.day_high = c2f(w.high_c, cfg.fahrenheit);
            r.night_low = c2f(w.low_c, cfg.fahrenheit);
            r.humidity = w.humidity;
            r.condition = w.condition;
        }
    }
    r
}

// ---------------------------------------------------------------------------------------------------- weather refresh
struct WeatherState {
    cur: Option<Weather>,
    hilo: Option<(f64, f64)>,
    last: Option<Instant>,
    last_fc: Option<Instant>,
    backoff: u32,
}

impl WeatherState {
    fn new() -> WeatherState {
        WeatherState { cur: None, hilo: None, last: None, last_fc: None, backoff: 0 }
    }
}

fn fetch_weather(cfg: &Config, st: &mut WeatherState) -> Result<Weather, String> {
    if cfg.provider == "open-meteo" {
        return weather::open_meteo(cfg.lat.unwrap_or(0.0), cfg.lon.unwrap_or(0.0));
    }
    let k = api_key("openweathermap").ok_or_else(|| "OpenWeatherMap key not set".to_string())?;
    let (t, h, c) = weather::owm_current(&k, cfg.lat.unwrap_or(0.0), cfg.lon.unwrap_or(0.0))?;
    let need_fc = st.hilo.is_none() || st.last_fc.map_or(true, |x| x.elapsed() >= Duration::from_secs(cfg.forecast_interval_min as u64 * 60));
    if need_fc {
        let hl = if cfg.onecall {
            weather::owm_onecall_hilo(&k, cfg.lat.unwrap_or(0.0), cfg.lon.unwrap_or(0.0))?
        } else {
            match weather::open_meteo(cfg.lat.unwrap_or(0.0), cfg.lon.unwrap_or(0.0)) {
                Ok(om) => (om.high_c, om.low_c),
                Err(_) => weather::owm_forecast_hilo(&k, cfg.lat.unwrap_or(0.0), cfg.lon.unwrap_or(0.0))?,
            }
        };
        st.hilo = Some(hl);
        st.last_fc = Some(Instant::now());
    }
    let (hi, lo) = st.hilo.unwrap_or((t, t));
    Ok(Weather { temp_c: t, high_c: hi.max(t), low_c: lo.min(t), humidity: h, condition: c, source: "openweathermap".to_string() })
}

/// Refresh the weather; returns a one line summary for the status.
fn refresh_weather(cfg: &Config, st: &mut WeatherState) -> String {
    st.last = Some(Instant::now());
    if cfg.location().is_none() {
        return "no location is set, so no weather is requested (use Find your location in the Live tab)".to_string();
    }
    match fetch_weather(cfg, st) {
        Ok(w) => {
            let s = format!("{}: {:.1} C, high {:.1}, low {:.1}, humidity {} %, condition {}", w.source, w.temp_c, w.high_c, w.low_c, w.humidity, w.condition);
            st.cur = Some(w);
            st.backoff = 0;
            s
        }
        Err(e) => {
            if e.contains("HTTP 429") {
                st.backoff = (st.backoff + 1).min(4);
            }
            if cfg.provider != "open-meteo" && cfg.fallback_open_meteo {
                if let Ok(w) = weather::open_meteo(cfg.lat.unwrap_or(0.0), cfg.lon.unwrap_or(0.0)) {
                    let s = format!("open-meteo (fallback after: {}): {:.1} C, humidity {} %", e, w.temp_c, w.humidity);
                    st.cur = Some(w);
                    return s;
                }
            }
            format!("weather failed: {}", e)
        }
    }
}

// ---------------------------------------------------------------------------------------------------- the runner
#[derive(Clone, Debug, Default, Serialize)]
pub struct LiveState {
    pub running: bool,
    pub sends_ok: u64,
    pub sends_failed: u64,
    pub last_ok: Option<String>,
    pub last_error: Option<String>,
    pub last_weather: Option<String>,
    pub last_values: Option<String>,
}

pub struct Runner {
    state: Arc<Mutex<LiveState>>,
    weather: Arc<Mutex<Option<Weather>>>,
    stop: Arc<AtomicBool>,
    handle: Mutex<Option<std::thread::JoinHandle<()>>>,
}

fn now_text() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn with_state(st: &Arc<Mutex<LiveState>>, f: impl FnOnce(&mut LiveState)) {
    if let Ok(mut g) = st.lock() {
        f(&mut g);
    }
}

fn sleep_checking(stop: &AtomicBool, total: Duration) {
    let step = Duration::from_millis(100);
    let mut left = total;
    while left > Duration::ZERO && !stop.load(Ordering::SeqCst) {
        let s = if left < step { left } else { step };
        std::thread::sleep(s);
        left = left.saturating_sub(s);
    }
}

fn run_loop(dir: PathBuf, state: Arc<Mutex<LiveState>>, shared_weather: Arc<Mutex<Option<Weather>>>, stop: Arc<AtomicBool>) {
    with_state(&state, |s| {
        s.running = true;
        s.last_error = None;
    });
    let mut stats = Stats::new();
    let mut dev: Option<live_hid::Channel> = None;
    let mut wst = WeatherState::new();
    while !stop.load(Ordering::SeqCst) {
        let cfg = live_config::load_from(&dir);
        if !cfg.enabled {
            break;
        }
        let interval = Duration::from_secs(cfg.weather_interval_min as u64 * 60 * (1u64 << wst.backoff));
        if cfg.send_weather && wst.last.map_or(true, |t| t.elapsed() >= interval) {
            let msg = refresh_weather(&cfg, &mut wst);
            with_state(&state, |s| s.last_weather = Some(format!("{}  [{}]", msg, now_text())));
            if let Ok(mut g) = shared_weather.lock() {
                *g = wst.cur.clone();
            }
        }
        if dev.is_none() {
            match live_hid::open_auto() {
                Ok(d) => dev = Some(d),
                Err(e) => {
                    with_state(&state, |s| s.last_error = Some(format!("{}  [{}]", e, now_text())));
                    sleep_checking(&stop, Duration::from_secs(5));
                    continue;
                }
            }
        }
        let cpu = stats.cpu();
        let gpu = stats.gpu();
        let r = build_realtime_at(&cfg, Local::now().naive_local(), cpu, gpu, &wst.cur);
        let sent = match dev.as_ref() {
            Some(d) => live_hid::send_realtime(d, &r),
            None => Err("no device".to_string()),
        };
        match sent {
            Ok(()) => with_state(&state, |s| {
                s.sends_ok += 1;
                s.last_ok = Some(now_text());
                s.last_values = Some(format!("{:?}", r));
            }),
            Err(e) => {
                dev = None;
                with_state(&state, |s| {
                    s.sends_failed += 1;
                    s.last_error = Some(format!("{}  [{}]", e, now_text()));
                });
            }
        }
        sleep_checking(&stop, Duration::from_millis(cfg.stats_interval_ms.max(500)));
    }
    // Release the HID channel before reporting that Live has stopped.
    drop(dev);
    with_state(&state, |s| s.running = false);
}

impl Runner {
    pub fn new() -> Runner {
        Runner {
            state: Arc::new(Mutex::new(LiveState::default())),
            weather: Arc::new(Mutex::new(None)),
            stop: Arc::new(AtomicBool::new(false)),
            handle: Mutex::new(None),
        }
    }

    pub fn state(&self) -> LiveState {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Start the sender thread (nothing happens when it already runs). The thread reads the settings again every cycle and stops by itself
    /// when `enabled` is no longer true.
    pub fn start(&self, dir: PathBuf) -> Result<(), String> {
        let mut h = self.handle.lock().map_err(|_| "LOCK_FAILED".to_string())?;
        if let Some(j) = h.as_ref() {
            if !j.is_finished() {
                return Ok(());
            }
        }
        self.stop.store(false, Ordering::SeqCst);
        let st = Arc::clone(&self.state);
        let wx = Arc::clone(&self.weather);
        let sp = Arc::clone(&self.stop);
        *h = Some(std::thread::spawn(move || run_loop(dir, st, wx, sp)));
        Ok(())
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    fn cached_weather(&self) -> Option<Weather> {
        self.weather.lock().ok().and_then(|g| g.clone())
    }

    fn count(&self, ok: bool, err: Option<String>, values: Option<String>) {
        with_state(&self.state, |s| {
            if ok {
                s.sends_ok += 1;
                s.last_ok = Some(now_text());
            } else {
                s.sends_failed += 1;
            }
            if err.is_some() {
                s.last_error = err;
            }
            if values.is_some() {
                s.last_values = values;
            }
        });
    }
}

static RUNNER: OnceLock<Runner> = OnceLock::new();

pub fn runner() -> &'static Runner {
    RUNNER.get_or_init(Runner::new)
}

/// Called once when the plugin starts: sends live data only when the saved settings say so.
pub fn autostart(dir: &Path) {
    if live_config::load_from(dir).enabled {
        let _ = runner().start(dir.to_path_buf());
    }
}

// ---------------------------------------------------------------------------------------------------- previews and a single send
fn current_packet(dir: &Path) -> (Config, Realtime) {
    let cfg = live_config::load_from(dir);
    let mut stats = Stats::new();
    std::thread::sleep(Duration::from_millis(400));
    let cpu = stats.cpu();
    let gpu = stats.gpu();
    let w = runner().cached_weather();
    let r = build_realtime_at(&cfg, Local::now().naive_local(), cpu, gpu, &w);
    (cfg, r)
}

/// The packet that would be sent now, as values and bytes. No device is opened, no network is used (the weather is the last one the sender fetched).
pub fn preview(dir: &Path) -> Value {
    let (cfg, r) = current_packet(dir);
    let frames: Vec<String> = proto::frames(&r).iter().map(|f| proto::hex(f)).collect();
    json!({
        "values": format!("{:?}", r),
        "weather_known": runner().cached_weather().is_some(),
        "send_weather": cfg.send_weather,
        "frames": frames,
        "device_action": "NONE"
    })
}

/// Send ONE packet now. Opens the keyboard's vendor channel; fails when the cable is not connected or the vendor program holds the device.
pub fn send_once(dir: &Path) -> Result<String, String> {
    let (_cfg, r) = current_packet(dir);
    let dev = live_hid::open_auto().map_err(|e| {
        runner().count(false, Some(e.clone()), None);
        e
    })?;
    match live_hid::send_realtime(&dev, &r) {
        Ok(()) => {
            runner().count(true, None, Some(format!("{:?}", r)));
            Ok(format!("sent one packet over the {}: {:?}", dev.name(), r))
        }
        Err(e) => {
            runner().count(false, Some(e.clone()), None);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(h: u32, m: u32, s: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 11).unwrap().and_hms_opt(h, m, s).unwrap()
    }

    fn wx() -> Option<Weather> {
        Some(Weather { temp_c: 8.4, high_c: 10.2, low_c: -2.6, humidity: 81, condition: 3, source: "test".to_string() })
    }

    #[test]
    fn the_sample_packet_matches_the_senders_self_test() {
        let cfg = Config::default();
        let r = build_realtime_at(&cfg, at(19, 30, 5), 42, Some(17), &wx());
        assert_eq!((r.year, r.month, r.day, r.hour, r.minute, r.second), (2026, 12, 11, 19, 30, 5));
        assert_eq!(r.weekday, 5, "2026-12-11 is a Friday and Sunday is 0");
        assert_eq!((r.cpu_load, r.gpu_load), (42, 17));
        assert_eq!((r.air_temp, r.day_high, r.night_low), (8, 10, -3));
        assert_eq!((r.humidity, r.condition), (81, 3));
        let d = proto::data_block(&r);
        assert_eq!((d[6], d[7], d[8], d[10], d[13], d[15], d[17], d[18], d[19], d[20], d[21]), (19, 30, 5, 5, 42, 17, 8, 10, 0xFD, 3, 81));
        assert_eq!(r, proto::sample());
    }

    #[test]
    fn the_twelve_hour_clock_sends_one_to_twelve() {
        let mut cfg = Config::default();
        cfg.hour12 = true;
        let h = |hour: u32| build_realtime_at(&cfg, at(hour, 0, 0), 0, None, &None).hour;
        assert_eq!((h(0), h(1), h(11), h(12), h(13), h(23)), (12, 1, 11, 12, 1, 11));
        cfg.hour12 = false;
        assert_eq!(build_realtime_at(&cfg, at(0, 5, 0), 0, None, &None).hour, 0);
    }

    #[test]
    fn fahrenheit_converts_the_three_temperatures() {
        let mut cfg = Config::default();
        cfg.fahrenheit = true;
        let r = build_realtime_at(&cfg, at(12, 0, 0), 0, None, &wx());
        assert_eq!((r.air_temp, r.day_high, r.night_low), (47, 50, 27));
    }

    #[test]
    fn switched_off_parts_are_not_sent() {
        let mut cfg = Config::default();
        cfg.send_cpu = false;
        cfg.send_gpu = false;
        cfg.send_weather = false;
        let r = build_realtime_at(&cfg, at(12, 0, 0), 55, Some(66), &wx());
        assert_eq!((r.cpu_load, r.gpu_load, r.air_temp, r.humidity, r.condition), (0, 0, 0, 0, 0));
        assert_eq!(r.hour, 12);
    }

    #[test]
    fn a_missing_gpu_reading_is_sent_as_zero() {
        let cfg = Config::default();
        let r = build_realtime_at(&cfg, at(12, 0, 0), 10, None, &None);
        assert_eq!((r.cpu_load, r.gpu_load), (10, 0));
    }

    #[test]
    fn keys_are_checked_before_they_are_stored() {
        assert!(key_problem("openweathermap", "0123456789abcdef").is_none());
        assert!(key_problem("openweathermap", "  0123456789ABCDEF0123456789abcdef  ").is_none());
        assert!(key_problem("openweathermap", "short").is_some());
        assert!(key_problem("openweathermap", "0123456789abcde!").is_some());
        assert!(key_problem("openweathermap", &"a".repeat(65)).is_some());
        assert!(key_problem("other", "0123456789abcdef").is_some());
        assert!(set_key("openweathermap", "short").is_err());
    }

    #[test]
    fn a_new_runner_is_idle_and_stopping_it_is_harmless() {
        let r = Runner::new();
        let s = r.state();
        assert!(!s.running);
        assert_eq!((s.sends_ok, s.sends_failed), (0, 0));
        r.stop();
        r.count(false, Some("e".to_string()), None);
        assert_eq!(r.state().sends_failed, 1);
        assert_eq!(r.state().last_error.as_deref(), Some("e"));
    }

    #[test]
    fn autostart_does_nothing_unless_the_settings_enable_it() {
        let d = std::env::temp_dir().join(format!("l99_live_autostart_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        autostart(&d);
        assert!(!runner().state().running);
        let _ = std::fs::remove_dir_all(&d);
    }
}
