//! AI coding tools: how much of each limit is used, and what they are doing.
//! Two tools report through hooks and a named pipe. The other keeps a local
//! log that is read from the end, and uses the hooks only for its questions.
//! No account tokens are touched.

use super::apps::{exe, stem};
use super::{post, Event};
use serde_json::{json, Value};
use std::sync::{atomic::{AtomicBool, Ordering::Relaxed}, OnceLock};
use std::thread::Thread;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Pipes::*;

/// Home folders of the tools. Labels on screen come from these.
pub const HOOKED: &str = ".claude";
pub const LOGGED: &str = ".codex";
pub const AGENT: &str = ".gemini/antigravity";
pub const TOOLS: [&str; 3] = [HOOKED, LOGGED, AGENT];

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
    /// Open, with nothing running.
    Idle,
    Gone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub session: String,
    pub phase: Phase,
    pub folder: String,
    /// The tool and the processes above it, one of which owns its window.
    pub pids: Vec<u32>,
    /// The tool itself, to notice when it closes.
    pub owner: Option<u32>,
    /// Final reply of the last turn. Kept in memory only.
    pub reply: Option<String>,
    /// The tool call this is about.
    pub mark: Option<String>,
}

/// Something a tool wants to know. Dropping it leaves the decision to the
/// tool's own prompt.
pub struct Ask {
    pub from: usize,
    pub session: String,
    pub folder: String,
    pub pids: Vec<u32>,
    pub want: Want,
    pub mark: Option<String>,
    line: Line,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    /// To use a tool, or to start on a plan. `whole` is false when `detail` is
    /// only the beginning.
    Leave { tool: String, detail: String, whole: bool, plan: bool },
    Choice(Vec<Question>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub text: String,
    pub header: String,
    /// Label and explanation.
    pub options: Vec<(String, String)>,
    pub many: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub picks: Vec<usize>,
    pub text: String,
}

/// A finished session that waits a while for what the user writes back.
pub struct Desk {
    pub from: usize,
    pub session: String,
    pub pids: Vec<u32>,
    line: Line,
}

impl Desk {
    pub fn send(self, text: &str) {
        self.line.say(text.into());
    }

    pub fn waiting(&self) -> bool {
        self.line.waiting()
    }
}

/// Connection to a waiting hook.
struct Line(HANDLE);
unsafe impl Send for Line {}

impl Drop for Line {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Line {
    fn say(self, text: String) {
        // The other side reads at its own pace.
        std::thread::spawn(move || unsafe {
            let line = self;
            let _ = WriteFile(line.0, Some(text.as_bytes()), None, None);
            let _ = FlushFileBuffers(line.0);
        });
    }

    /// True while the hook still waits.
    fn waiting(&self) -> bool {
        unsafe { PeekNamedPipe(self.0, None, 0, None, None, None) }.is_ok()
    }
}

impl Ask {
    /// One that nobody waits for.
    #[cfg(test)]
    pub fn sample(want: Want) -> Self {
        let line = Line(HANDLE::default());
        Self { from: 0, session: "s".into(), folder: "site".into(), pids: vec![], want, mark: None, line }
    }

    pub fn answer(self, allow: bool) {
        self.line.say(if allow { "allow" } else { "deny" }.into());
    }

    pub fn choose(self, answers: &[Answer]) {
        let all: Vec<Value> = answers.iter().map(|a| json!({ "picks": a.picks, "text": a.text })).collect();
        self.line.say(Value::Array(all).to_string());
    }

    pub fn waiting(&self) -> bool {
        self.line.waiting()
    }
}

/// The program of the tool that keeps logs, among the processes of a session.
/// It takes messages for its sessions.
pub fn program(pids: &[u32]) -> Option<String> {
    pids.iter().filter_map(|p| exe(*p)).find(|path| {
        // Its desktop app has the same name, but only opens a window.
        stem(path) == LOGGED.trim_start_matches('.')
            && !Path::new(path).parent().is_some_and(|dir| dir.join("resources").is_dir())
    })
}

/// Leaves a message for a session of that tool, and tells how it went.
pub fn queue(program: String, session: String, text: String) {
    use std::os::windows::process::CommandExt;
    std::thread::spawn(move || {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let done = std::process::Command::new(program)
            .args(["queue", "--thread", &session, "--resume", &format!("--message={text}")])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        if !done.is_ok_and(|s| s.success()) {
            post(Event::Unsent(session, text));
        }
    });
}

#[derive(Debug, PartialEq)]
pub enum Update {
    Limits(Limits),
    Activity(Activity),
}

/// Name of a tool, from its home folder.
pub fn name(tool: &str) -> String {
    let last = tool.rsplit('/').next().unwrap_or(tool);
    let mut letters = last.trim_start_matches('.').chars();
    letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// True when the second tool, which keeps logs, is there.
pub fn logged() -> bool {
    home().join(LOGGED).join("sessions").is_dir()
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

/// Whether to read the logs of the second tool, and the thread that does.
static FOLLOW: AtomicBool = AtomicBool::new(true);
static READER: OnceLock<Thread> = OnceLock::new();

pub fn follow(on: bool) {
    FOLLOW.store(on, Relaxed);
    if let Some(reader) = READER.get() {
        reader.unpark();
    }
}

/// Shows the hooked tool's last known limits until it reports new ones.
pub fn recall() {
    if let Some(update) = restore().filter(|_| crate::connect::connected(0)) {
        post(Event::Ai(0, update));
    }
}

pub fn start() {
    recall();
    if let Some(folder) = store().parent() {
        let _ = fs::create_dir_all(folder);
    }
    std::thread::spawn(listen);
    let logs = home().join(LOGGED).join("sessions");
    if logs.is_dir() {
        let _ = READER.set(std::thread::spawn(move || watch(&logs)).thread().clone());
    }
}

/// One end of the pipe the hook program writes to. Only this user may open it.
fn pipe(first: bool) -> Option<HANDLE> {
    unsafe {
        let mut rules = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;;GA;;;OW)(A;;GA;;;SY)"), SDDL_REVISION_1, &mut rules, None,
        )
        .ok()?;
        let access = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: rules.0,
            bInheritHandle: false.into(),
        };
        let pipe = CreateNamedPipeW(
            w!(r"\\.\pipe\skylight"),
            if first { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX },
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            // Finished sessions keep theirs for a while.
            PIPE_UNLIMITED_INSTANCES, 256, 4096, 0, Some(&access),
        );
        LocalFree(Some(HLOCAL(rules.0)));
        (!pipe.is_invalid()).then_some(pipe)
    }
}

/// Reads one line from each connection of the hook program.
fn listen() {
    let mut saved = vec![];
    let mut next = pipe(true);
    while let Some(now_open) = next {
        let line = Line(now_open);
        let connected = unsafe {
            ConnectNamedPipe(line.0, None).is_ok() || GetLastError() == ERROR_PIPE_CONNECTED
        };
        // Ready for the next caller before this one is served.
        next = pipe(false);
        if !connected {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        let (mut text, mut part, mut read) = (vec![], [0u8; 2048], 0);
        while text.len() < 65536
            && !text.ends_with(b"\n")
            && unsafe { ReadFile(line.0, Some(&mut part), Some(&mut read), None) }.is_ok()
            && read > 0
        {
            text.extend_from_slice(&part[..read as usize]);
        }
        let Ok(v) = serde_json::from_slice::<Value>(&text) else { continue };
        if v["kind"] == "run" {
            if let Some(mut run) = super::run::parse(&v) {
                run.pids = lineage(run.pids, "").0;
                post(Event::Run(run));
            }
            continue;
        }
        let Some(update) = message(&v, now()) else { continue };
        if matches!(update, Update::Limits(_)) && text != saved {
            let _ = fs::write(store(), &text);
            saved.clone_from(&text);
        }
        let from = v["from"].as_u64().map_or(0, |f| f as usize);
        if from >= TOOLS.len() {
            continue;
        }
        let more = match v["kind"].as_str() {
            Some("ask") => question(&v, from, &update, line).map(|ask| Event::Ask(Box::new(ask))),
            Some("reply") => desk(from, &update, line).map(Event::Desk),
            _ => None,
        };
        post(Event::Ai(from, update));
        if let Some(more) = more {
            post(more);
        }
    }
}

fn desk(from: usize, update: &Update, line: Line) -> Option<Desk> {
    let Update::Activity(a) = update else { return None };
    Some(Desk { from, session: a.session.clone(), pids: a.pids.clone(), line })
}

fn question(v: &Value, from: usize, update: &Update, line: Line) -> Option<Ask> {
    let Update::Activity(a) = update else { return None };
    Some(Ask {
        from,
        session: a.session.clone(),
        folder: a.folder.clone(),
        pids: a.pids.clone(),
        want: want(v)?,
        mark: a.mark.clone(),
        line,
    })
}

fn want(v: &Value) -> Option<Want> {
    let text = |v: &Value| v.as_str().map(visible);
    let Some(all) = v["questions"].as_array() else {
        return Some(Want::Leave {
            tool: text(&v["tool"])?, detail: text(&v["detail"])?, whole: v["whole"] == true, plan: v["plan"] == true,
        });
    };
    let all: Option<Vec<Question>> = all.iter().map(|q| {
        let options: Option<Vec<_>> = q["options"].as_array()?.iter().map(|o| Some((text(&o[0])?, text(&o[1])?))).collect();
        Some(Question { text: text(&q["text"])?, header: text(&q["header"])?, options: options?, many: q["many"] == true })
    }).collect();
    // More options than fit on the island are for the tool's own prompt.
    all.filter(|a| !a.is_empty() && a.iter().all(|q| q.options.len() <= 6)).map(Want::Choice)
}

/// Shows characters that could hide or reorder text as a plain mark.
fn visible(text: &str) -> String {
    let hides = |c: char| {
        (c.is_control() && c != '\n' && c != '\t')
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
    };
    text.chars().map(|c| if hides(c) { '\u{25a1}' } else { c }).collect()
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
    let pids = v["pids"].as_array()?.iter().filter_map(|p| Some(p.as_u64()? as u32)).collect();
    let (pids, owner) = lineage(pids, TOOLS[v["from"].as_u64().map_or(0, |f| f as usize).min(TOOLS.len() - 1)]);
    Some(Update::Activity(Activity {
        session: v["session"].as_str()?.into(),
        phase: match v["phase"].as_str()? {
            "working" => Phase::Working,
            "waiting" => Phase::Waiting,
            "done" => Phase::Done,
            "idle" => Phase::Idle,
            _ => Phase::Gone,
        },
        folder: v["folder"].as_str().unwrap_or("").into(),
        pids, owner,
        reply: v["reply"].as_str().map(plain).filter(|r| !r.is_empty()),
        mark: v["mark"].as_str().map(Into::into),
    }))
}

/// Leaves the desktop, which is above everything, out of a chain of processes
/// and finds the one that is the tool from the home folder `tool`.
fn lineage(mut pids: Vec<u32>, tool: &str) -> (Vec<u32>, Option<u32>) {
    let name = |p: &u32| exe(*p).map(|e| stem(&e)).unwrap_or_default();
    pids.retain(|p| name(p) != "explorer");
    let tool = tool.rsplit('/').next().unwrap_or(tool).trim_start_matches('.');
    // One comes in several editions, whose names begin the same.
    let owner = pids.iter().copied().find(|p| {
        let name = name(p);
        name == "node" || !tool.is_empty() && (name == tool || name.strip_prefix(tool).is_some_and(|rest| rest.starts_with(' ')))
    });
    (pids, owner)
}

/// Reply text without the marks meant for a markdown viewer.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let body = line.trim_start();
        if body.starts_with("```") {
            continue;
        }
        let indent = &line[..line.len() - body.len()];
        let body = body.trim_start_matches('#').trim_start_matches("> ");
        let body = body.strip_prefix("- ").or(body.strip_prefix("* ")).map_or(body.trim_start().into(), |b| format!("\u{2022} {b}"));
        out += indent;
        out += &links(&body.replace("**", "").replace('`', ""));
        out.push('\n');
    }
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out.trim().into()
}

/// `[name](address)` becomes `name`.
fn links(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some((before, name, after)) = (|| {
        let (before, tail) = rest.split_once('[')?;
        let (name, tail) = tail.split_once("](")?;
        let (_, after) = tail.split_once(')')?;
        Some((before, name, after))
    })() {
        out += before;
        out += name;
        rest = after;
    }
    out + rest
}

const LOOK: Duration = Duration::from_secs(8);
const LOOK_BUSY: Duration = Duration::from_secs(2);
const TAIL: u64 = 192 * 1024;
/// A log untouched for this long belongs to a session that is not running.
const STALE: i64 = 600;

fn watch(root: &Path) {
    // Size of every log at the last look, and which sessions are working.
    let mut seen: HashMap<PathBuf, u64> = HashMap::new();
    let mut busy: HashSet<PathBuf> = HashSet::new();
    let mut first = true;
    loop {
        if !FOLLOW.load(Relaxed) {
            // Begin afresh once it is wanted again.
            seen.clear();
            busy.clear();
            first = true;
            std::thread::park();
            continue;
        }
        let mut logs = logs(root);
        logs.sort_by_key(|l| l.2);
        let newest = logs.last().map(|l| l.0.clone());
        for (path, size, at) in logs {
            if seen.insert(path.clone(), size) == Some(size) {
                continue;
            }
            let recent = now() - at < STALE;
            // Old logs matter only for the last known limits.
            if first && !recent && newest.as_ref() != Some(&path) {
                continue;
            }
            let Ok(tail) = tail(&path, size) else { continue };
            let found = scan(&tail, at);
            if let Some(limits) = found.limits {
                post(Event::Ai(1, Update::Limits(limits)));
            }
            let Some(phase) = found.phase.filter(|_| recent) else { continue };
            if phase == Phase::Working { busy.insert(path.clone()) } else { busy.remove(&path) };
            let pids = running(LOGGED.trim_start_matches('.'));
            let (pids, owner) = lineage(pids, LOGGED);
            post(Event::Ai(1, Update::Activity(Activity {
                session: thread(&path),
                // What finished before we started is not news.
                phase: if first && phase == Phase::Done { Phase::Idle } else { phase },
                folder: folder(&path).unwrap_or_default(),
                pids, owner,
                reply: found.reply,
                mark: None,
            })));
        }
        first = false;
        std::thread::park_timeout(if busy.is_empty() { LOOK } else { LOOK_BUSY });
    }
}

/// Processes called `name`, each followed by the ones above it.
fn running(name: &str) -> Vec<u32> {
    let (mut parents, mut found) = (HashMap::new(), vec![]);
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut entry).is_ok();
        while more {
            let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            if stem(&String::from_utf16_lossy(&entry.szExeFile[..len])) == name {
                found.push(entry.th32ProcessID);
            }
            more = Process32NextW(all, &mut entry).is_ok();
        }
        let _ = CloseHandle(all);
    }
    let mut chain = vec![];
    for mut pid in found {
        while pid != 0 && !chain.contains(&pid) {
            chain.push(pid);
            pid = parents.get(&pid).copied().unwrap_or(0);
        }
    }
    chain
}

/// Path, size and time of recent logs. Folders are year/month/day, and a
/// session keeps writing where it began, so look a few days back.
fn logs(root: &Path) -> Vec<(PathBuf, u64, i64)> {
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
        .collect()
}

fn tail(path: &Path, size: u64) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL)))?;
    let mut bytes = vec![];
    file.take(TAIL).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[derive(Default, Debug, PartialEq)]
struct Found {
    limits: Option<Limits>,
    phase: Option<Phase>,
    reply: Option<String>,
}

/// Latest limits, phase and reply in a piece of log. Unknown lines are
/// skipped.
fn scan(text: &str, at: i64) -> Found {
    let (mut limits, mut phase, mut reply) = (None, None, None);
    const TURNS: [&str; 3] = ["\"task_started\"", "\"task_complete\"", "\"turn_aborted\""];
    for line in text.lines().rev() {
        // Cheap test first: most lines are long and irrelevant.
        let wanted = (limits.is_none() && line.contains("\"rate_limits\""))
            || (phase.is_none() && TURNS.iter().any(|t| line.contains(t)));
        if !wanted {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let p = &v["payload"];
        match p["type"].as_str() {
            Some("task_started") if phase.is_none() => phase = Some(Phase::Working),
            Some("turn_aborted") if phase.is_none() => phase = Some(Phase::Idle),
            Some("task_complete") if phase.is_none() => {
                phase = Some(Phase::Done);
                let text: Option<String> = p["last_agent_message"].as_str().map(|t| t.chars().take(8192).collect());
                reply = text.map(|t| plain(&t)).filter(|t| !t.is_empty());
            }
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
    Found { limits, phase, reply }
}

/// The session's own id, which ends the name of its log.
fn thread(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let id = name.len().checked_sub(36).and_then(|from| name.get(from..));
    id.map_or_else(|| name.to_string(), Into::into)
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
        let Found { limits, phase, .. } = scan(LOG, 7);
        let limits = limits.unwrap();
        assert_eq!(limits.short, Some(Limit { used: 0.95, resets: 100 }));
        assert_eq!(limits.week, Some(Limit { used: 0.48, resets: 900 }));
        assert_eq!((limits.at, phase), (7, Some(Phase::Working)));
    }

    #[test]
    fn log_without_limits_is_fine() {
        assert_eq!(scan("", 0), Found::default());
        let empty = r#"{"payload":{"type":"token_count","rate_limits":null}}"#;
        assert_eq!(scan(empty, 0), Found::default());
    }

    #[test]
    fn log_gives_the_reply_of_a_finished_turn() {
        let done = r#"{"payload":{"type":"task_complete","last_agent_message":"**Done.** See [the file](a/b.rs)."}}"#;
        let found = scan(done, 0);
        assert_eq!((found.phase, found.reply.as_deref()), (Some(Phase::Done), Some("Done. See the file.")));
        let next = format!("{done}\n{}", r#"{"payload":{"type":"task_started"}}"#);
        assert_eq!(scan(&next, 0).reply, None);
    }

    #[test]
    fn replies_lose_their_markup() {
        let text = "## Result\n\n\n\n- one `x`\n  - two\n```rust\nlet a = [1](b);\n```\n> quote [open";
        assert_eq!(plain(text), "Result\n\n\u{2022} one x\n  \u{2022} two\nlet a = 1;\nquote [open");
    }

    #[test]
    fn hidden_characters_become_visible() {
        assert_eq!(visible("ls\t-a\n\u{202e}x\r\u{200b}\u{1b}[2K"), "ls\t-a\n\u{25a1}x\u{25a1}\u{25a1}\u{25a1}[2K");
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

    #[test]
    fn logs_and_hooks_agree_on_the_session() {
        let id = "01a29f31-85e5-7871-a708-af07caa18139";
        assert_eq!(thread(Path::new(&format!("C:/x/rollout-2026-12-23T02-19-12-{id}.jsonl"))), id);
        assert_eq!(thread(Path::new("C:/x/odd.jsonl")), "odd");
    }

    #[test]
    fn questions_parse_and_hide_nothing() {
        let q = |n: usize| json!({ "questions": [{ "text": "Which\u{202e}?", "header": "Kind", "many": true, "options": vec![json!(["Red", "warm"]); n] }] });
        let Some(Want::Choice(all)) = want(&q(2)) else { panic!() };
        assert_eq!((all[0].text.as_str(), all[0].options.len(), all[0].many), ("Which\u{25a1}?", 2, true));
        assert_eq!(want(&q(7)), None);
        let leave = json!({ "tool": "Bash", "detail": "ls", "whole": true });
        assert_eq!(want(&leave), Some(Want::Leave { tool: "Bash".into(), detail: "ls".into(), whole: true, plan: false }));
    }

    #[test]
    fn names_come_from_the_folders() {
        assert!(TOOLS.iter().all(|t| name(t).chars().all(char::is_alphabetic) && name(t).starts_with(char::is_uppercase)));
    }
}
