//! The settings window on Windows, with a dark title bar.

use crate::i18n::tr;
use crate::ui::Ui;
use windows::core::{w, HSTRING, Interface, Result, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::ContainerVisual;

/// What Windows calls with messages for the window.
pub type Proc = WNDPROC;

pub struct Frame {
    window: HWND,
    _target: DesktopWindowTarget,
}

impl Frame {
    pub fn open(ui: &Ui, proc: Proc, size: (f32, f32), root: &ContainerVisual) -> Result<Self> {
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: proc,
                hInstance: instance,
                lpszClassName: w!("SkylightSettings"),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hIcon: LoadIconW(Some(instance), windows::core::PCWSTR(1 as _)).unwrap_or_default(),
                ..Default::default()
            });
            let kind = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            let px = |v: f32| (v * ui.scale).round() as i32;
            let mut r = RECT { left: 0, top: 0, right: px(size.0), bottom: px(size.1) };
            AdjustWindowRectEx(&mut r, kind, false, WS_EX_NOREDIRECTIONBITMAP)?;
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let title = HSTRING::from(tr("Skylight settings"));
            let window = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP, w!("SkylightSettings"), &title, kind,
                // Lower than the middle, so the island stays in view.
                (sw - w) / 2, ((sh - h) * 2 / 3).max(0), w, h, None, None, Some(instance), None,
            )?;
            let dark = BOOL(1);
            let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&dark as *const BOOL).cast(), 4);
            let bar = COLORREF(0x1c1a1a);
            let _ = DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR, (&bar as *const COLORREF).cast(), 4);
            let target = ui.c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(window, false)?;
            target.SetRoot(root)?;
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
            Ok(Self { window, _target: target })
        }
    }

    pub fn front(&self) {
        unsafe {
            let _ = ShowWindow(self.window, SW_RESTORE);
            let _ = SetForegroundWindow(self.window);
        }
    }

    /// Changes the title bar after a language switch.
    pub fn set_title(&self, title: &str) {
        unsafe {
            let _ = SetWindowTextW(self.window, &HSTRING::from(title));
        }
    }

    /// Whether Ctrl, Alt, Shift and Win are held.
    pub fn held(&self) -> [bool; 4] {
        [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN].map(|k| unsafe { GetKeyState(k.0 as i32) } < 0)
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.window) };
    }
}
