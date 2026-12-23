//! Windows keeps the list of devices, classic and low energy.

use super::{Device, Kind, Told, SETTLE};
use crate::sources::{post, Event};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::core::{Interface, Result, HSTRING};
use windows::Devices::Bluetooth::*;
use windows::Devices::Enumeration::*;
use windows::Foundation::{IPropertyValue, TypedEventHandler};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

const CONTAINER: &str = "System.Devices.Aep.ContainerId";
/// Battery level the system keeps for a device, in percent.
const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";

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
