//! Drop-in plugins: each plugin is a folder with a plugin.json manifest.
//! The host runs the plugin command, reads one JSON object from stdout, and
//! shows it as a card. Plugins can be written in any language.

use super::{post, Event};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PluginState {
    pub id: String,
    pub name: String,
    pub title: String,
    pub text: String,
    pub bar: String,
    pub lines: Vec<String>,
    pub actions: Vec<Action>,
    /// #RRGGBB or empty for default.
    pub color: String,
    pub hidden: bool,
}

#[derive(Clone)]
struct Spec {
    id: String,
    name: String,
    command: Vec<String>,
    dir: PathBuf,
    interval: Duration,
}

enum Msg {
    Action { id: String, action: String },
}

static TX: OnceLock<Sender<Msg>> = OnceLock::new();

pub struct Plugins {
    _tx: (),
}

pub fn request_action(id: &str, action: &str) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(Msg::Action { id: id.into(), action: action.into() });
    }
}

impl Plugins {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let _ = TX.set(tx);
        thread::Builder::new()
            .name("skylight-plugins".into())
            .spawn(move || run(rx))
            .ok();
        Self { _tx: () }
    }
}

fn run(rx: mpsc::Receiver<Msg>) {
    let specs = discover();
    if specs.is_empty() {
        // Keep thread alive to receive nothing; cheap and simple.
        while rx.recv().is_ok() {}
        return;
    }
    // Initial poll.
    for spec in &specs {
        poll(spec, None);
    }
    let mut next: Vec<(std::time::Instant, usize)> = specs
        .iter()
        .enumerate()
        .map(|(i, s)| (std::time::Instant::now() + s.interval, i))
        .collect();
    loop {
        // Wait until the soonest timer or a message.
        next.sort_by_key(|(t, _)| *t);
        let wait = next
            .first()
            .map(|(t, _)| t.saturating_duration_since(std::time::Instant::now()))
            .unwrap_or(Duration::from_secs(60));
        match rx.recv_timeout(wait) {
            Ok(Msg::Action { id, action }) => {
                if let Some(spec) = specs.iter().find(|s| s.id == id) {
                    poll(spec, Some(&action));
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let now = std::time::Instant::now();
        for (when, idx) in &mut next {
            if *when <= now {
                if let Some(spec) = specs.get(*idx) {
                    poll(spec, None);
                    *when = now + spec.interval;
                }
            }
        }
    }
}

fn poll(spec: &Spec, action: Option<&str>) {
    let Some(value) = invoke(spec, action) else { return };
    let state = parse_state(spec, &value);
    post(Event::Plugin(state));
}

fn invoke(spec: &Spec, action: Option<&str>) -> Option<Value> {
    let (prog, args) = spec.command.split_first()?;
    let mut cmd = Command::new(prog);
    cmd.args(args);
    cmd.current_dir(&spec.dir);
    cmd.env("SKYLIGHT_PLUGIN_ID", &spec.id);
    cmd.env("SKYLIGHT_PLUGIN_DIR", &spec.dir);
    if let Some(action) = action {
        cmd.env("SKYLIGHT_ACTION", action);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    serde_json::from_str(text).ok()
}

fn parse_state(spec: &Spec, v: &Value) -> PluginState {
    let name = v["name"].as_str().unwrap_or(&spec.name).to_string();
    let title = v["title"].as_str().unwrap_or(&name).to_string();
    let text = v["text"].as_str().unwrap_or("").to_string();
    let bar = v["bar"].as_str().unwrap_or(&title).to_string();
    let hidden = v["hidden"].as_bool().unwrap_or(false);
    let color = v["color"].as_str().unwrap_or("").to_string();
    let lines = v["lines"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    let actions = v["actions"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let id = x["id"].as_str()?.to_string();
                    let label = x["label"].as_str().unwrap_or(&id).to_string();
                    Some(Action { id, label })
                })
                .collect()
        })
        .unwrap_or_default();
    PluginState { id: spec.id.clone(), name, title, text, bar, lines, actions, color, hidden }
}

fn discover() -> Vec<Spec> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local/share/Skylight/plugins"));
        dirs.push(home.join(".config/Skylight/plugins"));
    }
    // Windows/macOS conventional locations can be added later.
    let mut specs = Vec::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let manifest = path.join("plugin.json");
            if !manifest.is_file() {
                continue;
            }
            if let Some(spec) = load_spec(&path, &manifest) {
                specs.push(spec);
            }
        }
    }
    specs.sort_by(|a, b| a.id.cmp(&b.id));
    specs
}

fn load_spec(dir: &Path, manifest: &Path) -> Option<Spec> {
    let text = fs::read_to_string(manifest).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let id = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("plugin")
        .to_string();
    let name = v["name"].as_str().unwrap_or(&id).to_string();
    let interval = v["interval"].as_u64().unwrap_or(10).max(1);
    let command = parse_command(&v["command"])?;
    Some(Spec {
        id,
        name,
        command,
        dir: dir.to_path_buf(),
        interval: Duration::from_secs(interval),
    })
}

fn parse_command(v: &Value) -> Option<Vec<String>> {
    if let Some(s) = v.as_str() {
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        return Some(vec!["sh".into(), "-c".into(), s.into()]);
    }
    let arr = v.as_array()?;
    let out: Vec<String> = arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
    if out.is_empty() { None } else { Some(out) }
}
