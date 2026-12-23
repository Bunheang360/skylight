//! How much memory is in use, and by what.

use super::apps::Faces;
use super::media::Art;
use super::{calls, post, Event};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[cfg_attr(windows, path = "../windows/sources/memory.rs")]
#[cfg_attr(target_os = "macos", path = "../mac/sources/memory.rs")]
#[cfg_attr(target_os = "linux", path = "../linux/sources/memory.rs")]
mod os;
pub use os::now;
use os::private;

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

/// Finds the apps that use most and posts them. `side` is the icon size.
pub fn look(side: u32) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        os::ready();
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
