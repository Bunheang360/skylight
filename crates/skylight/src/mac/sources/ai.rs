//! The Mac side of the AI tools: a socket only this user can open, where
//! Windows has a named pipe, and the list of processes.

use super::hear;
use crate::sources::apps::{exe, stem};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

/// Where the tools keep their folders.
pub(super) const HOME: &str = "HOME";

/// What a running process is called. The name it gave itself, since some
/// tools install their program under a version number.
pub(super) fn called(pid: u32) -> Option<String> {
    unsafe extern "C" {
        fn proc_name(pid: i32, buffer: *mut u8, size: u32) -> i32;
    }
    let mut name = [0u8; 64];
    let length = unsafe { proc_name(pid as i32, name.as_mut_ptr(), name.len() as u32) };
    if length > 0 {
        return Some(String::from_utf8_lossy(&name[..length as usize]).into_owned());
    }
    exe(pid)
}

/// Commands never open a window here.
pub(super) fn quiet(_: &mut std::process::Command) {}

/// Connection to a waiting hook.
pub(super) struct Line(Option<UnixStream>);

impl Line {
    pub(super) fn say(self, text: String) {
        // The other side reads at its own pace. Closing ends the answer.
        std::thread::spawn(move || {
            if let Some(mut line) = self.0 {
                let _ = line.write_all(text.as_bytes());
            }
        });
    }

    /// One that nobody waits on.
    #[cfg(test)]
    pub(super) fn nobody() -> Self {
        Line(None)
    }

    /// True while the hook still waits.
    pub(super) fn waiting(&self) -> bool {
        unsafe extern "C" {
            fn recv(socket: i32, buffer: *mut u8, size: usize, flags: i32) -> isize;
        }
        /// Look without taking, and without waiting.
        const PEEK: i32 = 0x2 | 0x80;
        let Some(line) = &self.0 else { return false };
        let mut byte = 0u8;
        match unsafe { recv(line.as_raw_fd(), &mut byte, 1, PEEK) } {
            // The other side closed.
            0 => false,
            n if n > 0 => true,
            _ => std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock,
        }
    }
}

/// Where the hook program connects.
fn open() -> Option<UnixListener> {
    let folder = crate::boot::own();
    std::fs::create_dir_all(&folder).ok()?;
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).ok()?;
    let path = folder.join("skylight.sock");
    // Only one island runs, so what is there was left behind.
    let _ = std::fs::remove_file(&path);
    let socket = UnixListener::bind(&path).ok()?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).ok()?;
    Some(socket)
}

/// Reads one line from each connection of the hook program.
pub(super) fn listen() {
    let Some(socket) = open() else { return };
    let mut saved = vec![];
    for connection in socket.incoming() {
        let Ok(mut line) = connection else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        // One that says nothing must not hold up the others.
        let _ = line.set_read_timeout(Some(Duration::from_secs(1)));
        let (mut text, mut part) = (vec![], [0u8; 2048]);
        while text.len() < 65536 && !text.ends_with(b"\n") {
            match line.read(&mut part) {
                Ok(0) | Err(_) => break,
                Ok(read) => text.extend_from_slice(&part[..read]),
            }
        }
        hear(text, Line(Some(line)), &mut saved);
    }
}

fn parent(pid: u32) -> Option<u32> {
    unsafe extern "C" {
        fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut u32, size: i32) -> i32;
    }
    // The basic information, whose fifth number is the parent.
    let mut info = [0u32; 34];
    let size = size_of_val(&info) as i32;
    let read = unsafe { proc_pidinfo(pid as i32, 3, 0, info.as_mut_ptr(), size) };
    (read == size).then(|| info[4])
}

/// Processes called `name`, each followed by the ones above it.
pub(super) fn running(name: &str) -> Vec<u32> {
    let parents: HashMap<u32, u32> = crate::sources::calls::running()
        .into_iter()
        .filter_map(|(pid, _)| Some((pid, parent(pid)?)))
        .collect();
    let mut chain = vec![];
    for mut pid in parents.keys().copied().filter(|p| called(*p).is_some_and(|n| stem(&n) == name)) {
        while pid > 1 && !chain.contains(&pid) {
            chain.push(pid);
            pid = parents.get(&pid).copied().or_else(|| parent(pid)).unwrap_or(0);
        }
    }
    chain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_tells_whether_the_hook_still_waits() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let line = Line(Some(ours));
        assert!(line.waiting());
        drop(theirs);
        assert!(!line.waiting());
        assert!(parent(std::process::id()).is_some_and(|p| p > 0));
    }
}
