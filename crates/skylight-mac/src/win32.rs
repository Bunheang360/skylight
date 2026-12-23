//! The window, message and timer calls of the island's app loop.

use crate::host;
use std::ffi::c_void;

#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HWND(pub *mut c_void);

impl Default for HWND {
    fn default() -> Self {
        Self(std::ptr::null_mut())
    }
}

#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

/// Screen coordinates are points from the top left of the main screen.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Default)]
#[repr(transparent)]
pub struct WPARAM(pub usize);
#[derive(Clone, Copy, Default)]
#[repr(transparent)]
pub struct LPARAM(pub isize);
#[derive(Clone, Copy, Default)]
#[repr(transparent)]
pub struct LRESULT(pub isize);

pub mod messaging {
    use super::*;
    use crate::types::{Error, Result, BOOL, PCWSTR};

    pub const WM_KILLFOCUS: u32 = 0x0008;
    pub const WM_ACTIVATE: u32 = 0x0006;
    pub const WM_CLOSE: u32 = 0x0010;
    pub const WM_ENDSESSION: u32 = 0x0016;
    pub const WM_MOUSEACTIVATE: u32 = 0x0021;
    pub const WM_DISPLAYCHANGE: u32 = 0x007E;
    pub const WM_KEYDOWN: u32 = 0x0100;
    pub const WM_CHAR: u32 = 0x0102;
    pub const WM_SYSKEYDOWN: u32 = 0x0104;
    pub const WM_TIMER: u32 = 0x0113;
    pub const WM_MOUSEMOVE: u32 = 0x0200;
    pub const WM_LBUTTONDOWN: u32 = 0x0201;
    pub const WM_LBUTTONUP: u32 = 0x0202;
    pub const WM_RBUTTONUP: u32 = 0x0205;
    pub const WM_MOUSEWHEEL: u32 = 0x020A;
    pub const WM_MOUSEHWHEEL: u32 = 0x020E;
    pub const WM_POWERBROADCAST: u32 = 0x0218;
    pub const WM_MOUSELEAVE: u32 = 0x02A3;
    pub const WM_DPICHANGED: u32 = 0x02E0;
    pub const WM_HOTKEY: u32 = 0x0312;
    pub const WM_USER: u32 = 0x0400;
    pub const WM_APP: u32 = 0x8000;
    pub const MA_NOACTIVATE: i32 = 3;
    pub const PBT_APMPOWERSTATUSCHANGE: u32 = 10;
    pub const PBT_POWERSETTINGCHANGE: u32 = 0x8013;
    pub const SW_SHOWNORMAL: i32 = 1;
    pub const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;

    pub struct SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(pub u32);

    pub type WNDPROC = Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>;

    #[derive(Default)]
    pub struct MSG(());

    /// Runs the application until `PostQuitMessage`. Messages go straight to
    /// their windows, so this never returns one.
    pub unsafe fn GetMessageW(_: &mut MSG, _: Option<HWND>, _: u32, _: u32) -> BOOL {
        host::run();
        BOOL(0)
    }
    pub unsafe fn TranslateMessage(_: &MSG) -> BOOL {
        BOOL(0)
    }
    pub unsafe fn DispatchMessageW(_: &MSG) -> LRESULT {
        LRESULT(0)
    }
    pub unsafe fn PostQuitMessage(_: i32) {
        host::quit();
    }
    pub unsafe fn PostMessageW(window: Option<HWND>, m: u32, w: WPARAM, l: LPARAM) -> Result<()> {
        host::post(window.unwrap_or_default(), m, w, l);
        Ok(())
    }
    pub unsafe fn DefWindowProcW(_: HWND, _: u32, _: WPARAM, _: LPARAM) -> LRESULT {
        LRESULT(0)
    }
    /// Messages of the Windows shell never arrive here.
    pub unsafe fn RegisterWindowMessageW(_: PCWSTR) -> u32 {
        0xC000
    }

    pub unsafe fn SetTimer(window: Option<HWND>, id: usize, ms: u32, _: Option<()>) -> usize {
        host::set_timer(window.unwrap_or_default(), id, ms);
        id
    }
    pub unsafe fn KillTimer(window: Option<HWND>, id: usize) -> Result<()> {
        host::kill_timer(window.unwrap_or_default(), id);
        Ok(())
    }

    pub unsafe fn GetCursorPos(to: &mut POINT) -> Result<()> {
        *to = host::pointer();
        Ok(())
    }
    pub unsafe fn GetWindowRect(window: HWND, to: &mut RECT) -> Result<()> {
        *to = host::frame(window).ok_or_else(|| Error::new("no such window"))?;
        Ok(())
    }
    pub unsafe fn GetForegroundWindow() -> HWND {
        host::key_window()
    }
    pub unsafe fn SetForegroundWindow(window: HWND) -> BOOL {
        host::focus(window);
        BOOL(1)
    }

    pub unsafe fn SystemParametersInfoW(
        what: u32, _: u32, to: Option<*mut c_void>, _: SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    ) -> Result<()> {
        match to {
            Some(to) if what == SPI_GETCLIENTAREAANIMATION => {
                unsafe { *(to as *mut BOOL) = BOOL::from(!host::reduce_motion()) };
                Ok(())
            }
            _ => Err(Error::new("not supported")),
        }
    }
}

pub mod input {
    use super::*;
    use crate::types::Result;

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct VIRTUAL_KEY(pub u16);

    pub const VK_LBUTTON: VIRTUAL_KEY = VIRTUAL_KEY(1);
    pub const VK_BACK: VIRTUAL_KEY = VIRTUAL_KEY(8);
    pub const VK_SHIFT: VIRTUAL_KEY = VIRTUAL_KEY(0x10);
    pub const VK_CONTROL: VIRTUAL_KEY = VIRTUAL_KEY(0x11);
    pub const VK_MENU: VIRTUAL_KEY = VIRTUAL_KEY(0x12);
    pub const VK_ESCAPE: VIRTUAL_KEY = VIRTUAL_KEY(0x1B);
    pub const VK_SPACE: VIRTUAL_KEY = VIRTUAL_KEY(0x20);
    pub const VK_DELETE: VIRTUAL_KEY = VIRTUAL_KEY(0x2E);
    pub const VK_LWIN: VIRTUAL_KEY = VIRTUAL_KEY(0x5B);
    pub const VK_F1: VIRTUAL_KEY = VIRTUAL_KEY(0x70);

    pub const TME_LEAVE: u32 = 2;

    pub struct TRACKMOUSEEVENT {
        pub cbSize: u32,
        pub dwFlags: u32,
        pub hwndTrack: HWND,
        pub dwHoverTime: u32,
    }

    /// Asks for one `WM_MOUSELEAVE` when the pointer has left the window.
    pub unsafe fn TrackMouseEvent(what: &mut TRACKMOUSEEVENT) -> Result<()> {
        host::track_leave(what.hwndTrack);
        Ok(())
    }
    /// A drag keeps reaching the window it began in without being asked.
    pub unsafe fn SetCapture(_: HWND) -> HWND {
        HWND::default()
    }
    pub unsafe fn ReleaseCapture() -> Result<()> {
        Ok(())
    }
    pub unsafe fn SetFocus(window: Option<HWND>) -> Result<HWND> {
        host::focus(window.unwrap_or_default());
        Ok(HWND::default())
    }
    /// Negative while the key is held.
    pub unsafe fn GetKeyState(key: i32) -> i16 {
        if host::held(key as u16) { i16::MIN } else { 0 }
    }
    pub unsafe fn GetAsyncKeyState(key: i32) -> i16 {
        unsafe { GetKeyState(key) }
    }
}

pub mod shell {
    pub const ABN_FULLSCREENAPP: u32 = 2;
}

pub mod registry {
    use crate::types::PCWSTR;

    #[derive(Clone, Copy)]
    pub struct HKEY(pub isize);
    pub const HKEY_CURRENT_USER: HKEY = HKEY(1);
    pub const RRF_RT_REG_DWORD: u32 = 0x10;

    pub struct WIN32_ERROR(pub u32);
    impl WIN32_ERROR {
        pub fn is_err(&self) -> bool {
            self.0 != 0
        }
    }

    /// The island reads one value: which way the touchpad scrolls. Zero means
    /// content moves with the fingers, which the Mac calls natural.
    pub unsafe fn RegGetValueW(
        _: HKEY, _: PCWSTR, value: PCWSTR, _: u32, _: Option<*mut u32>,
        to: Option<*mut core::ffi::c_void>, _: Option<*mut u32>,
    ) -> WIN32_ERROR {
        match to {
            Some(to) if unsafe { value.text() } == "ScrollDirection" => {
                unsafe { *(to as *mut u32) = !crate::host::natural_scrolling() as u32 };
                WIN32_ERROR(0)
            }
            _ => WIN32_ERROR(2),
        }
    }
}

pub mod winrt {
    use crate::types::Result;

    pub struct DISPATCHERQUEUE_THREAD_TYPE(pub i32);
    pub struct DISPATCHERQUEUE_THREAD_APARTMENTTYPE(pub i32);
    pub const DQTYPE_THREAD_CURRENT: DISPATCHERQUEUE_THREAD_TYPE = DISPATCHERQUEUE_THREAD_TYPE(2);
    pub const DQTAT_COM_STA: DISPATCHERQUEUE_THREAD_APARTMENTTYPE = DISPATCHERQUEUE_THREAD_APARTMENTTYPE(2);

    pub struct DispatcherQueueOptions {
        pub dwSize: u32,
        pub threadType: DISPATCHERQUEUE_THREAD_TYPE,
        pub apartmentType: DISPATCHERQUEUE_THREAD_APARTMENTTYPE,
    }

    /// The main run loop does this work on a Mac.
    pub unsafe fn CreateDispatcherQueueController(
        _: DispatcherQueueOptions,
    ) -> Result<super::DispatcherQueueController> {
        Ok(super::DispatcherQueueController)
    }
}

pub struct DispatcherQueueController;
