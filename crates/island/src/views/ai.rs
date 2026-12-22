//! AI tools: limits as rings, and what each session is doing.

use super::parts::tinted;
use super::{left, Activity, Form, Pointer, EXPANDED_WIDTH as W, PILL};
use crate::launch;
use crate::render::icons::{self, Icon};
use crate::render::text::{style, Align, Style};
use crate::shape::Shape;
use crate::sources::ai::{self, Limit, Limits, Phase, Update, HOOKED, LOGGED};
use crate::ui::{ms, Canvas, Layer, Ui};
use windows::core::Result;
use windows::UI::Composition::{AnimationIterationBehavior, SpriteVisual};

const PAD: f32 = 22.0;
const ROW: f32 = 84.0;
const TOP: f32 = 8.0;
const COMPACT: f32 = 204.0;
const TOOLS: usize = 2;
/// Most room one tool can need in the wide bar.
const GAUGE: f32 = 120.0;
/// Older readings are dimmed.
const OLD: i64 = 3600;
/// Finished work stays on the island this long.
const LINGER: i64 = 20;
/// Work with no sign of life for this long has probably crashed.
const LOST: i64 = 900;
/// Only announce the end of turns that took at least this long.
const LONG: i64 = 20;

type Rgb = (f32, f32, f32);
const GREEN: Rgb = (0.19, 0.82, 0.35);
const ORANGE: Rgb = (1.0, 0.62, 0.04);
const RED: Rgb = (1.0, 0.27, 0.23);
const WHITE: Rgb = (1.0, 1.0, 1.0);

struct Session {
    id: String,
    phase: Phase,
    folder: String,
    pids: Vec<u32>,
    /// Start of the current turn, and the last event.
    began: i64,
    at: i64,
}

#[derive(Default)]
struct Tool {
    limits: Option<Limits>,
    sessions: Vec<Session>,
}

impl Tool {
    /// The limit closest to running out.
    fn tightest(&self, now: i64) -> Option<f32> {
        let l = self.limits?;
        [l.short, l.week].into_iter().flatten().map(|l| l.now(now)).max_by(f32::total_cmp)
    }

    /// The session most worth showing: waiting, then working, then newest.
    fn top(&self) -> Option<&Session> {
        self.sessions.iter().max_by_key(|s| {
            (match s.phase { Phase::Waiting => 2, Phase::Working => 1, _ => 0 }, s.at)
        })
    }
}

/// Something the user should be told about right away.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    tool: usize,
    waiting: bool,
    folder: String,
    pub pids: Vec<u32>,
}

/// Everything known, without any drawing.
#[derive(Default)]
struct Model {
    tools: [Tool; TOOLS],
}

impl Model {
    fn apply(&mut self, tool: usize, update: Update, now: i64) -> Option<News> {
        let a = match update {
            Update::Limits(l) => {
                self.tools[tool].limits = Some(l);
                return None;
            }
            Update::Activity(a) => a,
        };
        let sessions = &mut self.tools[tool].sessions;
        let at = sessions.iter().position(|s| s.id == a.session);
        if a.phase == Phase::Gone {
            at.map(|i| sessions.remove(i));
            return None;
        }
        let before = at.map(|i| (sessions[i].phase, sessions[i].began));
        let began = match before {
            Some((Phase::Working | Phase::Waiting, began)) => began,
            _ => now,
        };
        let new = Session {
            id: a.session, phase: a.phase, folder: a.folder.clone(), pids: a.pids.clone(), began, at: now,
        };
        match at {
            Some(i) => sessions[i] = new,
            None => sessions.push(new),
        }
        let changed = before.map(|b| b.0) != Some(a.phase);
        let tell = match a.phase {
            Phase::Waiting => changed,
            Phase::Done => changed && now - began >= LONG,
            _ => false,
        };
        tell.then_some(News { tool, waiting: a.phase == Phase::Waiting, folder: a.folder, pids: a.pids })
    }

    fn expire(&mut self, now: i64) {
        for t in &mut self.tools {
            t.sessions.retain(|s| match s.phase {
                Phase::Done => now - s.at < LINGER,
                Phase::Waiting => true,
                _ => now - s.at < LOST,
            });
        }
    }

    fn live(&self) -> bool {
        self.tools.iter().any(|t| !t.sessions.is_empty())
    }

    fn known(&self) -> Vec<usize> {
        (0..TOOLS).filter(|i| self.tools[*i].limits.is_some() || !self.tools[*i].sessions.is_empty()).collect()
    }

    fn top(&self) -> Option<&Session> {
        let order = |s: &Session| match s.phase { Phase::Waiting => 2, Phase::Working => 1, _ => 0 };
        self.tools.iter().filter_map(Tool::top).max_by_key(|s| (order(s), s.at))
    }

    /// Fullest short limit, for the small ring.
    fn fullest(&self, now: i64) -> Option<f32> {
        let used = self.tools.iter().filter_map(|t| t.limits?.short).map(|l| l.now(now));
        used.max_by(f32::total_cmp)
    }
}

pub struct Ai {
    model: Model,
    news: Option<News>,
    form: Form,
    mark: Layer,
    ring: Layer,
    rows: Layer,
    banner: Layer,
    bubble: Layer,
    gauges: [Layer; TOOLS],
    /// Room each gauge needs for its text.
    widths: [f32; TOOLS],
}

impl Ai {
    pub fn new(ui: &Ui, main: &Shape, bubble: &Shape) -> Result<Self> {
        let blank = |size| ui.layer(size, |_| Ok(()));
        let me = Self {
            model: Model::default(),
            news: None,
            form: Form::Hidden,
            mark: blank((PILL, PILL))?,
            ring: blank((PILL, PILL))?,
            rows: blank((W, TOP * 2.0 + ROW * TOOLS as f32))?,
            banner: blank((W, 84.0))?,
            bubble: blank((PILL, PILL))?,
            gauges: [blank((GAUGE, PILL))?, blank((GAUGE, PILL))?],
            widths: [0.0; TOOLS],
        };
        let put = main.content.Children()?;
        for (layer, x) in [
            (&me.mark, left(COMPACT) + 1.0),
            (&me.ring, left(COMPACT) + COMPACT - PILL - 1.0),
            (&me.rows, left(W)),
            (&me.banner, left(W)),
        ] {
            layer.visual.SetOffset(ui.v3((x, 0.0)))?;
            put.InsertAtTop(&layer.visual)?;
        }
        for gauge in &me.gauges {
            put.InsertAtTop(&gauge.visual)?;
        }
        bubble.pinned.Children()?.InsertAtTop(&me.bubble.visual)?;
        Ok(me)
    }

    pub fn apply(&mut self, ui: &Ui, tool: usize, update: Update) -> Result<Option<News>> {
        let news = self.model.apply(tool, update, ai::now());
        self.draw(ui)?;
        Ok(news)
    }

    /// True while a permission request is on screen.
    pub fn asking(&self) -> bool {
        self.news.as_ref().is_some_and(|n| n.waiting)
    }

    /// True when the alert on screen asks for something already answered.
    pub fn answered(&self) -> bool {
        self.news.as_ref().is_some_and(|n| {
            n.waiting && self.model.tools[n.tool].top().is_none_or(|s| s.phase != Phase::Waiting)
        })
    }

    /// Shows `news` instead of the overview while the alert lasts.
    pub fn announce(&mut self, ui: &Ui, news: Option<News>) -> Result<()> {
        self.news = news;
        self.draw(ui)
    }

    pub fn expire(&mut self, ui: &Ui) -> Result<()> {
        self.model.expire(ai::now());
        self.draw(ui)
    }

    pub fn live(&self) -> bool {
        self.model.live()
    }

    /// Worth opening even when no session is running.
    pub fn ready(&self) -> bool {
        !self.model.known().is_empty()
    }

    fn draw(&mut self, ui: &Ui) -> Result<()> {
        let now = ai::now();
        for i in self.model.known() {
            self.widths[i] = gauge(ui, i, &self.model.tools[i], now)?.2;
        }
        let middle = (PILL / 2.0, PILL / 2.0);
        let (glyph, tint) = match self.model.top().map(|s| s.phase) {
            Some(Phase::Waiting) => (&icons::ALERT, ORANGE),
            Some(Phase::Done) => (&icons::CHECK, GREEN),
            _ => (&icons::SPARK, WHITE),
        };
        let used = self.model.fullest(now);
        match self.form {
            // Only the bubble can be on screen while hidden.
            Form::Hidden => self.bubble.redraw(ui, |c| {
                ring(c, middle, 11.5, 2.6, used.unwrap_or(0.0))?;
                tinted(c, glyph, middle, 14.0, tint, 1.0)
            }),
            Form::Compact => {
                self.mark.redraw(ui, |c| tinted(c, glyph, middle, 21.0, tint, 1.0))?;
                self.ring.redraw(ui, |c| match used {
                    Some(used) => ring(c, middle, 9.0, 3.2, used),
                    None => Ok(()),
                })
            }
            Form::Bar(_) => {
                for i in self.model.known() {
                    self.gauges[i].redraw(ui, |c| draw_gauge(c, i, &self.model.tools[i], now, &gauge(ui, i, &self.model.tools[i], now)?))?;
                }
                Ok(())
            }
            Form::Expanded => match &self.news {
                Some(news) => self.banner.redraw(ui, |c| draw_news(c, news)),
                None => self.rows.redraw(ui, |c| self.draw_rows(c, now)),
            },
        }
    }

    fn draw_rows(&self, c: &Canvas, now: i64) -> Result<()> {
        for (row, i) in self.model.known().into_iter().enumerate() {
            let y = TOP + row as f32 * ROW;
            let tool = &self.model.tools[i];
            let wide = W - PAD * 2.0 - 136.0;
            c.text.draw(c.dc, &label(i), style(17.0, 620.0, Align::Left), (PAD, y + 13.0, wide, 24.0), &c.white(1.0)?)?;
            let (what, tint) = match tool.top() {
                Some(s) if s.phase == Phase::Waiting => (format!("Needs you \u{b7} {}", s.folder), ORANGE),
                Some(s) if s.phase == Phase::Working => (format!("Working \u{b7} {}", s.folder), GREEN),
                Some(s) => (format!("Finished \u{b7} {}", s.folder), WHITE),
                None => (age(tool.limits.map_or(0, |l| l.at), now), WHITE),
            };
            let alpha = if tint == WHITE { 0.6 } else { 1.0 };
            c.text.draw(c.dc, &what, style(14.0, 500.0, Align::Left), (PAD, y + 36.0, wide, 20.0), &c.color(tint, alpha)?)?;
            let Some(limits) = tool.limits else { continue };
            if let Some(short) = limits.short.filter(|l| l.resets > now) {
                let text = format!("Resets {}", moment(short.resets, now));
                c.text.draw(c.dc, &text, style(12.0, 500.0, Align::Left), (PAD, y + 55.0, wide, 18.0), &c.white(0.4)?)?;
            }
            dial(c, (W - PAD - 92.0, y + 34.0), limits.short, "5 h", now)?;
            dial(c, (W - PAD - 24.0, y + 34.0), limits.week, "Week", now)?;
        }
        Ok(())
    }
}

impl Activity for Ai {
    fn size(&self, form: Form) -> (f32, f32) {
        match form {
            Form::Expanded if self.news.is_some() => (W, 84.0),
            Form::Expanded => (W, TOP * 2.0 + ROW * self.model.known().len().max(1) as f32),
            Form::Bar(_) => (10.0 + self.model.known().iter().map(|i| self.widths[*i]).sum::<f32>(), PILL),
            _ => (COMPACT, PILL),
        }
    }

    fn arrange(&mut self, ui: &Ui, form: Form) -> Result<()> {
        self.form = form;
        self.draw(ui)?;
        let open = form == Form::Expanded;
        self.mark.show(ui, form == Form::Compact)?;
        self.ring.show(ui, form == Form::Compact)?;
        self.rows.show(ui, open && self.news.is_none())?;
        self.banner.show(ui, open && self.news.is_some())?;
        let known = self.model.known();
        for (i, gauge) in self.gauges.iter().enumerate() {
            let on = known.contains(&i);
            let before: f32 = known.iter().filter(|k| **k < i).map(|k| self.widths[*k]).sum();
            let Form::Bar(x) = form else {
                gauge.show(ui, false)?;
                continue;
            };
            gauge.show(ui, on)?;
            gauge.visual.SetOffset(ui.v3((x + 4.0 + before, 0.0)))?;
            let busy = self.model.tools[i].top().is_some_and(|s| s.phase == Phase::Working);
            breathe(ui, &gauge.visual, busy && on && ui.motion)?;
        }
        let working = self.model.top().is_some_and(|s| s.phase == Phase::Working);
        breathe(ui, &self.mark.visual, form == Form::Compact && working && ui.motion)
    }

    fn bubble(&self) -> &Layer {
        &self.bubble
    }

    fn pointer(&mut self, _: &Ui, _: Pointer, _: f32, _: f32) -> Result<bool> {
        Ok(false)
    }

    fn open(&self) {
        let pids = self.news.as_ref().map(|n| &n.pids).or(self.model.top().map(|s| &s.pids));
        if let Some(pids) = pids {
            launch::focus_process(pids);
        }
    }
}

fn draw_news(c: &Canvas, news: &News) -> Result<()> {
    let (glyph, tint, title): (&Icon, _, _) = if news.waiting {
        (&icons::ALERT, ORANGE, "needs your permission")
    } else {
        (&icons::CHECK, GREEN, "finished")
    };
    let brush = c.color(tint, 0.2)?;
    let at = (PAD + 21.0, 42.0);
    c.disc(at, 21.0, &brush);
    tinted(c, glyph, at, 24.0, tint, 1.0)?;
    let (x, w) = (PAD + 56.0, W - PAD * 2.0 - 56.0);
    let title = format!("{} {title}", label(news.tool));
    c.text.draw(c.dc, &title, style(16.0, 620.0, Align::Left), (x, 19.0, w, 24.0), &c.white(1.0)?)?;
    c.text.draw(c.dc, &news.folder, style(14.0, 450.0, Align::Left), (x, 42.0, w, 20.0), &c.white(0.6)?)
}

const GAUGE_NAME: Style = style(12.0, 500.0, Align::Left);
const GAUGE_NUMBER: Style = style(12.5, 640.0, Align::Left);

/// Percentage text, where it starts, and the width of the whole gauge.
fn gauge(ui: &Ui, i: usize, tool: &Tool, now: i64) -> Result<(String, f32, f32)> {
    let number = tool.tightest(now).map_or("\u{2013}".into(), |u| format!("{:.0}%", u * 100.0));
    let x = 27.0 + ui.text.width(&label(i), GAUGE_NAME)?.ceil() + 4.5;
    let wide = x + ui.text.width(&number, GAUGE_NUMBER)?.ceil() + 10.0;
    Ok((number, x, wide.min(GAUGE)))
}

/// Ring, short name and percentage.
fn draw_gauge(c: &Canvas, i: usize, tool: &Tool, now: i64, (number, x, wide): &(String, f32, f32)) -> Result<()> {
    let at = (14.0, PILL / 2.0);
    let used = tool.tightest(now);
    let phase = tool.top().map(|s| s.phase);
    let old = phase.is_none() && tool.limits.is_none_or(|l| now - l.at > OLD);
    match phase {
        Some(Phase::Waiting) => {
            c.disc(at, 8.5, &c.color(ORANGE, 0.25)?);
            tinted(c, &icons::ALERT, at, 15.0, ORANGE, 1.0)?;
        }
        Some(Phase::Done) => tinted(c, &icons::CHECK, at, 18.0, GREEN, 1.0)?,
        _ => ring(c, at, 7.0, 2.8, used.unwrap_or(0.0))?,
    }
    let shade = if old { 0.6 } else { 1.0 };
    c.text.draw(c.dc, &label(i), GAUGE_NAME, (27.0, 0.0, x - 30.0, PILL), &c.white(0.55 * shade)?)?;
    c.text.draw(c.dc, number, GAUGE_NUMBER, (*x, 0.0, wide - x, PILL), &c.white(shade)?)
}

fn dial(c: &Canvas, at: (f32, f32), limit: Option<Limit>, name: &str, now: i64) -> Result<()> {
    let used = limit.map(|l| l.now(now));
    ring(c, at, 20.0, 5.0, used.unwrap_or(0.0))?;
    let number = used.map_or("\u{2013}".into(), |u| format!("{:.0}", u * 100.0));
    c.text.draw(c.dc, &number, style(14.0, 650.0, Align::Center), (at.0 - 20.0, at.1 - 10.0, 40.0, 20.0), &c.white(1.0)?)?;
    c.text.draw(c.dc, name, style(11.0, 550.0, Align::Center), (at.0 - 30.0, at.1 + 25.0, 60.0, 16.0), &c.white(0.5)?)
}

fn ring(c: &Canvas, at: (f32, f32), radius: f32, pen: f32, used: f32) -> Result<()> {
    let tint = if used >= 0.9 { RED } else if used >= 0.7 { ORANGE } else { GREEN };
    c.arc(at, radius, pen, 1.0, &c.color(tint, 0.25)?)?;
    if used > 0.005 { c.arc(at, radius, pen, used, &c.color(tint, 1.0)?) } else { Ok(()) }
}

/// Slow pulse run entirely by the compositor.
fn breathe(ui: &Ui, on: &SpriteVisual, yes: bool) -> Result<()> {
    if !yes {
        return Ok(());
    }
    let a = ui.c.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrame(0.0, 1.0)?;
    a.InsertKeyFrame(0.5, 0.35)?;
    a.InsertKeyFrame(1.0, 1.0)?;
    a.SetDuration(ms(1900))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    on.StartAnimation(&"Opacity".into(), &a)
}

/// Tool name as the user knows it, taken from its own folder.
fn label(tool: usize) -> String {
    let name = [HOOKED, LOGGED][tool].trim_start_matches('.');
    name[..1].to_uppercase() + &name[1..]
}

fn age(at: i64, now: i64) -> String {
    match (now - at).max(0) / 60 {
        0 => "Updated just now".into(),
        m @ 1..60 => format!("Updated {m} min ago"),
        m @ 60..1440 => format!("Updated {} h ago", m / 60),
        m => format!("Updated {} d ago", m / 1440),
    }
}

/// Local clock time, with the weekday when it is not soon.
fn moment(at: i64, now: i64) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::Globalization::*;
    use windows::Win32::System::Time::*;
    let ticks = (at + 11_644_473_600) * 10_000_000;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let mut text = [0u16; 40];
    unsafe {
        if FileTimeToSystemTime(&file, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
        {
            return String::new();
        }
        let len = GetTimeFormatEx(None, TIME_NOSECONDS, Some(&local), None, Some(&mut text));
        let time = String::from_utf16_lossy(&text[..(len.max(1) - 1) as usize]);
        if at - now < 20 * 3600 {
            return time;
        }
        let len = GetDateFormatEx(
            None, ENUM_DATE_FORMATS_FLAGS(0), Some(&local), windows::core::w!("ddd"), Some(&mut text), None,
        );
        format!("{} {time}", String::from_utf16_lossy(&text[..(len.max(1) - 1) as usize]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(session: &str, phase: Phase) -> Update {
        Update::Activity(ai::Activity { session: session.into(), phase, folder: "site".into(), pids: vec![] })
    }

    #[test]
    fn announces_waiting_once_and_only_long_turns() {
        let mut m = Model::default();
        assert_eq!(m.apply(0, act("a", Phase::Working), 0), None);
        assert!(m.apply(0, act("a", Phase::Waiting), 5).unwrap().waiting);
        assert_eq!(m.apply(0, act("a", Phase::Waiting), 6), None);
        m.apply(0, act("a", Phase::Working), 7);
        assert!(!m.apply(0, act("a", Phase::Done), 30).unwrap().waiting);
        m.apply(0, act("a", Phase::Working), 31);
        assert_eq!(m.apply(0, act("a", Phase::Done), 33), None);
    }

    #[test]
    fn sessions_leave_when_done_gone_or_lost() {
        let mut m = Model::default();
        m.apply(0, act("a", Phase::Done), 0);
        m.apply(0, act("b", Phase::Working), 0);
        m.apply(1, act("c", Phase::Waiting), 0);
        m.expire(LINGER);
        assert_eq!(m.top().unwrap().id, "c");
        m.apply(1, act("c", Phase::Gone), 21);
        assert_eq!(m.top().unwrap().id, "b");
        m.expire(LOST);
        assert!(!m.live());
    }

    #[test]
    fn ring_shows_the_fullest_current_limit() {
        let mut m = Model::default();
        let limits = |used, resets| Update::Limits(Limits { short: Some(Limit { used, resets }), week: None, at: 0 });
        m.apply(0, limits(0.4, 100), 0);
        m.apply(1, limits(0.9, 50), 0);
        assert_eq!(m.fullest(10), Some(0.9));
        assert_eq!(m.fullest(60), Some(0.4));
        assert_eq!(m.known(), [0, 1]);
    }

    #[test]
    fn gauge_shows_the_limit_closest_to_running_out() {
        let limit = |used, resets| Some(Limit { used, resets });
        let t = Tool { limits: Some(Limits { short: limit(0.9, 50), week: limit(0.4, 500), at: 0 }), sessions: vec![] };
        assert_eq!((t.tightest(10), t.tightest(60)), (Some(0.9), Some(0.4)));
        assert_eq!(Tool::default().tightest(0), None);
    }

    #[test]
    fn ages_read_naturally() {
        assert_eq!(age(100, 130), "Updated just now");
        assert_eq!(age(0, 60 * 5), "Updated 5 min ago");
        assert_eq!(age(0, 3600 * 30), "Updated 1 d ago");
    }
}
