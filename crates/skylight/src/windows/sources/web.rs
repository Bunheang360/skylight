//! Requests through WinHTTP.

use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

struct Handle(*mut core::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

pub(super) fn ask(host: &str, path: &str, form: Option<String>) -> Result<Vec<u8>> {
    let own = |h: *mut core::ffi::c_void| {
        if h.is_null() { Err(windows::core::Error::from_thread()) } else { Ok(Handle(h)) }
    };
    unsafe {
        let session = own(WinHttpOpen(
            w!("island-client/1.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0,
        ))?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 10000)?;
        let server = own(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let method: PCWSTR = if form.is_some() { w!("POST") } else { w!("GET") };
        let request = own(WinHttpOpenRequest(
            server.0, method, &HSTRING::from(path), None, None, std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        if form.is_some() {
            let kind: Vec<u16> = "Content-Type: application/x-www-form-urlencoded".encode_utf16().collect();
            WinHttpAddRequestHeaders(request.0, &kind, WINHTTP_ADDREQ_FLAG_ADD)?;
        }
        let form = form.unwrap_or_default();
        let body = (!form.is_empty()).then_some(form.as_ptr().cast());
        WinHttpSendRequest(request.0, None, body, form.len() as u32, form.len() as u32, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let mut body = vec![];
        let mut part = [0u8; 8192];
        loop {
            let mut read = 0;
            WinHttpReadData(request.0, part.as_mut_ptr() as _, part.len() as u32, &mut read)?;
            // Real answers are a few KB; stop anything absurd.
            if read == 0 || body.len() > 1 << 20 {
                return Ok(body);
            }
            body.extend_from_slice(&part[..read as usize]);
        }
    }
}
