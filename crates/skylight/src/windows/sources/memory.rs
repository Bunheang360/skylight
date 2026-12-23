//! As Windows counts it.

use super::{Use, GB};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

/// Prepares a thread for reading icons.
pub(super) fn ready() {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
}

pub fn now() -> Use {
    let mut s = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut s) }.is_err() {
        return Use::default();
    }
    Use { used: (s.ullTotalPhys - s.ullAvailPhys) as f32 / GB, total: s.ullTotalPhys as f32 / GB }
}

/// Memory only this process uses, as the task manager shows it.
pub(super) fn private(pid: u32) -> Option<u64> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        let read = GetProcessMemoryInfo(process, (&mut m as *mut PROCESS_MEMORY_COUNTERS_EX2).cast(), size);
        let _ = CloseHandle(process);
        read.ok()?;
        Some(m.PrivateWorkingSetSize as u64)
    }
}
