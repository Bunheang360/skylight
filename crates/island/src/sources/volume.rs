//! Master volume and the list of outputs.
#![allow(non_snake_case)] // COM method names

use super::{post, Event};
use windows::core::{implement, interface, IUnknown, Result, GUID, HRESULT, PCWSTR, HSTRING};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

pub struct Output {
    id: String,
    pub name: String,
    pub current: bool,
}

pub struct Volume {
    devices: IMMDeviceEnumerator,
    level: Option<IAudioEndpointVolume>,
    heard: IAudioEndpointVolumeCallback,
}

#[implement(IAudioEndpointVolumeCallback)]
struct Heard;
impl IAudioEndpointVolumeCallback_Impl for Heard_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        post(Event::Volume);
        Ok(())
    }
}

impl Volume {
    pub fn new() -> Result<Self> {
        let devices = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        Ok(Self { devices, level: None, heard: Heard.into() })
    }

    /// Binds to the current default output. Call when the view opens.
    pub fn open(&mut self) {
        self.close();
        self.level = (|| unsafe {
            let device = self.devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let level: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            level.RegisterControlChangeNotify(&self.heard)?;
            Result::Ok(level)
        })()
        .ok();
    }

    pub fn close(&mut self) {
        if let Some(level) = self.level.take() {
            let _ = unsafe { level.UnregisterControlChangeNotify(&self.heard) };
        }
    }

    pub fn get(&self) -> f32 {
        let level = self.level.as_ref();
        level.and_then(|l| unsafe { l.GetMasterVolumeLevelScalar().ok() }).unwrap_or(0.0)
    }

    pub fn set(&self, to: f32) {
        if let Some(level) = &self.level {
            unsafe {
                let _ = level.SetMasterVolumeLevelScalar(to.clamp(0.0, 1.0), std::ptr::null());
                let _ = level.SetMute(false, std::ptr::null());
            }
        }
    }

    pub fn outputs(&self) -> Result<Vec<Output>> {
        unsafe {
            let id = |d: &IMMDevice| -> Result<String> {
                let raw = d.GetId()?;
                let id = raw.to_string().unwrap_or_default();
                CoTaskMemFree(Some(raw.0 as _));
                Ok(id)
            };
            let current = self.devices.GetDefaultAudioEndpoint(eRender, eConsole).and_then(|d| id(&d));
            let current = current.unwrap_or_default();
            let all = self.devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            (0..all.GetCount()?)
                .map(|i| {
                    let device = all.Item(i)?;
                    let name = device.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?;
                    let id = id(&device)?;
                    Ok(Output { name: short(&name.to_string()), current: id == current, id })
                })
                .collect()
        }
    }

    /// Makes `output` the default for every kind of sound.
    pub fn choose(&mut self, output: &Output) -> Result<()> {
        unsafe {
            let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
            let id = HSTRING::from(&output.id);
            for role in [eConsole, eMultimedia, eCommunications] {
                policy.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role.0).ok()?;
            }
        }
        self.open();
        Ok(())
    }
}

/// "Speakers (Long Driver Name)" reads better as "Speakers".
fn short(name: &str) -> String {
    match name.split_once(" (") {
        Some((kind, driver)) if matches!(kind, "Headphones" | "Headset") => driver.trim_end_matches(')').into(),
        Some((kind, _)) => kind.into(),
        None => name.into(),
    }
}

// Windows has no public way to change the default output. This interface has
// been stable since Windows 7 and is what third-party switchers use. If it
// ever goes away, `choose` fails and nothing else is affected.
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn unused0(&self) -> HRESULT;
    fn unused1(&self) -> HRESULT;
    fn unused2(&self) -> HRESULT;
    fn unused3(&self) -> HRESULT;
    fn unused4(&self) -> HRESULT;
    fn unused5(&self) -> HRESULT;
    fn unused6(&self) -> HRESULT;
    fn unused7(&self) -> HRESULT;
    fn unused8(&self) -> HRESULT;
    fn unused9(&self) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: i32) -> HRESULT;
}

#[cfg(test)]
mod tests {
    use super::short;

    #[test]
    fn output_names_are_short() {
        assert_eq!(short("Speakers (Some Audio Driver)"), "Speakers");
        assert_eq!(short("Headphones (My Buds)"), "My Buds");
        assert_eq!(short("Monitor"), "Monitor");
    }
}
