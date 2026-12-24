//! Pictures of the windows below the island, each taken by itself. So the
//! island is never in them, and need not be hidden from screenshots.

use windows::core::{factory, w, Interface, Result, BOOL};
use windows::Foundation::Metadata::ApiInformation;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;

const KIND: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
/// Pictures grow in steps, not with every frame of an opening island.
const STEP: i32 = 512;
/// How often to look for the first picture of a window, a few ms apart.
const TRIES: u32 = 20;

/// Whether this Windows can do it without a coloured frame around the windows.
pub fn possible() -> bool {
    let quiet = ApiInformation::IsPropertyPresent(
        &"Windows.Graphics.Capture.GraphicsCaptureSession".into(), &"IsBorderRequired".into(),
    );
    quiet.unwrap_or(false) && GraphicsCaptureSession::IsSupported().unwrap_or(false)
}

pub struct Below {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    shared: IDirect3DDevice,
    /// Windows looked at, or None for one that cannot be.
    open: Vec<(Place, Option<Eye>)>,
    /// Area looked at last.
    area: RECT,
}

/// Where a window is, and how solid it is as a whole.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    window: HWND,
    at: RECT,
    solid: u8,
}

/// Looks at one window for as long as it is below the island.
struct Eye {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    /// Only this much from its top left corner is copied.
    size: SizeInt32,
    /// How often it may still wait for its first picture.
    tries: u32,
    /// Newest picture. Windows makes no others while this and the next wait.
    frame: Option<Direct3D11CaptureFrame>,
    /// Part of it that was read last.
    part: Option<(RECT, Vec<u8>)>,
}

impl Below {
    pub fn new() -> Result<Self> {
        let open = |kind| unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION,
                Some(&mut device), None, Some(&mut context),
            )?;
            Ok::<_, windows::core::Error>(device.zip(context))
        };
        // Some computers have no graphics card that can.
        let (device, context) = open(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| open(D3D_DRIVER_TYPE_WARP))?.ok_or(E_FAIL)?;
        let shared = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)? }.cast()?;
        Ok(Self { device, context, shared, open: vec![], area: RECT::default() })
    }

    /// Opaque BGRA pixels of an area of the screen, without the island. None if
    /// they are as before.
    pub fn look(&mut self, area: RECT) -> Result<Option<Vec<u8>>> {
        let now = windows(area);
        let same = area == self.area && !self.open.is_empty() && self.open.len() <= now.len()
            && self.open.iter().zip(&now).all(|(was, now)| was.0 == *now);
        let mut news = !same;
        for eye in self.open.iter_mut().filter_map(|o| o.1.as_mut()) {
            news |= eye.next();
        }
        if !news {
            return Ok(None);
        }
        self.area = area;
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        let mut all = vec![0; (w * h * 4) as usize];
        let mut old = std::mem::take(&mut self.open);
        for now in now {
            let place = now.at;
            let mut eye = match old.iter().position(|o| o.0.window == now.window) {
                Some(i) => old.swap_remove(i).1,
                None => Eye::open(&self.shared, now.window, reach(area, place)).ok(),
            };
            if let Some(eye) = &mut eye {
                eye.reach(&self.shared, reach(area, place))?;
                eye.next();
                let from = RECT {
                    left: (area.left - place.left).max(0),
                    top: (area.top - place.top).max(0),
                    right: area.right.min(place.right) - place.left,
                    bottom: area.bottom.min(place.bottom) - place.top,
                };
                if let Some((from, pixels)) = eye.read(&self.device, &self.context, from)? {
                    let at = (from.left + place.left - area.left, from.top + place.top - area.top);
                    let wide = (from.right - from.left) as usize;
                    under(&mut all, w as usize, pixels, wide, (at.0 as usize, at.1 as usize), now.solid);
                }
            }
            self.open.push((now, eye));
            // What is further down is covered.
            if all.iter().skip(3).step_by(4).all(|a| *a == 255) {
                break;
            }
        }
        Ok(Some(all))
    }
}

/// How far into a window the area goes, from its top left corner.
fn reach(area: RECT, place: RECT) -> SizeInt32 {
    let up = |v: i32| (v.max(1) + STEP - 1) / STEP * STEP;
    SizeInt32 {
        Width: up(area.right.min(place.right) - place.left),
        Height: up(area.bottom.min(place.bottom) - place.top),
    }
}

impl Eye {
    fn open(shared: &IDirect3DDevice, window: HWND, size: SizeInt32) -> Result<Self> {
        let item: GraphicsCaptureItem =
            unsafe { factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(window)? };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(shared, KIND, 2, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        let me = Self { pool, session, size, tries: TRIES, frame: None, part: None };
        me.session.SetIsBorderRequired(false)?;
        me.session.SetIsCursorCaptureEnabled(false)?;
        me.session.StartCapture()?;
        Ok(me)
    }

    /// Makes room for more of the window.
    fn reach(&mut self, shared: &IDirect3DDevice, to: SizeInt32) -> Result<()> {
        if to.Width > self.size.Width || to.Height > self.size.Height {
            self.size = SizeInt32 { Width: to.Width.max(self.size.Width), Height: to.Height.max(self.size.Height) };
            (self.frame, self.tries) = (None, TRIES);
            self.pool.Recreate(shared, KIND, 2, self.size)?;
        }
        Ok(())
    }

    /// Takes the newest picture. True if there was a new one.
    fn next(&mut self) -> bool {
        loop {
            let mut new = false;
            while let Ok(frame) = self.pool.TryGetNextFrame() {
                self.frame = Some(frame);
                self.part = None;
                new = true;
            }
            if self.frame.is_some() || self.tries == 0 {
                return new;
            }
            self.tries -= 1;
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    }

    /// Pixels of a part of the window, and which part it was.
    fn read(&mut self, device: &ID3D11Device, context: &ID3D11DeviceContext, want: RECT) -> Result<Option<(RECT, &[u8])>> {
        if let (Some(frame), false) = (&self.frame, self.part.as_ref().is_some_and(|p| p.0 == want)) {
            let real = frame.ContentSize()?;
            let part = RECT {
                right: want.right.min(real.Width).min(self.size.Width),
                bottom: want.bottom.min(real.Height).min(self.size.Height),
                ..want
            };
            // It may be shrinking right now.
            if part.right <= part.left || part.bottom <= part.top {
                return Ok(None);
            }
            let picture: ID3D11Texture2D = unsafe { frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()? };
            self.part = Some((part, copy(device, context, &picture, part)?));
        }
        Ok(self.part.as_ref().map(|(part, pixels)| (*part, pixels.as_slice())))
    }
}

impl Drop for Eye {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

/// Brings a part of a picture over from the graphics card.
fn copy(device: &ID3D11Device, context: &ID3D11DeviceContext, from: &ID3D11Texture2D, part: RECT) -> Result<Vec<u8>> {
    let (w, h) = ((part.right - part.left) as u32, (part.bottom - part.top) as u32);
    let what = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
    };
    let area = D3D11_BOX {
        left: part.left as u32, top: part.top as u32, front: 0,
        right: part.right as u32, bottom: part.bottom as u32, back: 1,
    };
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    unsafe {
        let mut near = None;
        device.CreateTexture2D(&what, None, Some(&mut near))?;
        let near = near.ok_or(E_FAIL)?;
        context.CopySubresourceRegion(&near, 0, 0, 0, 0, from, 0, Some(&area));
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&near, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        for y in 0..h as usize {
            let row = (map.pData as *const u8).add(y * map.RowPitch as usize);
            pixels.extend_from_slice(std::slice::from_raw_parts(row, w as usize * 4));
        }
        context.Unmap(&near, 0);
    }
    Ok(pixels)
}

/// Puts a picture below what is there already. Both are premultiplied.
fn under(all: &mut [u8], w: usize, part: &[u8], pw: usize, (x, y): (usize, usize), solid: u8) {
    for (n, row) in part.chunks_exact(pw * 4).enumerate() {
        let from = ((y + n) * w + x) * 4;
        let Some(to) = all.get_mut(from..from + pw * 4) else { return };
        for (to, from) in to.as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<4>().0) {
            let room = (255 - to[3] as u32) * solid as u32;
            if room > 0 {
                (0..4).for_each(|c| to[c] = (to[c] as u32 + from[c] as u32 * room / (255 * 255)).min(255) as u8);
            }
        }
    }
}

/// Windows below the island that reach into the area. The top one is first, and
/// the desktop last.
fn windows(area: RECT) -> Vec<Place> {
    unsafe extern "system" fn each(window: HWND, all: LPARAM) -> BOOL {
        unsafe { (*(all.0 as *mut Vec<HWND>)).push(window) };
        TRUE
    }
    let mut all = Vec::<HWND>::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
        let island = FindWindowW(w!("SkylightVisual"), None).unwrap_or_default();
        let input = FindWindowW(w!("SkylightInput"), None).unwrap_or_default();
        let from = all.iter().position(|w| *w == island).map_or(0, |i| i + 1);
        all.drain(..from);
        all.into_iter().filter(|w| *w != input).filter_map(|w| place(w, area)).collect()
    }
}

/// Says where a window is, if it can be seen in the area.
unsafe fn place(window: HWND, area: RECT) -> Option<Place> {
    unsafe {
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
            return None;
        }
        let (mut cloaked, mut at, mut hidden) = (0u32, RECT::default(), 0);
        DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut at as *mut _ as _, size_of::<RECT>() as u32).ok()?;
        let apart = at.left >= area.right || at.right <= area.left || at.top >= area.bottom || at.bottom <= area.top;
        if apart || at.left >= at.right || at.top >= at.bottom {
            return None;
        }
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, size_of::<u32>() as u32);
        // Some windows do not want to be in pictures either.
        let _ = GetWindowDisplayAffinity(window, &mut hidden);
        // Pictures leave out that a window is see-through as a whole.
        let (mut solid, mut how) = (255, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
        let _ = GetLayeredWindowAttributes(window, None, Some(&mut solid), Some(&mut how));
        if !how.contains(LWA_ALPHA) {
            solid = 255;
        }
        (cloaked == 0 && solid > 0 && hidden != WDA_EXCLUDEFROMCAPTURE.0).then_some(Place { window, at, solid })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_further_down_shows_only_through_gaps() {
        // Three pixels: covered, half covered and free.
        let mut all = [[9, 9, 9, 255], [100, 0, 0, 128], [0; 4]].concat();
        under(&mut all, 3, &[200, 200, 200, 255].repeat(3), 3, (0, 0), 255);
        assert_eq!(all, [[9, 9, 9, 255], [199, 99, 99, 255], [200, 200, 200, 255]].concat());
        // A smaller one, in the second row of two.
        let mut all = vec![0; 2 * 2 * 4];
        under(&mut all, 2, &[1, 2, 3, 255], 1, (1, 1), 255);
        assert_eq!(all, [[0; 4], [0; 4], [0; 4], [1, 2, 3, 255]].concat());
        // A window that is see-through as a whole.
        let mut all = vec![0; 4];
        under(&mut all, 1, &[0, 0, 200, 255], 1, (0, 0), 51);
        assert_eq!(all, [0, 0, 40, 51]);
    }

    #[test]
    fn pictures_grow_in_steps() {
        let area = RECT { left: 100, top: 0, right: 900, bottom: 80 };
        let size = |place| { let s = reach(area, place); (s.Width, s.Height) };
        assert_eq!(size(RECT { left: 0, top: 0, right: 2560, bottom: 1600 }), (1024, 512));
        assert_eq!(size(RECT { left: 50, top: 60, right: 200, bottom: 90 }), (512, 512));
    }

    /// Needs a desktop, so only by hand.
    #[test]
    #[ignore]
    fn the_desktop_can_be_seen() {
        assert!(possible());
        let mut below = Below::new().unwrap();
        let area = RECT { left: 100, top: 0, right: 900, bottom: 80 };
        for area in [area, RECT { bottom: 700, ..area }] {
            let all = below.look(area).unwrap().unwrap();
            assert!(all.iter().skip(3).step_by(4).all(|a| *a == 255));
        }
    }
}
