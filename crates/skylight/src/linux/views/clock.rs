//! Local time as the desktop is set to show it.

use std::ffi::CString;
use std::sync::OnceLock;

fn twelve_hours() -> bool {
    static TWELVE: OnceLock<bool> = OnceLock::new();
    *TWELVE.get_or_init(|| {
        if crate::kde::session() {
            return crate::kde::twelve_hours();
        }
        let asked = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "clock-format"])
            .output();
        asked.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("12h"))
    })
}

fn format(at: i64, shape: &str) -> String {
    let Ok(shape) = CString::new(shape) else { return String::new() };
    let (time, mut local) = (at as libc::time_t, unsafe { std::mem::zeroed::<libc::tm>() });
    let mut text = [0u8; 40];
    unsafe {
        if libc::localtime_r(&time, &mut local).is_null() {
            return String::new();
        }
        let len = libc::strftime(text.as_mut_ptr().cast(), text.len(), shape.as_ptr(), &local);
        String::from_utf8_lossy(&text[..len]).trim().into()
    }
}

fn local_parts(at: i64) -> (i32, i32, i32) {
    let (time, mut local) = (at as libc::time_t, unsafe { std::mem::zeroed::<libc::tm>() });
    unsafe {
        if libc::localtime_r(&time, &mut local).is_null() {
            return (0, 0, 0);
        }
    }
    (local.tm_mon + 1, local.tm_mday, local.tm_wday)
}

fn weekday_zh(at: i64) -> &'static str {
    ["周日", "周一", "周二", "周三", "周四", "周五", "周六"]
        .get(local_parts(at).2 as usize).copied().unwrap_or("")
}

/// The local date, to tell one day from the next.
pub(super) fn day(at: i64) -> String {
    format(at, "%Y-%m-%d")
}

/// The weekday and the day of the month.
pub(super) fn date(at: i64) -> String {
    if crate::i18n::chinese() {
        return format!("{} {}日", weekday_zh(at), local_parts(at).1);
    }
    format(at, "%a %-d")
}

/// Local clock time, with the weekday when it is not soon.
pub(super) fn moment(at: i64, now: i64) -> String {
    let mut time = format(at, if twelve_hours() { "%l:%M %p" } else { "%H:%M" });
    if crate::i18n::chinese() {
        // strftime runs in the C locale here, so spell AM/PM and the weekday in Chinese.
        if let Some(rest) = time.strip_suffix(" AM") {
            time = format!("上午{}", rest);
        } else if let Some(rest) = time.strip_suffix(" PM") {
            time = format!("下午{}", rest);
        }
        return if at - now < 20 * 3600 { time } else { format!("{} {time}", weekday_zh(at)) };
    }
    if at - now < 20 * 3600 { time } else { format!("{} {time}", format(at, "%a")) }
}
