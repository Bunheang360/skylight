//! Two windows: a click-through one for pixels and an invisible one for input
//! that always matches the island, so nothing around it blocks the desktop.

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Canvas in DIPs. Large enough for the biggest view plus spring overshoot.
pub const CANVAS: (f32, f32) = (480.0, 320.0);
const TOP: f32 = 8.0;
/// Sent by the shell when a fullscreen app opens or closes.
pub const WM_SHELL: u32 = WM_USER + 1;

pub struct Windows {
    pub visual: HWND,
    pub input: HWND,
    pub scale: f32,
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

            // Join as an app bar that reserves no space, only to hear about
            // fullscreen apps without polling.
            SHAppBarMessage(ABM_NEW, &mut Self::bar(input));

            let me = Self { visual, input, scale: GetDpiForWindow(visual) as f32 / 96.0 };
            me.place()?;
            me.show(true);
            Ok(me)
        }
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
        let (w, h) = (self.px(CANVAS.0), self.px(CANVAS.1));
        unsafe {
            SetWindowPos(
                self.visual, Some(HWND_TOPMOST), self.origin(), self.px(TOP), w, h, SWP_NOACTIVATE,
            )
        }
    }

    /// Covers `width` x `height` DIPs starting at canvas x `left`.
    pub fn fit_input(&self, left: f32, width: f32, height: f32) -> Result<()> {
        unsafe {
            SetWindowPos(
                self.input, Some(HWND_TOPMOST),
                self.origin() + self.px(left), self.px(TOP), self.px(width), self.px(height),
                SWP_NOACTIVATE,
            )
        }
    }

    pub fn show(&self, show: bool) {
        for w in [self.visual, self.input] {
            let _ = unsafe { ShowWindow(w, if show { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
        }
    }

    /// While on, every click on the desktop arrives as `WM_INPUT`.
    pub fn watch_clicks(&self, on: bool) {
        let device = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if on { self.input } else { HWND::default() },
        };
        let _ = unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) };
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

/// True when a `WM_INPUT` message is a mouse button going down.
pub fn is_click(l: LPARAM) -> bool {
    let mut data = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    unsafe {
        let read = GetRawInputData(
            HRAWINPUT(l.0 as _), RID_INPUT, Some(&mut data as *mut _ as _), &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        );
        // Left, right or middle button down.
        read != u32::MAX && data.data.mouse.Anonymous.Anonymous.usButtonFlags & 0x15 != 0
    }
}

unsafe extern "system" fn pass_through(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}
