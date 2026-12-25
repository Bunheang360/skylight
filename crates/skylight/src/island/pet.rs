//! What the pet feels like. Pure logic: it is told what happens and when, and
//! says what mood that makes, and when to look again.

use std::time::{Duration, Instant};

/// Someone pointed at it.
pub const GLAD: Duration = Duration::from_millis(2400);
/// How long it cheers or sulks.
pub const NEWS: Duration = Duration::from_secs(4);
/// News it could not show for this long is old.
const FRESH: Duration = Duration::from_secs(20);
/// How long after the last thing that happened it falls asleep.
const AWAKE: Duration = Duration::from_secs(20);
/// With nothing to do it naps for so long, then plays by itself, and naps again.
/// After playing everything its naps get longer, up to so many times.
const NAP: Duration = Duration::from_secs(3 * 60);
const LONGER: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Asleep,
    Awake,
    Dance,
    /// A build passed.
    Cheer,
    /// It failed.
    Sulk,
    Glad,
    /// Nothing happened for long, so it finds something to do.
    Play(Act),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Runs after a butterfly.
    Butterfly,
    /// Kicks a ball from one end of the island to the other.
    Ball,
    /// Walks from end to end.
    Stroll,
    /// Eats a strawberry.
    Snack,
    /// Dances without music.
    Disco,
    /// Pops soap bubbles.
    Bubbles,
    /// A duckling comes to see it.
    Duckling,
}

impl Act {
    pub const ALL: [Self; 7] =
        [Self::Butterfly, Self::Ball, Self::Stroll, Self::Snack, Self::Disco, Self::Bubbles, Self::Duckling];
    /// What it can do without room to run.
    pub const SMALL: [Self; 3] = [Self::Butterfly, Self::Disco, Self::Bubbles];

    pub fn lasts(self) -> Duration {
        Duration::from_millis(match self {
            Self::Butterfly => 11_700,
            Self::Ball => 10_400,
            Self::Stroll => 10_300,
            Self::Snack => 8_300,
            Self::Disco => 8_000,
            Self::Bubbles => 9_300,
            Self::Duckling => 11_300,
        })
    }
}

/// Why the pet comes by in a card of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// It has just moved in.
    New,
    /// Only to say hi.
    Passing,
    /// An AI tool is done.
    Done,
    /// A notification came.
    Notice,
}

/// How long it waits for the card about that to close.
const PATIENT: Duration = Duration::from_secs(30);
/// Notifications may come one after another, and the pet not each time.
const APART: Duration = Duration::from_secs(60);

/// What the pet wants to come by for, once the card about it has closed.
#[derive(Default)]
pub struct Errand {
    next: Option<(Why, Instant)>,
    /// When it last came for a notification.
    noticed: Option<Instant>,
}

impl Errand {
    pub fn hear(&mut self, why: Why, now: Instant) {
        if why == Why::Notice {
            let soon = self.noticed.is_some_and(|t| now.duration_since(t) < APART);
            // An AI tool that is done matters more.
            let better = self.next.is_some_and(|n| n.0 == Why::Done && now.duration_since(n.1) < PATIENT);
            if soon || better {
                return;
            }
        }
        self.next = Some((why, now));
    }

    /// The user has read the card, so there is nothing left to tell.
    pub fn forget(&mut self) {
        self.next = None;
    }

    /// The card has closed. What it comes for, unless that is old by now.
    pub fn go(&mut self, now: Instant) -> Option<Why> {
        let (why, heard) = self.next.take()?;
        if now.duration_since(heard) >= PATIENT {
            return None;
        }
        if why == Why::Notice {
            self.noticed = Some(now);
        }
        Some(why)
    }
}

/// How a build ended.
struct News {
    good: bool,
    heard: Instant,
    /// When it is over it, once it could be seen.
    until: Option<Instant>,
}

#[derive(Default)]
pub struct Mind {
    playing: bool,
    glad: Option<Instant>,
    news: Option<News>,
    awake: Option<Instant>,
    /// With nothing to do: what it plays, or none for a nap, and until when.
    idle: Option<(Option<Act>, Instant)>,
    /// How often it played, and how often since something happened.
    plays: usize,
    alone: usize,
}

impl Mind {
    /// Music plays, or no longer. Players say so again and again.
    pub fn play(&mut self, on: bool, now: Instant) {
        if self.playing != on {
            self.playing = on;
            self.stir(now);
        }
    }

    /// A build or test ended.
    pub fn built(&mut self, good: bool, now: Instant) {
        self.news = Some(News { good, heard: now, until: None });
    }

    /// The pointer came to it.
    pub fn pet(&mut self, now: Instant) {
        self.glad = Some(now + GLAD);
        self.stir(now + GLAD);
    }

    /// Something else happened.
    pub fn stir(&mut self, now: Instant) {
        self.awake = self.awake.max(Some(now + AWAKE));
    }

    /// Its mood now. News waits until it is `seen`, unless that takes too long.
    /// It plays only where it is seen, and one of these, if any.
    pub fn look(&mut self, now: Instant, seen: bool, acts: &[Act]) -> Mood {
        self.glad = self.glad.filter(|t| now < *t);
        self.news = self.news.take().filter(|n| match n.until {
            Some(until) => now < until,
            None => now.duration_since(n.heard) < FRESH,
        });
        if self.glad.is_some() {
            return Mood::Glad;
        }
        if let Some(news) = &mut self.news {
            if seen && news.until.is_none() {
                news.until = Some(now + NEWS);
                self.awake = self.awake.max(Some(now + NEWS + AWAKE));
            }
            return if news.good { Mood::Cheer } else { Mood::Sulk };
        }
        self.awake = self.awake.filter(|t| now < *t);
        if self.playing || self.awake.is_some() || !seen || acts.is_empty() {
            (self.idle, self.alone) = (None, 0);
            return match (self.playing, self.awake) {
                (true, _) => Mood::Dance,
                (_, Some(_)) => Mood::Awake,
                _ => Mood::Asleep,
            };
        }
        let idle = self.idle.get_or_insert((None, now + NAP));
        if now >= idle.1 {
            *idle = match idle.0 {
                Some(_) => (None, now + NAP * (1 + self.alone / acts.len()).min(LONGER) as u32),
                None => {
                    let act = acts[self.plays % acts.len()];
                    (self.plays, self.alone) = (self.plays + 1, self.alone + 1);
                    (Some(act), now + act.lasts())
                }
            };
        }
        idle.0.map_or(Mood::Asleep, Mood::Play)
    }

    /// When to look again, after a look. Dancing goes on until something
    /// happens, so it needs no timer. A nap has one, at its end.
    pub fn next(&self, now: Instant) -> Option<Duration> {
        let news = self.news.as_ref().and_then(|n| n.until);
        let until = self.glad.or(news).or(self.awake.or(self.idle.map(|i| i.1)).filter(|_| !self.playing))?;
        Some(until.saturating_duration_since(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Mood::*;

    const S: Duration = Duration::from_secs(1);
    const MS: Duration = Duration::from_millis(1);

    /// Follows its own timer from `now` until it wants none, as the app does.
    fn live(m: &mut Mind, mut now: Instant) -> (Vec<Mood>, Instant) {
        let mut moods = vec![m.look(now, true, &[])];
        while let Some(after) = m.next(now) {
            assert!(after > Duration::ZERO && moods.len() < 20, "{moods:?}");
            now += after;
            moods.push(m.look(now, true, &[]));
        }
        (moods, now)
    }

    #[test]
    fn it_sleeps_without_a_timer_until_something_happens() {
        let (mut m, now) = (Mind::default(), Instant::now());
        assert_eq!((m.look(now, true, &[]), m.next(now)), (Asleep, None));
        m.stir(now);
        let (moods, end) = live(&mut m, now);
        assert_eq!((moods, end), (vec![Awake, Asleep], now + AWAKE));
        assert_eq!(m.look(end + S * 9999, true, &[]), Asleep);
    }

    #[test]
    fn with_nothing_to_do_it_plays_between_its_naps() {
        let (mut m, mut now) = (Mind::default(), Instant::now());
        m.stir(now);
        let mut all = vec![];
        for _ in 0..34 {
            let mood = m.look(now, true, &Act::ALL);
            let wait = m.next(now).unwrap();
            all.push((mood, wait));
            now += wait;
        }
        assert_eq!((all[0], all[1]), ((Awake, AWAKE), (Asleep, NAP)));
        for (i, two) in all[1..].chunks(2).enumerate() {
            // Everything in turn, and longer naps from round to round.
            assert_eq!(two[0], (Asleep, NAP * (1 + i as u32 / 7)), "{i}");
            if let Some(play) = two.get(1) {
                let act = Act::ALL[i % 7];
                assert_eq!(*play, (Play(act), act.lasts()), "{i}");
            }
        }
        // They do not get longer for ever, and where there is no room to run it
        // only plays what needs none.
        m.alone = 9999;
        while !matches!(m.look(now, true, &Act::SMALL), Play(_)) {
            now += m.next(now).unwrap();
        }
        assert!(matches!(m.look(now, true, &Act::SMALL), Play(act) if Act::SMALL.contains(&act)));
        now += m.next(now).unwrap();
        assert_eq!((m.look(now, true, &Act::SMALL), m.next(now)), (Asleep, Some(NAP * LONGER as u32)));
        // Out of sight it needs no timer, and begins with a nap after that.
        assert_eq!((m.look(now, false, &Act::ALL), m.next(now)), (Asleep, None));
        assert_eq!((m.look(now, true, &Act::ALL), m.next(now)), (Asleep, Some(NAP)));
        // Whatever happens comes first, also in the middle of a game.
        m.look(now + NAP, true, &Act::ALL);
        for (what, mood) in [(Mind::pet as fn(&mut Mind, Instant), Glad), (|m, now| m.built(true, now), Cheer), (|m, now| m.play(true, now), Dance)] {
            let mut m = Mind { idle: Some((Some(Act::Stroll), now + NAP)), ..Mind::default() };
            what(&mut m, now);
            assert_eq!(m.look(now, true, &Act::ALL), mood);
        }
    }

    #[test]
    fn it_dances_as_long_as_music_plays_and_then_falls_asleep() {
        let (mut m, now) = (Mind::default(), Instant::now());
        m.play(true, now);
        let later = now + S * 3600;
        assert_eq!((m.look(later, true, &[]), m.next(later)), (Dance, None));
        m.play(false, later);
        assert_eq!(live(&mut m, later), (vec![Awake, Asleep], later + AWAKE));
    }

    #[test]
    fn the_same_news_of_a_player_again_does_not_wake_it() {
        let (mut m, now) = (Mind::default(), Instant::now());
        m.play(false, now);
        assert_eq!(m.look(now, true, &[]), Asleep);
        m.play(true, now);
        m.play(false, now);
        m.play(false, now + AWAKE);
        assert_eq!(m.look(now + AWAKE, true, &[]), Asleep);
    }

    #[test]
    fn a_build_makes_it_cheer_or_sulk_even_during_music() {
        for (good, mood) in [(true, Cheer), (false, Sulk)] {
            let (mut m, now) = (Mind::default(), Instant::now());
            m.built(good, now);
            assert_eq!(live(&mut m, now), (vec![mood, Awake, Asleep], now + NEWS + AWAKE));
            m.play(true, now);
            m.built(good, now);
            assert_eq!(live(&mut m, now).0, [mood, Dance]);
        }
    }

    #[test]
    fn news_waits_until_it_can_be_seen_but_not_for_long() {
        let (mut m, now) = (Mind::default(), Instant::now());
        m.built(true, now);
        // The card about the build covers the bar at first.
        m.look(now, false, &[]);
        let shut = now + S * 6;
        m.look(shut - MS, false, &[]);
        assert_eq!((m.look(shut, true, &[]), m.next(shut)), (Cheer, Some(NEWS)));

        let (mut m, late) = (Mind::default(), now + FRESH);
        m.built(false, now);
        m.look(now, false, &[]);
        assert_eq!(m.look(late, true, &[]), Asleep);
    }

    #[test]
    fn it_comes_once_for_what_happened_and_not_for_old_news() {
        let (mut e, now) = (Errand::default(), Instant::now());
        assert_eq!(e.go(now), None);
        e.hear(Why::Done, now);
        assert_eq!((e.go(now + S * 5), e.go(now + S * 5)), (Some(Why::Done), None));
        e.hear(Why::Done, now);
        assert_eq!(e.go(now + PATIENT), None);
        e.hear(Why::Done, now);
        e.forget();
        assert_eq!(e.go(now), None);
        // The tool matters more than a notification, whichever was first.
        for two in [[Why::Done, Why::Notice], [Why::Notice, Why::Done]] {
            two.into_iter().for_each(|why| e.hear(why, now));
            assert_eq!(e.go(now), Some(Why::Done));
        }
    }

    #[test]
    fn many_notifications_bring_it_once_a_minute() {
        let (mut e, now) = (Errand::default(), Instant::now());
        e.hear(Why::Notice, now);
        assert_eq!(e.go(now), Some(Why::Notice));
        e.hear(Why::Notice, now + APART - MS);
        assert_eq!(e.go(now + APART - MS), None);
        // That does not hold back an AI tool.
        e.hear(Why::Done, now + S);
        assert_eq!(e.go(now + S), Some(Why::Done));
        e.hear(Why::Notice, now + APART);
        assert_eq!(e.go(now + APART), Some(Why::Notice));
    }

    #[test]
    fn the_last_build_counts() {
        let (mut m, now) = (Mind::default(), Instant::now());
        m.built(false, now);
        assert_eq!(m.look(now, true, &[]), Sulk);
        m.built(true, now + S);
        assert_eq!((m.look(now + S, true, &[]), m.next(now + S)), (Cheer, Some(NEWS)));
    }

    #[test]
    fn it_is_glad_for_a_moment_however_long_someone_points_at_it() {
        let (mut m, now) = (Mind::default(), Instant::now());
        m.pet(now);
        assert_eq!(live(&mut m, now), (vec![Glad, Awake, Asleep], now + GLAD + AWAKE));
        // News it hears meanwhile comes after, and in full.
        m.pet(now);
        m.built(true, now);
        assert_eq!(live(&mut m, now), (vec![Glad, Cheer, Awake, Asleep], now + GLAD + NEWS + AWAKE));
    }
}
