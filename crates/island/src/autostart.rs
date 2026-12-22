//! "Start with Windows" through the per-user Run key.

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::System::Registry::*;

const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("DynamicIslet");

pub fn enabled() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, NAME, RRF_RT_REG_SZ, None, None, None).is_ok() }
}

pub fn set(on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, NAME);
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let value = HSTRING::from(format!("\"{}\"", exe.display()));
        let bytes = (value.len() as u32 + 1) * 2;
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER, KEY, NAME, REG_SZ.0, Some(value.as_ptr().cast()), bytes,
        );
    }
}
