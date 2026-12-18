//! flash_probe --list: is the screen in flash mode, and on which port? READ ONLY: the registry and the HID list; no port is opened and
//! nothing is sent. Flash mode = `USB\VID_EEEF&PID_268A\TEST_1.0` present (it appears only in the USB cable mode after Fn+X+0+6).

use l99_plugin::flash_port::{cable_keyboard_present, discover, flash_target};

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.len() != 1 || argv[0] != "--list" {
        println!("usage: flash_probe --list");
        std::process::exit(2);
    }
    println!("FLASH_PROBE (read only: registry and HID list; no port opened, nothing sent)");
    match cable_keyboard_present() {
        Ok(true) => println!("CABLE_KEYBOARD_0C45_800A=present (USB cable mode)"),
        Ok(false) => println!("CABLE_KEYBOARD_0C45_800A=absent (Fn+X+0+6 works only in the USB cable mode: Setting > Connection)"),
        Err(e) => println!("CABLE_KEYBOARD_0C45_800A=unknown ({})", e),
    }
    let ports = match discover() {
        Ok(p) => p,
        Err(e) => {
            println!("RESULT=FAIL {}", e);
            std::process::exit(2);
        }
    };
    if ports.is_empty() {
        println!("SCREEN_INSTANCES=none (the screen has never been seen as a USB serial device on this PC)");
    }
    for p in ports.iter() {
        println!("SCREEN_INSTANCE {} port {} {}", p.instance, if p.port.is_empty() { "-" } else { p.port.as_str() }, if p.present { "present" } else { "absent" });
    }
    match flash_target(&ports) {
        Ok(port) => println!("FLASH_MODE=YES PORT={}", port),
        Err(e) => println!("FLASH_MODE=NO {}", e),
    }
    println!("RESULT=PASS (read only)");
}
