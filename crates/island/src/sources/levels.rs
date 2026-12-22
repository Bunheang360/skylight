//! Live loudness per frequency band of whatever the PC is playing.
//! Nothing is recorded: samples are reduced to six numbers and dropped.

use super::{post, Event};
use std::f32::consts::PI;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use windows::core::Result;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

pub const BANDS: usize = 6;
const N: usize = 1024;
const FRAME: Duration = Duration::from_millis(33);

/// Switches capture on and off; off costs nothing.
#[derive(Clone, Default)]
pub struct Levels(Arc<(Mutex<bool>, Condvar)>);

impl Levels {
    pub fn start() -> Self {
        let me = Self::default();
        let shared = me.clone();
        std::thread::spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            loop {
                let (on, wake) = &*shared.0;
                drop(wake.wait_while(on.lock().unwrap(), |on| !*on).unwrap());
                if capture(&shared).is_err() {
                    // No output device, or it just went away.
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        });
        me
    }

    pub fn set(&self, on: bool) {
        *self.0 .0.lock().unwrap() = on;
        self.0 .1.notify_one();
    }

    fn on(&self) -> bool {
        *self.0 .0.lock().unwrap()
    }
}

/// Returns when switched off, or after a silence so a new default output is
/// picked up.
fn capture(shared: &Levels) -> Result<()> {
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
        let reader: IAudioCaptureClient = client.GetService()?;
        client.Start()?;

        let mut ring = [0f32; N];
        let mut shown = [0f32; BANDS];
        let mut peak = 0f32;
        let mut quiet = 0;
        while shared.on() && quiet < 90 {
            std::thread::sleep(FRAME);
            while reader.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                reader.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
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
