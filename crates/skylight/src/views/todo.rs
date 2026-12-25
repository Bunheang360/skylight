//! To-do: what needs doing today. A task done once goes as soon as it is
//! ticked, a daily one stays ticked until the next day.

use super::clock::day;
use super::draft::{self, Draft, Key, FIELD};
use super::parts::{icon, tinted};
use super::touch::Ripple;
use super::{left, Activity, Column, Form, Pointer, EXPANDED_WIDTH as W, PILL};
use crate::config::Config;
use crate::i18n::{fill, tr};
use crate::render::icons;
use crate::render::text::{style, Align};
use crate::shape::Shape;
use crate::sources::ai::now;
use crate::ui::{Canvas, Layer, Ui};
use std::{fs, io, path::{Path, PathBuf}};
use windows::core::{Interface, Result};
use windows::Foundation::Numerics::Vector3;
use windows::UI::Composition::*;

const PAD: f32 = 22.0;
const HEAD: f32 = 42.0;
const ROW: f32 = 32.0;
/// Rows shown at once. The rest scroll.
const ROWS: usize = 5;
const GAP: f32 = 8.0;
const FOOT: f32 = 16.0;
const COMPACT: f32 = 204.0;
const CHECK_X: f32 = PAD + 10.0;
const TEXT_X: f32 = PAD + 30.0;
/// Half the room around a button that still counts.
const NEAR: f32 = 16.0;
/// The button that takes back the last task to go.
const UNDO: (f32, f32, f32, f32) = (PAD + 62.0, 12.0, 68.0, 24.0);
/// How thick the line through a finished task is.
const STRIKE: f32 = 1.8;
/// How long it takes to be drawn.
const STRUCK: u64 = 260;
const GREEN: (f32, f32, f32) = (0.19, 0.82, 0.35);
const BLUE: (f32, f32, f32) = (0.39, 0.7, 1.0);
/// Longest task, in characters.
const MOST: usize = 200;

#[derive(Clone, Debug, PartialEq)]
struct Task {
    text: String,
    done: bool,
    daily: bool,
}

/// The tasks without any drawing.
#[derive(Debug, Default, PartialEq)]
struct List {
    /// The day the ticks belong to.
    day: String,
    tasks: Vec<Task>,
}

impl List {
    fn parse(file: &str) -> Self {
        let mut list = Self::default();
        for line in file.lines() {
            if let Some(day) = line.strip_prefix("day = ") {
                list.day = day.trim().into();
                continue;
            }
            let done = line.starts_with("[x] ");
            let Some(rest) = line.strip_prefix("[ ] ").or(line.strip_prefix("[x] ")) else { continue };
            let Some((kind @ ("once" | "daily"), text)) = rest.split_once(' ') else { continue };
            let text = text.trim();
            if !text.is_empty() {
                list.tasks.push(Task { text: text.into(), done, daily: kind == "daily" });
            }
        }
        list
    }

    fn write(&self) -> String {
        let mut out = format!("day = {}\n", self.day);
        for t in &self.tasks {
            let mark = if t.done { 'x' } else { ' ' };
            let kind = if t.daily { "daily" } else { "once " };
            out += &format!("[{mark}] {kind} {}\n", t.text);
        }
        out
    }

    /// Takes a new task, on one line. False when there is nothing in it.
    fn add(&mut self, text: &str) -> bool {
        let text: String = text.replace('\n', " ").trim().chars().take(MOST).collect();
        if text.is_empty() {
            return false;
        }
        self.tasks.push(Task { text, done: false, daily: false });
        true
    }

    /// A daily task is ticked or unticked. Any other is finished with, and goes.
    fn tick(&mut self, at: usize) {
        match self.tasks.get_mut(at) {
            Some(t) if t.daily => t.done ^= true,
            Some(_) => self.remove(at),
            None => {}
        }
    }

    fn repeat(&mut self, at: usize) {
        if let Some(t) = self.tasks.get_mut(at) {
            t.daily ^= true;
        }
    }

    fn remove(&mut self, at: usize) {
        if at < self.tasks.len() {
            self.tasks.remove(at);
        }
    }

    /// Puts back a task that went, as near to where it was as there is.
    fn restore(&mut self, at: usize, task: Task) {
        self.tasks.insert(at.min(self.tasks.len()), task);
    }

    /// Starts `today`, if it is not the day of the ticks. True when it did.
    fn roll(&mut self, today: &str) -> bool {
        if today.is_empty() || self.day == today {
            return false;
        }
        // Without a day there is no telling when the ticks were made.
        if !self.day.is_empty() {
            self.tasks.retain(|t| t.daily || !t.done);
            self.tasks.iter_mut().for_each(|t| t.done = false);
        }
        self.day = today.into();
        true
    }

    fn left(&self) -> usize {
        self.tasks.iter().filter(|t| !t.done).count()
    }
}

/// Where the list is kept. None when a file is there that cannot be read, so
/// it is never written over.
fn load(path: PathBuf) -> (List, Option<PathBuf>) {
    match fs::read(&path) {
        Ok(bytes) => (List::parse(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}')), Some(path)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (List::default(), Some(path)),
        Err(_) => (List::default(), None),
    }
}

fn save(path: &Path, list: &List) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("txt.new");
    fs::write(&new, list.write())?;
    fs::rename(new, path)
}

/// How far down the list can be scrolled.
fn end(tasks: usize) -> f32 {
    tasks.saturating_sub(ROWS) as f32 * ROW
}

fn rows(tasks: usize) -> usize {
    // An empty list still says that it is.
    tasks.clamp(1, ROWS)
}

/// Top of the text field.
fn field(tasks: usize) -> f32 {
    HEAD + rows(tasks) as f32 * ROW + GAP
}

fn tall(tasks: usize) -> f32 {
    field(tasks) + FIELD + FOOT
}

/// Where the task at `at` is once the one at `went` has gone, unless it is that one.
fn moved_up(at: usize, went: Option<usize>) -> Option<usize> {
    match went {
        Some(w) if w == at => None,
        Some(w) if w < at => Some(at - 1),
        _ => Some(at),
    }
}

/// Where the cross is on a card this wide.
fn cross_x(width: f32) -> f32 {
    width - PAD - 10.0
}

/// And the button left of it, for a daily task.
fn repeat_x(width: f32) -> f32 {
    cross_x(width) - 34.0
}

pub struct Todo {
    /// Width of the open card.
    wide_card: f32,
    list: List,
    path: Option<PathBuf>,
    draft: Draft,
    typing: bool,
    /// How far the list is scrolled.
    from: f32,
    form: Form,
    card: Layer,
    /// The card is only ever opened, so this stays empty.
    bubble: Layer,
    ripple: Ripple,
    /// The task being crossed out, which goes when that is done.
    going: Option<usize>,
    /// The last task to go, and where it was.
    gone: Option<(usize, Task)>,
    /// Grows from nothing to the width of the task, with the line in it.
    strike: ContainerVisual,
    line: Layer,
}

impl Todo {
    pub fn new(ui: &Ui, main: &Shape, bubble: &Shape) -> Result<Self> {
        let (list, path) = load(Config::path().with_file_name("todo.txt"));
        let mut me = Self {
            wide_card: W,
            list,
            path,
            draft: Draft::default(),
            typing: false,
            from: 0.0,
            form: Form::Hidden,
            card: ui.layer((W, tall(0)), |_| Ok(()))?,
            bubble: ui.layer((PILL, PILL), |_| Ok(()))?,
            ripple: Ripple::new(ui, &main.content)?,
            going: None,
            gone: None,
            strike: ui.c.CreateContainerVisual()?,
            line: ui.layer((1.0, STRIKE), |_| Ok(()))?,
        };
        me.card.visual.SetOffset(ui.v3((left(W), 0.0)))?;
        main.content.Children()?.InsertAtTop(&me.card.visual)?;
        me.strike.SetOpacity(0.0)?;
        me.strike.Children()?.InsertAtTop(&me.line.visual)?;
        main.content.Children()?.InsertAtTop(&me.strike.cast::<Visual>()?)?;
        bubble.pinned.Children()?.InsertAtTop(&me.bubble.visual)?;
        me.roll(ui)?;
        Ok(me)
    }

    fn save(&self) {
        if let Some(path) = &self.path {
            // It is still on the island, and the next change tries again.
            let _ = save(path, &self.list);
        }
    }

    /// Looks whether a new day has begun. True when the card changed.
    pub fn roll(&mut self, ui: &Ui) -> Result<bool> {
        if !self.list.roll(&day(now())) {
            return Ok(false);
        }
        // Yesterday's task is not brought back.
        (self.going, self.gone) = (None, None);
        self.strike.SetOpacity(0.0)?;
        // Nothing to keep for someone who never added a task.
        if !self.list.tasks.is_empty() {
            self.save();
        }
        self.from = self.from.min(end(self.list.tasks.len()));
        self.draw(ui)?;
        Ok(true)
    }

    /// Tasks still to be done.
    pub fn left(&self) -> usize {
        self.list.left()
    }

    pub fn typing(&self) -> bool {
        self.typing
    }

    pub fn stop_typing(&mut self, ui: &Ui) -> Result<()> {
        self.typing = false;
        self.draw(ui)
    }

    /// Takes a typed key. True when the clipboard is wanted.
    pub fn key(&mut self, ui: &Ui, unit: u16) -> Result<bool> {
        if !self.typing {
            return Ok(false);
        }
        match self.draft.key(unit) {
            Key::Paste => return Ok(true),
            Key::Changed => self.draw(ui)?,
            Key::Send => self.add(ui)?,
            Key::Leave => self.stop_typing(ui)?,
            Key::Nothing => {}
        }
        Ok(false)
    }

    pub fn paste(&mut self, ui: &Ui, text: &str) -> Result<()> {
        if self.typing && self.draft.put(text) == Key::Changed {
            self.draw(ui)?;
        }
        Ok(())
    }

    /// Adds what was written, and shows it at the end of the list.
    fn add(&mut self, ui: &Ui) -> Result<()> {
        if self.list.add(&self.draft.take()) {
            self.from = end(self.list.tasks.len());
            self.save();
        }
        self.draw(ui)
    }

    /// Whether a task is being crossed out, to be finished with shortly.
    pub fn striking(&self) -> bool {
        self.going.is_some()
    }

    /// Takes away the task that was crossed out. True when there was one.
    pub fn finish(&mut self, ui: &Ui) -> Result<bool> {
        let Some(at) = self.going.take() else { return Ok(false) };
        self.strike.SetOpacity(0.0)?;
        self.gone = self.list.tasks.get(at).cloned().map(|task| (at, task));
        self.list.tick(at);
        self.from = self.from.min(end(self.list.tasks.len()));
        self.save();
        self.draw(ui)?;
        Ok(true)
    }

    /// Starts the line through the task at `at`.
    fn cross_out(&mut self, ui: &Ui, at: usize) -> Result<()> {
        self.going = Some(at);
        let Some(task) = self.list.tasks.get(at) else { return Ok(()) };
        let wide = ui.text.width(&task.text, style(13.5, 520.0, Align::Left))?.min(repeat_x(self.wide_card) - NEAR - TEXT_X);
        self.line.resize(ui, (wide, STRIKE))?;
        self.line.redraw(ui, |c| {
            c.pill((0.0, 0.0, wide, STRIKE), &c.white(0.85)?);
            Ok(())
        })?;
        self.line.look(ui, 1.0, 0.0, 1.0, 1)?;
        self.strike.SetScale(Vector3 { x: 0.0, y: 1.0, z: 1.0 })?;
        ui.ease(&self.strike, "Scale.X", 1.0, STRUCK)
    }

    /// Keeps the line on its task, also when the list is scrolled.
    fn place_strike(&self, ui: &Ui) -> Result<()> {
        let first = (self.from / ROW).round() as usize;
        let row = self.going.filter(|at| (first..first + ROWS).contains(at)).map(|at| at - first);
        if let Some(row) = row {
            let y = HEAD + (row as f32 + 0.5) * ROW - STRIKE / 2.0;
            self.strike.SetOffset(ui.v3((left(self.wide_card) + TEXT_X, y)))?;
        }
        self.strike.SetOpacity(if row.is_some() && self.form == Form::Expanded { 1.0 } else { 0.0 })
    }

    fn draw(&mut self, ui: &Ui) -> Result<()> {
        self.place_strike(ui)?;
        if self.form != Form::Expanded {
            return Ok(());
        }
        let count = self.list.tasks.len();
        let width = self.wide_card;
        self.card.resize(ui, (width, tall(count)))?;
        let (list, draft, typing) = (&self.list, &self.draft, self.typing);
        let first = (self.from / ROW).round() as usize;
        let (going, undo) = (self.going, self.gone.is_some());
        self.card.redraw(ui, |c| {
            // A theme with marks of its own has a bolder title too.
            let themed = crate::theme::cute() || crate::theme::angel();
            let (size, heavy, title) = if themed {
                // Angel's outline is pale, so its title is a shade deeper.
                let (r, g, b) = crate::theme::line();
                let colour = if crate::theme::angel() { (r * 0.7, g * 0.7, b * 0.8) } else { crate::theme::accent((r, g, b)) };
                (16.5, 800.0, c.color(colour, 1.0)?)
            } else {
                (14.0, 650.0, c.white(0.95)?)
            };
            c.text.draw(c.dc, tr("To-do"), style(size, heavy, Align::Left), (PAD, 14.0, 160.0, 20.0), &title)?;
            let note = match list.left() {
                0 if count > 0 => tr("All done").into(),
                0 => String::new(),
                n => fill(tr("{n} left"), &[("n", &n)]),
            };
            c.text.draw(c.dc, &note, style(12.5, 560.0, Align::Right), (width - PAD - 120.0, 14.0, 120.0, 20.0), &c.white(0.55)?)?;
            if undo {
                let (x, y, w, h) = UNDO;
                c.pill(UNDO, &c.white(0.12)?);
                icon(c, &icons::UNDO, (x + 16.0, y + h / 2.0), 14.0, 0.85)?;
                c.text.draw(c.dc, tr("Undo"), style(12.0, 600.0, Align::Left), (x + 28.0, y + 3.0, w - 28.0, 18.0), &c.white(0.85)?)?;
            }
            for (i, task) in list.tasks.iter().enumerate().skip(first).take(ROWS) {
                let y = HEAD + ((i - first) as f32 + 0.5) * ROW;
                // It shows as ticked while the line is drawn through it.
                if going == Some(i) {
                    draw_task(c, &Task { done: true, ..task.clone() }, width, y)?;
                } else {
                    draw_task(c, task, width, y)?;
                }
            }
            if count == 0 {
                let area = (PAD, HEAD, width - PAD * 2.0, ROW);
                c.text.draw(c.dc, tr("Nothing for today"), style(13.5, 500.0, Align::Left), area, &c.white(0.45)?)?;
            }
            draft::draw(c, draft, typing, tr("Add a task"), !draft.empty(), (PAD, field(count), width - PAD * 2.0))
        })
    }

    fn pressed(&mut self, ui: &Ui, x: f32, y: f32) -> Result<bool> {
        // What was on screen when it was pressed, before a task goes.
        let (count, from, went) = (self.list.tasks.len(), self.from, self.going);
        if let Some(at) = went {
            // Its tick pressed again keeps the task. Anything else is done
            // after the task has gone.
            let row = at as f32 - (self.from / ROW).round();
            if (x - CHECK_X).abs() <= NEAR && ((y - HEAD) / ROW).floor() == row {
                self.going = None;
                self.draw(ui)?;
                return Ok(true);
            }
            self.finish(ui)?;
        }
        let (left_of, top_of, wide, high) = UNDO;
        if (left_of..left_of + wide).contains(&x) && (top_of..top_of + high).contains(&y) {
            if let Some((at, task)) = self.gone.take() {
                self.list.restore(at, task);
                self.save();
                self.draw(ui)?;
                return Ok(true);
            }
        }
        let top = field(count);
        if (top..top + FIELD).contains(&y) && (PAD..self.wide_card - PAD).contains(&x) {
            if draft::on_button(x, (PAD, self.wide_card - PAD * 2.0)) && !self.draft.empty() {
                self.add(ui)?;
            } else {
                self.typing = true;
                self.draw(ui)?;
            }
            return Ok(true);
        }
        let row = ((y - HEAD) / ROW).floor();
        if row < 0.0 || row >= rows(count) as f32 {
            return Ok(false);
        }
        let at = (from / ROW).round() as usize + row as usize;
        if at >= count {
            return Ok(false);
        }
        // The task that went has nothing left to press.
        let Some(at) = moved_up(at, went) else { return Ok(true) };
        let (repeat, cross) = (repeat_x(self.wide_card), cross_x(self.wide_card));
        let Some(button) = [CHECK_X, repeat, cross].into_iter().find(|b| (x - b).abs() <= NEAR) else {
            return Ok(false);
        };
        self.ripple.press(ui, (left(self.wide_card) + button, HEAD + (row + 0.5) * ROW), NEAR)?;
        if button == CHECK_X && !self.list.tasks[at].daily {
            self.cross_out(ui, at)?;
        } else if button == CHECK_X {
            self.list.tick(at);
        } else if button == repeat {
            self.list.repeat(at);
        } else {
            self.gone = Some((at, self.list.tasks[at].clone()));
            self.list.remove(at);
        }
        // There may be less to scroll now.
        self.from = self.from.min(end(self.list.tasks.len()));
        self.save();
        self.draw(ui)?;
        Ok(true)
    }
}

fn draw_task(c: &Canvas, task: &Task, width: f32, y: f32) -> Result<()> {
    let (repeat, cross) = (repeat_x(width), cross_x(width));
    if crate::theme::cute() {
        // The Ribbon theme's hearts: an outline, then a full one with its tick.
        let colour = crate::theme::accent((1.0, 1.0, 1.0));
        if task.done {
            tinted(c, &icons::HEART, (CHECK_X, y), 22.0, colour, 1.0)?;
            tinted(c, &icons::CHECK, (CHECK_X, y - 0.5), 10.0, (1.0, 1.0, 1.0), 1.0)?;
        } else {
            tinted(c, &icons::HEART_LINE, (CHECK_X, y), 19.0, colour, 0.85)?;
        }
    } else if crate::theme::angel() {
        crate::angel::mark(c, (CHECK_X, y), task.done, crate::theme::line())?;
    } else if task.done {
        c.disc((CHECK_X, y), 9.0, &c.color(GREEN, 1.0)?);
        tinted(c, &icons::CHECK, (CHECK_X, y), 14.0, (1.0, 1.0, 1.0), 1.0)?;
    } else {
        c.arc((CHECK_X, y), 8.2, 1.6, 1.0, &c.white(0.45)?)?;
    }
    let area = (TEXT_X, y - 10.0, repeat - NEAR - TEXT_X, 20.0);
    let ink = c.white(if task.done { 0.4 } else { 0.95 })?;
    c.text.draw(c.dc, &task.text, style(13.5, 520.0, Align::Left), area, &ink)?;
    let (tint, alpha) = if task.daily { (BLUE, 1.0) } else { (crate::theme::ink(), 0.25) };
    tinted(c, &icons::REPEAT, (repeat, y), 17.0, tint, alpha)?;
    icon(c, &icons::CROSS, (cross, y), 15.0, 0.4)
}

impl Activity for Todo {
    fn repaint(&mut self, ui: &Ui) -> Result<()> {
        self.draw(ui)
    }

    fn size(&self, form: Form) -> (f32, f32) {
        if form == Form::Expanded { (self.wide_card, tall(self.list.tasks.len())) } else { (COMPACT, PILL) }
    }

    fn arrange(&mut self, ui: &Ui, form: Form) -> Result<()> {
        self.form = form;
        self.typing &= form == Form::Expanded;
        self.draw(ui)?;
        self.card.show(ui, form == Form::Expanded)
    }

    fn set_column(&mut self, ui: &Ui, col: Column) -> Result<()> {
        if self.wide_card == col.width {
            return Ok(());
        }
        self.wide_card = col.width;
        self.card.resize(ui, (col.width, tall(self.list.tasks.len())))?;
        self.card.visual.SetOffset(ui.v3((col.from, 0.0)))?;
        self.draw(ui)
    }

    fn bubble(&self) -> &Layer {
        &self.bubble
    }

    fn pointer(&mut self, ui: &Ui, what: Pointer, x: f32, y: f32) -> Result<bool> {
        // Everywhere but on a button it can be dragged.
        if what == Pointer::Down { self.pressed(ui, x, y) } else { Ok(false) }
    }

    fn scroll(&mut self, ui: &Ui, by: f32) -> Result<bool> {
        let to = (self.from + by).clamp(0.0, end(self.list.tasks.len()));
        if to == self.from {
            return Ok(false);
        }
        self.from = to;
        self.draw(ui)?;
        Ok(true)
    }

    fn open(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_that_went_comes_back_where_it_was() {
        let mut l = list();
        let task = l.tasks[0].clone();
        l.tick(0);
        l.restore(0, task.clone());
        assert_eq!(l, list());
        l.tasks.clear();
        l.restore(5, task.clone());
        assert_eq!(l.tasks, [task]);
    }

    #[test]
    fn a_press_stays_on_its_task_when_one_above_goes() {
        let mut l = list();
        let pressed = l.tasks[2].clone();
        l.remove(0);
        assert_eq!(moved_up(2, Some(0)).map(|at| &l.tasks[at]), Some(&pressed));
        assert_eq!((moved_up(0, Some(1)), moved_up(1, Some(1)), moved_up(1, None)), (Some(0), None, Some(1)));
    }

    fn list() -> List {
        List::parse("day = 2026-12-23\n[ ] once  Send the report\n[x] once  Call the bank\n[x] daily Stretch\n")
    }

    fn texts(l: &List) -> Vec<(&str, bool, bool)> {
        l.tasks.iter().map(|t| (t.text.as_str(), t.done, t.daily)).collect()
    }

    #[test]
    fn the_file_reads_back_as_written() {
        let mut l = list();
        assert_eq!(texts(&l), [("Send the report", false, false), ("Call the bank", true, false), ("Stretch", true, true)]);
        assert!(l.add("  two\nlines [x] daily  "));
        assert_eq!(List::parse(&l.write()), l);
        let junk = "hello\n[ ] \n[ ] weekly thing\n[ ] once \n[y] once no\n";
        assert_eq!(List::parse(junk), List::default());
    }

    #[test]
    fn a_new_day_clears_what_was_done_and_brings_back_daily_tasks() {
        let mut l = list();
        assert!(!l.roll("2026-12-23"));
        assert_eq!(l.left(), 1);
        assert!(l.roll("2026-12-24"));
        assert_eq!(texts(&l), [("Send the report", false, false), ("Stretch", false, true)]);
        // Ticks of an unknown day are left alone, and so is an unknown today.
        let mut l = List::parse("[x] once  Call the bank");
        assert!(l.roll("2026-12-24") && !l.roll(""));
        assert_eq!(texts(&l), [("Call the bank", true, false)]);
    }

    #[test]
    fn buttons_change_only_their_task() {
        let mut l = list();
        l.repeat(0);
        l.tick(0);
        l.remove(1);
        l.remove(9);
        l.tick(9);
        assert_eq!(texts(&l), [("Send the report", true, true), ("Stretch", true, true)]);
        // Unticked again, as it is daily.
        l.tick(1);
        assert_eq!(texts(&l)[1], ("Stretch", false, true));
        assert!(!l.add("   "));
        assert!(l.add(&"x".repeat(MOST * 2)));
        assert_eq!(l.tasks[2].text.len(), MOST);
    }

    #[test]
    fn ticking_a_task_done_once_removes_it() {
        let mut l = list();
        l.tick(0);
        assert_eq!(texts(&l), [("Call the bank", true, false), ("Stretch", true, true)]);
    }

    #[test]
    fn the_card_grows_with_the_list_up_to_a_limit() {
        assert_eq!(tall(0), tall(1));
        assert!(tall(2) > tall(1));
        assert_eq!(tall(ROWS), tall(ROWS + 7));
        assert_eq!((end(ROWS), end(ROWS + 2)), (0.0, ROW * 2.0));
    }

    #[test]
    fn saving_makes_the_folder_and_loading_finds_it() {
        let dir = std::env::temp_dir().join(format!("skylight-todo-{}", std::process::id()));
        let file = dir.join("todo.txt");
        assert_eq!(load(file.clone()), (List::default(), Some(file.clone())));
        save(&file, &list()).unwrap();
        assert_eq!(load(file.clone()).0, list());
        fs::remove_dir_all(&dir).unwrap();
    }
}
