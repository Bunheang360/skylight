//! What is on screen behind the island, for glass. It never leaves memory. The island itself must be left out of screenshots while
//! this runs, or it would see itself.

use super::{post, Event};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;

/// Every so many pixels become one. It is blurred anyway.
const LESS: usize = 4;
const LIVELY: Duration = Duration::from_millis(70);
const CALM: Duration = Duration::from_millis(350);
/// Without a change for this long it looks less often.
const STILL: Duration = Duration::from_secs(2);

/// Small opaque BGRA image.
#[derive(Clone, PartialEq)]
pub struct Shot {
    pub pixels: Vec<u8>,
    pub size: (u32, u32),
    /// Pixels on screen it stands for.
    pub real: (u32, u32),
}

#[derive(Clone)]
pub struct Behind(Arc<(Mutex<Option<RECT>>, Condvar)>);

impl Behind {
    pub fn start() -> Self {
        let me = Self(Arc::new((Mutex::new(None), Condvar::new())));
        let mine = me.clone();
        std::thread::spawn(move || mine.run());
        me
    }

    /// Area to look at in screen pixels, or None to stop.
    pub fn watch(&self, area: Option<RECT>) {
        let mut now = self.0 .0.lock().unwrap();
        if *now != area {
            *now = area;
            self.0 .1.notify_one();
        }
    }

    fn run(&self) {
        let (lock, wake) = &*self.0;
        let (mut last, mut changed) = (None, Instant::now());
        let mut area = None;
        loop {
            let mut want = lock.lock().unwrap();
            if *want == area {
                let pause = if changed.elapsed() < STILL { LIVELY } else { CALM };
                want = if want.is_none() { wake.wait(want).unwrap() } else { wake.wait_timeout(want, pause).unwrap().0 };
            }
            area = *want;
            drop(want);
            let shot = area.and_then(grab);
            if let Some(new) = shot.as_ref().filter(|_| shot != last) {
                changed = Instant::now();
                post(Event::Behind(Box::new(new.clone())));
            }
            last = shot;
        }
    }
}

/// Copies part of the screen.
fn grab(area: RECT) -> Option<Shot> {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w <= 0 || h <= 0 {
        return None;
    }
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let screen = GetDC(None);
        let copy = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(copy, bitmap.into());
        let mut done = BitBlt(copy, 0, 0, w, h, Some(screen), area.left, area.top, SRCCOPY).is_ok();
        SelectObject(copy, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Top row first.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        done &= GetDIBits(copy, bitmap, 0, h as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS) == h;
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(copy);
        ReleaseDC(None, screen);
        done.then(|| shrink(&pixels, w as usize, h as usize))
    }
}

/// Averages squares of pixels.
fn shrink(pixels: &[u8], w: usize, h: usize) -> Shot {
    let (sw, sh) = (w.div_ceil(LESS), h.div_ceil(LESS));
    let mut out = Vec::with_capacity(sw * sh * 4);
    for y in 0..sh {
        for x in 0..sw {
            let (mut sum, mut n) = ([0u32; 3], 0);
            for row in y * LESS..((y + 1) * LESS).min(h) {
                for at in x * LESS..((x + 1) * LESS).min(w) {
                    let p = (row * w + at) * 4;
                    (0..3).for_each(|c| sum[c] += pixels[p + c] as u32);
                    n += 1;
                }
            }
            out.extend(sum.map(|s| (s / n) as u8));
            out.push(255);
        }
    }
    Shot { pixels: out, size: (sw as u32, sh as u32), real: (w as u32, h as u32) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinking_averages_and_covers_the_edges() {
        // Left four columns black, the rest white: 6 x 5 pixels.
        let pixels: Vec<u8> = (0..30).flat_map(|i| if i % 6 < 4 { [0, 0, 0, 9] } else { [255, 255, 255, 9] }).collect();
        let s = shrink(&pixels, 6, 5);
        assert_eq!((s.size, s.real), ((2, 2), (6, 5)));
        assert_eq!(s.pixels, [[0, 0, 0, 255], [255, 255, 255, 255]].concat().repeat(2));
    }
}
