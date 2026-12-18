//! live_try: the live channel from the command line (development and acceptance tool).
//!
//! live_try --list
//!     Read only: lists the HID collections of the cable (0C45:800A) and of the dongle receiver (05AC:024F). Opens no device.
//! live_try --send-once --confirm SEND-ONCE
//!     Opens the live channel (the cable when its vendor collection is present, otherwise the dongle) and sends ONE realtime packet with
//!     the PC's clock and fixed test readings (CPU 42 %, GPU 17 %, 8 degrees, humidity 81 %, high 10, low -3, rain), so that the
//!     Real-time page shows values that are easy to recognise. The packet is volatile (clock and readout); nothing persistent is written.

use chrono::{Datelike, Local, Timelike};
use l99_plugin::live_hid;
use l99_plugin::live_protocol::{self as proto, Realtime};

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let code = match run(&argv) {
        Ok(()) => 0,
        Err(e) => {
            println!("RESULT=FAIL {}", e);
            2
        }
    };
    std::process::exit(code);
}

fn test_packet() -> Realtime {
    let now = Local::now();
    Realtime {
        year: now.year(),
        month: now.month(),
        day: now.day(),
        hour: now.hour(),
        minute: now.minute(),
        second: now.second(),
        weekday: now.weekday().num_days_from_sunday(),
        cpu_load: 42,
        cpu_temp: 0,
        gpu_load: 17,
        gpu_temp: 0,
        air_temp: 8,
        day_high: 10,
        night_low: -3,
        condition: 3,
        humidity: 81,
    }
}

fn list() -> Result<(), String> {
    let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
    let mut n = 0;
    for d in api.device_list() {
        let ids = (d.vendor_id(), d.product_id());
        let which = if ids == (live_hid::VID, live_hid::PID) {
            "cable"
        } else if ids == (live_hid::DONGLE_VID, live_hid::DONGLE_PID) {
            "dongle"
        } else {
            continue;
        };
        n += 1;
        let live = (which == "cable" && d.usage_page() == live_hid::USAGE_PAGE && d.usage() == 1)
            || (which == "dongle" && d.usage_page() == live_hid::DONGLE_USAGE_PAGE && d.usage() == live_hid::DONGLE_USAGE);
        println!(
            "HID {:<6} {:04X}:{:04X} interface {:>2} usage 0x{:04X}/0x{:04X}{}",
            which,
            ids.0,
            ids.1,
            d.interface_number(),
            d.usage_page(),
            d.usage(),
            if live { "  <- live channel" } else { "" }
        );
    }
    println!("COLLECTIONS={}", n);
    println!("RESULT=PASS (read only, no device opened)");
    Ok(())
}

fn run(argv: &[String]) -> Result<(), String> {
    if argv.len() == 1 && argv[0] == "--list" {
        return list();
    }
    if argv.len() == 3 && argv[0] == "--send-once" && argv[1] == "--confirm" && argv[2] == "SEND-ONCE" {
        let r = test_packet();
        let ch = live_hid::open_auto()?;
        println!("CHANNEL={}", ch.name());
        match &ch {
            live_hid::Channel::Wired(_) => {
                for f in proto::frames(&r).iter() {
                    println!("TX {}", proto::hex(&f[..24]));
                }
            }
            live_hid::Channel::Dongle(_) => println!("TX {}", proto::hex(&proto::dongle_frame(&r))),
        }
        live_hid::send_realtime(&ch, &r)?;
        println!("SENT clock {:02}:{:02}:{:02}, CPU 42, GPU 17, air 8, humidity 81", r.hour, r.minute, r.second);
        println!("RESULT=PASS (one volatile packet; check the Real-time page)");
        return Ok(());
    }
    Err("usage: live_try --list | live_try --send-once --confirm SEND-ONCE".to_string())
}
