//! Finding a place for the weather: the Designer's Live tab sends a place name here and gets up to five places back (name, latitude, longitude).
//!
//! The text goes to the weather source the user has chosen (Open-Meteo by default, no key; OpenWeatherMap only when it is chosen and a key is stored),
//! and ONLY when the user presses Search. Nothing is looked up by itself, and nothing here uses the computer's location, the IP address or any device.
//! The coordinates are rounded to 4 decimals (about 11 m). The answer never contains the API key.

use serde_json::{json, Value};

pub const MAX_RESULTS: usize = 5;

/// The text the user typed: 2 to 80 characters, no control characters.
pub fn clean_query(q: &str) -> Result<String, String> {
    let t = q.trim();
    let n = t.chars().count();
    if n < 2 || n > 80 {
        return Err("type 2 to 80 characters".to_string());
    }
    if t.chars().any(|c| (c as u32) < 32 || c == '\u{7f}') {
        return Err("control characters are not allowed".to_string());
    }
    Ok(t.to_string())
}

pub fn service_ok(s: &str) -> bool {
    s == "open-meteo" || s == "openweathermap"
}

pub fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

/// The answer for the page: at most five places with a usable name and coordinates inside the range.
pub fn results_json(list: &[(String, f64, f64)]) -> Value {
    let items: Vec<Value> = list
        .iter()
        .filter(|(n, la, lo)| !n.trim().is_empty() && la.is_finite() && lo.is_finite() && (-90.0..=90.0).contains(la) && (-180.0..=180.0).contains(lo))
        .take(MAX_RESULTS)
        .map(|(n, la, lo)| json!({ "name": n, "lat": round4(*la), "lon": round4(*lo) }))
        .collect();
    json!({ "results": items })
}

/// Remove an API key from a text: the network library puts the whole address, with `appid=<key>`, into its error messages, and those messages are
/// shown in the Designer and kept in the status. A key is letters and digits only, so everything up to the next other character is hidden.
pub fn redact(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find("appid=") {
        out.push_str(&rest[..pos]);
        out.push_str("appid=<hidden>");
        let after = &rest[pos + 6..];
        let end = after.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(after.len());
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn reply(status: &'static str, v: Value) -> (&'static str, Value) {
    (status, v)
}

/// Handle a search request (the JSON body of `POST /api/live/search`): `{"q": "<place>", "service": "open-meteo" | "openweathermap"}`.
/// All checks happen before anything is sent anywhere.
pub fn run(body: &[u8]) -> (&'static str, Value) {
    let v: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(_) => return reply("400 Bad Request", json!({ "error": "INVALID_JSON" })),
    };
    let q = match v.get("q").and_then(|x| x.as_str()) {
        Some(s) => s,
        None => return reply("400 Bad Request", json!({ "error": "QUERY_REQUIRED" })),
    };
    let q = match clean_query(q) {
        Ok(q) => q,
        Err(e) => return reply("400 Bad Request", json!({ "error": "QUERY_REFUSED", "detail": e })),
    };
    // a missing service means Open-Meteo; a service that is not text is refused (it is never guessed)
    let service = match v.get("service") {
        None => "open-meteo",
        Some(x) => x.as_str().unwrap_or(""),
    };
    if !service_ok(service) {
        return reply("400 Bad Request", json!({ "error": "SERVICE_REFUSED", "detail": "the service must be open-meteo or openweathermap" }));
    }
    let key = if service == "openweathermap" {
        match crate::live::api_key("openweathermap") {
            Some(k) => Some(k),
            None => {
                return reply(
                    "400 Bad Request",
                    json!({ "error": "NO_KEY", "detail": "no OpenWeatherMap key is stored: store one, or choose Open-Meteo as the weather source" }),
                )
            }
        }
    } else {
        None
    };
    match crate::live_weather::geocode(service, key.as_deref(), &q) {
        Ok(list) => {
            let mut j = results_json(&list);
            j["query"] = json!(q);
            j["service"] = json!(service);
            reply("200 OK", j)
        }
        Err(e) => reply("502 Bad Gateway", json!({ "error": "SEARCH_FAILED", "detail": e })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(v: Value) -> Vec<u8> {
        v.to_string().into_bytes()
    }

    #[test]
    fn queries_are_checked_before_anything_is_sent() {
        assert_eq!(clean_query("  Lisbon  ").unwrap(), "Lisbon");
        assert_eq!(clean_query("Sao Paulo").unwrap(), "Sao Paulo");
        assert!(clean_query("").is_err());
        assert!(clean_query("a").is_err());
        assert!(clean_query(&"x".repeat(81)).is_err());
        assert!(clean_query("line\nbreak").is_err());
        assert!(clean_query("tab\there").is_err());
        assert!(clean_query("\u{7f}\u{7f}").is_err());
        assert_eq!(clean_query(&"x".repeat(80)).unwrap().len(), 80);
        assert_eq!(clean_query("\u{e9}\u{e9}").unwrap(), "\u{e9}\u{e9}");
    }

    #[test]
    fn only_the_two_known_services_are_accepted() {
        assert!(service_ok("open-meteo") && service_ok("openweathermap"));
        assert!(!service_ok("") && !service_ok("google") && !service_ok("Open-Meteo"));
    }

    #[test]
    fn coordinates_are_rounded_to_four_decimals() {
        assert_eq!(round4(38.722252), 38.7223);
        assert_eq!(round4(-9.139337), -9.1393);
        assert_eq!(round4(0.0), 0.0);
        assert_eq!(round4(51.5), 51.5);
    }

    #[test]
    fn the_answer_has_at_most_five_usable_places() {
        let list: Vec<(String, f64, f64)> = vec![
            ("A, X".to_string(), 10.123456, 20.654321),
            ("".to_string(), 1.0, 2.0),
            ("B, X".to_string(), 95.0, 2.0),
            ("C, X".to_string(), 1.0, 181.0),
            ("D, X".to_string(), f64::NAN, 2.0),
            ("E, X".to_string(), -33.8688, 151.2093),
            ("F, X".to_string(), 1.0, 1.0),
            ("G, X".to_string(), 2.0, 2.0),
            ("H, X".to_string(), 3.0, 3.0),
            ("I, X".to_string(), 4.0, 4.0),
            ("J, X".to_string(), 5.0, 5.0),
        ];
        let j = results_json(&list);
        let r = j["results"].as_array().unwrap();
        assert_eq!(r.len(), MAX_RESULTS);
        assert_eq!(r[0]["name"], "A, X");
        assert_eq!((r[0]["lat"].as_f64(), r[0]["lon"].as_f64()), (Some(10.1235), Some(20.6543)));
        assert_eq!(r[1]["name"], "E, X");
        assert_eq!(r[4]["name"], "H, X");
        assert_eq!(results_json(&[])["results"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn an_api_key_is_hidden_in_error_texts() {
        let key = "0123456789abcdef0123456789abcdef";
        let e = format!("Connection Failed: https://api.openweathermap.org/data/2.5/weather?lat=1&lon=2&units=metric&appid={}: Dns Failed", key);
        let r = redact(&e);
        assert!(!r.contains(key), "{}", r);
        assert!(r.contains("appid=<hidden>: Dns Failed"), "{}", r);
        assert!(r.contains("units=metric"));
        let two = format!("a appid={} b appid={}", key, key);
        assert_eq!(redact(&two), "a appid=<hidden> b appid=<hidden>");
        assert_eq!(redact(&format!("x?appid={}", key)), "x?appid=<hidden>");
        assert_eq!(redact("no key in this text"), "no key in this text");
        assert_eq!(redact(""), "");
        assert_eq!(redact("appid="), "appid=<hidden>");
    }

    #[test]
    fn the_designer_route_refuses_bad_search_requests_before_any_network_use() {
        let d = std::env::temp_dir().join(format!("l99_live_search_route_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let fonts = d.join("fonts");
        let x = crate::designer_extra::Extra { dir: &d, fonts: &fonts };
        let r = crate::designer_extra::route("POST", "/api/live/search", true, b"{}", &x).expect("the search route exists");
        assert_eq!(r.0, "400 Bad Request");
        assert_eq!(r.1["error"], "QUERY_REQUIRED");
        let r = crate::designer_extra::route("POST", "/api/live/search", false, b"{}", &x).expect("the search route exists");
        assert_eq!(r.0, "415 Unsupported Media Type");
        let r = crate::designer_extra::route("POST", "/api/live/search", true, b"{\"q\":\"x\"}", &x).expect("the search route exists");
        assert_eq!(r.1["error"], "QUERY_REFUSED");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bad_requests_are_refused_without_any_network_use() {
        let (s, v) = run(b"not json");
        assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "INVALID_JSON"));
        let (s, v) = run(&body(json!({})));
        assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "QUERY_REQUIRED"));
        let (s, v) = run(&body(json!({ "q": 5 })));
        assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "QUERY_REQUIRED"));
        for q in ["", "a", "bad\nquery"].iter() {
            let (s, v) = run(&body(json!({ "q": q })));
            assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "QUERY_REFUSED"), "{:?}", q);
        }
        let (s, v) = run(&body(json!({ "q": "Lisbon", "service": "elsewhere" })));
        assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "SERVICE_REFUSED"));
        let (s, v) = run(&body(json!({ "q": "Lisbon", "service": 5 })));
        assert_eq!((s, v["error"].as_str().unwrap()), ("400 Bad Request", "SERVICE_REFUSED"), "{}", v);
    }
}
