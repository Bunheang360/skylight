//! Running the program of a plugin, and ending it with all it started. A Mac
//! uses this file too.

use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

/// Gives it a group of its own, which what it starts belongs to as well.
pub(super) fn prepare(command: &mut Command) {
    command.process_group(0);
    // An app on a Mac does not know where Homebrew puts its programs.
    #[cfg(target_os = "macos")]
    {
        let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".into());
        command.env("PATH", format!("{path}:/opt/homebrew/bin:/usr/local/bin"));
    }
}

/// A program and everything it starts.
pub(super) struct Group(i32);

impl Group {
    pub(super) fn of(child: &Child) -> Self {
        Self(child.id() as i32)
    }

    pub(super) fn kill(self) {
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        const SIGKILL: i32 = 9;
        // Below zero means the whole group.
        unsafe { kill(-self.0, SIGKILL) };
    }

    /// Lets what is still running go on.
    pub(super) fn leave(self) {}
}
