//! Through a socket in the folder where the island keeps its settings.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// Where the running island listens.
pub fn socket() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    home.join("Library/Application Support/Skylight/skylight.sock")
}

/// Delivers one line and returns the connection.
pub fn open(message: &str) -> Option<UnixStream> {
    let mut line = UnixStream::connect(socket()).ok()?;
    line.set_write_timeout(Some(Duration::from_millis(400))).ok()?;
    line.write_all(format!("{message}\n").as_bytes()).ok()?;
    Some(line)
}

/// Parent processes, nearest first, so the island can find the terminal.
pub fn ancestors() -> Vec<u32> {
    unsafe extern "C" {
        fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut u32, size: i32) -> i32;
    }
    let mut chain = vec![];
    let mut pid = std::process::id();
    loop {
        // The basic information, whose fifth number is the parent.
        let mut info = [0u32; 34];
        let size = size_of_val(&info) as i32;
        let read = unsafe { proc_pidinfo(pid as i32, 3, 0, info.as_mut_ptr(), size) };
        pid = info[4];
        // The first process of all is nobody's terminal.
        if read != size || pid <= 1 || chain.contains(&pid) {
            return chain;
        }
        chain.push(pid);
    }
}
