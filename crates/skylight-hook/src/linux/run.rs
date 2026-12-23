//! What `sky` needs from Linux.

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// Keeps this program alive through Ctrl+C. A handler that does nothing, so
/// the command it starts still gets the usual behaviour.
pub(super) fn stay() {
    extern "C" fn ignore(_: i32) {}
    unsafe extern "C" {
        fn signal(number: i32, handler: extern "C" fn(i32)) -> usize;
    }
    // 2 is SIGINT, 3 is SIGQUIT.
    unsafe {
        signal(2, ignore);
        signal(3, ignore);
    }
}

/// Looks a command up like the shell does.
pub(super) fn find(program: &OsString) -> Option<PathBuf> {
    let runs = |p: &PathBuf| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    let given = PathBuf::from(program);
    if given.components().count() > 1 {
        return runs(&given).then_some(given);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|f| f.join(&given)).find(runs)
}
