//! Adds this app's hooks to the hooked AI tool's settings, and removes them.

use crate::sources::ai::{home, HOOKED};
use serde_json::{json, Map, Value};
use std::{fs, io, path::{Path, PathBuf}};

const MARK: &str = "skylight-hook";
/// The same from when the app was called Dynamic Islet.
const OLD: &str = "island-hook";
const EVENTS: [&str; 9] = [
    "SessionStart", "UserPromptSubmit", "PostToolUse", "PermissionRequest", "Notification", "Stop", "StopFailure",
    "Interrupt", "SessionEnd",
];

fn settings() -> PathBuf {
    home().join(HOOKED).join("settings.json")
}

/// False when the tool is not installed, so there is nothing to connect.
pub fn available() -> bool {
    home().join(HOOKED).is_dir()
}

pub fn connected() -> bool {
    fs::read_to_string(settings()).is_ok_and(|s| s.contains(MARK))
}

/// Whether anything of ours is there, under the old name too.
pub fn present() -> bool {
    fs::read_to_string(settings()).is_ok_and(|s| s.contains(MARK) || s.contains(OLD))
}

pub fn set(on: bool) -> io::Result<()> {
    let exe = if on { Some(place()?) } else { None };
    write(&settings(), exe.as_deref())
}

/// Rewrites one settings file, with our entries for `exe` or without them.
fn write(path: &Path, exe: Option<&str>) -> io::Result<()> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => "{}".into(),
        Err(e) => return Err(e),
    };
    // Some editors put an invisible mark at the start.
    let body = text.trim_start_matches('\u{feff}');
    // Refuse to touch a file we cannot fully understand.
    let mut all: Map<String, Value> = if body.trim().is_empty() { Map::new() } else { serde_json::from_str(body)? };
    remove(&mut all);
    if let Some(exe) = exe {
        add(&mut all, exe)?;
        if path.exists() {
            fs::write(path.with_extension("json.before-skylight"), &text)?;
        }
    }
    let new = path.with_extension("json.skylight-new");
    fs::write(&new, serde_json::to_string_pretty(&all)? + "\n")?;
    fs::rename(new, path)
}

/// Where the hook program comes from: the folder this program is in.
fn source() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("skylight-hook.exe"))
}

/// False when the hook program is missing, so this is not a whole copy.
pub fn complete() -> bool {
    source().is_ok_and(|hook| hook.exists())
}

/// Copies the hook program somewhere stable and returns its path.
fn place() -> io::Result<String> {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Skylight");
    fs::create_dir_all(&base)?;
    let to = base.join("skylight-hook.exe");
    let from = source()?;
    // Copying fails while the program runs, so leave an equal one alone.
    if fs::read(&from)? != fs::read(&to).unwrap_or_default() {
        fs::copy(from, &to)?;
    }
    Ok(to.to_string_lossy().replace('\\', "/"))
}

fn add(all: &mut Map<String, Value>, exe: &str) -> io::Result<()> {
    let odd = || io::Error::other("unexpected settings layout");
    let hooks = all.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or_else(odd)?;
    for event in EVENTS {
        let list = hooks.entry(event).or_insert_with(|| json!([])).as_array_mut().ok_or_else(odd)?;
        // Only this one waits for an answer.
        let entry = if event == "PermissionRequest" {
            json!({ "type": "command", "command": exe, "args": ["ask"], "timeout": 90 })
        } else {
            json!({ "type": "command", "command": exe, "args": ["event"], "async": true })
        };
        list.push(json!({ "hooks": [entry] }));
    }
    // Never replace a status line the user made.
    if !all.contains_key("statusLine") {
        all.insert("statusLine".into(), json!({ "type": "command", "command": if exe.contains(' ') { format!("\"{exe}\" status") } else { format!("{exe} status") } }));
    }
    Ok(())
}

fn remove(all: &mut Map<String, Value>) {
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
        add(&mut all, "C:/x/skylight-hook.exe").unwrap();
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
        write(&file, Some("C:/x/skylight-hook.exe")).unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains(MARK));
        assert_eq!(fs::read_to_string(dir.join("settings.json.before-skylight")).unwrap(), mine);
        write(&file, None).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), mine);
        for odd in ["", "\u{feff}{}"] {
            fs::write(&file, odd).unwrap();
            write(&file, Some("C:/x/skylight-hook.exe")).unwrap();
            assert!(fs::read_to_string(&file).unwrap().contains(MARK));
        }
        fs::write(&file, "{ // not plain json").unwrap();
        assert!(write(&file, Some("x/skylight-hook.exe")).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{ // not plain json");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn entries_from_the_old_name_are_replaced() {
        let mine = object(json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "my-own" }] }] } }));
        let (mut old, mut new) = (mine.clone(), mine.clone());
        add(&mut old, "C:/x/island-hook.exe").unwrap();
        add(&mut new, "C:/y/skylight-hook.exe").unwrap();
        remove(&mut old);
        assert_eq!(old, mine);
        add(&mut old, "C:/y/skylight-hook.exe").unwrap();
        assert_eq!(old, new);
    }

    #[test]
    fn works_on_empty_settings_and_never_doubles() {
        let mut all = Map::new();
        for _ in 0..2 {
            remove(&mut all);
            add(&mut all, "C:/x/skylight-hook.exe").unwrap();
        }
        assert_eq!(all["hooks"].as_object().unwrap().len(), EVENTS.len());
        assert_eq!(all["hooks"]["Stop"].as_array().unwrap().len(), 1);
        remove(&mut all);
        assert!(all.is_empty());
    }
}
