//! Looks at the paired devices now and then, to tell when one connects or
//! leaves.

use super::{Device, Kind, Told, SETTLE};
use crate::sources::{post, Event};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
use objc2::{class, msg_send, sel};
use objc2_foundation::NSString;
use std::collections::HashMap;
use std::time::{Duration, Instant};

type Object = Retained<AnyObject>;

#[link(name = "IOBluetooth", kind = "framework")]
unsafe extern "C" {}

/// macOS ends a program that asks about Bluetooth without saying why in the
/// Info.plist of its bundle, so without that nothing is asked. A terminal that
/// starts the program is asked for its own reason, so only a start by the
/// system counts: from Finder, `open` or at login.
fn may_ask() -> bool {
    if std::os::unix::process::parent_id() != 1 {
        return false;
    }
    unsafe {
        let bundle: Object = msg_send![class!(NSBundle), mainBundle];
        let key = NSString::from_str("NSBluetoothAlwaysUsageDescription");
        let why: Option<Object> = msg_send![&*bundle, objectForInfoDictionaryKey: &*key];
        why.is_some()
    }
}

fn answers(object: &AnyObject, what: Sel) -> bool {
    let yes: Bool = unsafe { msg_send![object, respondsToSelector: what] };
    yes.as_bool()
}

/// The level of headsets, which macOS only tells through calls of its own.
fn battery(device: &AnyObject) -> Option<u8> {
    [sel!(batteryPercentCombined), sel!(batteryPercentSingle), sel!(batteryPercentLeft)]
        .into_iter()
        .filter(|what| answers(device, *what))
        .map(|what| unsafe {
            let level: u8 = objc2::runtime::MessageReceiver::send_message(device, what, ());
            level
        })
        .find(|level| (1..=100).contains(level))
}

/// Each connected device by its address: name, kind and battery level.
type Connected = HashMap<String, (String, Kind, Option<u8>)>;

fn connected() -> Connected {
    let mut found = HashMap::new();
    let Some(class) = AnyClass::get(c"IOBluetoothDevice") else { return found };
    unsafe {
        let all: Option<Object> = msg_send![class, pairedDevices];
        let Some(all) = all else { return found };
        let count: usize = msg_send![&*all, count];
        for i in 0..count {
            let device: Object = msg_send![&*all, objectAtIndex: i];
            let on: Bool = msg_send![&*device, isConnected];
            if !on.as_bool() {
                continue;
            }
            let address: Option<Retained<NSString>> = msg_send![&*device, addressString];
            let name: Option<Retained<NSString>> = msg_send![&*device, name];
            let (Some(address), Some(name)) = (address, name) else { continue };
            let (major, minor): (u32, u32) =
                (msg_send![&*device, deviceClassMajor], msg_send![&*device, deviceClassMinor]);
            let name = name.to_string();
            let kind = Kind::classic(major as i32, minor as i32).named(&name);
            found.insert(address.to_string(), (name, kind, battery(&device)));
        }
    }
    found
}

pub fn start() {
    if !may_ask() {
        return;
    }
    std::thread::spawn(|| {
        let mut told = Told::default();
        let mut known: Option<Connected> = None;
        loop {
            let now = objc2::rc::autoreleasepool(|_| connected());
            // What is connected at the start is no news.
            if let Some(before) = &known {
                for (address, (name, kind, level)) in &now {
                    if before.contains_key(address) || !told.news(name, *kind, true, Instant::now()) {
                        continue;
                    }
                    let device = Device { name: name.clone(), kind: *kind, on: true, battery: *level };
                    post(Event::Device(device.clone()));
                    if level.is_none() {
                        std::thread::sleep(SETTLE);
                        let later = objc2::rc::autoreleasepool(|_| connected());
                        if let Some(level) = later.get(address).and_then(|d| d.2) {
                            post(Event::Device(Device { battery: Some(level), ..device }));
                        }
                    }
                }
                for (address, (name, kind, _)) in before {
                    if !now.contains_key(address) && told.news(name, *kind, false, Instant::now()) {
                        post(Event::Device(Device { name: name.clone(), kind: *kind, on: false, battery: None }));
                    }
                }
            }
            known = Some(now);
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}
