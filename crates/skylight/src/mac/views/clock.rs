//! Local time as the Mac is set to show it.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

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
        let time: Retained<NSString> =
            msg_send![class!(NSDateFormatter), localizedStringFromDate: &*date, dateStyle: 0usize, timeStyle: 1usize];
        if at - now < 20 * 3600 {
            return time.to_string();
        }
        let format: Retained<AnyObject> = msg_send![class!(NSDateFormatter), new];
        let _: () = msg_send![&*format, setLocalizedDateFormatFromTemplate: &*NSString::from_str("EEE")];
        let day: Retained<NSString> = msg_send![&*format, stringFromDate: &*date];
        format!("{day} {time}")
    }
}
