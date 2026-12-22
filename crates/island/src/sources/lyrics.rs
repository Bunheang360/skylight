//! Time-synced lyrics from a public lookup service. Off when the user says so.

use super::{post, Event};
use windows::core::{w, Result, HSTRING};
use windows::Win32::Networking::WinHttp::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: f64,
    pub text: String,
}

/// Looks up on a short-lived thread and posts `Event::Lyrics` with `key`.
pub fn find(key: String, title: String, artist: String, length: f64) {
    std::thread::spawn(move || {
        let path = format!(
            "/api/get?track_name={}&artist_name={}&duration={}",
            encode(&title), encode(&artist), length.round() as u32
        );
        let lines = get("lrclib.net", &path)
            .ok()
            .and_then(|body| serde_json::from_slice::<serde_json::Value>(&body).ok())
            .and_then(|v| v.get("syncedLyrics")?.as_str().map(parse))
            .unwrap_or_default();
        post(Event::Lyrics(key, lines));
    });
}

/// Index of the line being sung at `now`.
pub fn current(lines: &[Line], now: f64) -> Option<usize> {
    lines.partition_point(|l| l.at <= now).checked_sub(1)
}

/// Reads `[mm:ss.xx] text`, including several stamps on one line.
fn parse(text: &str) -> Vec<Line> {
    let mut lines = vec![];
    for mut rest in text.lines() {
        let mut stamps = vec![];
        while let Some((stamp, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some((m, s)) = stamp.split_once(':') else { break };
            let (Ok(m), Ok(s)) = (m.parse::<f64>(), s.parse::<f64>()) else { break };
            stamps.push(m * 60.0 + s);
            rest = after.trim_start();
        }
        lines.extend(stamps.into_iter().map(|at| Line { at, text: rest.trim().into() }));
    }
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    lines
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

struct Handle(*mut core::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn get(host: &str, path: &str) -> Result<Vec<u8>> {
    let own = |h: *mut core::ffi::c_void| {
        if h.is_null() { Err(windows::core::Error::from_thread()) } else { Ok(Handle(h)) }
    };
    unsafe {
        let session = own(WinHttpOpen(
            w!("lyrics-client/1.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0,
        ))?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 10000)?;
        let server = own(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let request = own(WinHttpOpenRequest(
            server.0, w!("GET"), &HSTRING::from(path), None, None, std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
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
    fn parses_stamps_tags_and_repeats() {
        let got = parse("[ar:Someone]\n[00:12.50] Hello\n[01:02.00][00:05.00] Again\n\njunk\n[00:20.0]");
        let want = [(5.0, "Again"), (12.5, "Hello"), (20.0, ""), (62.0, "Again")];
        assert_eq!(got, want.map(|(at, t)| Line { at, text: t.into() }));
    }

    #[test]
    fn finds_the_current_line() {
        let lines = parse("[00:05.00] a\n[00:10.00] b");
        assert_eq!(current(&lines, 2.0), None);
        assert_eq!(current(&lines, 5.0), Some(0));
        assert_eq!(current(&lines, 99.0), Some(1));
        assert_eq!(current(&[], 1.0), None);
    }

    #[test]
    fn encodes_reserved_and_foreign_characters() {
        assert_eq!(encode("a b&c=é"), "a%20b%26c%3D%C3%A9");
    }
}
