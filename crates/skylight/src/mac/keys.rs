//! Keyboard shortcuts that work in every app, through Carbon, which needs no
//! permission.

use skylight_mac::host;
use std::cell::RefCell;
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::WM_HOTKEY;

const COMMAND: u32 = 0x100;
const SHIFT: u32 = 0x200;
const OPTION: u32 = 0x800;
const CONTROL: u32 = 0x1000;

/// Reads "Ctrl+Alt+I" into modifiers and a key. Needs at least one of Ctrl,
/// Alt (Option) or Win (Command).
fn parse(text: &str) -> Option<(u32, u32)> {
    /// Key codes of A to Z, then 0 to 9.
    const LETTERS: [u32; 26] =
        [0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6];
    const DIGITS: [u32; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    const F_KEYS: [u32; 20] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90];
    let (mut mods, mut key) = (0, None);
    for part in text.split('+').map(|p| p.trim().to_uppercase()) {
        match part.as_str() {
            "CTRL" => mods |= CONTROL,
            "ALT" | "OPTION" => mods |= OPTION,
            "WIN" | "CMD" => mods |= COMMAND,
            "SHIFT" => mods |= SHIFT,
            "SPACE" => key = Some(49),
            p if p.len() == 1 && p.as_bytes()[0].is_ascii_uppercase() => {
                key = Some(LETTERS[(p.as_bytes()[0] - b'A') as usize]);
            }
            p if p.len() == 1 && p.as_bytes()[0].is_ascii_digit() => {
                key = Some(DIGITS[(p.as_bytes()[0] - b'0') as usize]);
            }
            p => {
                let n: usize = p.strip_prefix('F')?.parse().ok()?;
                key = Some(*F_KEYS.get(n.checked_sub(1)?)?);
            }
        }
    }
    let strong = mods & (CONTROL | OPTION | COMMAND) != 0;
    key.filter(|_| strong).map(|k| (mods, k))
}

#[repr(C)]
#[derive(Clone, Copy)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

type Handler = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void, handler: Handler, count: usize, types: *const EventType, data: *mut c_void,
        out: *mut *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        key: u32, mods: u32, id: HotKeyId, target: *mut c_void, options: u32, out: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    fn GetEventParameter(
        event: *mut c_void, name: u32, kind: u32, actual_kind: *mut u32, size: usize, actual: *mut usize,
        out: *mut c_void,
    ) -> i32;
}

const fn four(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

thread_local! {
    /// The window to tell, and what is registered.
    static HELD: RefCell<(usize, Vec<(u32, usize)>)> = const { RefCell::new((0, Vec::new())) };
}

unsafe extern "C" fn pressed(_: *mut c_void, event: *mut c_void, _: *mut c_void) -> i32 {
    let mut key = HotKeyId { signature: 0, id: 0 };
    let read = unsafe {
        GetEventParameter(
            event, four(b"----"), four(b"hkid"), std::ptr::null_mut(), size_of::<HotKeyId>(),
            std::ptr::null_mut(), (&raw mut key).cast(),
        )
    };
    if read == 0 {
        let window = HELD.with_borrow(|h| h.0);
        host::post(HWND(window as _), WM_HOTKEY, WPARAM(key.id as usize), LPARAM(0));
    }
    0
}

fn listen() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // A hot key was pressed.
        let kind = EventType { class: four(b"keyb"), kind: 5 };
        unsafe {
            InstallEventHandler(
                GetApplicationEventTarget(), pressed, 1, &kind, std::ptr::null_mut(), std::ptr::null_mut(),
            );
        }
    });
}

/// Registers `keys` as hotkeys 1, 2, 3… and returns those that failed, which
/// usually means another app has them.
pub fn set(window: HWND, keys: &[String]) -> Vec<String> {
    listen();
    let mut taken = vec![];
    HELD.with_borrow_mut(|h| h.0 = window.0 as usize);
    for (i, text) in keys.iter().enumerate().filter(|(_, t)| !t.is_empty()) {
        let id = i as u32 + 1;
        let mut made = std::ptr::null_mut();
        let done = parse(text).is_some_and(|(mods, key)| unsafe {
            let name = HotKeyId { signature: four(b"sky!"), id };
            RegisterEventHotKey(key, mods, name, GetApplicationEventTarget(), 0, &mut made) == 0
        });
        if done {
            HELD.with_borrow_mut(|h| h.1.push((id, made as usize)));
        } else {
            taken.push(text.clone());
        }
    }
    taken
}

pub fn clear(_: HWND, count: usize) {
    HELD.with_borrow_mut(|h| {
        h.1.retain(|(id, key)| {
            let gone = *id as usize <= count;
            if gone {
                unsafe { UnregisterEventHotKey(*key as *mut c_void) };
            }
            !gone
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_parse() {
        assert_eq!(parse("Ctrl+Alt+I"), Some((CONTROL | OPTION, 34)));
        assert_eq!(parse("win + shift + f5"), Some((COMMAND | SHIFT, 96)));
        assert_eq!(parse("Cmd+0"), Some((COMMAND, 29)));
        for bad in ["I", "Shift+I", "Ctrl+", "Ctrl+Alt+Nope", "Ctrl+F21", "Ctrl+F0", ""] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
