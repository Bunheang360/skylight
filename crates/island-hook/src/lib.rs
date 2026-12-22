//! Talking to the island, shared by the two small programs here.

use std::io::Write;
use std::time::{Duration, Instant};

const PIPE: &str = r"\\.\pipe\dynamic-islet";

/// Delivers one line to the island, if it is running.
pub fn send(message: &str) {
    open(message);
}

/// Delivers one line and returns the connection.
pub fn open(message: &str) -> Option<std::fs::File> {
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
pub fn ancestors() -> Vec<u32> {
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
    #[test]
    fn finds_its_own_parent() {
        assert!(!super::ancestors().is_empty());
    }
}
