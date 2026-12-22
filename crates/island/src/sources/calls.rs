//! Tells when an app starts and stops listening to a microphone, which is
//! what a voice call looks like from outside. The system's own record of
//! microphone use misses some apps and keeps stale entries, so this asks the
//! audio devices.

use super::apps::{exe, stem, Faces};
use super::media::Art;
use super::{post, Event};
use std::sync::Arc;
use std::time::Duration;
use windows::core::{Interface, Result};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;

const LOOK: Duration = Duration::from_secs(3);

#[derive(Clone)]
pub struct Call {
    pub name: String,
    pub icon: Option<Arc<Art>>,
    pub path: String,
    pub pids: Vec<u32>,
    /// Unix seconds.
    pub since: i64,
}

/// `side` is the icon size in pixels.
pub fn start(side: u32) {
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let Ok(devices) = (unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }) else { return };
        let mut faces = Faces::new(side);
        let mut seen = Seen::default();
        loop {
            if let Some(change) = seen.look(listeners(&devices)) {
                post(Event::Call(change.map(|path| {
                    let face = faces.get(&path, Some(&path));
                    let pids = running().into_iter().filter(|r| r.1 == path).map(|r| r.0).collect();
                    let since = super::ai::now() - LOOK.as_secs() as i64;
                    Box::new(Call { name: face.name, icon: face.icon, path, pids, since })
                })));
            }
            std::thread::sleep(LOOK);
        }
    });
}

/// Turns repeated looks into starts and ends.
#[derive(Default)]
struct Seen {
    call: Option<String>,
    /// Seen once. Anything shorter is a sound check, not a call.
    maybe: Option<String>,
}

impl Seen {
    /// `now` are the programs listening. Gives the new call, or `None` in it
    /// when the call ended.
    fn look(&mut self, now: Vec<String>) -> Option<Option<String>> {
        if self.call.as_ref().is_some_and(|c| now.contains(c)) {
            return None;
        }
        let next = now.into_iter().next();
        if next.is_some() && next == self.maybe {
            self.maybe = None;
            self.call = next.clone();
            return Some(next);
        }
        self.maybe = next;
        self.call.take().map(|_| None)
    }
}

/// Programs listening to any microphone, without parts of the system.
fn listeners(devices: &IMMDeviceEnumerator) -> Vec<String> {
    let mut found = vec![];
    let _ = each(devices, |_, path| {
        if !path.to_lowercase().contains(":\\windows\\") && !found.contains(&path) {
            found.push(path);
        }
    });
    found
}

/// Calls `f` for each program with an open stream from a microphone.
fn each(devices: &IMMDeviceEnumerator, mut f: impl FnMut(&IMMDevice, String)) -> Result<()> {
    unsafe {
        let all = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for i in 0..all.GetCount()? {
            let device = all.Item(i)?;
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let sessions = manager.GetSessionEnumerator()?;
            for i in 0..sessions.GetCount()? {
                let Ok(s) = sessions.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                if s.GetState().is_ok_and(|s| s == AudioSessionStateActive) {
                    if let Some(path) = s.GetProcessId().ok().and_then(exe) {
                        f(&device, path);
                    }
                }
            }
        }
    }
    Ok(())
}

fn running() -> Vec<(u32, String)> {
    let mut found = vec![];
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut p).is_ok();
        while more {
            if let Some(path) = exe(p.th32ProcessID) {
                found.push((p.th32ProcessID, path));
            }
            more = Process32NextW(list, &mut p).is_ok();
        }
        let _ = CloseHandle(list);
    }
    found
}

/// The microphones an app listens to.
pub struct Mic {
    devices: Vec<IAudioEndpointVolume>,
    /// Switched off from here, so it must be switched on again.
    ours: bool,
}

impl Mic {
    pub fn of(path: &str) -> Self {
        Self { devices: devices(&stem(path)).unwrap_or_default(), ours: false }
    }

    pub fn found(&self) -> bool {
        !self.devices.is_empty()
    }

    pub fn muted(&self) -> bool {
        self.found() && self.devices.iter().all(|d| unsafe { d.GetMute() }.is_ok_and(|m| m.as_bool()))
    }

    pub fn mute(&mut self, on: bool) {
        for d in &self.devices {
            let _ = unsafe { d.SetMute(on, std::ptr::null()) };
        }
        self.ours = on;
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        // Never leave the microphone off after the call.
        if self.ours {
            self.mute(false);
        }
    }
}

fn devices(program: &str) -> Result<Vec<IAudioEndpointVolume>> {
    let mut found = vec![];
    let all: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    each(&all, |device, path| {
        if stem(&path) == program {
            found.extend(unsafe { device.Activate(CLSCTX_ALL, None) });
        }
    })?;
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_start_on_the_second_look_and_end_at_once() {
        let mut s = Seen::default();
        let on = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(s.look(on(&["talk"])), None);
        assert_eq!(s.look(on(&["talk"])), Some(Some("talk".into())));
        // Another app joining does not take over.
        assert_eq!(s.look(on(&["game", "talk"])), None);
        assert_eq!(s.look(on(&["game"])), Some(None));
        assert_eq!(s.look(on(&["game"])), Some(Some("game".into())));
        assert_eq!(s.look(vec![]), Some(None));
        // A short sound check never shows.
        assert_eq!((s.look(on(&["rec"])), s.look(vec![])), (None, None));
    }
}
