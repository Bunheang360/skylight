//! Tells when an app starts and stops listening to a microphone, which is
//! what a voice call looks like from outside. The system's own record of
//! microphone use misses some apps and keeps stale entries, so this asks the
//! audio devices.

use super::media::Art;
use std::sync::Arc;
use std::time::Duration;

#[cfg_attr(windows, path = "../windows/sources/calls.rs")]
#[cfg_attr(target_os = "macos", path = "../mac/sources/calls.rs")]
#[cfg_attr(target_os = "linux", path = "../linux/sources/calls.rs")]
mod sys;
pub use sys::{running, start, Mic};
#[cfg(target_os = "macos")]
pub use sys::app_of;

const LOOK: Duration = Duration::from_secs(3);

#[derive(Clone)]
pub struct Call {
    pub name: String,
    pub icon: Option<Arc<Art>>,
    pub path: String,
    pub pids: Vec<u32>,
    /// Unix seconds.
    pub since: i64,
}

/// Turns repeated looks into starts and ends.
#[derive(Default)]
struct Seen {
    call: Option<String>,
    /// Seen once. Anything shorter is a sound check, not a call.
    maybe: Option<String>,
}

impl Seen {
    /// `now` are the programs listening. Gives the new call, or `None` in it
    /// when the call ended.
    fn look(&mut self, now: Vec<String>) -> Option<Option<String>> {
        if self.call.as_ref().is_some_and(|c| now.contains(c)) {
            return None;
        }
        let next = now.into_iter().next();
        if next.is_some() && next == self.maybe {
            self.maybe = None;
            self.call = next.clone();
            return Some(next);
        }
        self.maybe = next;
        self.call.take().map(|_| None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_start_on_the_second_look_and_end_at_once() {
        let mut s = Seen::default();
        let on = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(s.look(on(&["talk"])), None);
        assert_eq!(s.look(on(&["talk"])), Some(Some("talk".into())));
        // Another app joining does not take over.
        assert_eq!(s.look(on(&["game", "talk"])), None);
        assert_eq!(s.look(on(&["game"])), Some(None));
        assert_eq!(s.look(on(&["game"])), Some(Some("game".into())));
        assert_eq!(s.look(vec![]), Some(None));
        // A short sound check never shows.
        assert_eq!((s.look(on(&["rec"])), s.look(vec![])), (None, None));
    }
}
