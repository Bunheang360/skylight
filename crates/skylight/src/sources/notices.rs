//! Notifications from apps the user picked. The system only sends change
//! events to packaged apps, so this looks every couple of seconds, and only
//! while at least one app is picked.

use super::media::Art;
use std::sync::{Arc, Condvar, Mutex};

#[cfg_attr(windows, path = "../windows/sources/notices.rs")]
#[cfg_attr(target_os = "macos", path = "../mac/sources/notices.rs")]
#[cfg_attr(target_os = "linux", path = "../linux/sources/notices.rs")]
mod sys;

pub struct Notice {
    /// App id, for opening it.
    pub id: String,
    pub title: String,
    pub body: String,
    pub icon: Option<Art>,
}

#[derive(Default)]
struct Shared {
    allowed: Vec<String>,
    /// Apps seen with a notification, to choose from.
    apps: Vec<String>,
}

#[derive(Clone, Default)]
pub struct Notices(Arc<(Mutex<Shared>, Condvar)>);

impl Notices {
    pub fn allow(&self, apps: Vec<String>) {
        self.0 .0.lock().unwrap().allowed = apps;
        self.0 .1.notify_one();
    }

    /// Picked and recently seen apps, sorted, each with whether it is picked.
    pub fn choices(&self) -> Vec<(String, bool)> {
        choices(&self.0 .0.lock().unwrap())
    }
}

fn choices(s: &Shared) -> Vec<(String, bool)> {
    let mut all: Vec<_> = s.allowed.iter().map(|a| (a.clone(), true)).collect();
    all.extend(s.apps.iter().filter(|a| !picked(&s.allowed, a)).map(|a| (a.clone(), false)));
    all.sort_by_key(|a| a.0.to_lowercase());
    all
}

fn picked(allowed: &[String], app: &str) -> bool {
    allowed.iter().any(|a| a.to_lowercase() == app.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_sorted_and_not_doubled() {
        let s = Shared { allowed: vec!["mail".into()], apps: vec!["Zed".into(), "Mail".into(), "Chat".into()] };
        let got = choices(&s);
        let want = [("Chat", false), ("mail", true), ("Zed", false)];
        assert_eq!(got, want.map(|(a, p)| (a.to_string(), p)));
    }
}
