//! What the user added to the closed bar, left of the music: an icon of their
//! own, the date and time, the battery and how many tasks are left.

use super::parts::tinted;
use super::PILL;
use crate::render::icons;
use crate::render::text::{style, Align, Style};
use crate::shape::Shape;
use crate::ui::{Canvas, Layer, Ui};
use windows::core::Result;

const EDGE: f32 = 14.0;
const BETWEEN: f32 = 11.0;
const PICTURE: f32 = 20.0;
const CELL: (f32, f32) = (24.0, 12.0);
const TICK: f32 = 15.0;
const TEXT: Style = style(13.5, 600.0, Align::Left);
const EMOJI: Style = style(16.0, 500.0, Align::Left);
const GREEN: (f32, f32, f32) = (0.19, 0.82, 0.35);
const RED: (f32, f32, f32) = (1.0, 0.27, 0.23);
const WHITE: (f32, f32, f32) = (1.0, 1.0, 1.0);

#[derive(Clone, PartialEq, Debug)]
pub enum Part {
    /// An emoji or a few letters.
    Text(String),
    /// The user's picture, which the number tells apart from the one before.
    Picture(u64),
    Date(String),
    Time(String),
    Battery { level: u8, plugged: bool },
    Tasks(usize),
}

pub struct Extras {
    layer: Layer,
    parts: Vec<Part>,
    /// Premultiplied BGRA of a square, and its side.
    picture: Option<(Vec<u8>, u32)>,
    pictures: u64,
    width: f32,
    /// From where to where the tasks count is, to be clicked.
    tasks: Option<(f32, f32)>,
}

impl Extras {
    pub fn new(ui: &Ui, main: &Shape) -> Result<Self> {
        let layer = ui.layer((PILL, PILL), |_| Ok(()))?;
        main.content.Children()?.InsertAtTop(&layer.visual)?;
        Ok(Self { layer, parts: vec![], picture: None, pictures: 0, width: 0.0, tasks: None })
    }

    pub fn set_picture(&mut self, picture: Option<(Vec<u8>, u32)>) {
        self.picture = picture;
        self.pictures += 1;
    }

    /// The part that stands for the picture, if there is one.
    pub fn picture(&self) -> Option<Part> {
        self.picture.as_ref().map(|_| Part::Picture(self.pictures))
    }

    /// Room it takes on the bar. Nothing when there is nothing to show.
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Whether `x`, from its left edge, is on the number of tasks left.
    pub fn on_tasks(&self, x: f32) -> bool {
        self.tasks.is_some_and(|(from, to)| (from..to).contains(&x))
    }

    /// Draws again if something on it changed.
    pub fn set(&mut self, ui: &Ui, parts: Vec<Part>) -> Result<()> {
        if parts == self.parts {
            return Ok(());
        }
        let mut sizes = vec![];
        for part in &parts {
            sizes.push(match part {
                Part::Text(text) => ui.text.width(text, EMOJI)?.ceil(),
                Part::Picture(_) => PICTURE,
                Part::Date(text) | Part::Time(text) => ui.text.width(text, TEXT)?.ceil(),
                Part::Battery { level, .. } => CELL.0 + 6.0 + ui.text.width(&format!("{level}%"), TEXT)?.ceil(),
                Part::Tasks(left) => TICK + 4.0 + ui.text.width(&left.to_string(), TEXT)?.ceil(),
            });
        }
        self.parts = parts;
        self.width = if sizes.is_empty() {
            0.0
        } else {
            EDGE * 2.0 + sizes.iter().sum::<f32>() + BETWEEN * (sizes.len() - 1) as f32
        };
        let mut x = EDGE;
        self.tasks = None;
        for (part, wide) in self.parts.iter().zip(&sizes) {
            if matches!(part, Part::Tasks(_)) {
                // Half the gap on each side counts too.
                self.tasks = Some((x - BETWEEN / 2.0, x + wide + BETWEEN / 2.0));
            }
            x += wide + BETWEEN;
        }
        if self.width == 0.0 {
            return Ok(());
        }
        self.layer.resize(ui, (self.width, PILL))?;
        let (parts, picture) = (&self.parts, &self.picture);
        self.layer.redraw(ui, |c| {
            let mut x = EDGE;
            for (part, wide) in parts.iter().zip(&sizes) {
                draw(ui, c, part, picture, (x, *wide))?;
                x += wide + BETWEEN;
            }
            Ok(())
        })
    }

    /// Puts it at canvas `x`, or takes it off the bar.
    pub fn arrange(&self, ui: &Ui, x: Option<f32>) -> Result<()> {
        if let Some(x) = x {
            ui.spring_v3(&self.layer.visual, "Offset", ui.v3((x, 0.0)))?;
        }
        self.layer.show(ui, x.is_some())
    }
}

fn draw(ui: &Ui, c: &Canvas, part: &Part, picture: &Option<(Vec<u8>, u32)>, (x, wide): (f32, f32)) -> Result<()> {
    let middle = PILL / 2.0;
    let write = |text: &str, s: Style, from: f32, room: f32| {
        c.text.draw(c.dc, text, s, (from, 0.0, room, PILL), &c.white(0.95)?)
    };
    match part {
        // A little more room than measured, so nothing is ever cut to dots.
        Part::Text(text) => write(text, EMOJI, x, wide + 4.0),
        Part::Date(text) | Part::Time(text) => write(text, TEXT, x, wide + 4.0),
        Part::Picture(_) => match picture {
            Some((pixels, side)) => ui.gpu.rounded(c.dc, pixels, *side, (x + PICTURE / 2.0, middle), PICTURE, 5.0),
            None => Ok(()),
        },
        Part::Battery { level, plugged } => {
            let tint = match (plugged, level) {
                (true, _) => GREEN,
                (false, 0..=20) => RED,
                _ => WHITE,
            };
            let top = middle - CELL.1 / 2.0;
            // The case, its tip, and how full it is.
            c.card((x, top, CELL.0 - 3.0, CELL.1), 3.5, &c.white(0.25)?);
            c.card((x + CELL.0 - 2.0, middle - 2.5, 2.0, 5.0), 1.0, &c.white(0.4)?);
            let full = (CELL.0 - 7.0) * f32::from((*level).min(100)) / 100.0;
            c.card((x + 2.0, top + 2.0, full.max(2.0), CELL.1 - 4.0), 1.8, &c.color(tint, 1.0)?);
            write(&format!("{level}%"), TEXT, x + CELL.0 + 6.0, wide - CELL.0 - 2.0)
        }
        Part::Tasks(left) => {
            tinted(c, &icons::CHECK, (x + TICK / 2.0, middle), TICK, GREEN, 1.0)?;
            write(&left.to_string(), TEXT, x + TICK + 4.0, wide - TICK)
        }
    }
}
