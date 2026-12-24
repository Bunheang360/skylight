//! Adds this app's hooks to the AI tools' settings, and removes them.

use crate::sources::ai::{home, AGENT, HOOKED, LOGGED, TOOLS};
use serde_json::{json, Map, Value};
use std::{fs, io, path::{Path, PathBuf}};

const MARK: &str = "skylight-hook";
const HOOK: &str = if cfg!(windows) { "skylight-hook.exe" } else { "skylight-hook" };
/// The same from when the app was called Dynamic Islet.
const OLD: &str = "island-hook";
const EVENTS: [&str; 9] = [
    "SessionStart", "UserPromptSubmit", "PostToolUse", "PermissionRequest", "Notification", "Stop", "StopFailure",
    "Interrupt", "SessionEnd",
];
/// Our entry where a file has one entry for each program.
const OURS: &str = "skylight";
/// How long a tool lets the user think, and a finished session stay open for a
/// reply, in seconds. The island gives up a little earlier.
const ASKS: u32 = 300;
const REPLIES: u32 = 3600;
/// What the terminal says when a reply comes in, in place of "Stop hook feedback".
/// Versions that do not know the setting ignore it.
const REPLIED: &str = "Reply from Skylight";

fn settings(tool: usize) -> PathBuf {
    home().join(match tool {
        0 => ".claude/settings.json",
        1 => ".codex/hooks.json",
        _ => ".gemini/config/hooks.json",
    })
}

/// False when the tool is not installed, so there is nothing to connect.
pub fn available(tool: usize) -> bool {
    match tool {
        0 => home().join(HOOKED).is_dir(),
        1 => home().join(LOGGED).is_dir(),
        // The same tool as an app, for the terminal and as an editor.
        _ => ["", "-cli", "-ide"].iter().any(|kind| home().join(format!("{AGENT}{kind}")).is_dir()),
    }
}

pub fn connected(tool: usize) -> bool {
    fs::read_to_string(settings(tool)).is_ok_and(|s| s.contains(MARK))
}

/// Whether anything of ours is there, under the old name too.
pub fn present(tool: usize) -> bool {
    fs::read_to_string(settings(tool)).is_ok_and(|s| s.contains(MARK) || s.contains(OLD))
}

/// Connects a tool, or brings the entries of an older version up to date.
/// `commands` also asks before each command, for the tool where that is a choice.
pub fn renew(tool: usize, commands: bool) -> io::Result<()> {
    let text = fs::read_to_string(settings(tool)).unwrap_or_default();
    let current = serde_json::from_str::<Map<String, Value>>(text.trim_start_matches('\u{feff}')).is_ok_and(|now| {
        let mut new = now.clone();
        remove(&mut new);
        add(&mut new, &target().to_string_lossy().replace('\\', "/"), tool, commands).is_ok() && new == now
    });
    if !current {
        return set(tool, true, commands);
    }
    // Elsewhere an installer brings a newer hook program; on a Mac the app does.
    #[cfg(target_os = "macos")]
    place()?;
    Ok(())
}

pub fn set(tool: usize, on: bool, commands: bool) -> io::Result<()> {
    let exe = if on { Some(place()?) } else { None };
    write(&settings(tool), exe.as_deref(), tool, commands)
}

/// Takes our entries out of every tool.
pub fn leave() {
    for tool in (0..TOOLS.len()).filter(|t| present(*t)) {
        let _ = set(tool, false, false);
    }
}

/// Rewrites one settings file, with our entries for `exe` or without them.
fn write(path: &Path, exe: Option<&str>, tool: usize, commands: bool) -> io::Result<()> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if exe.is_none() {
                return Ok(());
            }
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            "{}".into()
        }
        Err(e) => return Err(e),
    };
    // Some editors put an invisible mark at the start.
    let body = text.trim_start_matches('\u{feff}');
    // Refuse to touch a file we cannot fully understand.
    let mut all: Map<String, Value> = if body.trim().is_empty() { Map::new() } else { serde_json::from_str(body)? };
    remove(&mut all);
    if let Some(exe) = exe {
        add(&mut all, exe, tool, commands)?;
        // Not over the copy from before we first came.
        if path.exists() && !text.contains(MARK) {
            fs::write(path.with_extension("json.before-skylight"), &text)?;
        }
    }
    let new = path.with_extension("json.skylight-new");
    fs::write(&new, serde_json::to_string_pretty(&all)? + "\n")?;
    fs::rename(new, path)
}

/// Where the hook program comes from: the folder this program is in.
fn source() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(HOOK))
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
/// False when the hook program is missing, so this is not a whole copy.
pub fn complete() -> bool {
    source().is_ok_and(|hook| hook.exists())
}

/// Where the tools find the hook program.
fn target() -> PathBuf {
    #[cfg(windows)]
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    #[cfg(target_os = "macos")]
    let base = crate::boot::folder();
    #[cfg(target_os = "linux")]
    let base = crate::boot::folder("XDG_DATA_HOME", ".local/share");
    base.join("Skylight").join(HOOK)
}

/// Copies the hook program somewhere stable and returns its path.
fn place() -> io::Result<String> {
    let to = target();
    if let Some(base) = to.parent() {
        fs::create_dir_all(base)?;
    }
    let from = source()?;
    // Copying fails while the program runs, so leave an equal one alone.
    if fs::read(&from)? != fs::read(&to).unwrap_or_default() {
        // Linux refuses to write over a program that runs, but not to replace
        // it, and on a Mac writing into one that was run breaks its signature.
        #[cfg(not(windows))]
        let _ = fs::remove_file(&to);
        fs::copy(from, &to)?;
    }
    Ok(to.to_string_lossy().replace('\\', "/"))
}

fn add(all: &mut Map<String, Value>, exe: &str, tool: usize, commands: bool) -> io::Result<()> {
    let odd = || io::Error::other("unexpected settings layout");
    // For tools that take one line instead of a program and its arguments.
    let line = |mode: &str| if exe.contains(' ') { format!("\"{exe}\" {mode}") } else { format!("{exe} {mode}") };
    let run = |mode: &str, time: u32| json!({ "type": "command", "command": line(&format!("{mode} {tool}")), "timeout": time });
    if tool == 2 {
        let asks = if commands { "^(ask_question|run_command)$" } else { "^ask_question$" };
        all.insert(OURS.into(), json!({
            "PreInvocation": [run("event", 5)],
            "PreToolUse": [{ "matcher": asks, "hooks": [run("ask", ASKS)] }],
            "Stop": [run("reply", ASKS)],
        }));
        return Ok(());
    }
    let hooks = all.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or_else(odd)?;
    let mut push = |event: &str, group: Value| {
        hooks.entry(event).or_insert_with(|| json!([])).as_array_mut().ok_or_else(odd).map(|list| list.push(group))
    };
    if tool == 1 {
        // Its log tells the rest.
        push("PermissionRequest", json!({ "hooks": [run("ask", ASKS)] }))?;
        return push("PreToolUse", json!({ "matcher": "^request_user_input$", "hooks": [run("ask", ASKS)] }));
    }
    for event in EVENTS {
        let entry = match event {
            // Only this one makes the tool wait for an answer.
            "PermissionRequest" => json!({ "type": "command", "command": exe, "args": ["ask"], "timeout": ASKS }),
            // Stays in the background, and wakes the session with a reply.
            "Stop" => json!({ "type": "command", "command": exe, "args": ["reply"], "asyncRewake": true, "rewakeSummary": REPLIED, "timeout": REPLIES }),
            _ => json!({ "type": "command", "command": exe, "args": ["event"], "async": true }),
        };
        push(event, json!({ "hooks": [entry] }))?;
    }
    // Never replace a status line the user made.
    if !all.contains_key("statusLine") {
        all.insert("statusLine".into(), json!({ "type": "command", "command": line("status") }));
    }
    Ok(())
}

fn remove(all: &mut Map<String, Value>) {
    if all.get(OURS).is_some_and(|o| o.to_string().contains(MARK)) {
        all.shift_remove(OURS);
    }
    let ours = |v: &Value| v["command"].as_str().is_some_and(|c| c.contains(MARK) || c.contains(OLD));
    if let Some(hooks) = all.get_mut("hooks").and_then(Value::as_object_mut) {
        let before = hooks.len();
        hooks.retain(|_, list| {
            let Some(list) = list.as_array_mut() else { return true };
            let had = list.len();
            list.retain(|group| !group["hooks"].as_array().is_some_and(|h| !h.is_empty() && h.iter().all(ours)));
            !list.is_empty() || had == 0
        });
        if hooks.is_empty() && before > 0 {
            all.shift_remove("hooks");
        }
    }
    if all.get("statusLine").is_some_and(ours) {
        all.shift_remove("statusLine");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn adding_then_removing_restores_everything() {
        let mine = object(json!({
            "theme": "dark",
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "my-own" }] }] },
            "statusLine": { "type": "command", "command": "my-line" }
        }));
        let mut all = mine.clone();
        add(&mut all, "C:/x/skylight-hook.exe", 0, false).unwrap();
        assert_eq!(all["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(all["statusLine"]["command"], "my-line");
        remove(&mut all);
        assert_eq!(all, mine);
    }

    #[test]
    fn file_round_trip_keeps_a_copy_and_refuses_broken_files() {
        let dir = std::env::temp_dir().join(format!("skylight-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        let mine = "{\n  \"theme\": \"dark\"\n}\n";
        fs::write(&file, mine).unwrap();
        write(&file, Some("C:/x/skylight-hook.exe"), 0, false).unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains(MARK));
        assert_eq!(fs::read_to_string(dir.join("settings.json.before-skylight")).unwrap(), mine);
        write(&file, None, 0, false).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), mine);
        for odd in ["", "\u{feff}{}"] {
            fs::write(&file, odd).unwrap();
            write(&file, Some("C:/x/skylight-hook.exe"), 0, false).unwrap();
            assert!(fs::read_to_string(&file).unwrap().contains(MARK));
        }
        fs::write(&file, "{ // not plain json").unwrap();
        assert!(write(&file, Some("x/skylight-hook.exe"), 0, false).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{ // not plain json");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn entries_from_the_old_name_are_replaced() {
        let mine = object(json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "my-own" }] }] } }));
        let (mut old, mut new) = (mine.clone(), mine.clone());
        add(&mut old, "C:/x/island-hook.exe", 0, false).unwrap();
        add(&mut new, "C:/y/skylight-hook.exe", 0, false).unwrap();
        remove(&mut old);
        assert_eq!(old, mine);
        add(&mut old, "C:/y/skylight-hook.exe", 0, false).unwrap();
        assert_eq!(old, new);
    }

    #[test]
    fn works_on_empty_settings_and_never_doubles() {
        let mut all = Map::new();
        for _ in 0..2 {
            remove(&mut all);
            add(&mut all, "C:/x/skylight-hook.exe", 0, false).unwrap();
        }
        assert_eq!(all["hooks"].as_object().unwrap().len(), EVENTS.len());
        assert_eq!(all["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert_eq!(all["hooks"]["Stop"][0]["hooks"][0]["rewakeSummary"], REPLIED);
        remove(&mut all);
        assert!(all.is_empty());
    }

    #[test]
    fn every_tool_gets_its_own_entries_and_loses_only_those() {
        let mine = [
            json!({ "theme": "dark" }),
            json!({ "description": "mine", "hooks": { "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "my-own" }] }] } }),
            json!({ "lint": { "Stop": [{ "command": "my-own" }] } }),
        ];
        for (tool, mine) in mine.into_iter().map(object).enumerate() {
            let mut all = mine.clone();
            add(&mut all, "C:/a b/skylight-hook.exe", tool, false).unwrap();
            assert!(Value::Object(all.clone()).to_string().contains("ask"));
            remove(&mut all);
            assert_eq!(all, mine);
        }
    }

    #[test]
    fn nothing_is_made_for_a_tool_that_was_never_connected() {
        let file = std::env::temp_dir().join(format!("skylight-none-{}", std::process::id())).join("hooks.json");
        write(&file, None, 1, false).unwrap();
        assert!(!file.parent().unwrap().exists());
    }

    #[test]
    fn commands_are_asked_about_only_when_wanted() {
        for commands in [false, true] {
            let mut all = Map::new();
            add(&mut all, "C:/x/skylight-hook.exe", 2, commands).unwrap();
            assert_eq!(all[OURS]["PreToolUse"][0]["matcher"].as_str().unwrap().contains("run_command"), commands);
        }
    }
}
