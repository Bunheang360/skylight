//! What `sky` needs from Windows.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Keeps this program alive through Ctrl+C.
pub(super) fn stay() {
    unsafe { SetConsoleCtrlHandler(Some(keep), 1) };
}

unsafe extern "system" fn keep(_: u32) -> i32 {
    1
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetConsoleCtrlHandler(handler: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
}

/// Looks a command up like the shell does, including scripts such as .cmd.
pub(super) fn find(program: &OsString) -> Option<PathBuf> {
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
