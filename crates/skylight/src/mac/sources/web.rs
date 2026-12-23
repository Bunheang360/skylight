//! HTTPS through the system's own networking, so tokens never show up in the
//! arguments of another program.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;
use std::sync::mpsc::channel;
use std::time::Duration;
use windows::core::{Error, Result};

type Object = Retained<AnyObject>;

fn text(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

pub fn ask(host: &str, path: &str, form: Option<String>) -> Result<Vec<u8>> {
    let (send, receive) = channel::<Option<Vec<u8>>>();
    let done = RcBlock::new(move |data: *mut AnyObject, _: *mut AnyObject, error: *mut AnyObject| {
        let body = (error.is_null() && !data.is_null()).then(|| unsafe {
            let length: usize = msg_send![data, length];
            let start: *const std::ffi::c_void = msg_send![data, bytes];
            // Real answers are a few KB; stop anything absurd.
            let length = length.min(1 << 20);
            if length == 0 { vec![] } else { std::slice::from_raw_parts(start.cast::<u8>(), length).to_vec() }
        });
        let _ = send.send(body);
    });
    objc2::rc::autoreleasepool(|_| unsafe {
        let url: Option<Object> = msg_send![class!(NSURL), URLWithString: &*text(&format!("https://{host}{path}"))];
        let url = url.ok_or_else(|| Error::new("not an address"))?;
        let request: Object = msg_send![class!(NSMutableURLRequest), requestWithURL: &*url];
        let _: () = msg_send![&*request, setTimeoutInterval: 10.0f64];
        let header = |name: &str, value: &str| {
            let _: () = msg_send![&*request, setValue: &*text(value), forHTTPHeaderField: &*text(name)];
        };
        header("User-Agent", "island-client/1.0");
        header("Accept-Language", "en");
        if let Some(form) = form {
            let body: Object = msg_send![
                class!(NSData), dataWithBytes: form.as_ptr().cast::<std::ffi::c_void>(), length: form.len()
            ];
            let _: () = msg_send![&*request, setHTTPMethod: &*text("POST")];
            let _: () = msg_send![&*request, setHTTPBody: &*body];
            header("Content-Type", "application/x-www-form-urlencoded");
        }
        // Keeps no cookies and no cache.
        let how: Object = msg_send![class!(NSURLSessionConfiguration), ephemeralSessionConfiguration];
        let session: Object = msg_send![class!(NSURLSession), sessionWithConfiguration: &*how];
        let task: Object = msg_send![&*session, dataTaskWithRequest: &*request, completionHandler: &*done];
        let _: () = msg_send![&*task, resume];
        let _: () = msg_send![&*session, finishTasksAndInvalidate];
        Ok::<(), Error>(())
    })?;
    receive
        .recv_timeout(Duration::from_secs(15))
        .ok()
        .flatten()
        .ok_or_else(|| Error::new("no answer"))
}
