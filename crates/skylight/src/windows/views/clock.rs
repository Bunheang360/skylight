/// Local clock time, with the weekday when it is not soon.
pub(super) fn moment(at: i64, now: i64) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::Globalization::*;
    use windows::Win32::System::Time::*;
    let ticks = (at + 11_644_473_600) * 10_000_000;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let mut text = [0u16; 40];
    unsafe {
        if FileTimeToSystemTime(&file, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
        {
            return String::new();
        }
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
