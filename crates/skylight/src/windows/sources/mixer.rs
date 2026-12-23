//! Apps making sound on the default output, and a volume for each.

use super::apps::{belongs, exe, stem};
use windows::core::{Interface, Result};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

pub struct Sound {
    /// Program name; one app can own several streams.
    pub stem: String,
    pub path: String,
    pub volume: f32,
    /// Playing right now.
    pub active: bool,
    streams: Vec<ISimpleAudioVolume>,
}

impl Sound {
    pub fn set(&mut self, to: f32) {
        self.volume = to.clamp(0.0, 1.0);
        for s in &self.streams {
            unsafe {
                let _ = s.SetMasterVolume(self.volume, std::ptr::null());
                let _ = s.SetMute(false, std::ptr::null());
            }
        }
    }
}

fn each(mut f: impl FnMut(IAudioSessionControl2, u32)) -> Result<()> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let all = manager.GetSessionEnumerator()?;
        for i in 0..all.GetCount()? {
            let Ok(s) = all.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            // Process 0 is the system's own sounds.
            match s.GetProcessId() {
                Ok(pid) if pid != 0 && pid != std::process::id() => f(s, pid),
                _ => {}
            }
        }
    }
    Ok(())
}

pub fn sounds() -> Vec<Sound> {
    let mut found: Vec<Sound> = vec![];
    let _ = each(|s, pid| unsafe {
        let (Some(path), Ok(volume)) = (exe(pid), s.cast::<ISimpleAudioVolume>()) else { return };
        let active = s.GetState().is_ok_and(|s| s == AudioSessionStateActive);
        let mut level = volume.GetMasterVolume().unwrap_or(1.0);
        if volume.GetMute().is_ok_and(|m| m.as_bool()) {
            level = 0.0;
        }
        let stem = stem(&path);
        match found.iter_mut().find(|f| f.stem == stem) {
            Some(f) => {
                if active && !f.active {
                    f.volume = level;
                }
                f.active |= active;
                f.streams.push(volume);
            }
            None => found.push(Sound { stem, path, volume: level, active, streams: vec![volume] }),
        }
    });
    found
}

/// Process that plays the sound of app `id`, and its program file. Prefers
/// one that is playing.
pub fn process(id: &str) -> Option<(u32, String)> {
    let mut best: Option<(bool, u32, String)> = None;
    let _ = each(|s, pid| {
        let Some(path) = exe(pid).filter(|p| belongs(id, &stem(p))) else { return };
        let active = unsafe { s.GetState() }.is_ok_and(|s| s == AudioSessionStateActive);
        if best.as_ref().is_none_or(|b| active && !b.0) {
            best = Some((active, pid, path));
        }
    });
    best.map(|b| (b.1, b.2))
}
