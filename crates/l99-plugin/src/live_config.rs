//! Settings of the live data sender. They live in `%APPDATA%\L99Live\config.toml`, the file the maintainer's command line live sender
//! already uses, so both programs see the same settings. The API key of the weather service is NOT here: it is kept in the Windows
//! credential store (see `live::set_key`).
//!
//! No location is built in: the location name, latitude and longitude are empty until the user chooses a place (the Designer's Live tab can search
//! a place name, or the user types the coordinates). Without a location no weather is requested at all. The default weather source is Open-Meteo (no key).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub fahrenheit: bool,
    /// the screen's clock is 24 h only; 12 h is sent as 1 to 12
    pub hour12: bool,
    /// "open-meteo" (default, no key) or "openweathermap" (needs a key)
    pub provider: String,
    pub onecall: bool,
    pub fallback_open_meteo: bool,
    /// a label for the chosen place; it is not used for the weather request
    pub location_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lat: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lon: Option<f64>,
    pub weather_interval_min: u32,
    pub forecast_interval_min: u32,
    pub stats_interval_ms: u64,
    pub send_cpu: bool,
    pub send_gpu: bool,
    pub send_weather: bool,
    /// the plugin sends live data to the keyboard only while this is true (default false: nothing is sent)
    pub enabled: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            fahrenheit: false,
            hour12: false,
            provider: "open-meteo".to_string(),
            onecall: false,
            fallback_open_meteo: true,
            location_name: String::new(),
            lat: None,
            lon: None,
            weather_interval_min: 10,
            forecast_interval_min: 60,
            stats_interval_ms: 1000,
            send_cpu: true,
            send_gpu: true,
            send_weather: true,
            enabled: false,
        }
    }
}

impl Config {
    /// The chosen place as (latitude, longitude); None until both are set.
    pub fn location(&self) -> Option<(f64, f64)> {
        match (self.lat, self.lon) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => None,
        }
    }
}

pub fn path_in(dir: &Path) -> PathBuf {
    dir.join("config.toml")
}

/// The settings of a folder; missing or unreadable files give the defaults.
pub fn load_from(dir: &Path) -> Config {
    std::fs::read_to_string(path_in(dir)).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default()
}

/// Save through a temporary file, so that a crash never leaves a half written file.
pub fn save_to(dir: &Path, c: &Config) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = toml::to_string_pretty(c).map_err(|e| e.to_string())?;
    let target = path_in(dir);
    let tmp = dir.join("config.toml.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())
}

const FIELDS: [&str; 16] = [
    "fahrenheit", "hour12", "provider", "onecall", "fallback_open_meteo", "location_name", "lat", "lon", "weather_interval_min",
    "forecast_interval_min", "stats_interval_ms", "send_cpu", "send_gpu", "send_weather", "enabled", "confirm",
];

fn want_bool(v: &Value, name: &str) -> Result<bool, String> {
    v.as_bool().ok_or_else(|| format!("{} must be true or false", name))
}

fn want_uint(v: &Value, name: &str, min: u64, max: u64) -> Result<u64, String> {
    let n = v.as_u64().ok_or_else(|| format!("{} must be a whole number", name))?;
    if n < min || n > max {
        return Err(format!("{} must be between {} and {}", name, min, max));
    }
    Ok(n)
}

/// A coordinate: a number inside the range, or null (= not set).
fn want_coord(v: &Value, name: &str, limit: f64) -> Result<Option<f64>, String> {
    if v.is_null() {
        return Ok(None);
    }
    let f = v.as_f64().ok_or_else(|| format!("{} must be a number or null", name))?;
    if !(-limit..=limit).contains(&f) {
        return Err(format!("{} must be between -{} and {}", name, limit, limit));
    }
    Ok(Some(f))
}

/// Apply the fields of a JSON object (any subset) to the settings after checking every one. Nothing is changed when a field is refused.
/// `confirm` is allowed in the object (the API uses it) and ignored here. `lat` and `lon` may be null (no location); after the update both must be
/// set or both must be empty. Returns notes the user should see.
pub fn apply_update(c: &mut Config, v: &Value) -> Result<Vec<String>, String> {
    let o = v.as_object().ok_or_else(|| "the settings must be a JSON object".to_string())?;
    for k in o.keys() {
        if !FIELDS.contains(&k.as_str()) {
            return Err(format!("unknown field '{}'", k));
        }
    }
    let mut n = c.clone();
    let mut notes: Vec<String> = Vec::new();
    for (k, val) in o.iter() {
        match k.as_str() {
            "fahrenheit" => n.fahrenheit = want_bool(val, k)?,
            "hour12" => n.hour12 = want_bool(val, k)?,
            "onecall" => n.onecall = want_bool(val, k)?,
            "fallback_open_meteo" => n.fallback_open_meteo = want_bool(val, k)?,
            "send_cpu" => n.send_cpu = want_bool(val, k)?,
            "send_gpu" => n.send_gpu = want_bool(val, k)?,
            "send_weather" => n.send_weather = want_bool(val, k)?,
            "enabled" => n.enabled = want_bool(val, k)?,
            "provider" => {
                let s = val.as_str().ok_or_else(|| "provider must be text".to_string())?;
                if s != "openweathermap" && s != "open-meteo" {
                    return Err("provider must be open-meteo or openweathermap".to_string());
                }
                n.provider = s.to_string();
            }
            "location_name" => {
                let s = val.as_str().ok_or_else(|| "location_name must be text".to_string())?.trim().to_string();
                if s.chars().count() > 80 || s.chars().any(|ch| (ch as u32) < 32) {
                    return Err("location_name must be at most 80 characters without control characters".to_string());
                }
                n.location_name = s;
            }
            "lat" => n.lat = want_coord(val, "lat", 90.0)?,
            "lon" => n.lon = want_coord(val, "lon", 180.0)?,
            "weather_interval_min" => {
                n.weather_interval_min = want_uint(val, k, 1, 1440)? as u32;
                if n.weather_interval_min < 10 {
                    notes.push("Weather services update about every 10 minutes; a shorter interval does not add accuracy.".to_string());
                }
            }
            "forecast_interval_min" => n.forecast_interval_min = want_uint(val, k, 10, 1440)? as u32,
            "stats_interval_ms" => n.stats_interval_ms = want_uint(val, k, 500, 60_000)?,
            _ => {}
        }
    }
    if n.lat.is_some() != n.lon.is_some() {
        return Err("set both lat and lon, or leave both empty".to_string());
    }
    if n.onecall && n.weather_interval_min > 0 && 1440 / n.weather_interval_min > 1000 {
        notes.push(format!("One Call would make {} calls a day, above the 1000 free calls a day.", 1440 / n.weather_interval_min));
    }
    *c = n;
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("l99_live_config_{}_{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_defaults_send_nothing_and_have_no_location() {
        let c = Config::default();
        assert!(!c.enabled);
        assert_eq!(c.provider, "open-meteo");
        assert_eq!(c.location_name, "");
        assert_eq!((c.lat, c.lon), (None, None));
        assert_eq!(c.location(), None);
        assert_eq!((c.weather_interval_min, c.forecast_interval_min, c.stats_interval_ms), (10, 60, 1000));
        assert!(c.send_cpu && c.send_gpu && c.send_weather && c.fallback_open_meteo);
        let j = serde_json::to_value(&c).unwrap();
        assert!(j.get("lat").is_none() && j.get("lon").is_none(), "no coordinates are written for an unset location");
        assert_eq!(j["location_name"], "");
    }

    #[test]
    fn a_saved_default_file_has_no_coordinates_and_loads_back_the_same() {
        let d = temp("default");
        save_to(&d, &Config::default()).unwrap();
        let text = std::fs::read_to_string(path_in(&d)).unwrap();
        assert!(!text.lines().any(|l| l.starts_with("lat ") || l.starts_with("lon ")), "{}", text);
        assert!(text.contains("provider = \"open-meteo\""));
        assert_eq!(load_from(&d), Config::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn settings_with_a_location_round_trip_through_the_toml_file() {
        let d = temp("roundtrip");
        assert_eq!(load_from(&d), Config::default());
        let mut c = Config::default();
        c.fahrenheit = true;
        c.lat = Some(48.85);
        c.lon = Some(2.35);
        c.location_name = "Paris, FR".to_string();
        save_to(&d, &c).unwrap();
        assert!(path_in(&d).is_file());
        assert!(!d.join("config.toml.tmp").exists());
        let back = load_from(&d);
        assert_eq!(back, c);
        assert_eq!(back.location(), Some((48.85, 2.35)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_of_the_old_command_line_sender_is_read_and_its_location_is_kept() {
        let d = temp("old");
        let old = "fahrenheit = false\nhour12 = true\nprovider = \"openweathermap\"\nonecall = false\nfallback_open_meteo = true\nlocation_name = \"Lisbon, PT\"\nlat = 38.7223\nlon = -9.1393\nweather_interval_min = 15\nforecast_interval_min = 60\nstats_interval_ms = 1000\nsend_cpu = true\nsend_gpu = false\nsend_weather = true\n";
        std::fs::write(path_in(&d), old).unwrap();
        let c = load_from(&d);
        assert!(c.hour12 && !c.send_gpu);
        assert_eq!(c.provider, "openweathermap", "a saved provider is never changed by the new default");
        assert_eq!(c.weather_interval_min, 15);
        assert_eq!(c.location(), Some((38.7223, -9.1393)));
        assert_eq!(c.location_name, "Lisbon, PT");
        assert!(!c.enabled, "a file without the new field never enables sending");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_broken_file_gives_the_defaults() {
        let d = temp("broken");
        std::fs::write(path_in(&d), "this is = not [valid").unwrap();
        assert_eq!(load_from(&d), Config::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn valid_updates_change_only_the_named_fields() {
        let mut c = Config::default();
        let notes = apply_update(&mut c, &json!({ "fahrenheit": true, "lat": 40.7, "lon": -74.0, "weather_interval_min": 5, "confirm": true })).unwrap();
        assert!(c.fahrenheit);
        assert_eq!(c.location(), Some((40.7, -74.0)));
        assert_eq!(c.weather_interval_min, 5);
        assert!(c.send_cpu && !c.enabled);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("10 minutes"));
    }

    #[test]
    fn a_place_is_chosen_with_name_and_coordinates_and_cleared_with_null() {
        let mut c = Config::default();
        apply_update(&mut c, &json!({ "location_name": "  Lisbon, PT  ", "lat": 38.7223, "lon": -9.1393 })).unwrap();
        assert_eq!(c.location_name, "Lisbon, PT");
        assert_eq!(c.location(), Some((38.7223, -9.1393)));
        // clearing: both null, the name empty
        apply_update(&mut c, &json!({ "location_name": "", "lat": null, "lon": null })).unwrap();
        assert_eq!((c.location_name.as_str(), c.lat, c.lon), ("", None, None));
        // setting nothing about the place leaves an unset place unset
        apply_update(&mut c, &json!({ "fahrenheit": true })).unwrap();
        assert_eq!(c.location(), None);
    }

    #[test]
    fn latitude_and_longitude_are_set_together_or_not_at_all() {
        let mut c = Config::default();
        let before = c.clone();
        assert!(apply_update(&mut c, &json!({ "lat": 10.0 })).unwrap_err().contains("both lat and lon"));
        assert_eq!(c, before);
        assert!(apply_update(&mut c, &json!({ "lat": 10.0, "lon": null })).is_err());
        assert_eq!(c, before);
        apply_update(&mut c, &json!({ "lat": 10.0, "lon": 20.0 })).unwrap();
        let with_place = c.clone();
        // one of them cleared alone is refused and changes nothing
        assert!(apply_update(&mut c, &json!({ "lat": null })).is_err());
        assert_eq!(c, with_place);
        // one of them changed alone is fine
        apply_update(&mut c, &json!({ "lon": 21.5 })).unwrap();
        assert_eq!(c.location(), Some((10.0, 21.5)));
    }

    #[test]
    fn a_refused_field_changes_nothing() {
        let mut c = Config::default();
        let before = c.clone();
        for bad in [
            json!({ "fahrenheit": "yes" }),
            json!({ "lat": 95.0, "lon": 0.0 }),
            json!({ "lat": 0.0, "lon": -181.0 }),
            json!({ "lat": "ten", "lon": 1.0 }),
            json!({ "provider": "other" }),
            json!({ "weather_interval_min": 0 }),
            json!({ "weather_interval_min": 5000 }),
            json!({ "forecast_interval_min": 5 }),
            json!({ "stats_interval_ms": 100 }),
            json!({ "location_name": "x".repeat(81) }),
            json!({ "location_name": 5 }),
            json!({ "acent": 1 }),
            json!([1, 2]),
        ]
        .iter()
        {
            assert!(apply_update(&mut c, bad).is_err(), "{}", bad);
            assert_eq!(c, before, "{}", bad);
        }
        // one good field next to a bad one: still nothing changes
        assert!(apply_update(&mut c, &json!({ "fahrenheit": true, "lat": 200.0, "lon": 0.0 })).is_err());
        assert_eq!(c, before);
    }

    #[test]
    fn one_call_with_a_very_short_interval_warns() {
        let mut c = Config::default();
        let notes = apply_update(&mut c, &json!({ "onecall": true, "weather_interval_min": 1 })).unwrap();
        assert!(notes.iter().any(|n| n.contains("One Call")), "{:?}", notes);
    }
}
