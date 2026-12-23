//! Tells when a Bluetooth device connects or leaves. The system keeps the
//! list, so this only waits for its messages.

use super::{post, Event};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{Interface, Result, HSTRING};
use windows::Devices::Bluetooth::*;
use windows::Devices::Enumeration::*;
use windows::Foundation::{IPropertyValue, TypedEventHandler};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

const CONTAINER: &str = "System.Devices.Aep.ContainerId";
/// Battery level the system keeps for a device, in percent.
const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
/// Headsets tell their battery level a moment after connecting.
const SETTLE: Duration = Duration::from_millis(1500);
/// A device with two kinds of Bluetooth connects twice at about this distance.
const TWICE: Duration = Duration::from_secs(10);
/// Mice and keyboards sleep and wake all day.
const SLEEPY: Duration = Duration::from_secs(1800);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Headphones,
    Earbuds,
    Speaker,
    Keyboard,
    Mouse,
    Gamepad,
    Phone,
    Watch,
    Other,
}

impl Kind {
    /// `major` and `minor` as in the class of a device.
    fn classic(major: i32, minor: i32) -> Self {
        match (major, minor) {
            (2, _) => Self::Phone,
            (4, 1 | 2 | 6) => Self::Headphones,
            (4, 5 | 7 | 8 | 10) => Self::Speaker,
            (5, m) if m & 0x10 != 0 => Self::Keyboard,
            (5, m) if m & 0x20 != 0 => Self::Mouse,
            (5, 1 | 2) => Self::Gamepad,
            (7, 1) => Self::Watch,
            _ => Self::Other,
        }
    }

    /// Category and sub-category of a low energy device.
    fn modern(category: u16, sub: u16) -> Self {
        match (category, sub) {
            (1, _) => Self::Phone,
            (3, _) => Self::Watch,
            (15, 1) => Self::Keyboard,
            (15, 2) => Self::Mouse,
            (15, 3 | 4) => Self::Gamepad,
            (33, _) => Self::Speaker,
            (37, 1) => Self::Earbuds,
            (37, _) => Self::Headphones,
            _ => Self::Other,
        }
    }

    /// Few devices say that they are earbuds, but their names do.
    fn named(self, name: &str) -> Self {
        let name = name.to_lowercase();
        let small = ["buds", "airpods", "earpods", "earbud", "freebuds", "tws"].iter().any(|w| name.contains(w));
        if small && matches!(self, Self::Headphones | Self::Other) && !name.contains("max") { Self::Earbuds } else { self }
    }

    fn sleepy(self) -> bool {
        matches!(self, Self::Mouse | Self::Keyboard)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub name: String,
    pub kind: Kind,
    pub on: bool,
    pub battery: Option<u8>,
}

/// Decides which of the system's messages are worth a word.
#[derive(Default)]
struct Told(HashMap<String, (bool, Instant)>);

impl Told {
    fn news(&mut self, name: &str, kind: Kind, on: bool, now: Instant) -> bool {
        let last = self.0.get(name).copied();
        let quiet = if kind.sleepy() { SLEEPY } else { TWICE };
        if last.is_some_and(|(was, at)| (was == on || kind.sleepy()) && now.duration_since(at) < quiet) {
            return false;
        }
        self.0.insert(name.into(), (on, now));
        on || !kind.sleepy()
    }
}

#[derive(Default)]
struct Shared {
    /// Watchers that listed what was already connected.
    ready: [bool; 2],
    known: HashMap<String, (String, Kind)>,
    told: Told,
}

pub fn start() {
    std::thread::spawn(|| {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let shared = Arc::new(Mutex::new(Shared::default()));
        // They work for as long as they are kept.
        let _watchers = [watch(false, &shared), watch(true, &shared)];
        loop {
            std::thread::park();
        }
    });
}

fn watch(modern: bool, shared: &Arc<Mutex<Shared>>) -> Result<DeviceWatcher> {
    let on = BluetoothConnectionStatus::Connected;
    let which = if modern {
        BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(on)?
    } else {
        BluetoothDevice::GetDeviceSelectorFromConnectionStatus(on)?
    };
    let watcher = DeviceInformation::CreateWatcherAqsFilterAndAdditionalProperties(&which, &wanted(CONTAINER))?;
    let mine = shared.clone();
    watcher.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, info| {
        let info = info.ok()?;
        let (id, name) = (info.Id()?, info.Name()?.to_string_lossy());
        if name.is_empty() {
            return Ok(());
        }
        let kind = kind(&id, modern).unwrap_or(Kind::Other).named(&name);
        let news = {
            let mut s = mine.lock().unwrap();
            s.known.insert(id.to_string_lossy(), (name.clone(), kind));
            s.ready[modern as usize] && s.told.news(&name, kind, true, Instant::now())
        };
        if news {
            let device = Device { name, kind, on: true, battery: None };
            post(Event::Device(device.clone()));
            std::thread::sleep(SETTLE);
            if let Ok(level) = battery(info) {
                post(Event::Device(Device { battery: Some(level), ..device }));
            }
        }
        Ok(())
    }))?;
    let mine = shared.clone();
    watcher.Removed(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, gone| {
        let id = gone.ok()?.Id()?.to_string_lossy();
        let mut s = mine.lock().unwrap();
        if let Some((name, kind)) = s.known.remove(&id) {
            // The other half of the same device may still be connected.
            let half = s.known.values().any(|k| k.0 == name);
            if !half && s.told.news(&name, kind, false, Instant::now()) {
                post(Event::Device(Device { name, kind, on: false, battery: None }));
            }
        }
        Ok(())
    }))?;
    let mine = shared.clone();
    watcher.EnumerationCompleted(&TypedEventHandler::new(move |_, _| {
        mine.lock().unwrap().ready[modern as usize] = true;
        Ok(())
    }))?;
    watcher.Start()?;
    Ok(watcher)
}

fn wanted(what: &str) -> windows::Foundation::Collections::IIterable<HSTRING> {
    vec![HSTRING::from(what)].into()
}

fn kind(id: &HSTRING, modern: bool) -> Result<Kind> {
    if modern {
        let look = BluetoothLEDevice::FromIdAsync(id)?.join()?.Appearance()?;
        return Ok(Kind::modern(look.Category()?, look.SubCategory()?));
    }
    let class = BluetoothDevice::FromIdAsync(id)?.join()?.ClassOfDevice()?;
    Ok(Kind::classic(class.MajorClass()?.0, class.MinorClass()?.0))
}

/// The level belongs to another entry of the same physical device.
fn battery(info: &DeviceInformation) -> Result<u8> {
    let id = info.Properties()?.Lookup(&CONTAINER.into())?.cast::<IPropertyValue>()?.GetGuid()?;
    let which = format!("System.Devices.ContainerId:=\"{{{id:?}}}\"");
    let all = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &which.into(), &wanted(BATTERY), DeviceInformationKind::Device,
    )?
    .join()?;
    for entry in &all {
        let level = entry.Properties()?.Lookup(&BATTERY.into()).and_then(|v| v.cast::<IPropertyValue>()?.GetUInt8());
        if let Ok(level) = level {
            return Ok(level.min(100));
        }
    }
    Err(windows::Win32::Foundation::E_FAIL.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_come_from_the_class_or_the_name() {
        assert_eq!(Kind::classic(4, 6), Kind::Headphones);
        assert_eq!((Kind::classic(5, 0x10), Kind::classic(5, 0x20), Kind::classic(5, 2)), (Kind::Keyboard, Kind::Mouse, Kind::Gamepad));
        assert_eq!(Kind::classic(4, 1).named("Galaxy Buds2 Pro"), Kind::Earbuds);
        assert_eq!(Kind::classic(4, 1).named("Someone's AirPods Max"), Kind::Headphones);
        assert_eq!(Kind::classic(4, 5).named("Speaker Buds"), Kind::Speaker);
        assert_eq!(Kind::modern(15, 2), Kind::Mouse);
    }

    #[test]
    fn one_device_is_told_once() {
        let (mut t, now) = (Told::default(), Instant::now());
        let at = |s| now + Duration::from_secs(s);
        assert!(t.news("Buds", Kind::Earbuds, true, at(0)));
        assert!(!t.news("Buds", Kind::Earbuds, true, at(2)));
        assert!(t.news("Buds", Kind::Earbuds, false, at(4)));
        assert!(t.news("Buds", Kind::Earbuds, true, at(6)));
    }

    #[test]
    fn a_mouse_that_naps_stays_quiet() {
        let (mut t, now) = (Told::default(), Instant::now());
        let at = |s| now + Duration::from_secs(s);
        assert!(t.news("Mouse", Kind::Mouse, true, at(0)));
        assert!(!t.news("Mouse", Kind::Mouse, false, at(600)));
        assert!(!t.news("Mouse", Kind::Mouse, true, at(700)));
        assert!(t.news("Mouse", Kind::Mouse, true, at(1900)));
    }
}
