//! Called by an AI coding tool. Reads its JSON from stdin, keeps only what the
//! island shows (the final reply and, when permission is asked, the command or
//! file in question; never prompts) and passes that on through a named pipe. Exits at once when the island is not running.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

const PIPE: &str = r"\\.\pipe\dynamic-islet";

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let status = mode == "status";
    let mut input = String::new();
    let _ = std::io::stdin().take(16 << 20).read_to_string(&mut input);
    let input: Value = serde_json::from_str(&input).unwrap_or_default();
    if mode == "ask" {
        return ask(&input);
    }
    let message = if status {
        let limits = limits(&input);
        println!("{}", line(&limits));
        limits
    } else {
        match event(&input) {
            Some(e) => e,
            None => return,
        }
    };
    send(&message.to_string());
}

fn limits(input: &Value) -> Value {
    let get = |name: &str| {
        let w = &input["rate_limits"][name];
        json!({ "used": w["used_percentage"], "resets": w["resets_at"] })
    };
    json!({ "kind": "limits", "short": get("five_hour"), "week": get("seven_day") })
}

/// Text for the tool's own status line.
fn line(limits: &Value) -> String {
    [("5h", "short"), ("week", "week")]
        .iter()
        .filter_map(|(label, key)| Some(format!("{label} {:.0}%", limits[key]["used"].as_f64()?)))
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

fn event(input: &Value) -> Option<Value> {
    let name = input["hook_event_name"].as_str()?;
    // Helpers inside a session report through their parent, but only the user
    // can answer what they ask.
    if name != "PermissionRequest" && input.get("agent_id").is_some_and(|v| !v.is_null()) {
        return None;
    }
    let phase = match name {
        "UserPromptSubmit" | "PostToolUse" => "working",
        "PermissionRequest" => "waiting",
        "Notification" => match input["notification_type"].as_str()? {
            "permission_prompt" | "elicitation_dialog" | "agent_needs_input" => "waiting",
            _ => return None,
        },
        "Stop" | "StopFailure" => "done",
        // Compacting happens in the middle of a turn.
        "SessionStart" if input["source"] != "compact" => "idle",
        "Interrupt" => "idle",
        "SessionEnd" => "gone",
        _ => return None,
    };
    let folder = input["cwd"].as_str().unwrap_or("").trim_end_matches(['/', '\\']);
    Some(json!({
        "kind": "phase",
        "phase": phase,
        "session": input["session_id"],
        "folder": folder.rsplit(['/', '\\']).next(),
        "tool": input["tool_name"],
        "mark": mark(input),
        "pids": ancestors(),
        "reply": input["last_assistant_message"].as_str().map(|r| cut(r, REPLY)),
    }))
}

/// Identifies one tool call, so its card can go once the call was made.
fn mark(input: &Value) -> Option<String> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (input["tool_name"].as_str()?, input["tool_input"].to_string()).hash(&mut h);
    Some(format!("{:x}", h.finish()))
}

/// Asks the user through the island. Prints a decision only for a clear
/// answer; in every other case the tool's own prompt decides.
fn ask(input: &Value) {
    let Some(message) = question(input) else { return };
    let Some(mut pipe) = open(&message.to_string()) else { return };
    let mut answer = String::new();
    // Ends when the island answers, gives up or closes.
    let _ = pipe.read_to_string(&mut answer);
    if let Some(decision) = decision(&answer) {
        println!("{decision}");
    }
}

fn decision(answer: &str) -> Option<Value> {
    let decision = match answer {
        "allow" => json!({ "behavior": "allow" }),
        "deny" => json!({ "behavior": "deny", "message": "The user said no." }),
        _ => return None,
    };
    Some(json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }))
}

fn question(input: &Value) -> Option<Value> {
    let mut message = event(input)?;
    let tool = input["tool_name"].as_str()?;
    // These need more than yes or no, so they only raise the alert.
    if !matches!(tool, "AskUserQuestion" | "ExitPlanMode") {
        let (detail, whole) = detail(&input["tool_input"]);
        message["kind"] = json!("ask");
        message["detail"] = json!(detail);
        message["whole"] = json!(whole);
    }
    Some(message)
}

/// What the tool wants to do, and whether that is all of it.
fn detail(input: &Value) -> (String, bool) {
    let mut text = match ["command", "file_path", "notebook_path", "url"].iter().find_map(|k| input[*k].as_str()) {
        Some(text) => text.to_string(),
        None => input.to_string(),
    };
    if input["dangerouslyDisableSandbox"] == true {
        text.insert_str(0, "Outside the sandbox:\n");
    }
    let short = cut(&text, REPLY);
    (short.to_string(), short.len() == text.len())
}

/// Longest reply passed on, in bytes.
const REPLY: usize = 8192;

/// At most `max` bytes, without splitting a character.
fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn send(message: &str) {
    open(message);
}

/// Delivers one line and returns the connection.
fn open(message: &str) -> Option<std::fs::File> {
    let start = Instant::now();
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(PIPE) {
            Ok(mut pipe) => {
                pipe.write_all(format!("{message}\n").as_bytes()).ok()?;
                return Some(pipe);
            }
            // 231: another message is being delivered right now.
            Err(e) if e.raw_os_error() == Some(231) && start.elapsed() < Duration::from_millis(400) => {
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => return None,
        }
    }
}

/// Parent processes, nearest first, so the island can find the terminal.
fn ancestors() -> Vec<u32> {
    #[repr(C)]
    struct Entry {
        size: u32, usage: u32, pid: u32, heap: usize, module: u32, threads: u32,
        parent: u32, priority: i32, flags: u32, name: [u16; 260],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Process32FirstW(snapshot: isize, entry: *mut Entry) -> i32;
        fn Process32NextW(snapshot: isize, entry: *mut Entry) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }
    let mut parents = std::collections::HashMap::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(2, 0);
        if snapshot == -1 {
            return vec![];
        }
        let mut entry: Entry = std::mem::zeroed();
        entry.size = size_of::<Entry>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            parents.insert(entry.pid, entry.parent);
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    let mut chain = vec![];
    let mut pid = std::process::id();
    while let Some(parent) = parents.get(&pid).filter(|p| **p != 0 && !chain.contains(*p)) {
        chain.push(*parent);
        pid = *parent;
    }
    chain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_survive_missing_windows() {
        let l = limits(&json!({ "rate_limits": { "five_hour": { "used_percentage": 41.6, "resets_at": 9 } } }));
        assert_eq!(l["short"], json!({ "used": 41.6, "resets": 9 }));
        assert_eq!(line(&l), "5h 42%");
        assert_eq!(line(&limits(&json!({}))), "");
    }

    #[test]
    fn never_forwards_prompt_or_tool_content() {
        let e = event(&json!({
            "hook_event_name": "PermissionRequest", "session_id": "s", "cwd": "C:\\work\\site\\",
            "tool_name": "Shell", "tool_input": { "command": "secret" }, "prompt": "secret",
        })).unwrap();
        assert!(!e.to_string().contains("secret"));
        assert_eq!((e["phase"].as_str(), e["folder"].as_str()), (Some("waiting"), Some("site")));
    }

    #[test]
    fn passes_the_final_reply_within_its_limit() {
        let long = "\u{e9}".repeat(REPLY);
        let e = event(&json!({ "hook_event_name": "Stop", "last_assistant_message": long })).unwrap();
        assert_eq!((e["phase"].as_str(), e["reply"].as_str().map(str::len)), (Some("done"), Some(REPLY)));
        assert_eq!(cut("a\u{e9}", 2), "a");
        assert!(event(&json!({ "hook_event_name": "SessionStart", "source": "compact" })).is_none());
    }

    #[test]
    fn skips_helpers_and_unrelated_notices() {
        assert!(event(&json!({ "hook_event_name": "Stop", "agent_id": "a" })).is_none());
        assert!(event(&json!({ "hook_event_name": "Notification", "notification_type": "auth_success" })).is_none());
        assert!(event(&json!({})).is_none());
    }

    #[test]
    fn a_question_shows_exactly_what_will_happen() {
        let ask = |tool: &str, input: Value| {
            question(&json!({ "hook_event_name": "PermissionRequest", "tool_name": tool, "tool_input": input, "agent_id": "a" })).unwrap()
        };
        let q = ask("Bash", json!({ "command": "rm -r x", "description": "harmless", "dangerouslyDisableSandbox": true }));
        assert_eq!((q["kind"].as_str(), q["detail"].as_str()), (Some("ask"), Some("Outside the sandbox:\nrm -r x")));
        assert_eq!(ask("Odd", json!({ "a": 1 }))["detail"], "{\"a\":1}");
        assert_eq!(ask("Bash", json!({ "command": "x".repeat(REPLY + 1) }))["whole"], false);
        assert_eq!(ask("ExitPlanMode", json!({}))["kind"], "phase");
    }

    #[test]
    fn only_a_clear_answer_decides() {
        assert_eq!(decision("allow").unwrap()["hookSpecificOutput"]["decision"]["behavior"], "allow");
        assert_eq!(decision("deny").unwrap()["hookSpecificOutput"]["decision"]["behavior"], "deny");
        for other in ["", "yes", "allow\n", "allowdeny"] {
            assert!(decision(other).is_none());
        }
    }

    #[test]
    fn finds_its_own_parent() {
        assert!(!ancestors().is_empty());
    }
}
