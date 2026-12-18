//! Connection detection for the AULA L99: USB cable, 2.4 GHz dongle and the Bluetooth slots BT1, BT2, BT3.
//!
//! Pure functions over Windows device paths and PnP names. Nothing here opens a device.
//!
//! Evidence (owner logs of 2026-12-18, PnP lists and Raw Input R3 runs):
//! * Cable mode: HID `VID_0C45&PID_800A`. The live data channel of the plugin is usage page 0xFF13, usage 1 (live_hid.rs).
//! * Dongle: the USB receiver is `VID_05AC&PID_024F` with 5 interfaces. It enumerates whenever it is plugged in, in EVERY
//!   keyboard mode, so its presence does not prove that the keyboard uses it. Touches arrive on MI_00 (keyboard) and
//!   MI_02 Col01 (consumer, report id 01).
//! * Bluetooth: HID over GATT (`{00001812-...}`) with `VID&0105AC_PID&024F` and the device address in the path. Its
//!   collections are present only while the keyboard is connected over Bluetooth.
//! * The screen's own serial port is a separate USB device `VID_EEEF&PID_268A` (COM6 in normal mode, COM4 in flash mode on
//!   the owner's PC). It says nothing about the keyboard link.
//! * The connection modes are chosen one at a time on the keyboard (Setting > Connection).
//! Not verified: whether BT1, BT2 and BT3 use different Bluetooth addresses. The address is kept so that a slot can be
//! named once it is known.

use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Link {
    Usb,
    Dongle,
    Bluetooth,
}

impl Link {
    pub fn name(self) -> &'static str {
        match self {
            Link::Usb => "usb",
            Link::Dongle => "dongle",
            Link::Bluetooth => "bluetooth",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Keyboard,
    Consumer,
    SystemControl,
    Mouse,
    Vendor,
    Other,
}

/// One L99 collection, read from its device path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub link: Link,
    /// 12 upper-case hex digits, Bluetooth only
    pub bt_address: Option<String>,
    /// MI_xx of a USB composite device
    pub interface: Option<u8>,
    /// Colxx of a top-level collection
    pub collection: Option<u8>,
}

const USB_ID: &str = "VID_0C45&PID_800A";
const DONGLE_ID: &str = "VID_05AC&PID_024F";
const BT_ID: &str = "VID&0105AC_PID&024F";
const HOGP: &str = "{00001812-0000-1000-8000-00805F9B34FB}";
const SCREEN_ID: &str = "VID_EEEF&PID_268A";

fn two_hex(u: &str, key: &str) -> Option<u8> {
    let i = u.find(key)? + key.len();
    let h = u.get(i..i + 2)?;
    u8::from_str_radix(h, 16).ok()
}

fn bt_address(u: &str) -> Option<String> {
    let i = u.find("_REV&")? + 5;
    let rest = &u[i..];
    let j = rest.find('_')? + 1;
    let a = rest.get(j..j + 12)?;
    if a.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(a.to_string())
    } else {
        None
    }
}

/// Classifies a Raw Input or hidapi device path. `None` when it is not an L99 collection.
pub fn classify_path(path: &str) -> Option<Endpoint> {
    let u = path.to_ascii_uppercase();
    let link = if u.contains(HOGP) && u.contains(BT_ID) {
        Link::Bluetooth
    } else if u.contains(USB_ID) {
        Link::Usb
    } else if u.contains(DONGLE_ID) {
        Link::Dongle
    } else {
        return None;
    };
    let bt = if link == Link::Bluetooth { bt_address(&u) } else { None };
    Some(Endpoint { link, bt_address: bt, interface: two_hex(&u, "MI_"), collection: two_hex(&u, "&COL") })
}

/// The role of a top-level collection from its usage page and usage.
pub fn role(usage_page: u16, usage: u16) -> Role {
    match (usage_page, usage) {
        (0x01, 0x06) => Role::Keyboard,
        (0x0C, 0x01) => Role::Consumer,
        (0x01, 0x80) => Role::SystemControl,
        (0x01, 0x02) => Role::Mouse,
        (p, _) if p >= 0xFF00 => Role::Vendor,
        _ => Role::Other,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveChannel {
    /// the vendor collection that the plugin writes live data to
    Known { usage_page: u16, usage: u16 },
    /// not implemented yet (dongle: port of the reference project pending; Bluetooth: unknown)
    NotYetSupported,
}

pub fn live_channel(link: Link) -> LiveChannel {
    match link {
        Link::Usb => LiveChannel::Known { usage_page: 0xFF13, usage: 0x0001 },
        Link::Dongle | Link::Bluetooth => LiveChannel::NotYetSupported,
    }
}

/// A present collection as an enumeration reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub path: String,
    pub usage_page: u16,
    pub usage: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Presence {
    pub usb: bool,
    pub dongle_receiver: bool,
    /// addresses of connected Bluetooth L99s ("?" when the path has none)
    pub bluetooth: BTreeSet<String>,
}

pub fn presence(seen: &[Seen]) -> Presence {
    let mut p = Presence::default();
    for s in seen {
        if let Some(e) = classify_path(&s.path) {
            match e.link {
                Link::Usb => p.usb = true,
                Link::Dongle => p.dongle_receiver = true,
                Link::Bluetooth => {
                    p.bluetooth.insert(e.bt_address.unwrap_or_else(|| "?".to_string()));
                }
            }
        }
    }
    p
}

/// The link guessed from what is present, before any input has been seen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Guess {
    Usb,
    Bluetooth(String),
    /// only the receiver is present: the keyboard is on the dongle, or it is off or asleep
    DongleOrIdle,
    /// more than one keyboard link at once (not expected, because modes are exclusive); wait for input
    Ambiguous,
    None,
}

pub fn guess(p: &Presence) -> Guess {
    let bt = p.bluetooth.len();
    if p.usb && bt == 0 {
        Guess::Usb
    } else if p.usb || bt > 1 {
        Guess::Ambiguous
    } else if bt == 1 {
        Guess::Bluetooth(p.bluetooth.iter().next().cloned().unwrap_or_default())
    } else if p.dongle_receiver {
        Guess::DongleOrIdle
    } else {
        Guess::None
    }
}

/// The link that last delivered L99 input. Input is the only proof of the active link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Active {
    pub link: Link,
    pub bt_address: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Tracker {
    current: Option<Active>,
}

impl Tracker {
    pub fn current(&self) -> Option<&Active> {
        self.current.as_ref()
    }

    /// Feed the device path of an input event. Returns the new active link when it changed.
    pub fn observe(&mut self, path: &str) -> Option<Active> {
        let e = classify_path(path)?;
        let a = Active { link: e.link, bt_address: e.bt_address };
        if self.current.as_ref() == Some(&a) {
            return None;
        }
        self.current = Some(a.clone());
        Some(a)
    }
}

/// A label for the user: "USB", "Dongle", or the slot name the user gave this Bluetooth address ("BT ?" when unknown).
pub fn label(a: &Active, slots: &[(String, String)]) -> String {
    match a.link {
        Link::Usb => "USB".to_string(),
        Link::Dongle => "Dongle".to_string(),
        Link::Bluetooth => {
            let addr = a.bt_address.clone().unwrap_or_default();
            slots
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(&addr))
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| "BT ?".to_string())
        }
    }
}

/// The COM number of the screen's serial port from a PnP instance id and friendly name.
pub fn screen_port(instance_id: &str, friendly_name: &str) -> Option<u32> {
    if !instance_id.to_ascii_uppercase().contains(SCREEN_ID) {
        return None;
    }
    let u = friendly_name.to_ascii_uppercase();
    let i = u.rfind("(COM")? + 4;
    let rest = &u[i..];
    let j = rest.find(')')?;
    rest[..j].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    // paths built from the instance ids of the owner's PnP lists of 2026-12-18
    const DONGLE_KB: &str = r"\\?\HID#VID_05AC&PID_024F&MI_00#b&32480fca&0&0000#{884b96c3-56ef-11d1-bc8c-00a0c91e6bf6}";
    const DONGLE_CC: &str = r"\\?\HID#VID_05AC&PID_024F&MI_02&Col01#b&1d0d7e3f&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
    const USB_KB: &str = r"\\?\HID#VID_0C45&PID_800A&MI_01&Col03#a&2a8220a4&0&0002#{884b96c3-56ef-11d1-bc8c-00a0c91e6bf6}";
    const BT_KB: &str = r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&0105ac_PID&024f_REV&0138_cc4060385baa&Col01#a&24a64730&0&0000#{884b96c3-56ef-11d1-bc8c-00a0c91e6bf6}";
    const LAPTOP: &str = r"\\?\HID#VID_048D&PID_C968&Col04#7&151834a2&0&0003#{884b96c3-56ef-11d1-bc8c-00a0c91e6bf6}";

    fn seen(p: &str) -> Seen {
        Seen { path: p.to_string(), usage_page: 1, usage: 6 }
    }

    #[test]
    fn paths_of_every_link_are_classified() {
        let d = classify_path(DONGLE_KB).unwrap();
        assert_eq!((d.link, d.interface, d.collection), (Link::Dongle, Some(0), None));
        let c = classify_path(DONGLE_CC).unwrap();
        assert_eq!((c.link, c.interface, c.collection), (Link::Dongle, Some(2), Some(1)));
        let u = classify_path(USB_KB).unwrap();
        assert_eq!((u.link, u.interface, u.collection), (Link::Usb, Some(1), Some(3)));
        let b = classify_path(BT_KB).unwrap();
        assert_eq!((b.link, b.interface, b.collection), (Link::Bluetooth, None, Some(1)));
        assert_eq!(b.bt_address.as_deref(), Some("CC4060385BAA"));
        assert!(classify_path(LAPTOP).is_none());
    }

    #[test]
    fn roles_follow_usage() {
        assert_eq!(role(1, 6), Role::Keyboard);
        assert_eq!(role(0x0C, 1), Role::Consumer);
        assert_eq!(role(1, 0x80), Role::SystemControl);
        assert_eq!(role(1, 2), Role::Mouse);
        assert_eq!(role(0xFF60, 0x61), Role::Vendor);
        assert_eq!(role(1, 0x0E), Role::Other);
    }

    #[test]
    fn only_the_cable_has_a_known_live_channel() {
        assert_eq!(live_channel(Link::Usb), LiveChannel::Known { usage_page: 0xFF13, usage: 1 });
        assert_eq!(live_channel(Link::Dongle), LiveChannel::NotYetSupported);
        assert_eq!(live_channel(Link::Bluetooth), LiveChannel::NotYetSupported);
    }

    #[test]
    fn the_receiver_alone_does_not_prove_the_dongle_link() {
        assert_eq!(guess(&presence(&[seen(DONGLE_KB), seen(LAPTOP)])), Guess::DongleOrIdle);
        assert_eq!(guess(&presence(&[seen(DONGLE_KB), seen(BT_KB)])), Guess::Bluetooth("CC4060385BAA".to_string()));
        assert_eq!(guess(&presence(&[seen(DONGLE_KB), seen(USB_KB)])), Guess::Usb);
        assert_eq!(guess(&presence(&[seen(USB_KB), seen(BT_KB)])), Guess::Ambiguous);
        assert_eq!(guess(&presence(&[seen(LAPTOP)])), Guess::None);
    }

    #[test]
    fn input_decides_the_active_link_and_changes_are_reported_once() {
        let mut t = Tracker::default();
        assert!(t.observe(LAPTOP).is_none());
        assert_eq!(t.observe(DONGLE_KB).unwrap().link, Link::Dongle);
        assert!(t.observe(DONGLE_CC).is_none());
        let b = t.observe(BT_KB).unwrap();
        assert_eq!((b.link, b.bt_address.as_deref()), (Link::Bluetooth, Some("CC4060385BAA")));
        assert!(t.observe(BT_KB).is_none());
        assert_eq!(t.current().unwrap().link, Link::Bluetooth);
    }

    #[test]
    fn bluetooth_slots_are_named_by_address() {
        let a = Active { link: Link::Bluetooth, bt_address: Some("CC4060385BAA".to_string()) };
        let slots = vec![("cc4060385baa".to_string(), "BT1".to_string())];
        assert_eq!(label(&a, &slots), "BT1");
        assert_eq!(label(&a, &[]), "BT ?");
        assert_eq!(label(&Active { link: Link::Dongle, bt_address: None }, &[]), "Dongle");
    }

    #[test]
    fn the_screen_port_number_is_read_from_the_name() {
        assert_eq!(screen_port(r"USB\VID_EEEF&PID_268A\TEST_1.0", "USB Serial Device (COM6)"), Some(6));
        assert_eq!(screen_port(r"USB\VID_EEEF&PID_268A\TEST_1.0", "USB Serial Device (COM4)"), Some(4));
        assert_eq!(screen_port(r"USB\VID_1234&PID_5678\X", "USB Serial Device (COM6)"), None);
        assert_eq!(screen_port(r"USB\VID_EEEF&PID_268A\X", "USB Serial Device"), None);
    }
}
