//! The hook programs talk through a named pipe.

use super::hear;
use crate::sources::apps::{exe, stem};
use std::collections::HashMap;
use std::time::Duration;
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Pipes::*;

/// Where the tools keep their folders.
pub(super) const HOME: &str = "USERPROFILE";

/// What a running process is called.
pub(super) fn called(pid: u32) -> Option<String> {
    exe(pid)
}

/// Runs a command without a window of its own.
pub(super) fn quiet(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Connection to a waiting hook.
pub(super) struct Line(HANDLE);
unsafe impl Send for Line {}

impl Drop for Line {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Line {
    /// One that nobody waits on.
    #[cfg(test)]
    pub(super) fn nobody() -> Self {
        Self(HANDLE::default())
    }

    pub(super) fn say(self, text: String) {
        // The other side reads at its own pace.
        std::thread::spawn(move || unsafe {
            let line = self;
            let _ = WriteFile(line.0, Some(text.as_bytes()), None, None);
            let _ = FlushFileBuffers(line.0);
        });
    }

    /// True while the hook still waits.
    pub(super) fn waiting(&self) -> bool {
        unsafe { PeekNamedPipe(self.0, None, 0, None, None, None) }.is_ok()
    }
}

/// One end of the pipe the hook program writes to. Only this user may open it.
fn pipe(first: bool) -> Option<HANDLE> {
    unsafe {
        let mut rules = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;;GA;;;OW)(A;;GA;;;SY)"), SDDL_REVISION_1, &mut rules, None,
        )
        .ok()?;
        let access = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: rules.0,
            bInheritHandle: false.into(),
        };
        let pipe = CreateNamedPipeW(
            w!(r"\\.\pipe\skylight"),
            if first { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX },
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            // Finished sessions keep theirs for a while.
            PIPE_UNLIMITED_INSTANCES, 256, 4096, 0, Some(&access),
        );
        LocalFree(Some(HLOCAL(rules.0)));
        (!pipe.is_invalid()).then_some(pipe)
    }
}

/// Reads one line from each connection of the hook program.
pub(super) fn listen() {
    let mut saved = vec![];
    let mut next = pipe(true);
    while let Some(now_open) = next {
        let line = Line(now_open);
        let connected = unsafe {
            ConnectNamedPipe(line.0, None).is_ok() || GetLastError() == ERROR_PIPE_CONNECTED
        };
        // Ready for the next caller before this one is served.
        next = pipe(false);
        if !connected {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        let (mut text, mut part, mut read) = (vec![], [0u8; 2048], 0);
        while text.len() < 65536
            && !text.ends_with(b"\n")
            && unsafe { ReadFile(line.0, Some(&mut part), Some(&mut read), None) }.is_ok()
            && read > 0
        {
            text.extend_from_slice(&part[..read as usize]);
        }
        hear(text, line, &mut saved);
    }
}

/// Processes called `name`, each followed by the ones above it.
pub(super) fn running(name: &str) -> Vec<u32> {
    let (mut parents, mut found) = (HashMap::new(), vec![]);
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut entry).is_ok();
        while more {
            let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            if stem(&String::from_utf16_lossy(&entry.szExeFile[..len])) == name {
                found.push(entry.th32ProcessID);
            }
            more = Process32NextW(all, &mut entry).is_ok();
        }
        let _ = CloseHandle(all);
    }
    let mut chain = vec![];
    for mut pid in found {
        while pid != 0 && !chain.contains(&pid) {
            chain.push(pid);
            pid = parents.get(&pid).copied().unwrap_or(0);
        }
    }
    chain
}
