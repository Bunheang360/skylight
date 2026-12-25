//! The pet on the closed bar. What it does in a mood is drawn once, as a strip
//! of film behind a window as wide as one drawing. The compositor moves the
//! film from drawing to drawing, so it costs this process nothing, and asleep
//! nothing moves. On a Mac the compositor is this process, which draws again
//! only when the drawing changes.

use super::PILL;
use crate::island::pet::{Act, Mood};
use crate::pets::{Air, Animal, Drawing, Eye, Mouth, Paw, Pose, Thing, COLUMNS, ROWS};
use crate::shape::Shape;
use crate::ui::{ms, Canvas, Ui};
use std::time::Instant;
use windows::core::{Interface, Result};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::UI::Composition::*;

/// What the bar gets wider by, so that nothing on it is covered.
pub const ROOM: f32 = 50.0;
/// Free space at its right, for the round end of the bar.
const BESIDE: f32 = 8.0;
/// Side of one dot of the drawings, at most.
const DOT: f32 = 2.0;
/// Part of a turn of the film in which one drawing takes the place of another.
/// It is over long before the next frame of any screen.
const SNAP: f32 = 0.00001;

/// Where the middle of the pet is on a bar from one canvas x to another, and
/// which part of the bar is its own. Without room of its own the bar is empty,
/// so it is in the middle.
pub fn perch((from, to): (f32, f32), room: f32) -> (f32, (f32, f32)) {
    if room > 0.0 {
        return (to - BESIDE - DOT * COLUMNS as f32 / 2.0, (to - room, to));
    }
    let middle = (from + to) / 2.0;
    (middle, (middle - ROOM / 2.0, middle + ROOM / 2.0))
}

/// With less room to each side than this it does not run about.
const SOME: i32 = 12;

/// How many dots it can walk to each side on an empty bar of this width. On a
/// very wide one it stays near the middle.
pub fn reach(wide: f32) -> i32 {
    ((wide / 2.0 - BESIDE) / DOT - COLUMNS as f32 / 2.0).clamp(0.0, 20.0) as i32
}

/// Pixels of the screen for one dot. Never a part of one, which would blur it.
pub fn dot(scale: f32) -> f32 {
    (DOT * scale).floor().max(1.0)
}

/// How long a pose shows, in hundredths of a second, and what is in the air.
pub type Step = (u32, Pose, Vec<Air>);

/// What it does by itself, step by step, and where it has got to.
pub struct Play {
    pub steps: Vec<Step>,
    at: i32,
    /// It can go so many dots to each side of its place.
    reach: i32,
}

pub fn happy() -> Pose {
    Pose { eye: Eye::Happy, ..Pose::default() }
}

/// Something it plays with, and where.
pub type With = Option<(Thing, (i32, i32))>;

impl Play {
    /// Something it does in its place.
    pub fn new() -> Self {
        Self { steps: vec![], at: 0, reach: 0 }
    }

    pub fn add(&mut self, time: u32, pose: Pose, air: Vec<Air>) {
        self.steps.push((time, Pose { at: self.at, ..pose }, air));
    }

    /// Walks or runs there, as far as it can. `with` says at each step where
    /// what it plays with is, from where the pet is.
    fn go(&mut self, to: i32, fast: bool, mut with: impl FnMut(i32) -> With) {
        let to = to.clamp(-self.reach, self.reach);
        for step in 0.. {
            let way = (to - self.at).signum();
            if way == 0 {
                break;
            }
            self.at += if fast { way * (to - self.at).abs().min(2) } else { way };
            let (foot, down) = ([-1, 0, 1, 0][step % 4], step as i32 % 2);
            let walk = Pose { turned: way, foot, wag: down, tilt: 1 - down, with: with(self.at), ..Pose::default() };
            if fast {
                self.add(7, Pose { eye: Eye::Shiny, mouth: Mouth::Open, up: down, hop: down, ..walk }, vec![]);
            } else {
                self.add(9, Pose { dy: down, ..walk }, vec![]);
            }
        }
    }

    /// Hops on the spot, as it has seen something.
    pub fn hop(&mut self, look: i32, with: With) {
        let sees = Pose { eye: Eye::Shiny, look, with, ..Pose::default() };
        self.add(10, Pose { tall: -1, mouth: Mouth::Small, ..sees }, vec![]);
        for up in [1, 2, 1] {
            self.add(7, Pose { up, hop: 1, mouth: Mouth::Open, left: Paw::Up, right: Paw::Up, ..sees }, vec![]);
        }
        self.add(9, Pose { tall: -1, ..sees }, vec![]);
    }

    /// Waves with both paws, one after the other.
    pub fn wave(&mut self, times: i32) {
        for i in 0..times {
            let paws = if i % 2 == 0 { (Paw::Up, Paw::Wave) } else { (Paw::Wave, Paw::Up) };
            let wag = 1 - i % 2;
            self.add(11, Pose { left: paws.0, right: paws.1, wag, mouth: Mouth::Open, ..happy() }, vec![]);
        }
    }

    /// Hearts go up while it is happy with what it has.
    pub fn love(&mut self, turned: i32, times: i32, with: impl Fn(i32) -> With) {
        for i in 0..times {
            let heart = vec![Air::Heart(turned == 0, 0, (6 - 2 * i).max(0), (i as usize).min(2))];
            self.add(14, Pose { turned, blush: true, wag: i % 2, tilt: i % 2, with: with(i), ..happy() }, heart);
        }
    }
}

/// From one end to the other in `t` from 0 to 1, steeply up and down a hill
/// this high, so that it does not pass before the face of who kicked it.
fn throw((from, to): (i32, i32), (ground, high): (i32, i32), t: f32) -> (i32, i32) {
    let across = from as f32 + (to - from) as f32 * t;
    (across.round() as i32, ground - (high as f32 * (1.0 - (2.0 * t - 1.0).powi(4))).round() as i32)
}

/// How high above the ground something is that falls and bounces.
const FALL: [i32; 12] = [18, 15, 11, 6, 0, 4, 6, 4, 0, 2, 1, 0];

/// What it does by itself, from where it is. It can go `reach` dots to each
/// side of its place, and stays where it ends.
fn play(animal: Animal, act: Act, from: i32, reach: i32) -> Vec<Step> {
    use Air::*;
    let calm = Pose::default();
    let happy = happy();
    let mut p = Play { steps: vec![], at: from, reach };
    // It wakes up and stretches.
    p.add(20, Pose { eye: Eye::Half, mouth: Mouth::Small, dy: 1, ..calm }, vec![]);
    p.add(34, Pose { eye: Eye::Shut, mouth: Mouth::Open, tall: 1, left: Paw::Up, right: Paw::Up, ..calm }, vec![]);
    p.add(16, Pose { eye: Eye::Shiny, tall: -1, ..calm }, vec![]);
    let (left, right) = (animal.span(-1), animal.span(1));
    match act {
        Act::Butterfly => {
            // How far left and right it flies, and how it flutters.
            let (lo, hi) = (2 - reach, 11 + reach);
            let mut beat = 0;
            let mut fly = |x: i32, y: i32| {
                beat += 1;
                Some((Thing::Butterfly(beat % 2 == 0), (x, y + [0, -1, -1, 0, 1, 1][beat % 6])))
            };
            // It comes floating in from above, and the pet sees it.
            for i in 0..12 {
                let with = fly(hi - [0, 1, 2, 2, 1, 0][i as usize % 6], (i - 6).min(3));
                let sees = if i > 4 { Pose { eye: Eye::Shiny, look: 1, twitch: (i == 6) as i32, ..calm } } else { calm };
                p.add(10, Pose { with, ..sees }, vec![]);
            }
            let with = fly(hi, 2);
            p.hop(1, with);
            // There, and it flies away over the pet, to the other end.
            p.go(hi + 2 - right.1, true, |_| fly(hi, 3));
            let jump = Pose { turned: 1, mouth: Mouth::Open, left: Paw::Up, right: Paw::Up, hop: 1, ..calm };
            for (time, up, x, y) in [(9, 0, 0, 2), (8, 1, 1, 1), (10, 2, 3, 0), (8, 1, 5, 0)] {
                p.add(time, Pose { up, tall: -((up == 0) as i32), with: fly(hi - x, y), ..jump }, vec![]);
            }
            let mut x = hi - 5;
            for _ in 0..4 {
                x = (x - 2).max(lo);
                p.add(8, Pose { eye: Eye::Shiny, look: -1, with: fly(x, 1), ..calm }, vec![]);
            }
            p.go(lo + 5 - left.0, true, |_| {
                x = (x - 3).max(lo);
                fly(x, 2)
            });
            while x > lo {
                x = (x - 2).max(lo);
                p.add(8, Pose { eye: Eye::Shiny, look: -1, with: fly(x, 2), ..calm }, vec![]);
            }
            for (time, up, y) in [(9, 0, 2), (8, 1, 0), (10, 2, -3), (8, 1, -6)] {
                p.add(time, Pose { up, turned: -1, tall: -((up == 0) as i32), with: fly(lo, y), ..jump }, vec![]);
            }
            // Where did it go?
            for look in [1, -1] {
                p.add(28, Pose { look, mouth: Mouth::Small, ..calm }, vec![]);
            }
            // It sits down on the pet, which holds its breath.
            let top = (p.at + animal.top().0, animal.top().1);
            for i in 0..6 {
                let with = Some((Thing::Butterfly(i % 2 == 0), (top.0 + [3, 2, 1, 1, 0, 0][i as usize], top.1 - 5 + i)));
                p.add(10, Pose { eye: Eye::Shiny, mouth: Mouth::Small, with, ..calm }, vec![]);
            }
            for i in 0..9 {
                let with = Some((Thing::Butterfly(i % 2 == 0), top));
                let mouth = if i > 3 { Mouth::Smile } else { Mouth::Small };
                p.add(16, Pose { blush: true, mouth, with, ..happy }, vec![]);
            }
            for i in 1..6 {
                let with = Some((Thing::Butterfly(i % 2 == 0), (top.0 + i, top.1 - 2 * i)));
                p.add(10, Pose { eye: Eye::Shiny, mouth: Mouth::Open, look: 1, with, ..calm }, vec![]);
            }
            p.wave(6);
            p.go(0, false, |_| None);
        }
        Act::Ball => {
            // Where it lies at each end, and the pet beside it.
            let (lo, hi, ground) = (1 - reach, 14 + reach, 12);
            for (i, high) in FALL.into_iter().enumerate() {
                let sees = if i > 2 { Pose { eye: Eye::Shiny, look: 1, ..calm } } else { calm };
                p.add(6, Pose { with: Some((Thing::Ball(i as i32 / 3), (hi, ground - high))), ..sees }, vec![]);
            }
            let lies = |x| Some((Thing::Ball(3), (x, ground)));
            p.hop(1, lies(hi));
            p.go(hi - right.1, true, |_| lies(hi));
            for (ends, way) in [((hi, lo), 1), ((lo, hi), -1)] {
                let kick = Pose { turned: way, eye: Eye::Shiny, ..calm };
                p.add(10, Pose { tall: -1, with: lies(ends.0), ..kick }, vec![]);
                // The pet looks after it, and then runs.
                let mut t = 0.0;
                let mut flies = |by: f32| {
                    t = f32::min(t + by, 1.0);
                    (t < 1.0, Some((Thing::Ball(3 - way * (t * 8.0) as i32), throw(ends, (ground, 11), t))))
                };
                for i in 0..4 {
                    let turned = if i < 2 { way } else { -way };
                    p.add(7, Pose { turned, up: (i == 0) as i32, mouth: Mouth::Open, foot: way, with: flies(0.09).1, ..kick }, vec![]);
                }
                p.go(if way > 0 { ends.1 + 5 - left.0 } else { ends.1 - right.1 }, true, |_| flies(0.06).1);
                // It is there before the ball.
                while let (true, with) = flies(0.06) {
                    p.add(7, Pose { turned: -way, mouth: Mouth::Small, with, ..kick }, vec![]);
                }
            }
            p.love(1, 5, |_| lies(hi));
            // One last kick, up and away.
            p.add(10, Pose { turned: 1, tall: -1, with: lies(hi), ..happy }, vec![]);
            for i in 1..7 {
                let with = Some((Thing::Ball(3 - i), (hi - i, ground - 4 * i)));
                p.add(6, Pose { turned: 1, up: (i < 3) as i32, mouth: Mouth::Open, with, ..happy }, vec![]);
            }
            p.wave(6);
            p.go(0, false, |_| None);
        }
        Act::Stroll => {
            // To the nearer end first, then all the way, and home.
            let near = if from > 0 { reach } else { -reach };
            for to in [near, -near] {
                let way = (to - p.at).signum();
                p.go(to, false, |_| None);
                // What is out there?
                p.add(24, Pose { eye: Eye::Shiny, turned: way, ..calm }, vec![]);
                p.add(8, Pose { twitch: 1, turned: way, ..calm }, vec![]);
                p.add(16, Pose { turned: way, ..calm }, vec![]);
                p.add(12, calm, vec![]);
            }
            p.go(0, false, |_| None);
            p.wave(4);
        }
        Act::Snack => {
            let (lo, ground) = (1 - reach, 11);
            for (i, high) in FALL.into_iter().enumerate() {
                let sees = if i > 2 { Pose { eye: Eye::Shiny, look: -1, ..calm } } else { calm };
                p.add(6, Pose { with: Some((Thing::Berry(0), (lo, ground - high))), ..sees }, vec![]);
            }
            let lies = |eaten| Some((Thing::Berry(eaten), (lo, ground)));
            p.hop(-1, lies(0));
            p.go(lo + 5 - left.0, true, |_| lies(0));
            let eats = Pose { turned: -1, ..calm };
            // It smells good.
            for i in 0..4 {
                p.add(12, Pose { eye: Eye::Shiny, mouth: Mouth::Small, dy: i % 2, with: lies(0), ..eats }, vec![]);
            }
            for bite in 0..3 {
                p.add(13, Pose { mouth: Mouth::Open, dy: 1, with: lies(bite), ..eats }, vec![]);
                for i in 0..4 {
                    let mouth = if i % 2 == 0 { Mouth::None } else { Mouth::Small };
                    p.add(9, Pose { mouth, dy: i % 2, blush: true, with: lies(bite + 1), ..happy }, vec![]);
                }
            }
            p.love(0, 6, |_| None);
            p.go(0, false, |_| None);
        }
        Act::Disco => {
            const NOTES: [(i32, i32); 4] = [(17, 4), (16, 2), (17, 0), (17, 0)];
            for (turn, way) in [1, -1, -1, 1].into_iter().enumerate() {
                // Four steps to a side.
                for i in 0..4 {
                    p.at = (p.at + 2 * way).clamp(-reach, reach);
                    let side = if i % 2 == 0 { -1 } else { 1 };
                    let paws = if side < 0 { (Paw::Up, Paw::Out) } else { (Paw::Out, Paw::Up) };
                    let sway = Pose { dx: side, left: paws.0, right: paws.1, hop: 1, wag: -side, tilt: side, ..happy };
                    let note = vec![Note(NOTES[i].0, NOTES[i].1, turn)];
                    p.add(9, Pose { tall: -1, left: Paw::Out, right: Paw::Out, ..happy }, note.clone());
                    p.add(12, Pose { tall: 1, lean: side, foot: -side, ..sway }, note);
                }
                // Round and round.
                for i in 0..8 {
                    let turned = [-1, 0, 1, 0][i % 4];
                    let spin = Pose { turned, up: 1, hop: 1, left: Paw::Up, right: Paw::Up, ..happy };
                    p.add(6, spin, vec![Spark(3, 4, i % 3)]);
                }
            }
            p.add(12, Pose { tall: -1, left: Paw::Out, right: Paw::Out, ..happy }, vec![]);
            for (n, up) in [(0, 1), (1, 2), (2, 1)] {
                let sparks = vec![Spark(3, 4, n), Spark(17, 3, (n + 1) % 3), Confetti(n as i32)];
                p.add(11, Pose { up, hop: 1, mouth: Mouth::Open, left: Paw::Up, right: Paw::Up, ..happy }, sparks);
            }
            // It bows.
            for (time, dy) in [(12, 0), (50, 2), (20, 0)] {
                p.add(time, Pose { dy, left: Paw::Out, right: Paw::Out, ..happy }, vec![]);
            }
        }
        Act::Bubbles => {
            for (n, to) in [reach, -reach, 0].into_iter().enumerate() {
                let x = to + animal.top().0 + 1;
                let look = (to - p.at).signum();
                let mut y = 17;
                let mut rises = || {
                    y = (y - 1).max(1);
                    (y, Some((Thing::Bubble((y < 12) as usize), (x + [0, 0, 1, 1][y as usize / 2 % 4], y))))
                };
                for _ in 0..4 {
                    p.add(8, Pose { eye: Eye::Shiny, look, with: rises().1, ..calm }, vec![]);
                }
                p.go(to, true, |_| rises().1);
                loop {
                    let (y, with) = rises();
                    p.add(8, Pose { eye: Eye::Shiny, mouth: Mouth::Small, with, ..calm }, vec![]);
                    if y == 1 {
                        break;
                    }
                }
                let jump = Pose { mouth: Mouth::Open, left: Paw::Up, right: Paw::Up, hop: 1, ..calm };
                p.add(10, Pose { tall: -1, eye: Eye::Shiny, with: Some((Thing::Bubble(1), (x, 1))), ..calm }, vec![]);
                p.add(7, Pose { up: 1, with: Some((Thing::Bubble(1), (x, 0))), ..jump }, vec![]);
                for up in [2, 1] {
                    p.add(8, Pose { up, eye: Eye::Shut, with: Some((Thing::Bubble(2), (x, 0))), ..jump }, vec![]);
                }
                if n == 0 {
                    // So that is what they do.
                    p.add(30, Pose { eye: Eye::Shiny, mouth: Mouth::Small, tall: -1, ..calm }, vec![]);
                }
                p.wave(3);
            }
            p.love(0, 5, |_| None);
        }
        Act::Duckling => {
            let ground = 10;
            let mut foot = 0;
            let mut duck = |way: i32, x: i32| {
                foot += 1;
                Some((Thing::Duckling(way, foot % 2 == 0), (x, ground)))
            };
            // It comes in from the right, up to the pet.
            let (out, near) = (reach + 24, p.at + right.1 + 1);
            for (i, x) in (near..=out).rev().enumerate() {
                let sees = if i > 5 { Pose { turned: 1, eye: Eye::Shiny, twitch: (i == 7) as i32, ..calm } } else { calm };
                p.add(8, Pose { with: duck(-1, x), ..sees }, vec![]);
            }
            p.love(1, 6, |i| Some((Thing::Duckling(-1, false), (near, ground - i % 2))));
            // It follows the pet, and then the pet follows it.
            p.go(-reach, false, |at| duck(-1, at + left.1 + 1));
            let behind = p.at + left.1 + 1;
            for i in 0..4 {
                let with = Some((Thing::Duckling(-1, false), (behind, ground - i % 2)));
                p.add(14, Pose { turned: 1, blush: true, mouth: Mouth::Open, wag: i % 2, with, ..happy }, vec![]);
            }
            let ahead = behind.max(p.at + right.1 + 1);
            for x in behind..ahead {
                p.add(8, Pose { turned: 1, with: duck(1, x), ..calm }, vec![]);
            }
            p.go(4, false, |at| duck(1, at + right.1 + 1));
            for (i, x) in (p.at + right.1 + 2..=out).enumerate() {
                let paw = if i / 2 % 2 == 0 { Paw::Up } else { Paw::Wave };
                p.add(8, Pose { turned: 1, right: paw, left: paw, mouth: Mouth::Open, with: duck(1, x), ..happy }, vec![]);
            }
            p.go(0, false, |_| None);
        }
    }
    // Then it sits for as long as is left.
    let rest = (act.lasts().as_millis() as u32 / 10).saturating_sub(p.steps.iter().map(|s| s.0).sum());
    for (time, eye) in [(rest / 2, Eye::Open), (8, Eye::Half), (10, Eye::Shut), (8, Eye::Half)] {
        p.add(time, Pose { eye, ..calm }, vec![]);
    }
    p.add(rest.saturating_sub(rest / 2 + 26), calm, vec![]);
    p.steps
}

/// All it does in a mood, from where it is. Apart from falling asleep it begins
/// again after that.
fn scene(animal: Animal, mood: Mood, from: i32, reach: i32) -> Vec<Step> {
    if let Mood::Play(act) = mood {
        return play(animal, act, from, reach);
    }
    let mut all = react(mood);
    all.iter_mut().for_each(|step| step.1.at = from);
    all
}

/// What it does when something happens, or nothing yet.
fn react(mood: Mood) -> Vec<Step> {
    use Air::*;
    let calm = Pose::default();
    let still = |time, pose| (time, pose, vec![]);
    let mut all = vec![];
    match mood {
        Mood::Awake => {
            let blink = [(5, Eye::Half), (8, Eye::Shut), (5, Eye::Half)].map(|(time, eye)| still(time, Pose { eye, ..calm }));
            let (left, right) = (Pose { look: -1, ..calm }, Pose { look: 1, ..calm });
            // It breathes and blinks.
            all.extend([still(45, calm), still(38, Pose { dy: 1, ..calm }), still(40, calm)]);
            all.extend(blink.clone());
            // It looks around, and an ear hears something.
            all.extend([still(28, calm), still(34, left)]);
            for time in [8, 16] {
                all.extend([still(8, Pose { twitch: -1, ..left }), still(time, left)]);
            }
            all.extend([still(34, right), still(8, Pose { twitch: 1, ..right }), still(22, right)]);
            all.extend(blink);
            // It is pleased to see you.
            let pleased = Pose { eye: Eye::Shiny, ..calm };
            for _ in 0..2 {
                all.extend([still(11, Pose { wag: 1, tilt: 1, ..pleased }), still(11, Pose { dy: 1, tilt: -1, ..pleased })]);
            }
            all.push(still(40, Pose { wag: 1, ..pleased }));
        }
        Mood::Dance => {
            let happy = Pose { eye: Eye::Happy, ..calm };
            let low = Pose { tall: -1, left: Paw::Out, right: Paw::Out, ..happy };
            const RIGHT: [(i32, i32); 8] = [(16, 5), (17, 4), (16, 3), (17, 2), (16, 1), (17, 0), (17, 0), (17, 0)];
            const LEFT: [(i32, i32); 6] = [(0, 6), (1, 5), (0, 4), (1, 3), (0, 2), (1, 1)];
            for tune in 0..2 {
                let mut step = 0;
                let mut add = |time, pose| {
                    let mut notes = vec![Note(RIGHT[step].0, RIGHT[step].1, tune)];
                    notes.extend(step.checked_sub(2).map(|i| Note(LEFT[i].0, LEFT[i].1, tune + 1)));
                    all.push((time, pose, notes));
                    step += 1;
                };
                for side in [-1, 1] {
                    let paws = if side < 0 { (Paw::Up, Paw::Out) } else { (Paw::Out, Paw::Up) };
                    let sway = Pose { dx: side, left: paws.0, right: paws.1, hop: 1, ..happy };
                    add(10, Pose { wag: if side < 0 { 0 } else { -1 }, ..low });
                    add(9, Pose { wag: -side, tilt: side, ..sway });
                    add(12, Pose { wag: -side, tilt: side, tall: 1, lean: side, foot: -side, hop: 2, ..sway });
                    add(9, sway);
                }
            }
            let leap = Pose { mouth: Mouth::Open, left: Paw::Up, right: Paw::Up, up: 1, hop: 1, ..happy };
            all.push(still(9, low));
            all.extend([still(8, Pose { wag: 1, ..leap }), still(12, Pose { wag: 1, up: 2, ..leap }), still(8, leap)]);
        }
        Mood::Cheer => {
            let eager = Pose { eye: Eye::Shiny, ..calm };
            all.extend([still(12, eager), still(12, Pose { tall: -1, ..eager })]);
            all.push(still(14, Pose { tall: -1, dy: 1, left: Paw::Out, right: Paw::Out, ..eager }));
            let glad = Pose { eye: Eye::Happy, mouth: Mouth::Open, ..calm };
            let (arms, land) = (
                Pose { left: Paw::Up, right: Paw::Up, ..glad }, Pose { left: Paw::Out, right: Paw::Out, ..glad },
            );
            for jump in 0..4 {
                let ((ax, ay), (bx, by)) = if jump % 2 == 0 { ((3, 4), (17, 3)) } else { ((2, 6), (17, 5)) };
                let wave = Pose { left: Paw::Wave, right: Paw::Wave, up: 2, hop: 1, ..glad };
                all.extend([
                    (7, Pose { tall: 1, wag: 1, ..arms }, vec![Spark(ax, ay, 0)]),
                    (7, Pose { up: 1, hop: 1, wag: 1, ..arms }, vec![Spark(ax, ay, 1), Spark(bx, by, 0), Confetti(0)]),
                    (9, Pose { up: 2, hop: 1, tilt: 1, wag: 1, ..arms }, vec![Spark(ax, ay, 2), Spark(bx, by, 1), Confetti(1)]),
                    (9, Pose { tilt: -1, ..wave }, vec![Spark(bx, by, 2), Spark(10, 0, 0), Confetti(2)]),
                    (7, Pose { up: 1, hop: 1, ..arms }, vec![Confetti(3)]),
                    (9, Pose { tall: -1, wag: -1, ..land }, vec![Confetti(4)]),
                    (8, land, vec![Confetti(5)]),
                    (9, Pose { tall: -1, wag: 1, ..land }, vec![Confetti(6)]),
                ]);
            }
            for i in 0..8 {
                all.push((10, Pose { dy: i % 2, wag: 1 - i % 2, ..arms }, vec![Confetti(7 + i)]));
            }
            all.push((22, arms, vec![Confetti(15)]));
        }
        Mood::Sulk => {
            let hurt = Pose { eye: Eye::Half, mouth: Mouth::Frown, ears: 1, ..calm };
            // The capybara's orange rolls off.
            all.extend([
                still(22, Pose { mouth: Mouth::Small, ..calm }), still(10, Pose { aside: 1, tilt: 1, ..hurt }),
                still(10, Pose { dy: 1, falls: Some((16, 4)), tilt: 1, ..hurt }),
                still(9, Pose { tall: -1, falls: Some((17, 9)), tilt: 1, ..hurt }),
            ]);
            let sad = Pose { tall: -1, eye: Eye::Wet, mouth: Mouth::Frown, ears: 2, sad: true, ..calm };
            let away = Pose { look: 1, ..sad };
            let weep = |pose| [(14, Tear(0)), (9, Tear(1)), (9, Tear(2)), (12, Splash)].map(|(time, drop)| (time, pose, vec![drop]));
            all.push(still(40, sad));
            all.extend(weep(sad));
            all.extend([still(9, Pose { dy: 1, ..sad }), still(9, sad), still(9, Pose { dy: 1, ..sad }), still(30, away)]);
            all.extend(weep(away));
            let shut = Pose { eye: Eye::Shut, ..sad };
            all.extend([still(24, Pose { dy: 1, ..shut }), (12, shut, vec![Sigh(8)]), (12, shut, vec![Sigh(6)]), still(30, sad)]);
            all.extend(weep(sad));
            all.push(still(42, sad));
        }
        Mood::Glad => {
            let glad = Pose { eye: Eye::Happy, blush: true, ..calm };
            all.push(still(14, Pose { mouth: Mouth::Small, ..calm }));
            all.push(still(16, Pose { eye: Eye::Shiny, mouth: Mouth::Open, tall: 1, hop: 1, ..calm }));
            all.push(still(10, Pose { tall: -1, ..glad }));
            for i in 0..20 {
                let (odd, sway) = (i % 2, [-1, 0, 1, 0][i as usize % 4]);
                let mouth = if i > 5 { Mouth::Open } else { Mouth::Smile };
                let pose = Pose { left: Paw::Cheek, right: Paw::Cheek, mouth, dx: sway, tilt: sway, wag: odd * 2 - 1, dy: odd, ..glad };
                // A large heart on one side, then a small one on the other.
                let hearts = [(0, true), (4, false), (8, true), (12, false)].into_iter().filter_map(|(from, near)| {
                    let (age, large) = (i - from, if near { 2 } else { 1 });
                    let y = if near { 6 - age } else { 8 - age };
                    (0..6).contains(&age).then(|| Heart(near, odd, y, age.min(large) as usize))
                });
                all.push((10, pose, hearts.collect()));
            }
        }
        Mood::Asleep => {
            let tired = Pose { mouth: Mouth::Small, ..calm };
            let shut = Pose { eye: Eye::Shut, ..tired };
            // A yawn first.
            all.extend([
                still(22, Pose { eye: Eye::Half, ..tired }), still(12, Pose { mouth: Mouth::Open, ..shut }),
                still(48, Pose { mouth: Mouth::Yawn, tall: 1, left: Paw::Out, right: Paw::Out, ..shut }), still(12, shut),
                still(16, Pose { eye: Eye::Half, dy: 1, ..tired }), still(22, Pose { tall: -1, dy: 1, ..shut }),
            ]);
            let lies = Pose { eye: Eye::Shut, mouth: Mouth::None, lying: true, ..calm };
            all.push(still(26, lies));
            const FLOATS: [(i32, i32, usize); 6] = [(15, 5, 0), (16, 4, 0), (15, 3, 0), (16, 2, 1), (15, 1, 1), (16, 0, 1)];
            for i in 0..12 {
                let (x, y, size) = FLOATS[i as usize % 6];
                all.push((20, Pose { breath: i / 2 % 2, twitch: (i == 8) as i32, ..lies }, vec![Sleep(x, y, size)]));
            }
            all.push((20, lies, vec![Sleep(15, 1, 1)]));
        }
        Mood::Play(_) => {}
    }
    all
}

/// The step that stands for a mood when nothing may move.
fn quiet(mood: Mood, steps: usize) -> usize {
    match mood {
        Mood::Awake | Mood::Play(_) => 0,
        // A paw up, tears, a heart.
        Mood::Dance => 2,
        Mood::Cheer => 5,
        Mood::Sulk => 5,
        Mood::Glad => 7,
        Mood::Asleep => steps - 1,
    }
}

/// The drawings of something, each once, which of them shows for how long, and
/// where it is meanwhile, in dots.
pub struct Film {
    /// Dots of one drawing.
    pub size: (usize, usize),
    drawings: Vec<Drawing>,
    steps: Vec<(i32, u32)>,
    across: Vec<(i32, u32)>,
    down: Vec<(i32, u32)>,
}

/// Values that each hold for a time, as key frames from 0 to 1.
fn keys(steps: &[(i32, u32)]) -> Vec<(f32, i32)> {
    let long = steps.iter().map(|s| s.1).sum::<u32>() as f32;
    let (mut keys, mut from) = (vec![], 0);
    for same in steps.chunk_by(|a, b| a.0 == b.0) {
        let start = if from == 0 { 0.0 } else { from as f32 / long + SNAP };
        from += same.iter().map(|s| s.1).sum::<u32>();
        keys.extend([(start, same[0].0), (from as f32 / long, same[0].0)]);
    }
    keys
}

impl Film {
    pub fn new(size: (usize, usize), all: impl IntoIterator<Item = (u32, Drawing, (i32, i32))>) -> Self {
        let mut film = Self { size, drawings: vec![], steps: vec![], across: vec![], down: vec![] };
        for (time, drawing, (x, y)) in all {
            let at = film.drawings.iter().position(|d| *d == drawing).unwrap_or_else(|| {
                film.drawings.push(drawing);
                film.drawings.len() - 1
            });
            film.steps.push((at as i32, time));
            film.across.push((x, time));
            film.down.push((y, time));
        }
        film
    }

    fn pet(animal: Animal, steps: &[Step]) -> Self {
        Self::new((COLUMNS, ROWS), steps.iter().map(|(time, pose, air)| (*time, animal.draw(pose, air), (pose.at, 0))))
    }

    /// What it plays with, or none if there is nothing.
    fn thing(steps: &[Step]) -> Option<Self> {
        let mut at = steps.iter().find_map(|s| s.1.with)?.1;
        Some(Self::new((Thing::SIZE, Thing::SIZE), steps.iter().map(|(time, pose, _)| match pose.with {
            Some((thing, to)) => {
                at = to;
                (*time, thing.draw(), to)
            }
            None => (*time, Drawing::EMPTY, at),
        })))
    }

    fn time(&self) -> u32 {
        self.steps.iter().map(|s| s.1).sum()
    }
}

/// Shows a film: a window as large as one drawing, which itself moves about.
pub struct Reel {
    /// Pixels of the screen for one dot.
    dot: f32,
    window: ContainerVisual,
    film: Option<SpriteVisual>,
}

impl Reel {
    pub fn new(ui: &Ui, (wide, high): (usize, usize), dot: f32, on: &ContainerVisual) -> Result<Self> {
        let window = ui.c.CreateContainerVisual()?;
        window.SetSize(Vector2 { x: dot * wide as f32, y: dot * high as f32 })?;
        window.SetClip(&ui.c.CreateInsetClip()?)?;
        on.Children()?.InsertAtTop(&window)?;
        Ok(Self { dot, window, film: None })
    }

    /// Stands still, so many dots from its place.
    fn stay(&self, x: i32) -> Result<()> {
        for what in ["Offset.X", "Offset.Y"] {
            self.window.StopAnimation(&what.into())?;
        }
        self.window.SetOffset(Vector3 { x: x as f32 * self.dot, y: 0.0, z: 0.0 })?;
        self.film.as_ref().map_or(Ok(()), |film| film.StopAnimation(&"Offset.X".into()))
    }

    fn clear(&mut self) -> Result<()> {
        self.film.take().map_or(Ok(()), |old| self.window.Children()?.Remove(&old))
    }

    /// Puts in another film. Its last drawing stays, unless it goes on and on.
    pub fn load(&mut self, ui: &Ui, film: &Film, again: bool) -> Result<()> {
        let dot = self.dot;
        let (wide, high) = (dot * film.size.0 as f32, dot * film.size.1 as f32);
        let long = wide * film.drawings.len() as f32;
        // A little less, as a surface is rounded up to whole pixels.
        let size = ((long - 0.1) / ui.scale, (high - 0.1) / ui.scale);
        let surface = ui.gpu.surface(size, ui.scale, |dc| {
            let c = Canvas { dc, text: &ui.text };
            let mut all = film.drawings.iter().enumerate();
            all.try_for_each(|(i, drawing)| drawing.paint(&c, (i as f32 * wide / ui.scale, 0.0), dot / ui.scale))
        })?;
        let (v, brush) = (ui.c.CreateSpriteVisual()?, ui.c.CreateSurfaceBrush()?);
        brush.SetSurface(&surface)?;
        v.SetSize(Vector2 { x: long, y: high })?;
        v.SetBrush(&brush)?;
        self.window.Children()?.InsertAtTop(&v)?;
        let end = |steps: &[(i32, u32)]| steps.last().map_or(0, |s| s.0) as f32;
        v.SetOffset(Vector3 { x: -wide * end(&film.steps), y: 0.0, z: 0.0 })?;
        self.window.SetOffset(Vector3 { x: dot * end(&film.across), y: dot * end(&film.down), z: 0.0 })?;
        let (strip, window) = (&v.cast::<Visual>()?, &self.window.cast::<Visual>()?);
        for (what, which, steps, by) in [
            (strip, "Offset.X", &film.steps, -wide), (window, "Offset.X", &film.across, dot), (window, "Offset.Y", &film.down, dot),
        ] {
            if steps.windows(2).all(|s| s[0].0 == s[1].0) {
                continue;
            }
            let (a, steady) = (ui.c.CreateScalarKeyFrameAnimation()?, ui.c.CreateLinearEasingFunction()?);
            for (at, value) in keys(steps) {
                a.InsertKeyFrameWithEasingFunction(at, by * value as f32, &steady)?;
            }
            a.SetDuration(ms(u64::from(film.time()) * 10))?;
            if again {
                a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            }
            what.StartAnimation(&which.into(), &a)?;
        }
        let old = self.film.replace(v);
        old.map_or(Ok(()), |old| self.window.Children()?.Remove(&old))
    }
}

pub struct Pet {
    animal: Animal,
    /// Its place on the bar.
    root: ContainerVisual,
    own: Reel,
    /// What it plays with.
    thing: Reel,
    /// Its mood and whether it moves, or none while it cannot be seen.
    now: Option<(Mood, bool)>,
    at: Option<Vector3>,
    /// How far it can walk to each side, in dots.
    reach: i32,
    /// Where it is on its way, and since when.
    path: Vec<(i32, u32)>,
    since: Instant,
}

impl Pet {
    pub fn new(ui: &Ui, main: &Shape, animal: Animal) -> Result<Self> {
        let root = ui.c.CreateContainerVisual()?;
        let own = Reel::new(ui, (COLUMNS, ROWS), dot(ui.scale), &root)?;
        let thing = Reel::new(ui, (Thing::SIZE, Thing::SIZE), dot(ui.scale), &root)?;
        root.SetOpacity(0.0)?;
        main.lodge.Children()?.InsertAtTop(&root)?;
        Ok(Self { animal, root, own, thing, now: None, at: None, reach: 0, path: vec![], since: Instant::now() })
    }

    pub fn remove(&self, main: &Shape) -> Result<()> {
        main.lodge.Children()?.Remove(&self.root)
    }

    /// What it can do by itself where it is.
    pub fn acts(&self) -> &'static [Act] {
        if self.reach < SOME { &Act::SMALL } else { &Act::ALL }
    }

    /// Puts the middle of it at this canvas x, from where it can walk `reach`
    /// dots to each side. `low` is how much lower than usual the bar's row is.
    pub fn place(&mut self, ui: &Ui, x: f32, low: f32, reach: i32) -> Result<()> {
        let dot = dot(ui.scale);
        if reach != self.reach {
            // The bar is another one now, so it comes back to its place.
            self.reach = reach;
            self.path.clear();
            self.now = self.now.map(|n| (n.0, !n.1));
            self.own.stay(0)?;
            self.thing.clear()?;
        }
        let left = (x * ui.scale - dot * COLUMNS as f32 / 2.0).round();
        let top = (low * ui.scale + (PILL * ui.scale - dot * ROWS as f32) / 2.0).round();
        let to = Vector3 { x: left, y: top, z: 0.0 };
        if self.at.replace(to) == Some(to) {
            return Ok(());
        }
        if self.now.is_some() {
            return ui.spring_v3(&self.root, "Offset", to);
        }
        self.root.StopAnimation(&"Offset".into())?;
        self.root.SetOffset(to)
    }

    /// Dots from its place to where it walked.
    fn walked(&self) -> i32 {
        let mut left = self.since.elapsed().as_millis() as u32 / 10;
        let now = self.path.iter().find(|(_, time)| {
            let here = left < *time;
            left = left.saturating_sub(*time);
            here
        });
        now.or(self.path.last()).map_or(0, |p| p.0)
    }

    /// The same, on the canvas.
    pub fn aside(&self, ui: &Ui) -> f32 {
        self.walked() as f32 * dot(ui.scale) / ui.scale
    }

    /// Shows a mood, or hides it. Hidden or without animations nothing moves.
    pub fn play(&mut self, ui: &Ui, mood: Option<Mood>) -> Result<()> {
        let now = mood.map(|m| (m, ui.motion));
        if now == self.now {
            return Ok(());
        }
        let was = std::mem::replace(&mut self.now, now);
        // Whatever it was up to, it stops where it is.
        let from = self.walked();
        self.path = vec![(from, 1)];
        self.own.stay(from)?;
        self.thing.clear()?;
        let Some((mood, moves)) = now else {
            return ui.ease(&self.root, "Opacity", 0.0, 100);
        };
        let mut steps = scene(self.animal, mood, from, self.reach);
        // It had fallen asleep before it could be seen.
        if !moves || (mood == Mood::Asleep && was.is_none()) {
            let at = quiet(mood, steps.len());
            steps = steps.split_off(at);
            steps.truncate(1);
        }
        let film = Film::pet(self.animal, &steps);
        self.own.load(ui, &film, !matches!(mood, Mood::Asleep | Mood::Play(_)))?;
        if let Some(thing) = Film::thing(&steps) {
            self.thing.load(ui, &thing, false)?;
        }
        (self.path, self.since) = (film.across, Instant::now());
        if was.is_none() { ui.ease(&self.root, "Opacity", 1.0, 220) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::pet::{GLAD, NEWS};
    use std::time::Duration;
    use Mood::*;

    const MOODS: [Mood; 6] = [Asleep, Awake, Dance, Cheer, Sulk, Glad];
    /// As far as it can go on a bar with nothing else on it.
    const FAR: i32 = 17;

    fn film(animal: Animal, mood: Mood) -> Film {
        Film::pet(animal, &scene(animal, mood, 0, FAR))
    }

    #[test]
    fn every_pet_can_do_everything() {
        for animal in Animal::ALL {
            for mood in MOODS.into_iter().chain(Act::ALL.map(Play)) {
                let film = film(animal, mood);
                assert!(film.drawings.len() > 5, "{animal:?} {mood:?}");
                assert!(film.steps.iter().all(|s| s.1 >= 5 && (s.0 as usize) < film.drawings.len()), "{animal:?} {mood:?}");
            }
        }
        // And each looks like itself.
        let all = Animal::ALL.map(Animal::portrait);
        assert!((0..all.len()).all(|i| !all[..i].contains(&all[i])));
    }

    #[test]
    fn what_it_does_for_a_moment_is_over_with_its_mood() {
        for (mood, long) in [(Glad, GLAD), (Cheer, NEWS), (Sulk, NEWS)] {
            assert_eq!(Duration::from_millis(u64::from(film(Animal::Fox, mood).time()) * 10), long, "{mood:?}");
        }
        // From wherever it begins, and with much room, little or none.
        for (animal, act) in Animal::ALL.into_iter().flat_map(|animal| Act::ALL.map(|act| (animal, act))) {
            for (from, reach) in [(0, FAR), (FAR, FAR), (-FAR, FAR), (5, FAR), (20, 20), (0, 2), (0, 0)] {
                let time: u32 = scene(animal, Play(act), from, reach).iter().map(|s| s.0).sum();
                assert_eq!(Duration::from_millis(u64::from(time) * 10), act.lasts(), "{animal:?} {act:?} {from} {reach}");
            }
        }
    }

    #[test]
    fn it_goes_step_by_step_and_stays_on_the_bar() {
        assert!(reach(BESIDE) == 0 && reach(126.0) == FAR && reach(9999.0) == 20);
        for (animal, act) in Animal::ALL.into_iter().flat_map(|animal| Act::ALL.map(|act| (animal, act))) {
            for reach in if Act::SMALL.contains(&act) { [0, 2, FAR] } else { [SOME, FAR, 20] } {
                let steps = scene(animal, Play(act), 0, reach);
                assert!(steps.iter().all(|s| s.1.at.abs() <= reach), "{animal:?} {act:?} {reach}");
                assert!(steps.windows(2).all(|s| (s[1].1.at - s[0].1.at).abs() <= 2), "{animal:?} {act:?} {reach}");
                // Nothing it plays with jumps from place to place.
                for two in steps.windows(2) {
                    if let (Some((_, a)), Some((_, b))) = (two[0].1.with, two[1].1.with) {
                        let far = (a.0 - b.0).abs().max((a.1 - b.1).abs());
                        assert!(far <= 6, "{animal:?} {act:?} {reach}: {a:?} {b:?}");
                    }
                }
            }
        }
        // It goes to both ends, and home again.
        let path: Vec<i32> = scene(Animal::Fox, Play(Act::Stroll), 0, FAR).iter().map(|s| s.1.at).collect();
        assert!(path.contains(&FAR) && path.contains(&-FAR) && path[path.len() - 1] == 0);
    }

    #[test]
    fn what_it_plays_with_is_gone_at_the_end() {
        for (animal, act) in Animal::ALL.into_iter().flat_map(|animal| Act::ALL.map(|act| (animal, act))) {
            let steps = scene(animal, Play(act), 0, FAR);
            let alone = matches!(act, Act::Stroll | Act::Disco);
            assert!(Film::thing(&steps).is_none() == alone && steps[steps.len() - 1].1.with.is_none(), "{animal:?} {act:?}");
        }
        assert!(Act::SMALL.iter().all(|act| Act::ALL.contains(act)));
    }

    #[test]
    fn one_drawing_shows_at_any_time() {
        for mood in MOODS.into_iter().chain(Act::ALL.map(Play)) {
            let film = film(Animal::Capybara, mood);
            let keys = keys(&film.steps);
            assert!(keys[0].0 == 0.0 && keys[keys.len() - 1].0 == 1.0, "{mood:?}");
            assert!(keys.windows(2).all(|k| k[0].0 < k[1].0), "{mood:?} {keys:?}");
            // It stays while its step lasts, and the next takes over at once.
            assert!(keys.chunks(2).all(|k| k[0].1 == k[1].1), "{mood:?}");
            assert!(keys[1..keys.len() - 1].chunks(2).all(|k| k[1].0 - k[0].0 < SNAP * 1.1), "{mood:?}");
        }
    }

    #[test]
    fn it_is_sharp_and_fits_the_bar_at_any_scale() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 3.0] {
            let dot = dot(scale);
            assert!(dot >= 1.0 && dot.fract() == 0.0, "{scale}");
            let (w, h) = (dot * COLUMNS as f32 / scale, dot * ROWS as f32 / scale);
            assert!(w + BESIDE <= ROOM && h <= PILL && h > 25.0, "{scale}: {w} {h}");
        }
    }

    #[test]
    fn it_never_covers_what_is_on_the_bar() {
        let half = DOT * COLUMNS as f32 / 2.0;
        for parts in [PILL, 204.0, 370.0] {
            // The bar as wide as its parts and the pet, which are at its start.
            let bar = (100.0, 100.0 + parts + ROOM);
            let (middle, own) = perch(bar, ROOM);
            assert!(middle - half >= bar.0 + parts && middle + half <= bar.1 && own == (bar.0 + parts, bar.1));
        }
        let (middle, own) = perch((100.0, 226.0), 0.0);
        assert!(middle == 163.0 && own.0 <= middle - half && own.1 >= middle + half);
    }

    /// What is on the screen, dot by dot. Nothing is black, as the bar is.
    #[cfg(target_os = "linux")]
    fn seen(ui: &Ui, main: &Shape, (left, top): (u32, u32)) -> Vec<String> {
        ui.c.advance();
        let mut to = tiny_skia::Pixmap::new(200, 60).unwrap();
        ui.c.render(&main.root, &mut to);
        let dot = |i: u32| {
            let (x, y) = (left + i % COLUMNS as u32 * 2, top + i / COLUMNS as u32 * 2);
            let p = to.pixel(x, y).unwrap();
            // All of a dot has one colour.
            assert!((0..4).all(|i| to.pixel(x + i % 2, y + i / 2) == Some(p)), "{x} {y}");
            format!("{:02x}{:02x}{:02x}", p.red(), p.green(), p.blue())
        };
        (0..(COLUMNS * ROWS) as u32).map(dot).collect()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn it_looks_as_drawn_and_holds_still_without_animations() {
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let mut ui = Ui::new(Compositor::new().unwrap(), 1.0, false, None).unwrap();
        let main = Shape::new(&ui, (200.0, 60.0), 100.0, (160.0, PILL)).unwrap();
        let mut pet = Pet::new(&ui, &main, Animal::Capybara).unwrap();
        pet.place(&ui, 100.0, 0.0, 0).unwrap();
        let at = (80, 0);
        let shown = |mood, step: usize| {
            let (_, pose, air) = &scene(Animal::Capybara, mood, 0, 0)[step];
            let letters = Animal::Capybara.draw(pose, air).letters();
            letters.into_iter().map(|l| if l == "-" { "000000".into() } else { l }).collect::<Vec<_>>()
        };
        assert!(seen(&ui, &main, at).iter().all(|dot| dot == "000000"));
        for mood in MOODS {
            pet.play(&ui, Some(mood)).unwrap();
            ui.c.advance();
            wait(240);
            assert!(seen(&ui, &main, at) == shown(mood, quiet(mood, scene(Animal::Capybara, mood, 0, 0).len())), "{mood:?}");
            // Nothing is left to draw.
            assert!(!ui.c.advance(), "{mood:?}");
        }
        ui.motion = true;
        pet.play(&ui, Some(Dance)).unwrap();
        assert!(ui.c.advance());
        // The third step is from 0.19 to 0.31 seconds.
        wait(250);
        assert!(seen(&ui, &main, at) == shown(Dance, 2));
        // Hidden, it rests even with animations, and it is asleep at once if it
        // was when it comes back.
        pet.play(&ui, None).unwrap();
        wait(140);
        ui.c.advance();
        assert!(!ui.c.advance());
        pet.play(&ui, Some(Asleep)).unwrap();
        ui.c.advance();
        wait(240);
        assert!(seen(&ui, &main, at) == shown(Asleep, scene(Animal::Capybara, Asleep, 0, 0).len() - 1) && !ui.c.advance());
    }

    /// Falling asleep before one's eyes takes a moment, and then nothing moves.
    #[cfg(target_os = "linux")]
    #[test]
    fn it_falls_asleep_and_then_lies_still() {
        let ui = Ui::new(Compositor::new().unwrap(), 1.0, true, None).unwrap();
        let main = Shape::new(&ui, (200.0, 60.0), 100.0, (160.0, PILL)).unwrap();
        let mut pet = Pet::new(&ui, &main, Animal::Bear).unwrap();
        pet.play(&ui, Some(Awake)).unwrap();
        pet.play(&ui, Some(Asleep)).unwrap();
        assert!(ui.c.advance());
        let long = u64::from(film(Animal::Bear, Asleep).time()) * 10;
        std::thread::sleep(Duration::from_millis(long + 60));
        ui.c.advance();
        assert!(!ui.c.advance());
    }
}
