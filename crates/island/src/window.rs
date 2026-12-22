//! Two windows: a click-through one for pixels and an invisible one for input
//! that always matches the island, so nothing around it blocks the desktop.

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Canvas in DIPs. Large enough for the biggest view plus spring overshoot.
pub const CANVAS: (f32, f32) = (640.0, 400.0);
const TOP: f32 = 8.0;
/// Sent by the shell when a fullscreen app opens or closes.
pub const WM_SHELL: u32 = WM_USER + 1;

/// Tallest an island may get: down to the taskbar, with some air.
pub fn tallest(scale: f32) -> f32 {
    let mut area = RECT::default();
    let read = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    let bottom = if read.is_ok() && area.bottom > 0 { area.bottom as f32 / scale } else { 640.0 };
    (bottom - TOP - 24.0).max(CANVAS.1 - 40.0)
}

pub struct Windows {
    pub visual: HWND,
    pub input: HWND,
    pub scale: f32,
    /// Height of the canvas now, in DIPs. Grows only for a tall view.
    pub room: f32,
}

impl Windows {
    pub fn create(proc: WNDPROC) -> Result<Self> {
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let register = |name: PCWSTR, proc| {
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: proc,
                    hInstance: instance,
                    lpszClassName: name,
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    ..Default::default()
                })
            };
            register(w!("IsletVisual"), Some(pass_through));
            register(w!("IsletInput"), proc);

            let common = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
            let visual = CreateWindowExW(
                common | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT,
                w!("IsletVisual"), w!("Dynamic Islet"), WS_POPUP,
                0, 0, 1, 1, None, None, Some(instance), None,
            )?;
            let input = CreateWindowExW(
                common, w!("IsletInput"), w!("Dynamic Islet Input"), WS_POPUP,
                0, 0, 1, 1, None, None, Some(instance), None,
            )?;
            // Alpha 1 is invisible but still receives the mouse.
            SetLayeredWindowAttributes(input, COLORREF(0), 1, LWA_ALPHA)?;

            let me = Self { visual, input, scale: GetDpiForWindow(visual) as f32 / 96.0, room: CANVAS.1 };
            me.join();
            me.place()?;
            me.show(true);
            Ok(me)
        }
    }

    /// Joins as an app bar that reserves no space, only to hear about
    /// fullscreen apps without polling. Needed again if the shell restarts.
    pub fn join(&self) {
        unsafe { SHAppBarMessage(ABM_NEW, &mut Self::bar(self.input)) };
    }

    /// Current scale of the display the island is on.
    pub fn real_scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.visual) as f32 / 96.0 }
    }

    fn bar(input: HWND) -> APPBARDATA {
        APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: input,
            uCallbackMessage: WM_SHELL,
            ..Default::default()
        }
    }

    /// Puts the canvas at the top centre of the main display.
    pub fn place(&self) -> Result<()> {
        let (w, h) = (self.px(CANVAS.0), self.px(self.room));
        unsafe {
            SetWindowPos(
                self.visual, Some(HWND_TOPMOST), self.origin(), self.px(TOP), w, h, SWP_NOACTIVATE,
            )
        }
    }

    /// Covers `width` x `height` DIPs starting at canvas x `left`.
    pub fn fit_input(&self, left: f32, width: f32, height: f32) -> Result<()> {
        // A hidden island leaves a thin strip on the screen edge to find it by.
        let (top, height) =
            if height > 0.0 { (self.px(TOP), self.px(height)) } else { (0, 2) };
        unsafe {
            SetWindowPos(
                self.input, Some(HWND_TOPMOST),
                self.origin() + self.px(left), top, self.px(width), height,
                SWP_NOACTIVATE,
            )
        }
    }

    /// Leaves the island out of screenshots and screen sharing.
    pub fn private(&self, on: bool) {
        let what = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        let _ = unsafe { SetWindowDisplayAffinity(self.visual, what) };
    }

    pub fn show(&self, show: bool) {
        for w in [self.visual, self.input] {
            let _ = unsafe { ShowWindow(w, if show { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
        }
    }

    fn origin(&self) -> i32 {
        (unsafe { GetSystemMetrics(SM_CXSCREEN) } - self.px(CANVAS.0)) / 2
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }
}

impl Drop for Windows {
    fn drop(&mut self) {
        unsafe { SHAppBarMessage(ABM_REMOVE, &mut Self::bar(self.input)) };
    }
}

unsafe extern "system" fn pass_through(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}
