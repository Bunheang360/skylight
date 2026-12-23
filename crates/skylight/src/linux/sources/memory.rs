//! As the kernel counts it.

use super::{Use, GB};
use std::fs::read_to_string;

/// Icons need no preparation here.
pub(super) fn ready() {}

pub fn now() -> Use {
    read(&read_to_string("/proc/meminfo").unwrap_or_default()).unwrap_or_default()
}

fn read(text: &str) -> Option<Use> {
    let get = |name: &str| {
        let line = text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))?;
        Some(line.split_whitespace().next()?.parse::<f32>().ok()? * 1024.0 / GB)
    };
    let (total, free) = (get("MemTotal")?, get("MemAvailable")?);
    Some(Use { used: (total - free).max(0.0), total })
}

/// Memory only this process uses.
pub(super) fn private(pid: u32) -> Option<u64> {
    let text = read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let mut pages = text.split_whitespace().skip(1).map(|n| n.parse::<u64>().ok());
    let (resident, shared) = (pages.next()??, pages.next()??);
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(1) as u64;
    Some(resident.saturating_sub(shared) * page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_can_be_freed_is_not_in_use() {
        let got = read("MemTotal:       16777216 kB\nMemFree: 100 kB\nMemAvailable:    4194304 kB\n").unwrap();
        assert_eq!((got.total, got.used), (16.0, 12.0));
        assert_eq!(read("nonsense"), None);
    }
}
