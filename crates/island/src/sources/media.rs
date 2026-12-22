//! Now playing, from the system's media sessions.

use super::{post, Event};
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};
use windows::core::{Interface, Result};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::IRandomAccessStreamReference;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream;

type Manager = GlobalSystemMediaTransportControlsSessionManager;
type Session = GlobalSystemMediaTransportControlsSession;
const PLAYING: GlobalSystemMediaTransportControlsSessionPlaybackStatus =
    GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;

#[derive(Clone)]
pub struct Art {
    /// Square, premultiplied BGRA.
    pub pixels: Vec<u8>,
    pub side: u32,
    pub accent: (f32, f32, f32),
}

#[derive(Clone)]
pub struct Track {
    pub title: String,
    pub artist: String,
    /// Player that owns the session.
    pub app: String,
    pub playing: bool,
    pub seekable: bool,
    /// Seconds; zero when the player does not say.
    pub length: f64,
    position: f64,
    at: Instant,
    pub art: Option<std::sync::Arc<Art>>,
}

impl Track {
    pub fn position(&self) -> f64 {
        let run = if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        let now = self.position + run;
        if self.length > 0.0 { now.min(self.length) } else { now }
    }

    /// Assume a seek worked until the player reports back.
    pub fn moved_to(&mut self, seconds: f64) {
        self.position = seconds;
        self.at = Instant::now();
    }

    pub fn same_song(&self, other: &Track) -> bool {
        self.title == other.title && self.artist == other.artist
    }
}

pub enum Command {
    Toggle,
    Next,
    Previous,
    Seek(f64),
    /// Something changed. True when it may be the song itself.
    Refresh(bool),
    Switch,
}

/// `side` is the artwork size to decode, in pixels.
pub fn start(side: u32) -> Sender<Command> {
    let (send, receive) = channel();
    let me = send.clone();
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let Ok(manager) = Manager::RequestAsync().and_then(|m| m.join()) else { return };
        let tell = me.clone();
        let _ = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = tell.send(Command::Switch);
            Ok(())
        }));
        let mut session = attach(&manager, &me);
        let mut art = None;
        let mut fresh = true;
        loop {
            let track = session.as_ref().and_then(|s| read(s, side, fresh, &mut art).ok());
            post(Event::Media(track.map(Box::new)));
            fresh = false;
            // Players fire several events per change, so gather them.
            let Ok(mut next) = receive.recv() else { return };
            loop {
                match next {
                    Command::Switch => {
                        session = attach(&manager, &me);
                        fresh = true;
                    }
                    Command::Refresh(song) => fresh |= song,
                    command => {
                        let _ = session.as_ref().map(|s| control(s, command));
                    }
                }
                match receive.recv_timeout(Duration::from_millis(60)) {
                    Ok(more) => next = more,
                    Err(_) => break,
                }
            }
        }
    });
    send
}

fn attach(manager: &Manager, tell: &Sender<Command>) -> Option<Session> {
    let s = manager.GetCurrentSession().ok()?;
    let (a, b, c) = (tell.clone(), tell.clone(), tell.clone());
    let _ = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = a.send(Command::Refresh(true));
        Ok(())
    }));
    let _ = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
        let _ = b.send(Command::Refresh(false));
        Ok(())
    }));
    let _ = s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = c.send(Command::Refresh(false));
        Ok(())
    }));
    Some(s)
}

fn control(s: &Session, command: Command) -> Result<()> {
    match command {
        Command::Toggle => s.TryTogglePlayPauseAsync()?.join()?,
        Command::Next => s.TrySkipNextAsync()?.join()?,
        Command::Previous => s.TrySkipPreviousAsync()?.join()?,
        Command::Seek(to) => s.TryChangePlaybackPositionAsync((to * 1e7) as i64)?.join()?,
        _ => true,
    };
    Ok(())
}

fn read(
    s: &Session,
    side: u32,
    fresh: bool,
    art: &mut Option<std::sync::Arc<Art>>,
) -> Result<Track> {
    let song = s.TryGetMediaPropertiesAsync()?.join()?;
    let info = s.GetPlaybackInfo()?;
    let time = s.GetTimelineProperties()?;
    if fresh {
        *art = song.Thumbnail().and_then(|t| decode(&t, side)).ok().map(Into::into);
    }
    let playing = info.PlaybackStatus()? == PLAYING;
    let mut position = time.Position()?.duration as f64 / 1e7;
    if playing {
        // The report may be old; players only refresh it now and then.
        let now = unsafe { GetSystemTimeAsFileTime() };
        let now = ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64;
        let age = (now - time.LastUpdatedTime()?.universal_time) as f64 / 1e7;
        if (0.0..36000.0).contains(&age) {
            position += age;
        }
    }
    Ok(Track {
        title: song.Title()?.to_string_lossy(),
        artist: song.Artist()?.to_string_lossy(),
        app: s.SourceAppUserModelId()?.to_string_lossy(),
        playing,
        seekable: info.Controls()?.IsPlaybackPositionEnabled().unwrap_or(false),
        length: (time.EndTime()?.duration - time.StartTime()?.duration) as f64 / 1e7,
        position,
        at: Instant::now(),
        art: art.clone(),
    })
}

/// Decodes at display size, cropped to a centred square.
pub fn decode(from: &IRandomAccessStreamReference, side: u32) -> Result<Art> {
    let stream = from.OpenReadAsync()?.join()?;
    unsafe {
        let stream: IStream = CreateStreamOverRandomAccessStream(&stream)?;
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let frame = wic
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            .GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let short = w.min(h).max(1);
        let fit = |v: u32| ((v as u64 * side as u64).div_ceil(short as u64) as u32).max(side);
        let (w, h) = (fit(w), fit(h));
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, w, h, WICBitmapInterpolationModeFant)?;
        let bgra = wic.CreateFormatConverter()?;
        bgra.Initialize(
            &scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut pixels = vec![0; (side * side * 4) as usize];
        let area = WICRect {
            X: ((w - side) / 2) as i32,
            Y: ((h - side) / 2) as i32,
            Width: side as i32,
            Height: side as i32,
        };
        bgra.cast::<IWICBitmapSource>()?.CopyPixels(&area, side * 4, &mut pixels)?;
        let accent = accent(&pixels);
        Ok(Art { pixels, side, accent })
    }
}

/// Dominant vivid colour, lifted so it reads on black.
fn accent(bgra: &[u8]) -> (f32, f32, f32) {
    // Vote by hue so two strong colours do not average into mud.
    let mut bins = [[0f32; 4]; 12];
    for p in bgra.as_chunks::<4>().0 {
        let (b, g, r) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let spread = max - min;
        if spread < 0.08 {
            continue;
        }
        let hue = if max == r {
            ((g - b) / spread).rem_euclid(6.0)
        } else if max == g {
            (b - r) / spread + 2.0
        } else {
            (r - g) / spread + 4.0
        };
        let weight = spread * spread;
        let bin = &mut bins[(hue * 2.0) as usize % 12];
        for (sum, v) in bin.iter_mut().zip([r, g, b, 1.0]) {
            *sum += v * weight;
        }
    }
    let best = bins.iter().max_by(|a, b| a[3].total_cmp(&b[3])).unwrap();
    // Too little colour to call it one.
    if best[3] < bgra.len() as f32 / 4.0 * 0.004 {
        return (1.0, 1.0, 1.0);
    }
    let (r, g, b) = (best[0] / best[3], best[1] / best[3], best[2] / best[3]);
    let lift = 0.95 / r.max(g).max(b);
    let soft = |v: f32| (v * lift) * 0.85 + 0.15 * 0.95;
    (soft(r), soft(g), soft(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(colors: &[([u8; 3], usize)]) -> Vec<u8> {
        colors.iter().flat_map(|(c, n)| [c[2], c[1], c[0], 255].repeat(*n)).collect()
    }

    #[test]
    fn accent_of_grey_is_white() {
        assert_eq!(accent(&fill(&[([90, 90, 90], 100)])), (1.0, 1.0, 1.0));
    }

    #[test]
    fn accent_picks_the_larger_colour_and_brightens_it() {
        let (r, g, b) = accent(&fill(&[([90, 10, 10], 70), ([10, 10, 90], 30), ([0, 0, 0], 100)]));
        assert!(r > 0.9 && g < 0.4 && b < 0.4, "{r} {g} {b}");
    }

    #[test]
    fn position_runs_only_while_playing_and_stops_at_the_end() {
        let mut t = Track {
            title: "a".into(), artist: "b".into(), app: "c".into(), playing: false,
            seekable: true, length: 100.0, position: 40.0,
            at: Instant::now() - Duration::from_secs(10), art: None,
        };
        assert_eq!(t.position(), 40.0);
        t.playing = true;
        assert!((t.position() - 50.0).abs() < 0.5);
        t.position = 99.0;
        assert_eq!(t.position(), 100.0);
    }
}
