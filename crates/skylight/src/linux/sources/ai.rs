//! The hook program talks through a socket only this user can reach.

use super::hear;
use crate::sources::apps::stem;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// Where the tools keep their folders.
pub(super) const HOME: &str = "HOME";

/// What a running process is called. The name it gave itself, since some
/// tools install their program under a version number.
pub(super) fn called(pid: u32) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|n| n.trim().to_string())
}

/// Connection to a waiting hook.
pub(super) struct Line(UnixStream);

impl Line {
    /// One that nobody waits on.
    #[cfg(test)]
    pub(super) fn nobody() -> Self {
        Self(UnixStream::pair().unwrap().0)
    }

    pub(super) fn say(self, text: String) {
        let mut line = self.0;
        // The other side reads at its own pace.
        std::thread::spawn(move || line.write_all(text.as_bytes()));
    }

    /// True while the hook still waits.
    pub(super) fn waiting(&self) -> bool {
        let mut byte = 0u8;
        let got = unsafe {
            libc::recv(self.0.as_raw_fd(), (&raw mut byte).cast(), 1, libc::MSG_PEEK | libc::MSG_DONTWAIT)
        };
        // Zero is a closed connection; an error other than "nothing yet" too.
        got > 0 || (got < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock)
    }
}

/// Commands never open a window here.
pub(super) fn quiet(_: &mut std::process::Command) {}

/// Reads one line from each connection of the hook program.
pub(super) fn listen() {
    let mut saved = vec![];
    let Some(socket) = crate::boot::socket() else { return };
    for connection in socket.incoming() {
        let Ok(connection) = connection else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        // A caller that says nothing must not hold up the next one.
        let _ = connection.set_read_timeout(Some(Duration::from_millis(500)));
        let _ = connection.set_write_timeout(Some(Duration::from_millis(500)));
        let mut text = vec![];
        let Ok(reader) = connection.try_clone() else { continue };
        let _ = BufReader::new(reader.take(65536)).read_until(b'\n', &mut text);
        // Another start of the island passes on what it wanted this way.
        if crate::boot::command(&text) {
            continue;
        }
        hear(text, Line(connection), &mut saved);
    }
}

/// Parent of a process.
fn parent(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name before it may hold anything, brackets included.
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

/// Processes called `name`, each followed by the ones above it.
pub(super) fn running(name: &str) -> Vec<u32> {
    let entries = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let pids = entries.filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok());
    let found: Vec<u32> = pids.filter(|p| called(*p).is_some_and(|n| stem(&n) == name)).collect();
    let mut parents = HashMap::new();
    let mut chain = vec![];
    for mut pid in found {
        // The first process of all owns nothing of interest.
        while pid > 1 && !chain.contains(&pid) {
            chain.push(pid);
            pid = *parents.entry(pid).or_insert_with(|| parent(pid).unwrap_or(0));
        }
    }
    chain
}
