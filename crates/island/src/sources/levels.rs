//! Live loudness per frequency band of the player on show.
//! Nothing is recorded: samples are reduced to six numbers and dropped.

use super::mixer::process;
use super::{post, Event};
use std::f32::consts::PI;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use windows::core::{implement, Error, Interface, Ref, Result, HRESULT};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;

pub const BANDS: usize = 6;
const N: usize = 1024;
const FRAME: Duration = Duration::from_millis(33);

/// The app to listen to, or none. Listening to nothing costs nothing.
#[derive(Clone, Default)]
pub struct Levels(Arc<(Mutex<Option<String>>, Condvar)>);

impl Levels {
    pub fn start() -> Self {
        let me = Self::default();
        let shared = me.clone();
        std::thread::spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            loop {
                let (app, wake) = &*shared.0;
                let app = wake.wait_while(app.lock().unwrap(), |app| app.is_none()).unwrap().clone();
                let app = app.unwrap_or_default();
                // Without a match, or if Windows refuses, use everything
                // the PC plays.
                let own = process(&app).and_then(|(pid, _)| one(pid).ok());
                let whole = own.is_none();
                if own.map_or_else(all, Ok).and_then(|input| capture(&shared, &app, input, whole)).is_err() {
                    // No output device, or it just went away.
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        });
        me
    }

    pub fn set(&self, app: Option<&str>) {
        let mut now = self.0 .0.lock().unwrap();
        if now.as_deref() != app {
            *now = app.map(Into::into);
            self.0 .1.notify_one();
        }
    }

    fn wants(&self, app: &str) -> bool {
        self.0 .0.lock().unwrap().as_deref() == Some(app)
    }
}

struct Input {
    client: IAudioClient,
    channels: usize,
    rate: f32,
}

/// Everything the default output plays.
fn all() -> Result<Input> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let (channels, rate) = ((*format).nChannels as usize, (*format).nSamplesPerSec as f32);
        // The shared mix is always 32-bit float.
        let ready = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 1_000_000, 0, format, None,
        );
        CoTaskMemFree(Some(format as _));
        ready?;
        Ok(Input { client, channels, rate })
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// Only what `pid` and its children play. Needs Windows build 20348.
fn one(pid: u32) -> Result<Input> {
    /// A variant holding a blob, laid out by hand so nothing tries to free it.
    #[repr(C)]
    struct Blob {
        kind: u16,
        unused: [u16; 3],
        size: u32,
        data: *const AUDIOCLIENT_ACTIVATION_PARAMS,
    }
    unsafe {
        let params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        const VT_BLOB: u16 = 65;
        let blob = Blob { kind: VT_BLOB, unused: [0; 3], size: size_of_val(&params) as u32, data: &params };
        let (send, receive) = channel();
        let ready: IActivateAudioInterfaceCompletionHandler = Ready(send).into();
        let work = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID,
            Some(&blob as *const Blob as *const PROPVARIANT), &ready,
        )?;
        let _ = receive.recv_timeout(Duration::from_secs(2));
        let (mut result, mut client) = (HRESULT(0), None);
        work.GetActivateResult(&mut result, &mut client)?;
        result.ok()?;
        let client: IAudioClient = client.ok_or_else(Error::empty)?.cast()?;
        const FLOAT: u16 = 3;
        let format = WAVEFORMATEX {
            wFormatTag: FLOAT, nChannels: 2, nSamplesPerSec: 48_000, nAvgBytesPerSec: 48_000 * 8,
            nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0,
        };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 1_000_000, 0, &format, None,
        )?;
        Ok(Input { client, channels: 2, rate: 48_000.0 })
    }
}

/// Returns when another app is wanted, or after a silence so a new output or
/// process is picked up.
fn capture(shared: &Levels, app: &str, Input { client, channels, rate }: Input, whole: bool) -> Result<()> {
    unsafe {
        let reader: IAudioCaptureClient = client.GetService()?;
        client.Start()?;

        let mut ring = [0f32; N];
        let mut shown = [0f32; BANDS];
        let mut peak = 0f32;
        let (mut quiet, mut age, mut starved) = (0, 0, 0);
        while shared.wants(app) && quiet < 90 {
            std::thread::sleep(FRAME);
            age += 1;
            // The app may have started its own stream by now.
            if whole && age % 90 == 0 && process(app).is_some() {
                break;
            }
            starved += 1;
            while reader.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                reader.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                starved = 0;
                let count = frames as usize;
                let keep = count.min(N);
                ring.copy_within(keep.., 0);
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                let samples = data as *const f32;
                for i in 0..keep {
                    let at = (count - keep + i) * channels;
                    ring[N - keep + i] = if silent { 0.0 } else { *samples.add(at) };
                }
                reader.ReleaseBuffer(frames)?;
            }
            // A silent app may send nothing at all.
            if starved == 4 {
                ring = [0.0; N];
            }
            let bands = analyse(&ring, rate);
            let loudest = bands.iter().copied().fold(0.0, f32::max);
            quiet = if loudest < 1e-6 { quiet + 1 } else { 0 };
            // Follow the song's own loudness so quiet tracks still move.
            peak = (peak * 0.99).max(loudest).max(0.0003);
            for (now, new) in shown.iter_mut().zip(bands) {
                let new = (new / peak).sqrt().min(1.0);
                *now = if new > *now { new } else { *now * 0.78 + new * 0.22 };
            }
            post(Event::Levels(shown));
        }
        client.Stop()
    }
}

/// Average magnitude in six bands spaced by ear, roughly 60 Hz to 9 kHz.
fn analyse(samples: &[f32; N], rate: f32) -> [f32; BANDS] {
    let mut re = [0f32; N];
    let mut im = [0f32; N];
    for (i, s) in samples.iter().enumerate() {
        let window = 0.5 - 0.5 * (2.0 * PI * i as f32 / N as f32).cos();
        re[(i as u32).reverse_bits() as usize >> (32 - N.ilog2())] = s * window;
    }
    let mut half = 1;
    while half < N {
        let (step_i, step_r) = (-PI / half as f32).sin_cos();
        for start in (0..N).step_by(half * 2) {
            let (mut wr, mut wi) = (1f32, 0f32);
            for a in start..start + half {
                let b = a + half;
                let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
                (wr, wi) = (wr * step_r - wi * step_i, wr * step_i + wi * step_r);
            }
        }
        half *= 2;
    }
    const EDGES: [f32; BANDS + 1] = [50.0, 130.0, 300.0, 700.0, 1600.0, 3800.0, 9000.0];
    std::array::from_fn(|band| {
        let bin = |hz: f32| (hz * N as f32 / rate).round() as usize;
        let low = bin(EDGES[band]).max(1);
        let high = bin(EDGES[band + 1]).clamp(low + 1, N / 2);
        let sum: f32 = (low..high).map(|i| re[i].hypot(im[i])).sum();
        // Highs carry less energy, so tilt them up.
        sum / (high - low) as f32 / N as f32 * (1.0 + band as f32 * 1.2)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32) -> [f32; N] {
        std::array::from_fn(|i| (2.0 * PI * hz * i as f32 / 48000.0).sin())
    }

    #[test]
    fn each_tone_lights_its_own_band() {
        for (band, hz) in [90.0, 210.0, 500.0, 1100.0, 2500.0, 6000.0].into_iter().enumerate() {
            let got = analyse(&tone(hz), 48000.0);
            let best = (0..BANDS).max_by(|a, b| got[*a].total_cmp(&got[*b])).unwrap();
            assert_eq!(best, band, "{hz} Hz gave {got:?}");
        }
    }

    #[test]
    fn silence_is_zero() {
        assert_eq!(analyse(&[0.0; N], 48000.0), [0.0; BANDS]);
    }
}
