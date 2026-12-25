//! Local time as the Mac is set to show it.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

fn zh_locale() -> Retained<AnyObject> {
    unsafe { msg_send![class!(NSLocale), localeWithLocaleIdentifier: &*NSString::from_str("zh_CN")] }
}

fn zh_time(date: &AnyObject) -> String {
    unsafe {
        // How this Mac writes a short time says whether it counts to 12 or 24.
        let own: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
        let _: () = msg_send![&*own, setTimeStyle: 1usize];
        let pattern: Retained<NSString> = msg_send![&*own, dateFormat];
        let shape = if pattern.to_string().contains(['H', 'k']) { "HH:mm" } else { "ah:mm" };
        let format: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
        let zh = zh_locale();
        let _: () = msg_send![&*format, setLocale: &*zh];
        let _: () = msg_send![&*format, setDateFormat: &*NSString::from_str(shape)];
        let time: Retained<NSString> = msg_send![&*format, stringFromDate: date];
        time.to_string()
    }
}

/// The local date, to tell one day from the next.
pub(super) fn day(at: i64) -> String {
    unsafe {
        let date: Retained<AnyObject> = msg_send![class!(NSDate), dateWithTimeIntervalSince1970: at as f64];
        let format: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
        // Else the year follows the calendar the Mac is set to.
        let fixed: Retained<AnyObject> =
            msg_send![class!(NSLocale), localeWithLocaleIdentifier: &*NSString::from_str("en_US_POSIX")];
        let _: () = msg_send![&*format, setLocale: &*fixed];
        let _: () = msg_send![&*format, setDateFormat: &*NSString::from_str("yyyy-MM-dd")];
        let day: Retained<NSString> = msg_send![&*format, stringFromDate: &*date];
        day.to_string()
    }
}

/// The weekday and the day of the month.
pub(super) fn date(at: i64) -> String {
    unsafe {
        let date: Retained<AnyObject> = msg_send![class!(NSDate), dateWithTimeIntervalSince1970: at as f64];
        let format: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
        if crate::i18n::chinese() {
            let zh = zh_locale();
            let _: () = msg_send![&*format, setLocale: &*zh];
        }
        let _: () = msg_send![&*format, setLocalizedDateFormatFromTemplate: &*NSString::from_str("EEEd")];
        let text: Retained<NSString> = msg_send![&*format, stringFromDate: &*date];
        text.to_string()
    }
}

/// Local clock time, with the weekday when it is not soon.
pub(super) fn moment(at: i64, now: i64) -> String {
    unsafe {
        let date: Retained<AnyObject> = msg_send![class!(NSDate), dateWithTimeIntervalSince1970: at as f64];
        // No date and a short time, in the user's own hour style.
        let time: String = if crate::i18n::chinese() {
            zh_time(&date)
        } else {
            let s: Retained<NSString> =
                msg_send![class!(NSDateFormatter), localizedStringFromDate: &*date, dateStyle: 0usize, timeStyle: 1usize];
            s.to_string()
        };
        if at - now < 20 * 3600 {
            return time;
        }
        let format: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
        if crate::i18n::chinese() {
            let zh = zh_locale();
            let _: () = msg_send![&*format, setLocale: &*zh];
        }
        let _: () = msg_send![&*format, setLocalizedDateFormatFromTemplate: &*NSString::from_str("EEE")];
        let day: Retained<NSString> = msg_send![&*format, stringFromDate: &*date];
        format!("{day} {time}")
    }
}
