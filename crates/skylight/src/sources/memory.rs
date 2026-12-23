//! How much memory is in use, and by what.

use super::apps::Faces;
use super::media::Art;
use super::{calls, post, Event};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

const GB: f32 = 1024.0 * 1024.0 * 1024.0;
/// Apps that are listed.
pub const TOP: usize = 4;

/// In GB.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Use {
    pub used: f32,
    pub total: f32,
}

impl Use {
    pub fn part(&self) -> f32 {
        if self.total > 0.0 { self.used / self.total } else { 0.0 }
    }
}

#[derive(Clone)]
pub struct App {
    pub name: String,
    pub icon: Option<Arc<Art>>,
    pub used: f32,
}

pub fn now() -> Use {
    let mut s = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut s) }.is_err() {
        return Use::default();
    }
    Use { used: (s.ullTotalPhys - s.ullAvailPhys) as f32 / GB, total: s.ullTotalPhys as f32 / GB }
}

/// Finds the apps that use most and posts them. `side` is the icon size.
pub fn look(side: u32) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let each = calls::running().into_iter().filter_map(|(pid, path)| Some((path, private(pid)?)));
        let mut faces = Faces::new(side);
        let apps = largest(each)
            .into_iter()
            .map(|(path, bytes)| {
                let face = faces.get(&path, Some(&path));
                App { name: face.name, icon: face.icon, used: bytes as f32 / GB }
            })
            .collect();
        post(Event::Memory(apps));
        BUSY.store(false, Ordering::Relaxed);
    });
}

/// Adds up the processes of each program, largest first.
fn largest(each: impl Iterator<Item = (String, u64)>) -> Vec<(String, u64)> {
    let mut sums: HashMap<String, u64> = HashMap::new();
    for (path, bytes) in each {
        *sums.entry(path).or_default() += bytes;
    }
    let mut all: Vec<_> = sums.into_iter().collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    all.truncate(TOP);
    all
}

/// Memory only this process uses, as the task manager shows it.
fn private(pid: u32) -> Option<u64> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processes_of_one_app_count_together() {
        let all = [("a", 5), ("b", 7), ("a", 4), ("c", 1), ("d", 2), ("e", 3)];
        let got = largest(all.into_iter().map(|(p, b)| (p.to_string(), b)));
        assert_eq!(got.iter().map(|g| (g.0.as_str(), g.1)).collect::<Vec<_>>(), [("a", 9), ("b", 7), ("e", 3), ("d", 2)]);
    }

    #[test]
    fn this_computer_has_memory() {
        let now = now();
        assert!(now.total > 0.5 && now.part() > 0.0 && now.part() < 1.0);
        assert!(private(std::process::id()).is_some_and(|b| b > 0));
    }
}
