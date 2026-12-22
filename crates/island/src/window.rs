//! Two windows: a click-through one for pixels and an invisible one for input
//! that always matches the island, so nothing around it blocks the desktop.

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Canvas in DIPs. Large enough for the biggest view plus spring overshoot.
pub const CANVAS: (f32, f32) = (480.0, 260.0);
const TOP: f32 = 8.0;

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

            let scale = GetDpiForSystem() as f32 / 96.0;
            let (cw, ch) = ((CANVAS.0 * scale) as i32, (CANVAS.1 * scale) as i32);
            let x = (GetSystemMetrics(SM_CXSCREEN) - cw) / 2;
            let y = (TOP * scale) as i32;
            let common = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;

            let visual = CreateWindowExW(
                common | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT,
                w!("IsletVisual"), w!("Dynamic Islet"), WS_POPUP,
                x, y, cw, ch, None, None, Some(instance), None,
            )?;
            let input = CreateWindowExW(
                common, w!("IsletInput"), w!("Dynamic Islet Input"), WS_POPUP,
                x, y, 1, 1, None, None, Some(instance), None,
            )?;
            // Alpha 1 is invisible but still receives the mouse.
            SetLayeredWindowAttributes(input, COLORREF(0), 1, LWA_ALPHA)?;
            let _ = ShowWindow(visual, SW_SHOWNOACTIVATE);
            let _ = ShowWindow(input, SW_SHOWNOACTIVATE);
            Ok(Self { visual, input, scale })
        }
    }

    /// Fits the input window to an island of `size` DIPs.
    pub fn fit_input(&self, size: (f32, f32)) -> Result<()> {
        let (w, h) = ((size.0 * self.scale) as i32, (size.1 * self.scale) as i32);
        unsafe {
            let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
            let y = (TOP * self.scale) as i32;
            SetWindowPos(self.input, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE)
        }
    }
}

unsafe extern "system" fn pass_through(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}
