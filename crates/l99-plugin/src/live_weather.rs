//! Weather for the screen's readout: OpenWeatherMap (current weather; today's high and low from Open-Meteo, which includes the past hours)
//! or Open-Meteo alone. Ported from the maintainer's live sender (L99-LIVE-SENDER-R3, user-tested 2026-12-11).
//! The functions that call the network are not run by the tests; the small pure helpers are.

use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Weather {
    pub temp_c: f64,
    pub high_c: f64,
    pub low_c: f64,
    pub humidity: i32,
    /// 0 clear, 1 partly cloudy, 2 cloudy, 3 rain, 4 storm, 5 snow
    pub condition: i32,
    pub source: String,
}

/// OpenWeatherMap condition id to the screen's condition number.
pub fn owm_condition(id: i64) -> i32 {
    match id {
        800 => 0,
        801..=802 => 1,
        803..=804 => 2,
        300..=399 | 500..=599 => 3,
        200..=299 => 4,
        600..=699 => 5,
        700..=799 => 2,
        _ => 2,
    }
}

/// WMO weather code (Open-Meteo) to the screen's condition number.
pub fn wmo_condition(c: i64) -> i32 {
    match c {
        0 => 0,
        1 | 2 => 1,
        3 | 45 | 48 => 2,
        51..=67 | 80..=82 => 3,
        95..=99 => 4,
        71..=77 | 85 | 86 => 5,
        _ => 2,
    }
}

/// Percent-encode a text for a URL query.
pub fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{:02X}", b) })
        .collect()
}

fn get(url: &str) -> Result<Value, String> {
    match ureq::get(url).timeout(std::time::Duration::from_secs(15)).call() {
        Ok(r) => r.into_json::<Value>().map_err(|e| e.to_string()),
        Err(ureq::Error::Status(code, _)) => Err(format!("HTTP {}", code)),
        Err(e) => Err(crate::live_search::redact(&e.to_string())),
    }
}

fn num(v: &Value) -> Result<f64, String> {
    v.as_f64().ok_or_else(|| "missing number".to_string())
}

/// Current temperature, humidity and condition from OpenWeatherMap.
pub fn owm_current(key: &str, lat: f64, lon: f64) -> Result<(f64, i32, i32), String> {
    let v = get(&format!("https://api.openweathermap.org/data/2.5/weather?lat={}&lon={}&units=metric&appid={}", lat, lon, key))?;
    Ok((num(&v["main"]["temp"])?, num(&v["main"]["humidity"])? as i32, owm_condition(v["weather"][0]["id"].as_i64().unwrap_or(803))))
}

/// Today's high and low from the free 5-day forecast (an approximation).
pub fn owm_forecast_hilo(key: &str, lat: f64, lon: f64) -> Result<(f64, f64), String> {
    let v = get(&format!("https://api.openweathermap.org/data/2.5/forecast?lat={}&lon={}&units=metric&appid={}", lat, lon, key))?;
    let tz = v["city"]["timezone"].as_i64().unwrap_or(0);
    let list = v["list"].as_array().ok_or_else(|| "forecast list missing".to_string())?;
    let day = |dt: i64| (dt + tz).div_euclid(86400);
    let today = day(chrono::Utc::now().timestamp());
    let temps: Vec<f64> = list
        .iter()
        .filter(|e| day(e["dt"].as_i64().unwrap_or(0)) == today)
        .filter_map(|e| e["main"]["temp"].as_f64())
        .collect();
    if temps.is_empty() {
        return Err("no forecast slots for today".to_string());
    }
    Ok((temps.iter().cloned().fold(f64::MIN, f64::max), temps.iter().cloned().fold(f64::MAX, f64::min)))
}

pub fn owm_onecall_hilo(key: &str, lat: f64, lon: f64) -> Result<(f64, f64), String> {
    let v = get(&format!("https://api.openweathermap.org/data/3.0/onecall?lat={}&lon={}&exclude=minutely,hourly,alerts&units=metric&appid={}", lat, lon, key))?;
    Ok((num(&v["daily"][0]["temp"]["max"])?, num(&v["daily"][0]["temp"]["min"])?))
}

pub fn open_meteo(lat: f64, lon: f64) -> Result<Weather, String> {
    let v = get(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,relative_humidity_2m,weather_code&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1",
        lat, lon
    ))?;
    Ok(Weather {
        temp_c: num(&v["current"]["temperature_2m"])?,
        humidity: num(&v["current"]["relative_humidity_2m"])? as i32,
        condition: wmo_condition(v["current"]["weather_code"].as_i64().unwrap_or(3)),
        high_c: num(&v["daily"]["temperature_2m_max"][0])?,
        low_c: num(&v["daily"]["temperature_2m_min"][0])?,
        source: "open-meteo".to_string(),
    })
}

/// Places that match a name: (display name, latitude, longitude).
pub fn geocode(provider: &str, key: Option<&str>, q: &str) -> Result<Vec<(String, f64, f64)>, String> {
    let mut out: Vec<(String, f64, f64)> = Vec::new();
    if provider == "openweathermap" {
        let k = key.ok_or_else(|| "OpenWeatherMap key not set".to_string())?;
        let v = get(&format!("https://api.openweathermap.org/geo/1.0/direct?q={}&limit=5&appid={}", enc(q), k))?;
        for e in v.as_array().cloned().unwrap_or_default() {
            let name = [e["name"].as_str(), e["state"].as_str(), e["country"].as_str()].iter().flatten().cloned().collect::<Vec<_>>().join(", ");
            out.push((name, num(&e["lat"])?, num(&e["lon"])?));
        }
    } else {
        let v = get(&format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=5&language=en&format=json", enc(q)))?;
        for e in v["results"].as_array().cloned().unwrap_or_default() {
            let name = [e["name"].as_str(), e["admin1"].as_str(), e["country_code"].as_str()].iter().flatten().cloned().collect::<Vec<_>>().join(", ");
            out.push((name, num(&e["latitude"])?, num(&e["longitude"])?));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openweathermap_ids_map_to_the_screens_conditions() {
        let t: [(i64, i32); 12] = [(800, 0), (801, 1), (802, 1), (803, 2), (804, 2), (300, 3), (521, 3), (211, 4), (601, 5), (741, 2), (781, 2), (999, 2)];
        for (id, c) in t.iter() {
            assert_eq!(owm_condition(*id), *c, "id {}", id);
        }
    }

    #[test]
    fn wmo_codes_map_to_the_screens_conditions() {
        let t: [(i64, i32); 10] = [(0, 0), (1, 1), (2, 1), (3, 2), (45, 2), (61, 3), (81, 3), (95, 4), (75, 5), (86, 5)];
        for (c, want) in t.iter() {
            assert_eq!(wmo_condition(*c), *want, "code {}", c);
        }
        assert_eq!(wmo_condition(1234), 2);
    }

    #[test]
    fn url_encoding_keeps_safe_characters_and_escapes_the_rest() {
        assert_eq!(enc("Lisbon"), "Lisbon");
        assert_eq!(enc("New York"), "New%20York");
        assert_eq!(enc("a&b=c"), "a%26b%3Dc");
        assert_eq!(enc("x-y_z.~"), "x-y_z.~");
        assert_eq!(enc("\u{e9}"), "%C3%A9");
    }
}
