//! Small HTTPS requests. Nothing about the user or this app is in the headers.

use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn get(host: &str, path: &str) -> Result<Vec<u8>> {
    ask(host, path, None)
}

/// Sends `fields` the way a web form does.
pub fn send(host: &str, path: &str, fields: &[(&str, &str)]) -> Result<Vec<u8>> {
    let body: Vec<String> = fields.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect();
    ask(host, path, Some(body.join("&")))
}

struct Handle(*mut core::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn ask(host: &str, path: &str, form: Option<String>) -> Result<Vec<u8>> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_reserved_and_foreign_characters() {
        assert_eq!(encode("a b&c=\u{e9}"), "a%20b%26c%3D%C3%A9");
    }
}
