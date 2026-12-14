//! live_search_try: runs the place search of the Designer's Live tab once from the command line (a real network request to the chosen weather source).
//!
//! live_search_try --q <place name> [--service open-meteo|openweathermap]
//! Prints STATUS=<http status> and the JSON answer. It only sends the text you give it to the service, and nothing else; it changes no file and opens no device.

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let (mut q, mut service) = (String::new(), "open-meteo".to_string());
    let mut i = 0;
    while i < argv.len() {
        let key = argv[i].as_str();
        let val = match argv.get(i + 1) {
            Some(v) => v.clone(),
            None => {
                eprintln!("ERROR: missing value after {}", key);
                std::process::exit(2);
            }
        };
        match key {
            "--q" => q = val,
            "--service" => service = val,
            other => {
                eprintln!("ERROR: unknown argument {}", other);
                std::process::exit(2);
            }
        }
        i += 2;
    }
    let body = serde_json::json!({ "q": q, "service": service }).to_string();
    let (status, v) = l99_plugin::live_search::run(body.as_bytes());
    println!("STATUS={}", status);
    println!("{}", v);
    let n = v["results"].as_array().map(|a| a.len()).unwrap_or(0);
    println!("RESULTS={}", n);
    std::process::exit(if status == "200 OK" && n > 0 { 0 } else { 3 });
}
