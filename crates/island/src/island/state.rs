//! Decides which activity is shown and in which form. Pure logic, no Windows.

/// Things that can occupy the island, in default order of importance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Music,
    Ai,
    Notice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// Put away by the user.
    Hidden,
    /// Nothing to show.
    Idle,
    /// Main pill, plus a detached bubble when a second activity is live.
    Compact { main: Kind, bubble: Option<Kind> },
    Expanded(Kind),
}

#[derive(Default)]
pub struct State {
    /// Live activities, kept sorted by importance.
    live: Vec<Kind>,
    /// Not running, but has something to show when asked.
    ready: Vec<Kind>,
    /// Activity the user swiped to.
    picked: Option<Kind>,
    expanded: Option<Kind>,
    /// Briefly expanded without the user asking.
    alert: Option<Kind>,
    hidden: bool,
}

impl State {
    pub fn view(&self) -> View {
        if let Some(kind) = self.alert.or(self.expanded) {
            return View::Expanded(kind);
        }
        if self.hidden {
            return View::Hidden;
        }
        match self.main() {
            None => View::Idle,
            Some(main) => View::Compact {
                main,
                bubble: self.live.iter().copied().find(|k| *k != main),
            },
        }
    }

    fn main(&self) -> Option<Kind> {
        self.picked.or(self.live.first().copied())
    }

    pub fn set_live(&mut self, kind: Kind, live: bool) {
        self.live.retain(|k| *k != kind);
        if live {
            self.live.push(kind);
            self.live.sort();
            return;
        }
        if self.ready.contains(&kind) {
            // Still worth looking at, so leave it open.
            self.picked = self.picked.filter(|k| *k != kind);
            return;
        }
        for slot in [&mut self.picked, &mut self.expanded, &mut self.alert] {
            if *slot == Some(kind) {
                *slot = None;
            }
        }
    }

    pub fn set_ready(&mut self, kind: Kind, ready: bool) {
        self.ready.retain(|k| *k != kind);
        if ready {
            self.ready.push(kind);
            self.ready.sort();
        }
    }

    /// Opens the main activity, or the bubble when `bubble` is set.
    pub fn expand(&mut self, bubble: bool) {
        match self.view() {
            View::Compact { main, bubble: other } => {
                self.expanded = if bubble { other.or(Some(main)) } else { Some(main) };
            }
            View::Idle => self.expanded = self.ready.first().copied(),
            _ => {}
        }
    }

    pub fn collapse(&mut self) {
        self.expanded = None;
        self.alert = None;
    }

    /// Back to normal after the pointer leaves. Alerts end on their own.
    pub fn close(&mut self) {
        self.expanded = None;
    }

    /// Puts the island away until `reveal`. Alerts still show, briefly.
    pub fn hide(&mut self) {
        self.collapse();
        self.hidden = true;
    }

    pub fn reveal(&mut self) {
        self.hidden = false;
    }

    /// Moves to the next live activity, keeping the current form.
    pub fn swipe(&mut self, forward: bool) {
        let Some(now) = self.expanded.or(self.main()) else { return };
        // An open island can also reach activities that are only ready.
        let mut all = self.live.clone();
        if self.expanded.is_some() {
            all.extend(self.ready.iter().filter(|k| !self.live.contains(k)));
            all.sort();
        }
        let Some(at) = all.iter().position(|k| *k == now) else { return };
        let n = all.len();
        let next = all[(at + if forward { 1 } else { n - 1 }) % n];
        if self.live.contains(&next) {
            self.picked = Some(next);
        }
        if self.expanded.is_some() {
            self.expanded = Some(next);
        }
    }

    /// Expands on its own. Ends with `alert_over` or `collapse`.
    pub fn alert(&mut self, kind: Kind) {
        self.alert = Some(kind);
    }

    pub fn alert_over(&mut self) {
        self.alert = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::*;

    fn with(kinds: &[Kind]) -> State {
        let mut s = State::default();
        kinds.iter().for_each(|k| s.set_live(*k, true));
        s
    }

    #[test]
    fn idle_until_something_is_live() {
        let mut s = State::default();
        assert_eq!(s.view(), View::Idle);
        s.expand(false);
        s.swipe(true);
        assert_eq!(s.view(), View::Idle);
    }

    #[test]
    fn music_is_main_whatever_started_first() {
        let s = with(&[Ai, Music]);
        assert_eq!(s.view(), View::Compact { main: Music, bubble: Some(Ai) });
    }

    #[test]
    fn repeated_updates_do_not_duplicate() {
        let s = with(&[Music, Music]);
        assert_eq!(s.view(), View::Compact { main: Music, bubble: None });
    }

    #[test]
    fn bubble_and_main_expand_separately() {
        let mut s = with(&[Music, Ai]);
        s.expand(true);
        assert_eq!(s.view(), View::Expanded(Ai));
        s.collapse();
        s.expand(false);
        assert_eq!(s.view(), View::Expanded(Music));
    }

    #[test]
    fn swipe_wraps_and_survives_collapse() {
        let mut s = with(&[Music, Ai]);
        s.expand(false);
        s.swipe(true);
        assert_eq!(s.view(), View::Expanded(Ai));
        s.collapse();
        assert_eq!(s.view(), View::Compact { main: Ai, bubble: Some(Music) });
        s.swipe(false);
        assert_eq!(s.view(), View::Compact { main: Music, bubble: Some(Ai) });
    }

    #[test]
    fn alert_returns_to_what_was_open() {
        let mut s = with(&[Music]);
        s.expand(false);
        s.alert(Notice);
        assert_eq!(s.view(), View::Expanded(Notice));
        s.alert_over();
        assert_eq!(s.view(), View::Expanded(Music));
    }

    #[test]
    fn ready_activity_opens_on_request_only() {
        let mut s = State::default();
        s.set_ready(Ai, true);
        assert_eq!(s.view(), View::Idle);
        s.expand(false);
        assert_eq!(s.view(), View::Expanded(Ai));
        s.close();
        s.set_live(Music, true);
        assert_eq!(s.view(), View::Compact { main: Music, bubble: None });
        s.expand(false);
        s.swipe(true);
        assert_eq!(s.view(), View::Expanded(Ai));
        s.close();
        assert_eq!(s.view(), View::Compact { main: Music, bubble: None });
    }

    #[test]
    fn hidden_survives_new_activity_but_not_reveal() {
        let mut s = with(&[Music]);
        s.expand(false);
        s.hide();
        s.set_live(Ai, true);
        s.expand(false);
        assert_eq!(s.view(), View::Hidden);
        s.alert(Notice);
        assert_eq!(s.view(), View::Expanded(Notice));
        s.alert_over();
        assert_eq!(s.view(), View::Hidden);
        s.reveal();
        assert_eq!(s.view(), View::Compact { main: Music, bubble: Some(Ai) });
    }

    #[test]
    fn ending_an_activity_clears_every_trace() {
        let mut s = with(&[Music, Ai]);
        s.swipe(true);
        s.expand(false);
        s.set_live(Ai, false);
        assert_eq!(s.view(), View::Compact { main: Music, bubble: None });
        s.set_live(Music, false);
        assert_eq!(s.view(), View::Idle);
    }
}
