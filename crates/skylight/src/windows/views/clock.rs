use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};

fn weekday_zh(day_of_week: u16) -> &'static str {
    ["周日", "周一", "周二", "周三", "周四", "周五", "周六"]
        .get(day_of_week as usize).copied().unwrap_or("")
}

/// Whether the user counts the hours to 12.
fn twelve_hours() -> bool {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_ITIME};
    let mut value = [0u16; 2];
    let len = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), LOCALE_ITIME, Some(&mut value)) };
    len > 0 && value[0] == u16::from(b'0')
}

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
    if crate::i18n::chinese() {
        return format!("{} {}日", weekday_zh(local.wDayOfWeek), local.wDay);
    }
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
    let zh = crate::i18n::chinese();
    let locale = if zh { windows::core::w!("zh-CN") } else { windows::core::PCWSTR::null() };
    // Chinese words would bring their own hour style, so the user's is spelled out.
    let shape = match zh {
        false => windows::core::PCWSTR::null(),
        true if twelve_hours() => windows::core::w!("tth:mm"),
        true => windows::core::w!("HH:mm"),
    };
    unsafe {
        let len = GetTimeFormatEx(locale, TIME_NOSECONDS, Some(&local), shape, Some(&mut text));
        let time = String::from_utf16_lossy(&text[..(len.max(1) - 1) as usize]);
        if at - now < 20 * 3600 {
            return time;
        }
        if zh {
            return format!("{} {time}", weekday_zh(local.wDayOfWeek));
        }
        let len = GetDateFormatEx(
            locale, ENUM_DATE_FORMATS_FLAGS(0), Some(&local), windows::core::w!("ddd"), Some(&mut text), None,
        );
        format!("{} {time}", String::from_utf16_lossy(&text[..(len.max(1) - 1) as usize]))
    }
}
