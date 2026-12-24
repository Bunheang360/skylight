use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};

/// Unix seconds as local date and time.
fn local(at: i64) -> Option<SYSTEMTIME> {
    use windows::Win32::System::Time::*;
    let ticks = (at + 11_644_473_600) * 10_000_000;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&file, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
    }
    Some(local)
}

/// The local date, to tell one day from the next.
pub(super) fn day(at: i64) -> String {
    local(at).map_or(String::new(), |d| format!("{:04}-{:02}-{:02}", d.wYear, d.wMonth, d.wDay))
}

/// The weekday and the day of the month.
pub(super) fn date(at: i64) -> String {
    use windows::Win32::Globalization::*;
    let Some(local) = local(at) else { return String::new() };
    let mut text = [0u16; 40];
    let len = unsafe {
        GetDateFormatEx(None, ENUM_DATE_FORMATS_FLAGS(0), Some(&local), windows::core::w!("ddd d"), Some(&mut text), None)
    };
    String::from_utf16_lossy(&text[..(len.max(1) - 1) as usize])
}

/// Local clock time, with the weekday when it is not soon.
pub(super) fn moment(at: i64, now: i64) -> String {
    use windows::Win32::Globalization::*;
    let Some(local) = local(at) else { return String::new() };
    let mut text = [0u16; 40];
    unsafe {
        let len = GetTimeFormatEx(None, TIME_NOSECONDS, Some(&local), None, Some(&mut text));
        let time = String::from_utf16_lossy(&text[..(len.max(1) - 1) as usize]);
        if at - now < 20 * 3600 {
            return time;
        }
        let len = GetDateFormatEx(
            None, ENUM_DATE_FORMATS_FLAGS(0), Some(&local), windows::core::w!("ddd"), Some(&mut text), None,
        );
        format!("{} {time}", String::from_utf16_lossy(&text[..(len.max(1) - 1) as usize]))
    }
}
