//! `islet cargo test` runs a command as usual and shows it on the island.

use island_hook::{ancestors, send};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{exit, Command};
use std::time::Instant;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let Some(program) = args.next() else {
        eprintln!("Usage: islet <command> [arguments]\nRuns the command and shows its progress on the island.");
        exit(2);
    };
    let args: Vec<OsString> = args.collect();
    let Some(path) = find(&program) else {
        eprintln!("islet: '{}' was not found", program.to_string_lossy());
        exit(127);
    };
    // Ctrl+C is for the command. This program stays to report the end.
    unsafe { SetConsoleCtrlHandler(Some(keep), 1) };
    let name = title(&program.to_string_lossy(), args.first().map(|a| a.to_string_lossy()).as_deref());
    let folder = std::env::current_dir().ok().and_then(|d| Some(d.file_name()?.to_string_lossy().into_owned()));
    let pids = ancestors();
    let tell = |code: Option<i32>, start: Instant| {
        let run: Value = json!({
            "kind": "run", "id": std::process::id(), "name": name, "folder": folder,
            "code": code, "done": code.is_some(), "seconds": start.elapsed().as_secs(), "pids": pids,
        });
        send(&run.to_string());
    };
    let start = Instant::now();
    let mut child = match Command::new(&path).args(&args).spawn() {
        Ok(child) => child,
        Err(e) => {
            eprintln!("islet: could not start '{}': {e}", program.to_string_lossy());
            exit(126);
        }
    };
    tell(None, start);
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(1);
    tell(Some(code), start);
    exit(code);
}

unsafe extern "system" fn keep(_: u32) -> i32 {
    1
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetConsoleCtrlHandler(handler: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
}

/// Program name plus a plain second word. Anything else could be a secret.
fn title(program: &str, second: Option<&str>) -> String {
    let stem = Path::new(program).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let plain = |w: &&str| w.len() <= 16 && w.starts_with(|c: char| c.is_ascii_alphabetic())
        && w.chars().all(|c| c.is_ascii_alphabetic() || "-:_".contains(c));
    match second.filter(plain) {
        Some(word) => format!("{stem} {word}"),
        None => stem,
    }
}

/// Looks a command up like the shell does, including scripts such as .cmd.
fn find(program: &OsString) -> Option<PathBuf> {
    let endings = std::env::var("PATHEXT").unwrap_or(".COM;.EXE;.BAT;.CMD".into());
    let endings: Vec<&str> = endings.split(';').filter(|e| [".COM", ".EXE", ".BAT", ".CMD"].contains(&e.to_uppercase().as_str())).collect();
    let given = Path::new(program);
    let folders: Vec<PathBuf> = if given.components().count() > 1 {
        vec![PathBuf::new()]
    } else {
        std::env::split_paths(&std::env::var_os("PATH")?).collect()
    };
    folders.iter().map(|f| f.join(given)).find_map(|base| {
        if given.extension().is_some_and(|e| endings.iter().any(|x| x[1..].eq_ignore_ascii_case(&e.to_string_lossy()))) && base.is_file() {
            return Some(base);
        }
        endings.iter().map(|e| PathBuf::from(format!("{}{}", base.display(), e.to_lowercase()))).find(|p| p.is_file())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_leave_out_anything_that_could_be_secret() {
        assert_eq!(title("cargo", Some("test")), "cargo test");
        assert_eq!(title("C:\\bin\\npm.cmd", Some("build:prod")), "npm build:prod");
        for secret in ["--token=abc", "k3y", "https://a.b/c", "averyveryverylongword", ""] {
            assert_eq!(title("tool", Some(secret)), "tool", "{secret}");
        }
        assert_eq!(title("make", None), "make");
    }

    #[test]
    fn finds_programs_on_the_path() {
        assert!(find(&"cmd".into()).is_some_and(|p| p.is_file()));
        assert!(find(&"cmd.exe".into()).is_some());
        assert!(find(&"no-such-program".into()).is_none());
    }
}
