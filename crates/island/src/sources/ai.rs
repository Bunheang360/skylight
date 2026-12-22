//! AI coding tools: how much of each limit is used, and what they are doing.
//! One tool reports through hooks and a named pipe. The other keeps a local
//! log that is read from the end. No account tokens are touched.

use super::{post, Event};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_PIPE_CONNECTED};
use windows::Win32::Storage::FileSystem::{ReadFile, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
use windows::Win32::System::Pipes::*;

/// Home folders of the two tools. Labels on screen come from these.
pub const HOOKED: &str = ".claude";
pub const LOGGED: &str = ".codex";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limit {
    /// 0 to 1.
    pub used: f32,
    /// Unix seconds.
    pub resets: i64,
}

impl Limit {
    /// Past its reset time the old figure no longer holds.
    pub fn now(self, now: i64) -> f32 {
        if self.resets > now { self.used } else { 0.0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    pub short: Option<Limit>,
    pub week: Option<Limit>,
    /// When this was read, Unix seconds.
    pub at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Working,
    Waiting,
    Done,
    Gone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub session: String,
    pub phase: Phase,
    pub folder: String,
    /// Processes above the tool, one of which owns its window.
    pub pids: Vec<u32>,
}

#[derive(Debug, PartialEq)]
pub enum Update {
    Limits(Limits),
    Activity(Activity),
}

pub fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").unwrap_or_default().into()
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Last limits from the hooked tool, kept so a restart still has them.
fn store() -> PathBuf {
    crate::config::Config::path().with_file_name("usage.json")
}

fn restore() -> Option<Update> {
    let at = fs::metadata(store()).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    message(&serde_json::from_slice(&fs::read(store()).ok()?).ok()?, at.as_secs() as i64)
}

pub fn start() {
    if let Some(update) = restore() {
        post(Event::Ai(0, update));
    }
    if let Some(folder) = store().parent() {
        let _ = fs::create_dir_all(folder);
    }
    std::thread::spawn(listen);
    let logs = home().join(LOGGED).join("sessions");
    if logs.is_dir() {
        std::thread::spawn(move || watch(&logs));
    }
}

/// Reads messages from the hook program, one connection each. The default
/// pipe security only lets this user write to it.
fn listen() {
    unsafe {
        let pipe = CreateNamedPipeW(
            w!(r"\\.\pipe\dynamic-islet"),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1, 0, 4096, 0, None,
        );
        if pipe.is_invalid() {
            return;
        }
        let mut saved = vec![];
        loop {
            if ConnectNamedPipe(pipe, None).is_err() && GetLastError() != ERROR_PIPE_CONNECTED {
                let _ = CloseHandle(pipe);
                return;
            }
            let mut text = vec![];
            let mut part = [0u8; 2048];
            let mut read = 0;
            while text.len() < 65536 && ReadFile(pipe, Some(&mut part), Some(&mut read), None).is_ok() && read > 0 {
                text.extend_from_slice(&part[..read as usize]);
            }
            let _ = DisconnectNamedPipe(pipe);
            if let Some(update) = serde_json::from_slice(&text).ok().and_then(|v| message(&v, now())) {
                if matches!(update, Update::Limits(_)) && text != saved {
                    let _ = fs::write(store(), &text);
                    saved.clone_from(&text);
                }
                post(Event::Ai(0, update));
            }
        }
    }
}

fn message(v: &Value, now: i64) -> Option<Update> {
    if v["kind"] == "limits" {
        let get = |name: &str| {
            Some(Limit {
                used: v[name]["used"].as_f64()? as f32 / 100.0,
                resets: v[name]["resets"].as_f64()? as i64,
            })
        };
        let limits = Limits { short: get("short"), week: get("week"), at: now };
        return (limits.short.is_some() || limits.week.is_some()).then_some(Update::Limits(limits));
    }
    Some(Update::Activity(Activity {
        session: v["session"].as_str()?.into(),
        phase: match v["phase"].as_str()? {
            "working" => Phase::Working,
            "waiting" => Phase::Waiting,
            "done" => Phase::Done,
            _ => Phase::Gone,
        },
        folder: v["folder"].as_str().unwrap_or("").into(),
        pids: v["pids"].as_array()?.iter().filter_map(|p| Some(p.as_u64()? as u32)).collect(),
    }))
}

const LOOK: Duration = Duration::from_secs(8);
const TAIL: u64 = 192 * 1024;
/// A log untouched for this long belongs to a session that is not running.
const STALE: i64 = 600;

fn watch(root: &Path) {
    let mut seen = (PathBuf::new(), 0);
    loop {
        if let Some((path, size, at)) = newest(root) {
            if seen != (path.clone(), size) {
                let first = seen.1 == 0;
                if let Ok(tail) = tail(&path, size) {
                    let (limits, phase) = scan(&tail, at);
                    if let Some(limits) = limits {
                        post(Event::Ai(1, Update::Limits(limits)));
                    }
                    // On start, only report work that is really under way.
                    let fresh = now() - at < STALE;
                    if let Some(phase) = phase.filter(|p| fresh && !(first && *p == Phase::Done)) {
                        post(Event::Ai(1, Update::Activity(Activity {
                            session: path.to_string_lossy().into(),
                            phase,
                            folder: folder(&path).unwrap_or_default(),
                            pids: vec![],
                        })));
                    }
                }
                seen = (path, size);
            }
        }
        std::thread::sleep(LOOK);
    }
}

/// Most recently written log. Folders are year/month/day, and a session keeps
/// writing where it began, so look a few days back.
fn newest(root: &Path) -> Option<(PathBuf, u64, i64)> {
    let last = |dir: &Path, n: usize| -> Vec<PathBuf> {
        let mut all: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        all.sort();
        all.split_off(all.len().saturating_sub(n))
    };
    let days = last(root, 2).into_iter().flat_map(|y| last(&y, 2)).flat_map(|m| last(&m, 3));
    days.flat_map(|day| fs::read_dir(day).into_iter().flatten().flatten())
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let at = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
            Some((e.path(), m.len(), at))
        })
        .max_by_key(|f| f.2)
}

fn tail(path: &Path, size: u64) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL)))?;
    let mut bytes = vec![];
    file.take(TAIL).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Latest limits and phase in a piece of log. Unknown lines are skipped.
fn scan(text: &str, at: i64) -> (Option<Limits>, Option<Phase>) {
    let (mut limits, mut phase) = (None, None);
    for line in text.lines().rev() {
        // Cheap test first: most lines are long and irrelevant.
        let wanted = (limits.is_none() && line.contains("\"rate_limits\""))
            || (phase.is_none() && (line.contains("\"task_started\"") || line.contains("\"task_complete\"")));
        if !wanted {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let p = &v["payload"];
        match p["type"].as_str() {
            Some("task_started") if phase.is_none() => phase = Some(Phase::Working),
            Some("task_complete") if phase.is_none() => phase = Some(Phase::Done),
            Some("token_count") if limits.is_none() => {
                let mut found = Limits { at, ..Default::default() };
                for w in [&p["rate_limits"]["primary"], &p["rate_limits"]["secondary"]] {
                    let (Some(used), Some(resets)) = (w["used_percent"].as_f64(), w["resets_at"].as_i64()) else {
                        continue;
                    };
                    let limit = Some(Limit { used: used as f32 / 100.0, resets });
                    if w["window_minutes"].as_i64().unwrap_or(0) <= 1440 {
                        found.short = limit;
                    } else {
                        found.week = limit;
                    }
                }
                limits = (found.short.is_some() || found.week.is_some()).then_some(found);
            }
            _ => {}
        }
        if limits.is_some() && phase.is_some() {
            break;
        }
    }
    (limits, phase)
}

/// Project folder name from the log's first line.
fn folder(path: &Path) -> Option<String> {
    let mut head = vec![];
    File::open(path).ok()?.take(8192).read_to_end(&mut head).ok()?;
    let head = String::from_utf8_lossy(&head);
    let cwd = head.split_once("\"cwd\":\"")?.1.split_once('"')?.0;
    cwd.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().map(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = r#"cut off line "rate_limits"
{"type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":10.0,"window_minutes":300,"resets_at":50},"secondary":null}}}
{"type":"event_msg","payload":{"type":"task_started"}}
{"type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":95.0,"window_minutes":300,"resets_at":100},"secondary":{"used_percent":48.0,"window_minutes":10080,"resets_at":900}}}}
{"type":"response_item","payload":{"type":"message","text":"\"task_complete\""}}"#;

    #[test]
    fn log_gives_the_latest_limits_and_phase() {
        let (limits, phase) = scan(LOG, 7);
        let limits = limits.unwrap();
        assert_eq!(limits.short, Some(Limit { used: 0.95, resets: 100 }));
        assert_eq!(limits.week, Some(Limit { used: 0.48, resets: 900 }));
        assert_eq!((limits.at, phase), (7, Some(Phase::Working)));
    }

    #[test]
    fn log_without_limits_is_fine() {
        assert_eq!(scan("", 0), (None, None));
        let empty = r#"{"payload":{"type":"token_count","rate_limits":null}}"#;
        assert_eq!(scan(empty, 0), (None, None));
    }

    #[test]
    fn limit_clears_after_its_reset() {
        let l = Limit { used: 0.9, resets: 100 };
        assert_eq!((l.now(99), l.now(100)), (0.9, 0.0));
    }

    #[test]
    fn pipe_messages_parse() {
        let v = serde_json::json!({ "kind": "limits", "short": { "used": 50, "resets": 9 }, "week": { "used": null, "resets": null } });
        let want = Limits { short: Some(Limit { used: 0.5, resets: 9 }), week: None, at: 3 };
        assert_eq!(message(&v, 3), Some(Update::Limits(want)));
        let none = serde_json::json!({ "kind": "limits", "short": {}, "week": {} });
        assert_eq!(message(&none, 3), None);
        let v = serde_json::json!({ "kind": "phase", "phase": "waiting", "session": "s", "folder": "site", "pids": [4, 5] });
        let Some(Update::Activity(a)) = message(&v, 0) else { panic!() };
        assert_eq!((a.phase, a.folder.as_str(), a.pids), (Phase::Waiting, "site", vec![4, 5]));
    }
}
