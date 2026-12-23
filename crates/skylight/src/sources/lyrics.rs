//! Time-synced lyrics from a public lookup service. Off when the user says so.

use super::web::{encode, get};
use super::{post, Event};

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
}
