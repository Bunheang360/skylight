//! Through a socket in the user's own runtime folder, and `/proc`.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// Where the running island listens.
pub fn socket() -> PathBuf {
    let private = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute());
    match private {
        Some(folder) => folder.join("skylight.sock"),
        // Without one, a name that other users do not share.
        None => std::env::temp_dir().join(format!("skylight-{}.sock", user())),
    }
}

fn user() -> u32 {
    std::fs::metadata("/proc/self").map_or(0, |m| std::os::unix::fs::MetadataExt::uid(&m))
}

/// Delivers one line and returns the connection.
pub fn open(message: &str) -> Option<UnixStream> {
    let path = socket();
    // In a shared folder, another user could have set the trap first.
    let owner = std::fs::metadata(&path).ok().map(|m| std::os::unix::fs::MetadataExt::uid(&m))?;
    if owner != user() {
        return None;
    }
    let mut line = UnixStream::connect(path).ok()?;
    line.set_write_timeout(Some(Duration::from_millis(400))).ok()?;
    line.write_all(format!("{message}\n").as_bytes()).ok()?;
    Some(line)
}

/// Parent processes, nearest first, so the island can find the terminal.
pub fn ancestors() -> Vec<u32> {
    let parent = |pid: u32| -> Option<u32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // The name before it may hold anything, brackets included.
        stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
    };
    let mut chain: Vec<u32> = vec![];
    let mut pid = std::process::id();
    // The first process of all owns nothing of interest.
    while let Some(up) = parent(pid).filter(|p| *p > 1 && !chain.contains(p)) {
        chain.push(up);
        pid = up;
    }
    chain
}
