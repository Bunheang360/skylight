//! The pets that can live on the bar, drawn for Skylight and under its licence.
//! Each is put together from small parts, so that every part of it can move,
//! and all share the same poses. A dot of a drawing is a whole number of pixels
//! on the screen.

use crate::ui::Canvas;
use windows::core::Result;

pub const COLUMNS: usize = 20;
pub const ROWS: usize = 18;
/// Where they stand. Their outline is a row below that.
const GROUND: i32 = 16;
/// Dots around a drawing that can still be drawn on, but are not seen.
const AROUND: i32 = 4;

/// Red, green and blue, as in `0xff9a45`.
type Ink = u32;
/// Rows of letters that stand for inks. A full stop is nothing.
type Part = &'static [&'static str];

const LINE: Ink = 0x43293a;
const DARK: Ink = 0x2a1822;
const WHITE: Ink = 0xffffff;
const SHADE: Ink = 0x7a3350;
const CHEEK: Ink = 0xff9a9f;
const BLUSH: Ink = 0xff8089;
const MOUTH: Ink = 0x9c3448;
const TONGUE: Ink = 0xff8fa0;
const GLOW: Ink = 0xb99ad6;
const TEAR: Ink = 0x8cc8ff;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Animal {
    Capybara,
    Fox,
    Owl,
    Cat,
    Dog,
    Panda,
    Pig,
    RedPanda,
    Penguin,
    Bear,
    Otter,
}

impl Animal {
    pub const ALL: [Self; 11] = [
        Self::Capybara, Self::Fox, Self::Owl, Self::Cat, Self::Dog, Self::Panda, Self::Pig, Self::RedPanda, Self::Penguin,
        Self::Bear, Self::Otter,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Capybara => "Capybara",
            Self::Fox => "Fox",
            Self::Owl => "Owl",
            Self::Cat => "Cat",
            Self::Dog => "Dog",
            Self::Panda => "Panda",
            Self::Pig => "Pig",
            Self::RedPanda => "Red panda",
            Self::Penguin => "Penguin",
            Self::Bear => "Bear",
            Self::Otter => "Otter",
        }
    }

    /// The one with this name, however it is spelled out.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name().eq_ignore_ascii_case(name))
    }

    /// How it looks when nothing happens.
    pub fn portrait(self) -> Drawing {
        self.draw(&Pose::default(), &[])
    }

    /// The first column of it and the one after its last, near the ground, when
    /// it goes left, -1, or right, 1.
    pub fn span(self, way: i32) -> (i32, i32) {
        let drawing = self.draw(&Pose { turned: way, ..Pose::default() }, &[]);
        let low = drawing.0.chunks(COLUMNS).skip(ROWS / 2);
        let all: Vec<i32> = low.flat_map(|row| (0..COLUMNS).filter(|x| row[*x].is_some())).map(|x| x as i32).collect();
        (all.iter().copied().min().unwrap_or(0), all.iter().copied().max().unwrap_or(0) + 1)
    }

    /// Where something small sits down on it: on the nose of the capybara, which
    /// has its orange on the head, and on the heads of the others.
    pub fn top(self) -> (i32, i32) {
        match look(self) {
            None => (13, 2),
            Some(look) if look.tail.is_some() => (4, 1),
            Some(_) => (6, 1),
        }
    }

    pub fn draw(self, pose: &Pose, air: &[Air]) -> Drawing {
        // The capybara is drawn going right. The others go left, so that their
        // tails are behind them.
        let way = if self == Self::Capybara { 1 } else { -1 };
        let pose = &Pose { look: if pose.turned == 0 { pose.look } else { way }, ..*pose };
        let (mut g, tail) = match look(self) {
            None => (if pose.lying { loaf(pose) } else { capybara(pose) }, false),
            Some(look) => (if pose.lying { lie(&look, pose) } else { stand(&look, pose) }, look.tail.is_some()),
        };
        let side = match self {
            Self::Capybara => Side::Long,
            _ if tail => Side::Tail,
            _ => Side::Middle,
        };
        if pose.turned == -way {
            g.mirror();
        }
        for a in air {
            a.draw(&mut g, side);
        }
        g.done()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Eye {
    Open,
    Shiny,
    Wet,
    Half,
    Shut,
    Happy,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mouth {
    Smile,
    Open,
    Yawn,
    Frown,
    Small,
    None,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Paw {
    Down,
    /// Held out to the side.
    Out,
    Up,
    /// Up, and further out where no tail is in the way.
    Wave,
    Cheek,
}

/// How a pet holds itself. What only some of them have, such as the capybara's
/// orange, the others leave out.
#[derive(Clone, Copy)]
pub struct Pose {
    pub eye: Eye,
    pub mouth: Mouth,
    pub left: Paw,
    pub right: Paw,
    /// The head, from its place to the right and down.
    pub dx: i32,
    pub dy: i32,
    /// 1 is stretched, -1 squashed.
    pub tall: i32,
    /// Off the ground.
    pub up: i32,
    /// Dots to the right of its place on the bar. The drawing is the same.
    pub at: i32,
    /// Goes left, -1, or right, 1.
    pub turned: i32,
    /// Where it looks: -1 left, 1 right.
    pub look: i32,
    /// 1 for ears that hang a little, 2 for flat ones.
    pub ears: i32,
    /// The left ear, -1, or the right one, 1, twitches.
    pub twitch: i32,
    /// The top of the head trails behind.
    pub lean: i32,
    pub wag: i32,
    /// The left foot, -1, or the right one, 1, is lifted.
    pub foot: i32,
    pub blush: bool,
    /// Down, with the tail on the ground.
    pub sad: bool,
    pub lying: bool,
    /// Lying, its back goes up and down.
    pub breath: i32,
    /// The orange: how far above the head, to its side, leaning which way, and
    /// where it is while it falls.
    pub hop: i32,
    pub aside: i32,
    pub tilt: i32,
    pub falls: Option<(i32, i32)>,
    /// What it plays with, and where that is, in dots from the corner of the
    /// pet's own place. Drawn by itself.
    pub with: Option<(Thing, (i32, i32))>,
}

/// What it plays with.
#[derive(Clone, Copy, PartialEq)]
pub enum Thing {
    /// Whether its wings are open.
    Butterfly(bool),
    /// How far it has rolled.
    Ball(i32),
    /// How much of it is eaten.
    Berry(usize),
    /// Still small, whole, or popped.
    Bubble(usize),
    /// Goes left, -1, or right, 1, and which foot is in front.
    Duckling(i32, bool),
}

impl Thing {
    /// Dots to each side that it needs at most.
    pub const SIZE: usize = 8;

    /// In the top left corner of a drawing.
    pub fn draw(self) -> Drawing {
        const BUTTERFLY: [Part; 2] = [
            &["..b.b..", "..bbb..", "..BkB..", "..bkb..", "...k..."],
            &["bb...bb", "bBb.bBb", ".bBkBb.", "..bkb..", ".b.k.b."],
        ];
        const BALL: [Part; 4] = [
            &[".rrr.", "rrrrr", "wwwww", "rrrrr", ".rrr."],
            &[".wrr.", "wwwrr", "rwwwr", "rrwww", ".rrw."],
            &[".rwr.", "rrwrr", "rrwrr", "rrwrr", ".rwr."],
            &[".rrw.", "rrwww", "rwwwr", "wwwrr", ".wrr."],
        ];
        const BERRY: [Part; 4] = [
            &["..g..", ".ggg.", "rrrrr", "rsrsr", ".rrr.", "..r.."],
            &["..g..", ".gg..", "rrr..", "rsrr.", ".rrr.", "..r.."],
            &[".....", ".....", "rr...", "rsr..", ".rr..", "..r.."],
            &[],
        ];
        const BUBBLE: [Part; 3] = [
            &[".....", "..o..", ".o.o.", "..o..", "....."],
            &[".ooo.", "ow..o", "o...o", "o...o", ".ooo."],
            &["o.o.o", ".....", "o...o", ".....", "o.o.o"],
        ];
        const DUCKLING: [Part; 2] = [
            &["...yyy..", "...ykyoo", "y..yyy..", "yyyyyyy.", ".yYYyyy.", "..yyyy..", "..o..o.."],
            &["...yyy..", "...ykyoo", "y..yyy..", "yyyyyyy.", ".yYYyyy.", "..yyyy..", "...oo..."],
        ];
        const INKS: &[(char, Ink)] = &[
            ('b', 0x7cc4ff), ('B', 0xffe27a), ('r', 0xff5964), ('w', 0xfff6e4), ('g', 0x6ccf6a), ('s', 0xffe08a),
            ('o', 0xa9dcff), ('y', 0xffd84d), ('Y', 0xf0ad2e), ('k', DARK),
        ];
        let part = match self {
            Self::Butterfly(open) => BUTTERFLY[open as usize],
            Self::Ball(turn) => BALL[turn.rem_euclid(4) as usize],
            Self::Berry(eaten) => BERRY[eaten],
            Self::Bubble(n) => BUBBLE[n],
            Self::Duckling(_, foot) => DUCKLING[foot as usize],
        };
        let mut all = Drawing::EMPTY;
        for (j, row) in part.iter().enumerate() {
            for (i, letter) in row.chars().enumerate().filter(|l| l.1 != '.') {
                let x = if matches!(self, Self::Duckling(-1, _)) { row.len() - 1 - i } else { i };
                // On the black bar only light colours show.
                let ink = match (self, letter) {
                    (Self::Butterfly(_), 'k') => 0xf3ecff,
                    (Self::Duckling(..), 'o') => 0xff9a3c,
                    _ => ink(INKS, letter),
                };
                all.0[j * COLUMNS + x] = Some(ink);
            }
        }
        all
    }
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            eye: Eye::Open, mouth: Mouth::Smile, left: Paw::Down, right: Paw::Down, dx: 0, dy: 0, tall: 0, up: 0, at: 0, turned: 0, look: 0,
            ears: 0, twitch: 0, lean: 0, wag: 0, foot: 0, blush: false, sad: false, lying: false, breath: 0, hop: 0, aside: 0,
            tilt: 0, falls: None, with: None,
        }
    }
}

/// Where a pet leaves room beside it.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    /// It stands in the middle.
    Middle,
    /// It is further left, with a tail on the right.
    Tail,
    /// It is seen from the side and takes the whole width.
    Long,
}

/// What is in the air around a pet.
#[derive(Clone, Copy)]
pub enum Air {
    /// Place and which of them.
    Note(i32, i32, usize),
    Spark(i32, i32, usize),
    Sleep(i32, i32, usize),
    /// On the side where most room is, or the other one, that far from the top
    /// and from the edge, and its size.
    Heart(bool, i32, i32, usize),
    /// Falls from an eye, or has fallen.
    Tear(i32),
    Splash,
    Sigh(i32),
    Confetti(i32),
}

impl Air {
    fn draw(self, g: &mut Grid, side: Side) {
        const HEARTS: [Part; 3] = [&["h"], &["h.h", "hhh", ".h."], &["hh.hh", "hwhhh", ".hhh.", "..h.."]];
        const NOTES: [Part; 2] = [&[".n.", ".nn", "nn."], &[".nn", ".n.", "nn."]];
        const SPARKS: [Part; 3] = [&["y"], &[".y.", "ywy", ".y."], &["y.y", "...", "y.y"]];
        const SLEEP: [Part; 2] = [&["zzz", ".z.", "zzz"], &["zzzz", "..z.", ".z..", "zzzz"]];
        const PAPER: [Ink; 5] = [0xff8fb3, 0x6fb6ff, 0xffcf4a, 0x7ed68a, 0xc79bff];
        let eye = if side == Side::Long { (9, 14) } else { (if side == Side::Tail { 4 } else { 6 }, 13) };
        match self {
            Self::Note(x, y, n) => g.fly((x, y), NOTES[n % 2], &[('n', [0x6fb6ff, 0xff8fb3, 0xffc94d][n % 3])]),
            Self::Spark(x, y, n) => {
                let by = (n > 0) as i32;
                g.fly((x - by, y - by), SPARKS[n], &[('y', 0xffc933), ('w', 0xfff6cf)]);
            }
            Self::Sleep(x, y, n) => g.fly((x, y), SLEEP[n], &[('z', 0x8bb8ff)]),
            Self::Heart(near, x, y, n) => {
                let from = match (side, near) {
                    (Side::Long, true) => 0,
                    (Side::Long, false) => 2,
                    (Side::Tail, true) => 15,
                    (Side::Middle, true) => 16,
                    (_, false) => 0,
                };
                g.fly((from + x, y), HEARTS[n], &[('h', 0xff5478), ('w', 0xffc2cf)]);
            }
            Self::Tear(down) => {
                let y = eye.1 + down;
                g.over.push(((eye.0, y), 0x6db8ff));
                if down < 2 {
                    g.over.push(((eye.0, y + 1), 0x6db8ff));
                }
            }
            Self::Splash => g.over.extend([((eye.0 - 1, GROUND), 0xa9d6ff), ((eye.0 + 1, GROUND), 0xa9d6ff)]),
            Self::Sigh(y) => g.fly((17, y), &[".d", "dd"], &[('d', 0xcfd6e4)]),
            Self::Confetti(n) => {
                for i in 0..9 {
                    let (x, y) = ((i * 7 + 3) % 20, (i * 5 + n * 2) % 22 - 3);
                    // Never before a face.
                    if y < 4 || (y < 11 && !(3..=15).contains(&x)) {
                        g.behind.push(((x, y), PAPER[i as usize % 5]));
                    }
                }
            }
        }
    }
}

/// Dots, row by row.
#[derive(Clone, PartialEq)]
pub struct Drawing([Option<Ink>; COLUMNS * ROWS]);

impl Drawing {
    pub const EMPTY: Self = Self([None; COLUMNS * ROWS]);

    /// Draws it with its top left corner here and dots of this size.
    pub fn paint(&self, c: &Canvas, (x, y): (f32, f32), dot: f32) -> Result<()> {
        for (j, row) in self.0.chunks(COLUMNS).enumerate() {
            let mut from = 0;
            // Dots of one colour are one stroke.
            for run in row.chunk_by(|a, b| a == b) {
                if let Some(ink) = run[0] {
                    let part = |shift: u32| (ink >> shift & 0xff) as f32 / 255.0;
                    let area = (x + from as f32 * dot, y + j as f32 * dot, run.len() as f32 * dot, dot);
                    c.card(area, 0.0, &c.color((part(16), part(8), part(0)), 1.0)?);
                }
                from += run.len();
            }
        }
        Ok(())
    }

    /// Every dot as its colour, or as a dash where there is none.
    #[cfg(all(test, target_os = "linux"))]
    pub fn letters(&self) -> Vec<String> {
        self.0.iter().map(|dot| dot.map_or("-".into(), |ink| format!("{ink:06x}"))).collect()
    }
}

const WIDE: usize = COLUMNS + 2 * AROUND as usize;
const HIGH: usize = ROWS + 2 * AROUND as usize;

/// A drawing in the making.
struct Grid {
    inks: &'static [(char, Ink)],
    dots: [Option<Ink>; WIDE * HIGH],
    behind: Vec<((i32, i32), Ink)>,
    over: Vec<((i32, i32), Ink)>,
}

fn place((x, y): (i32, i32)) -> Option<usize> {
    let (x, y) = (x + AROUND, y + AROUND);
    ((0..WIDE as i32).contains(&x) && (0..HIGH as i32).contains(&y)).then(|| y as usize * WIDE + x as usize)
}

fn beside((x, y): (i32, i32)) -> [(i32, i32); 4] {
    [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]
}

fn ink(inks: &[(char, Ink)], letter: char) -> Ink {
    inks.iter().find(|i| i.0 == letter).map_or(LINE, |i| i.1)
}

/// `a`, and `part` of the way to the colour of shadows.
fn shaded(a: Ink, part: f64) -> Ink {
    [16, 8, 0].into_iter().fold(0, |all, shift| {
        let (from, to) = (f64::from(a >> shift & 0xff), f64::from(SHADE >> shift & 0xff));
        all | ((from + (to - from) * part).round() as u32) << shift
    })
}

/// A part, from which corner, and whether it is mirrored.
type Put = ((i32, i32), Part, bool);

impl Grid {
    fn new(inks: &'static [(char, Ink)]) -> Self {
        Self { inks, dots: [None; WIDE * HIGH], behind: vec![], over: vec![] }
    }

    fn at(&self, at: (i32, i32)) -> Option<Ink> {
        place(at).and_then(|i| self.dots[i])
    }

    fn dot(&mut self, at: (i32, i32), ink: Ink) {
        if let Some(i) = place(at) {
            self.dots[i] = Some(ink);
        }
    }

    fn dots(&mut self, all: &[(i32, i32)], ink: Ink) {
        all.iter().for_each(|at| self.dot(*at, ink));
    }

    fn put(&mut self, at: (i32, i32), part: Part) {
        self.parts(&[(at, part, false)], false);
    }

    /// The same, with an outline against what is there.
    fn lay(&mut self, at: (i32, i32), part: Part) {
        self.parts(&[(at, part, false)], true);
    }

    /// Puts several parts down as one. The later ones cover the earlier.
    fn parts(&mut self, all: &[Put], line: bool) {
        let mut new = [None; WIDE * HIGH];
        let mut places = vec![];
        for ((x, y), part, mirrored) in all {
            for (j, row) in part.iter().enumerate() {
                for (i, letter) in row.chars().enumerate().filter(|l| l.1 != '.') {
                    let i = if *mirrored { row.len() - 1 - i } else { i };
                    let at = (x + i as i32, y + j as i32);
                    if let Some(i) = place(at) {
                        new[i] = Some(ink(self.inks, letter));
                        places.push(at);
                    }
                }
            }
        }
        for at in places.iter().filter(|_| line).flat_map(|at| beside(*at)) {
            if place(at).is_some_and(|i| new[i].is_none() && self.dots[i].is_some()) {
                self.dot(at, LINE);
            }
        }
        for at in places {
            place(at).into_iter().for_each(|i| self.dots[i] = new[i]);
        }
    }

    fn fly(&mut self, (x, y): (i32, i32), part: Part, inks: &[(char, Ink)]) {
        for (j, row) in part.iter().enumerate() {
            for (i, letter) in row.chars().enumerate().filter(|l| l.1 != '.') {
                self.behind.push(((x + i as i32, y + j as i32), ink(inks, letter)));
            }
        }
    }

    /// Turns it to the other side.
    fn mirror(&mut self) {
        self.dots.chunks_mut(WIDE).for_each(<[_]>::reverse);
    }

    fn done(self) -> Drawing {
        let mut all = [None; COLUMNS * ROWS];
        for (i, to) in all.iter_mut().enumerate() {
            let at = ((i % COLUMNS) as i32, (i / COLUMNS) as i32);
            let line = || beside(at).into_iter().any(|b| self.at(b).is_some()).then_some(LINE);
            let last = |of: &[((i32, i32), Ink)]| of.iter().rev().find(|o| o.0 == at).map(|o| o.1);
            *to = last(&self.over).or_else(|| self.at(at)).or_else(line).or_else(|| last(&self.behind));
        }
        Drawing(all)
    }
}

enum Nose {
    Dot(Ink),
    Snout,
    Beak,
    /// A bill, wider than a beak.
    Bill,
}

struct Tail {
    up: Part,
    low: Part,
    /// Round it while it lies.
    round: Part,
}

/// The parts of a pet that stands and looks at you.
struct Look {
    inks: &'static [(char, Ink)],
    face: [Part; 8],
    /// The upper row of the body, and those below.
    body: [Part; 2],
    /// The left ear, its place on the head, and a flat right one.
    ears: Option<(Part, (i32, i32), Part)>,
    /// Ears that hang at the side.
    side: Option<Part>,
    nose: Nose,
    tail: Option<Tail>,
    /// One, two and three rows of an arm, and the letter of the feet.
    arm: [Part; 3],
    foot: char,
    /// Closed eyes, where a dark line would not show.
    lid: Option<Ink>,
    tuft: bool,
    shell: bool,
    /// Beside it while it is sad.
    comfort: Option<Part>,
    /// Its back while it lies, and what is on that: how far to the right, how
    /// far below the top or else on the ground, and whether with an outline.
    back: [Part; 3],
    lying: &'static [(i32, Option<i32>, bool, Part)],
}

const SHELL: Part = &[".ss.", "sSss", "ssSs"];
const FEET: Part = &["ddd", "ddd"];
const ARMS: [Part; 3] = [&["cc"], &["cc", "cc"], &["cc", "cc", "cc"]];
const DARK_ARMS: [Part; 3] = [&["dd"], &["dd", "dd"], &["dd", "dd", "dd"]];
const BACK: [Part; 3] = [&["..ccccc.."], &[".ccccccc."], &["ccccccccc"]];
const FLAT: Part = &["cc", "ccc", "cc"];

const PLAIN: Look = Look {
    inks: &[], face: [&["cccccccccccc"]; 8], body: [&["cwwwwwwc"], &["ccwwwwcc"]], ears: None, side: None, nose: Nose::Snout,
    tail: None, arm: ARMS, foot: 'd', lid: None, tuft: false, shell: false, comfort: None, back: BACK, lying: &[],
};

const FULL: Part = &["cccccccccccc"];
const TOP: Part = &[".cccccccccc."];
const PALE: Part = &["wwwwwwwwwwww"];
const CHIN: Part = &[".wwwwwwwwww."];

/// All but the capybara, which is seen from the side.
fn look(animal: Animal) -> Option<Look> {
    Some(match animal {
        Animal::Capybara => return None,
        Animal::Fox => Look {
            inks: &[('c', 0xff9a45), ('w', 0xfff3e0), ('i', 0xffd3b0), ('d', 0x8a4b30)],
            face: [TOP, FULL, FULL, FULL, &["wwccccccccww"], PALE, PALE, CHIN],
            ears: Some((&["cc..", "cic.", "ciic"], (0, -3), FLAT)),
            nose: Nose::Dot(0x5a3024),
            tail: Some(Tail {
                up: &["....www.", "...wwwww", "...wwwww", "...ccccc", "...ccccc", "..ccccc.", ".ccccc..", "cccc...."],
                low: &["ccccww", "cccwww"],
                round: &["wwwcccc", ".wwcccc"],
            }),
            ..PLAIN
        },
        Animal::Owl => Look {
            inks: &[('c', 0xc08850), ('w', 0xfff3dc), ('d', 0x94643a), ('o', 0xffb53d), ('O', 0xf3933a), ('s', 0xe2b684)],
            face: [&[".ccccddcccc."], &["cwwwcddcwwwc"], &["wwwwwccwwwww"], PALE, PALE, PALE, &["cwwwwwwwwwwc"], TOP],
            body: [&["cwswwswc"], &["cwwsswwc"]],
            ears: Some((&["c...", "cc.."], (0, -2), FLAT)),
            nose: Nose::Beak,
            arm: DARK_ARMS,
            foot: 'o',
            lying: &[(12, Some(3), true, &["dddd.", ".dddd", "..ddd"]), (17, None, true, &["oo", "oo"])],
            ..PLAIN
        },
        Animal::Cat => Look {
            inks: &[('c', 0xb1bfd9), ('w', 0xffffff), ('i', 0xffb9c6), ('t', 0x8291b2), ('d', 0xffffff)],
            face: [
                &[".cctcttctcc."], &["ccctcttctccc"], FULL, FULL, &["tcccccccccct"], &["ccccwwwwcccc"], &["tccwwwwwwcct"],
                &[".ccwwwwwwcc."],
            ],
            ears: Some((&["c...", "cc..", "cicc"], (0, -3), FLAT)),
            nose: Nose::Dot(0xff8799),
            tail: Some(Tail {
                up: &[".....cc.", "....ccc.", "....tt..", "....cc..", ".....cc.", "....ttt.", "..cccc..", "cccc...."],
                low: &["......", "ctcctc"],
                round: &[".......", ".ctcctc"],
            }),
            lying: &[(13, Some(0), false, &["t...", "t..t", "t..t"])],
            ..PLAIN
        },
        Animal::Dog => Look {
            inks: &[
                ('c', 0xf9c07a), ('w', 0xfff8ec), ('b', 0xb06f3f), ('d', 0xfff8ec), ('q', 0xd9904f), ('r', 0xf0585c), ('y', 0xffd04d),
            ],
            face: [
                &[".ccccwwcccc."], &["cccccwwccccc"], &["cccccwwqqqcc"], &["cccccwwqqqqc"], &["ccccwwwwqqcc"], &["cccwwwwwwccc"],
                &["ccwwwwwwwwcc"], &[".cwwwwwwwwc."],
            ],
            body: [&["rrryyrrr"], &["ccwwwwcc"]],
            side: Some(&["bb", "bb", "bb", "bb", "b."]),
            nose: Nose::Dot(0x5a3024),
            tail: Some(Tail {
                up: &["........", "........", ".....ww.", "....cww.", "....ccc.", "...ccc..", ".cccc...", "ccc....."],
                low: &["......", "cccwww"],
                round: &[".......", "wwwcccc"],
            }),
            ..PLAIN
        },
        Animal::Panda => Look {
            inks: &[('c', 0xffffff), ('j', 0x6d6d82), ('d', 0x5a5a6b)],
            face: [
                TOP, FULL, &["ccjjccccjjcc"], &["cjjjjccjjjjc"], &["cjjjjccjjjjc"], &["cjjjccccjjjc"], FULL, TOP,
            ],
            body: [&["jjjjjjjj"], &["jccccccj"]],
            ears: Some((&[".jj.", "jjjj", "jjjj"], (-1, -2), &["jj", "jjj", "jj"])),
            nose: Nose::Dot(0x3c3c4a),
            arm: DARK_ARMS,
            lid: Some(0x1c0f18),
            back: [&["..jjjjc.."], &[".jjjjccc."], &["jjjjccccc"]],
            lying: &[(15, None, true, FEET)],
            ..PLAIN
        },
        Animal::Pig => Look {
            inks: &[('c', 0xffc0cb), ('t', 0xf994a9), ('n', 0xb04c66), ('d', 0xf994a9), ('w', 0xffdde3)],
            face: [TOP, FULL, FULL, FULL, FULL, &["ccccttttcccc"], &["ccccnttncccc"], TOP],
            ears: Some((&["tt..", "ttt."], (0, -2), &["tt", "ttt", "tt"])),
            tail: Some(Tail {
                up: &["........", "........", "........", ".....tt.", "....t.t.", "....ttt.", ".ttt....", "........"],
                low: &["......", "ttt..."],
                round: &[],
            }),
            lying: &[(15, None, true, FEET), (18, Some(1), false, &["t", "t"])],
            ..PLAIN
        },
        Animal::RedPanda => Look {
            inks: &[('c', 0xec7039), ('w', 0xfff5e6), ('j', 0x7a3b30), ('d', 0x7a3b30), ('i', 0xc9694a), ('R', 0xffc078)],
            face: [TOP, &["ccwwccccwwcc"], FULL, FULL, &["wccccccccccw"], &["wwcwwwwwwcww"], &["wwcwwwwwwcww"], CHIN],
            body: [&["cjjjjjjc"], &["cjjjjjjc"]],
            ears: Some((&[".ww.", "wiiw", "wiic"], (-1, -2), &["ww", "www", "ww"])),
            nose: Nose::Dot(0x5a2a20),
            arm: DARK_ARMS,
            tail: Some(Tail {
                up: &["....jjj.", "...jjjjj", "...ccccc", "...RRRRR", "...ccccc", "..RRRRR.", ".ccccc..", "cccc...."],
                low: &["cRcRcj", "RcRcRj"],
                round: &["jcRRccR", ".cRRccR"],
            }),
            ..PLAIN
        },
        Animal::Penguin => Look {
            inks: &[('c', 0x6c97f2), ('w', 0xffffff), ('d', 0x4f78d6), ('o', 0xffb53d), ('O', 0xf3933a)],
            face: [
                TOP, FULL, &["ccwwwccwwwcc"], &["cwwwwwwwwwwc"], &["cwwwwwwwwwwc"], &["cwwwwwwwwwwc"], &["cwwwwwwwwwwc"],
                &[".cwwwwwwwwc."],
            ],
            body: [&["cwwwwwwc"], &["cwwwwwwc"]],
            nose: Nose::Bill,
            arm: DARK_ARMS,
            foot: 'o',
            tuft: true,
            lying: &[(12, Some(3), true, &["dddd.", ".dddd", "..ddd"]), (17, None, true, &["oo", "oo"])],
            ..PLAIN
        },
        Animal::Bear => Look {
            inks: &[('c', 0xbd8050), ('m', 0xf8d8aa), ('d', 0x94603a), ('w', 0xf8d8aa), ('y', 0xffcf4a), ('q', 0xe58a50)],
            face: [
                TOP, FULL, FULL, FULL, &["ccccmmmmcccc"], &["cccmmmmmmccc"], &["cccmmmmmmccc"], &[".ccmmmmmmcc."],
            ],
            body: [&["ccwwwwcc"], &["cwwwwwwc"]],
            ears: Some((&[".cc.", "cmmc", "cmmc"], (-1, -2), FLAT)),
            nose: Nose::Dot(0x4a2c1e),
            // Honey.
            comfort: Some(&["yyy", "qyq", "qqq", "qqq"]),
            lying: &[(15, None, true, FEET)],
            ..PLAIN
        },
        Animal::Otter => Look {
            inks: &[('c', 0xb28258), ('w', 0xfeedd2), ('d', 0x8a5c3a), ('s', 0xffa9a0), ('S', 0xffdcd6)],
            face: [TOP, FULL, FULL, FULL, &["ccccwwwwcccc"], &["cwwwwwwwwwwc"], PALE, CHIN],
            side: Some(&["dd", "dd"]),
            nose: Nose::Dot(0x4a2c1e),
            tail: Some(Tail {
                up: &["........", "........", ".....cc.", ".....cc.", "....ccc.", "...cccc.", ".ccccc..", "ccccc..."],
                low: &["ccccc.", "cccccc"],
                round: &["..ccccc", "ccccccc"],
            }),
            shell: true,
            lying: &[(13, Some(-2), true, SHELL)],
            ..PLAIN
        },
    })
}

fn stand(look: &Look, pose: &Pose) -> Grid {
    let mut g = Grid::new(look.inks);
    let x = if look.tail.is_some() { 2 } else { 4 };
    // Rows of the body, and the one its feet are in.
    let (tall, base) = (2 + pose.tall, GROUND - pose.up);
    if let Some(tail) = &look.tail {
        if pose.sad {
            g.put((x + 10, GROUND - 1), tail.low);
        } else {
            // Its root stays where it is.
            let by = |j: usize| if j < 5 { pose.wag } else { 0 };
            (0..8).for_each(|j| g.put((x + 9 + by(j), base - 8 + j as i32), &tail.up[j..=j]));
        }
    }
    for j in 0..tall {
        g.put((x + 2, base - tall + j), look.body[(j > 0) as usize]);
    }
    let foot = ink(look.inks, look.foot);
    for (side, from) in [(-1, 0), (1, 5)] {
        let y = base - (pose.foot == side) as i32;
        (0..3).for_each(|i| g.dot((x + 2 + from + i, y), foot));
    }
    if pose.up > 0 {
        // In the air there is more between them.
        for i in [2, 5] {
            place((x + 2 + i, base)).into_iter().for_each(|i| g.dots[i] = None);
        }
    }
    let y = base - tall - 8 + pose.dy;
    for at in (0..8).map(|i| (x + 2 + i, y + 8)) {
        if let Some(ink) = g.at(at) {
            g.dot(at, shaded(ink, 0.16));
        }
    }
    let paws = [(pose.left, true), (pose.right, false)];
    for (_, left) in paws.into_iter().filter(|p| p.0 == Paw::Out) {
        let arm = look.arm[(tall > 1) as usize];
        g.lay((if left { x } else { x + 10 }, base - tall + (tall > 1) as i32), arm);
    }
    let x = x + pose.dx;
    head(&mut g, look, (x, y), pose, false);
    for (paw, left) in paws {
        let out = (paw == Paw::Wave && look.tail.is_none()) as i32;
        let up = if left { x - 1 - out } else { x + 11 + out };
        match paw {
            Paw::Up => g.lay((up, y + 3), look.arm[2]),
            Paw::Wave => g.lay((up, y + 3 + out), look.arm[2]),
            Paw::Cheek => g.lay((if left { x } else { x + 10 }, y + 6), look.arm[1]),
            Paw::Down | Paw::Out => {}
        }
    }
    if look.shell && pose.left == Paw::Down && pose.right == Paw::Down && tall > 1 {
        g.lay((x - pose.dx + 4, base - 2), if tall > 2 { &SHELL[1..] } else { SHELL });
    }
    if let Some(comfort) = look.comfort.filter(|_| pose.sad) {
        g.lay((16, 13), comfort);
    }
    g
}

fn lie(look: &Look, pose: &Pose) -> Grid {
    let mut g = Grid::new(look.inks);
    let top = GROUND - 6 - pose.breath;
    for y in top..=GROUND {
        g.put((10, y), look.back[(y - top).min(2) as usize]);
    }
    if let Some(tail) = &look.tail {
        g.lay((12, GROUND - 1), tail.round);
    }
    for (x, y, line, part) in look.lying {
        g.parts(&[((*x, y.map_or(GROUND - 1, |y| top + y)), part, false)], *line);
    }
    head(&mut g, look, (1, GROUND - 7), pose, true);
    g
}

/// Its top left corner is that of the face. `line` parts it from the body.
fn head(g: &mut Grid, look: &Look, (x, y): (i32, i32), pose: &Pose, line: bool) {
    let mut all: Vec<Put> = vec![];
    let twitches = |side| pose.twitch == side;
    if let Some((ear, (ex, ey), flat)) = look.ears {
        if pose.ears > 1 {
            all.extend([((x - 2, y + 2), flat, true), ((x + 11, y + 2), flat, false)]);
        } else {
            let down = |side| y + ey + pose.ears.max(twitches(side) as i32);
            all.push(((x + ex + pose.lean, down(-1)), ear, false));
            all.push(((x + 8 - ex + pose.lean, down(1)), ear, true));
        }
    }
    if look.tuft {
        all.push(((x + 5 + pose.lean, y - 1), &["cc"], false));
        if pose.ears == 0 {
            all.push(((x + 6 + pose.lean - (pose.twitch != 0) as i32, y - 2), &["c"], false));
        }
    }
    for (j, row) in look.face.into_iter().enumerate() {
        all.push(((x + if j < 2 { pose.lean } else { 0 }, y + j as i32), row, false));
    }
    g.parts(&all, line);
    if let Some(ear) = look.side {
        for (side, x) in [(-1, x - 1), (1, x + 11)] {
            let y = y + 1 + pose.ears.min(1) - twitches(side) as i32;
            g.parts(&[((x, y), ear, side > 0)], true);
        }
    }

    let beak = matches!(look.nose, Nose::Beak | Nose::Bill);
    let shine = if beak { 0xa3abd0 } else { WHITE };
    for x in [x + 2, x + 8] {
        eye(g, (x, y + 3), pose, shine, look.lid.unwrap_or(DARK));
    }
    let row = y + 6;
    if pose.blush {
        g.dots(&[(x, row), (x + 1, row), (x + 2, row), (x + 9, row), (x + 10, row), (x + 11, row)], BLUSH);
        g.dots(&[(x + 1, row + 1), (x + 10, row + 1)], BLUSH);
    } else {
        g.dots(&[(x, row), (x + 1, row), (x + 10, row), (x + 11, row)], CHEEK);
    }
    // The two dots in the middle of a row, and those beside them.
    let middle = |y| [(x + 5, y), (x + 6, y)];
    let sides = |y| [(x + 4, y), (x + 7, y)];
    let wide = matches!(pose.mouth, Mouth::Open | Mouth::Yawn);
    match look.nose {
        Nose::Snout => match pose.mouth {
            Mouth::Open | Mouth::Yawn => g.dots(&middle(row + 1), MOUTH),
            Mouth::Smile => g.dots(&middle(row + 1), 0xe07a92),
            Mouth::Frown => g.dots(&middle(row + 1), 0xb04c66),
            Mouth::Small | Mouth::None => {}
        },
        Nose::Beak | Nose::Bill => {
            let (upper, lower) = (ink(look.inks, 'o'), ink(look.inks, 'O'));
            let bill = matches!(look.nose, Nose::Bill);
            g.dots(&middle(row - 1), upper);
            g.dots(&middle(row), if wide { 0xc8445a } else { lower });
            if wide {
                g.dots(&middle(row + 1), lower);
            }
            if bill {
                g.dots(&sides(if wide { row - 1 } else { row }), if wide { upper } else { lower });
            }
        }
        Nose::Dot(nose) => {
            let line = if look.lid.is_some() { 0x4a4a5a } else { 0x7a4234 };
            g.dots(&middle(row - 1), nose);
            match pose.mouth {
                Mouth::Smile => g.dots(&middle(row), 0xf07f8f),
                Mouth::Open | Mouth::Yawn => {
                    g.dots(&middle(row), MOUTH);
                    g.dots(&middle(row + 1), TONGUE);
                    if pose.mouth == Mouth::Yawn {
                        g.dots(&sides(row), MOUTH);
                    }
                }
                Mouth::Frown => {
                    g.dots(&middle(row), line);
                    g.dots(&sides(row + 1), line);
                }
                Mouth::Small => g.dots(&middle(row + 1), line),
                Mouth::None => {}
            }
        }
    }
}

/// Two dots wide and three high. Shut, it reaches a dot further on both sides.
fn eye(g: &mut Grid, (x, y): (i32, i32), pose: &Pose, shine: Ink, lid: Ink) {
    let at = x + pose.look;
    let from = match pose.eye {
        Eye::Happy => return g.dots(&[(x - 1, y + 1), (x, y), (x + 1, y), (x + 2, y + 1)], lid),
        Eye::Shut => return g.dots(&[(x - 1, y), (x, y + 1), (x + 1, y + 1), (x + 2, y)], lid),
        Eye::Half => 1,
        Eye::Open | Eye::Shiny | Eye::Wet => 0,
    };
    for y in y + from..y + 3 {
        g.dots(&[(at, y), (at + 1, y)], DARK);
    }
    if from == 0 {
        g.dot((at, y), shine);
    }
    match pose.eye {
        Eye::Shiny => g.dot((at + 1, y + 2), GLOW),
        Eye::Wet => g.dots(&[(at, y + 2), (at + 1, y + 2)], TEAR),
        _ => {}
    }
}

const BROWN: &[(char, Ink)] = &[
    ('c', 0xd9a066), ('s', 0xa9744a), ('S', 0xc08655), ('d', 0x8f5f3c), ('o', 0xffa33a), ('O', 0xffd595), ('v', 0x6cc45a),
    ('w', 0xefc793),
];

/// A round loaf with a big soft nose, and an orange on its head.
fn capybara(pose: &Pose) -> Grid {
    let mut g = Grid::new(BROWN);
    // Sad, its head hangs and its ear with it, and the orange lies before it.
    let (dx, dy, ears) = if pose.sad { (pose.dx - 2, pose.dy + 2, 1) } else { (pose.dx, pose.dy, pose.ears) };
    let base = GROUND - pose.up;
    let high = if pose.tall < 0 { 6 } else { 7 + pose.tall };
    for j in 0..high {
        let row: Part = match j + (pose.tall < 0) as i32 {
            0 => &["..ccccccccc"],
            1 => &[".cccccccccc"],
            _ => &["ccccccccccc"],
        };
        g.put((1, base - high + j), row);
    }
    let (coat, foot) = (ink(BROWN, 'c'), ink(BROWN, 'd'));
    if pose.wag != 0 {
        g.dot((0, base - 4 - (pose.wag > 0) as i32), coat);
    }
    for (side, x) in [(-1, 2), (1, 9)] {
        let y = base - (pose.foot == side) as i32;
        g.dots(&[(x, y), (x + 1, y), (x + 2, y)], foot);
    }
    g.dots(&[(3, base - 1), (3, base - 2), (4, base - 3), (5, base - 3)], shaded(coat, 0.22));
    let (x, y) = (7 + dx, GROUND - 10 - pose.tall - pose.up + dy);
    profile(&mut g, (x, y), pose, ears);
    if matches!(pose.left, Paw::Up | Paw::Wave) {
        g.lay((x + 6, y + 8 - (pose.left == Paw::Up) as i32), &["cc", "cc"]);
    }
    let on = (x + 5 + pose.aside, y - 3 - pose.hop);
    orange(&mut g, pose.falls.or(pose.sad.then_some((17, GROUND - 2))).unwrap_or(on), pose.tilt);
    g
}

/// The same, lying.
fn loaf(pose: &Pose) -> Grid {
    let mut g = Grid::new(BROWN);
    let top = GROUND - 6 - pose.breath;
    for y in top..=GROUND {
        let row: Part = match y - top {
            0 => &["..ccccccc.."],
            1 => &[".cccccccccc"],
            _ => &["cccccccccccc"],
        };
        g.put((1, y), row);
    }
    g.dots(&[(2, GROUND), (3, GROUND), (4, GROUND)], ink(BROWN, 'd'));
    profile(&mut g, (7, GROUND - 7), pose, 0);
    orange(&mut g, (12, GROUND - 10), 0);
    g
}

/// The capybara's head, from the side.
fn profile(g: &mut Grid, (x, y): (i32, i32), pose: &Pose, ears: i32) {
    const HEAD: Part = &[
        ".cccccccc..", "ccccccccccs", "ccccccccSss", "ccccccccSss", "ccccccccSss", "ccccccccSss", "ccccccccSss", ".cccccccss.",
    ];
    let ear = ((x + 1, y - 2 + ears.max((pose.twitch != 0) as i32)), &[".dd", "ddd", "ddd"] as Part, false);
    g.parts(&[ear, ((x, y), HEAD, false)], true);
    g.dots(&[(x + 3, y), (x + 4, y)], ink(BROWN, 'w'));
    // Shut, its eye is lower than that of the others.
    let low = matches!(pose.eye, Eye::Shut | Eye::Happy) as i32;
    eye(g, (x + 4, y + 2 + low), pose, WHITE, DARK);
    if pose.blush {
        g.dots(&[(x + 1, y + 5), (x + 2, y + 5), (x + 3, y + 5), (x + 1, y + 6), (x + 2, y + 6), (x + 3, y + 6)], BLUSH);
    } else {
        g.dots(&[(x + 1, y + 5), (x + 2, y + 5)], CHEEK);
    }
    g.dot((x + 9, y + 3), DARK);
    let line = 0x6b3a26;
    match pose.mouth {
        Mouth::Smile => g.dots(&[(x + 7, y + 5), (x + 8, y + 6), (x + 9, y + 6)], line),
        Mouth::Open => {
            g.dots(&[(x + 7, y + 5), (x + 8, y + 5), (x + 9, y + 5)], line);
            g.dots(&[(x + 8, y + 6), (x + 9, y + 6)], TONGUE);
        }
        Mouth::Yawn => {
            (7..10).for_each(|i| g.dots(&[(x + i, y + 5), (x + i, y + 6)], MOUTH));
            g.dots(&[(x + 8, y + 7), (x + 9, y + 7)], TONGUE);
        }
        Mouth::Frown => g.dots(&[(x + 7, y + 6), (x + 8, y + 5), (x + 9, y + 5)], line),
        Mouth::Small | Mouth::None => g.dots(&[(x + 8, y + 6), (x + 9, y + 6)], line),
    }
}

fn orange(g: &mut Grid, at: (i32, i32), tilt: i32) {
    g.lay(at, match tilt {
        0 => &[".v.", "oOo", "ooo"],
        1.. => &["..v", "oOo", "ooo"],
        _ => &["v..", "Ooo", "ooo"],
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_are_whole() {
        for look in Animal::ALL.into_iter().filter_map(look) {
            let known = |part: Part| part.iter().flat_map(|r| r.chars()).all(|c| c == '.' || look.inks.iter().any(|i| i.0 == c));
            let wide = |part: Part, wide: usize| part.len() == 1 && part[0].len() == wide && known(part);
            assert!(look.face.into_iter().all(|row| wide(row, 12)));
            assert!(look.body.into_iter().all(|row| wide(row, 8)));
            assert!(look.back.into_iter().all(|row| wide(row, 9)));
            assert!(look.lying.iter().all(|l| known(l.3)) && look.comfort.is_none_or(known) && look.side.is_none_or(known));
            assert!(look.arm.into_iter().all(known) && look.inks.iter().any(|i| i.0 == look.foot));
            assert!(look.ears.is_none_or(|(ear, _, flat)| known(ear) && known(flat) && ear.iter().all(|r| r.len() == 4)));
            assert!(look.tail.is_none_or(|t| t.up.len() == 8 && known(t.up) && known(t.low) && known(t.round)));
        }
    }

    #[test]
    fn a_name_finds_its_pet() {
        for animal in Animal::ALL {
            assert_eq!(Animal::named(&animal.name().to_lowercase()), Some(animal));
        }
        assert_eq!((Animal::named("no"), Animal::named("")), (None, None));
    }
}
