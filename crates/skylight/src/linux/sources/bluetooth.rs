//! BlueZ keeps the list of devices and tells when one connects or leaves.

use super::{Device, Kind, Told, SETTLE};
use crate::sources::{bus, post, Event};
use std::collections::HashMap;
use std::time::Instant;
use zbus::blocking::Connection;

const SERVICE: &str = "org.bluez";
const DEVICE: &str = "org.bluez.Device1";

pub fn start() {
    std::thread::spawn(|| {
        let Some(bus) = bus::system() else { return };
        // Listening comes first, so nothing is missed in between.
        let Some(news) = bus::changes(&bus, "/org/bluez") else { return };
        let mut known: HashMap<String, (String, Kind)> = HashMap::new();
        let mut told = Told::default();
        for (path, interface, new) in news {
            let Some(on) = new.get("Connected").filter(|_| interface == DEVICE).and_then(bus::yes) else { continue };
            // One that leaves for good may be gone from the list already.
            let Some((name, kind)) = look(&bus, &path).or_else(|| known.get(&path).cloned()) else { continue };
            known.insert(path.clone(), (name.clone(), kind));
            if !told.news(&name, kind, on, Instant::now()) {
                continue;
            }
            let device = Device { name, kind, on, battery: None };
            post(Event::Device(device.clone()));
            if on {
                std::thread::sleep(SETTLE);
                if let Some(level) = battery(&bus, &path) {
                    post(Event::Device(Device { battery: Some(level), ..device }));
                }
            }
        }
    });
}

fn look(bus: &Connection, path: &str) -> Option<(String, Kind)> {
    let device = bus::proxy(bus, SERVICE, path, DEVICE)?;
    let name: String = device.get_property("Alias").ok()?;
    let class = device.get_property::<u32>("Class").ok().map(|c| Kind::classic((c >> 8 & 0x1f) as i32, (c >> 2 & 0x3f) as i32));
    let look = || device.get_property::<u16>("Appearance").ok().map(|a| Kind::modern(a >> 6, a & 0x3f));
    let kind = class.filter(|k| *k != Kind::Other).or_else(look).unwrap_or(Kind::Other).named(&name);
    (!name.is_empty()).then_some((name, kind))
}

fn battery(bus: &Connection, path: &str) -> Option<u8> {
    let level: u8 = bus::proxy(bus, SERVICE, path, "org.bluez.Battery1")?.get_property("Percentage").ok()?;
    Some(level.min(100))
}
