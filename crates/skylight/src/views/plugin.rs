//! Generic card for drop-in plugins.

use super::parts::tinted;
use super::{left, Activity, Form, Pointer, EXPANDED_WIDTH as W, PILL};
use crate::render::icons;
use crate::render::text::{style, Align};
use crate::shape::Shape;
use crate::sources::plugins::PluginState;
use crate::ui::{Layer, Ui};
use windows::core::Result;

const PAD: f32 = 20.0;
const TALL: f32 = 92.0;
const COMPACT: f32 = 220.0;
type Rgb = (f32, f32, f32);
const ACCENT: Rgb = (0.45, 0.78, 1.0);

pub struct PluginView {
    states: Vec<PluginState>,
    index: usize,
    form: Form,
    card: Layer,
    pill: Layer,
    bubble: Layer,
    // action hitboxes in expanded form: (id, x, y, w, h)
    hits: Vec<(String, f32, f32, f32, f32)>,
}

impl PluginView {
    pub fn new(ui: &Ui, main: &Shape, bubble: &Shape) -> Result<Self> {
        let me = Self {
            states: Vec::new(),
            index: 0,
            form: Form::Hidden,
            card: ui.layer((W, TALL), |_| Ok(()))?,
            pill: ui.layer((COMPACT, PILL), |_| Ok(()))?,
            bubble: ui.layer((PILL, PILL), |_| Ok(()))?,
            hits: Vec::new(),
        };
        for (layer, w) in [(&me.card, W), (&me.pill, COMPACT)] {
            layer.visual.SetOffset(ui.v3((left(w), 0.0)))?;
            main.content.Children()?.InsertAtTop(&layer.visual)?;
        }
        bubble.pinned.Children()?.InsertAtTop(&me.bubble.visual)?;
        Ok(me)
    }



    pub fn apply(&mut self, ui: &Ui, state: PluginState) -> Result<()> {
        if let Some(pos) = self.states.iter().position(|s| s.id == state.id) {
            let was_current = pos == self.index;
            self.states[pos] = state;
            if was_current && self.states.get(self.index).is_some_and(|s| s.hidden) {
                self.index = self.states.iter().position(|s| !s.hidden).unwrap_or(0);
            }
        } else {
            let show = !state.hidden;
            self.states.push(state);
            self.states.sort_by(|a, b| a.id.cmp(&b.id));
            if show {
                if let Some(pos) = self.states.iter().position(|s| !s.hidden) {
                    if self.states.get(self.index).is_some_and(|s| s.hidden) {
                        self.index = pos;
                    }
                }
            }
        }
        self.draw(ui)
    }

    pub fn live(&self) -> bool {
        self.states.iter().any(|s| !s.hidden)
    }

    pub fn current(&self) -> Option<&PluginState> {
        self.states.get(self.index).filter(|s| !s.hidden).or_else(|| self.states.iter().find(|s| !s.hidden))
    }

    fn color(state: &PluginState) -> Rgb {
        parse_hex(&state.color).unwrap_or(ACCENT)
    }

    fn draw(&mut self, ui: &Ui) -> Result<()> {
        self.hits.clear();
        let Some(state) = self.current().cloned() else { return Ok(()); };
        let tint = Self::color(&state);
        match self.form {
            Form::Hidden | Form::Bar(_) | Form::Wings(..) => self.bubble.redraw(ui, |c| {
                let middle = (PILL / 2.0, PILL / 2.0);
                c.disc(middle, 12.0, &c.color(tint, 0.22)?);
                tinted(c, &icons::PROMPT, middle, 17.0, tint, 1.0)
            }),
            Form::Compact => self.pill.redraw(ui, |c| {
                let middle = (PILL / 2.0 + 1.0, PILL / 2.0);
                tinted(c, &icons::PROMPT, middle, 18.0, tint, 1.0)?;
                let label = if state.bar.is_empty() { &state.title } else { &state.bar };
                let area = (PILL + 8.0, 0.0, COMPACT - PILL - 16.0, PILL);
                c.text.draw(c.dc, label, style(14.0, 600.0, Align::Left), area, &c.white(0.96)?)
            }),
            Form::Expanded => {
                let lines = state.lines.clone();
                let actions = state.actions.clone();
                let title = state.title.clone();
                let text = state.text.clone();
                self.card.redraw(ui, |c| {
                    let at = (PAD + 16.0, 24.0);
                    c.disc(at, 16.0, &c.color(tint, 0.20)?);
                    tinted(c, &icons::PROMPT, at, 20.0, tint, 1.0)?;
                    let x = PAD + 42.0;
                    let w = W - x - PAD;
                    c.text.draw(c.dc, &title, style(16.0, 650.0, Align::Left), (x, 12.0, w, 24.0), &c.white(1.0)?)?;
                    if !text.is_empty() {
                        c.text.draw(c.dc, &text, style(14.0, 500.0, Align::Left), (x, 36.0, w, 20.0), &c.white(0.82)?)?;
                    }
                    let mut y = 58.0f32;
                    for line in lines.iter().take(2) {
                        c.text.draw(c.dc, line, style(12.5, 450.0, Align::Left), (x, y, w, 18.0), &c.white(0.62)?)?;
                        y += 18.0;
                    }
                    // actions
                    let mut ax = x;
                    for action in actions.iter().take(3) {
                        let bw = (action.label.chars().count() as f32 * 7.5 + 18.0).max(54.0);
                        let by = TALL - 28.0;
                        c.pill((ax, by, bw, 22.0), &c.color(tint, 0.18)?);
                        c.text.draw(c.dc, &action.label, style(12.0, 600.0, Align::Center), (ax, by, bw, 22.0), &c.color(tint, 1.0)?)?;
                        ax += bw + 8.0;
                    }
                    Ok(())
                })?;
                // record hits (must match draw)
                let x = PAD + 42.0;
                let mut ax = x;
                for action in actions.iter().take(3) {
                    let bw = (action.label.chars().count() as f32 * 7.5 + 18.0).max(54.0);
                    let by = TALL - 28.0;
                    self.hits.push((action.id.clone(), ax, by, bw, 22.0));
                    ax += bw + 8.0;
                }
                Ok(())
            }
        }
    }
}

impl Activity for PluginView {
    fn size(&self, form: Form) -> (f32, f32) {
        if form == Form::Expanded { (W, TALL) } else { (COMPACT, PILL) }
    }

    fn arrange(&mut self, ui: &Ui, form: Form) -> Result<()> {
        self.form = form;
        self.draw(ui)?;
        self.pill.show(ui, form == Form::Compact)?;
        self.card.show(ui, form == Form::Expanded)
    }

    fn bubble(&self) -> &Layer {
        &self.bubble
    }

    fn pointer(&mut self, _ui: &Ui, what: Pointer, x: f32, y: f32) -> Result<bool> {
        if what != Pointer::Up {
            return Ok(false);
        }
        let Some(state) = self.current().cloned() else { return Ok(false); };
        for (id, hx, hy, hw, hh) in &self.hits {
            if x >= *hx && x <= *hx + *hw && y >= *hy && y <= *hy + *hh {
                crate::sources::plugins::request_action(&state.id, id);
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn scroll(&mut self, ui: &Ui, delta: f32) -> Result<bool> {
        let visible: Vec<usize> = self.states.iter().enumerate().filter(|(_, s)| !s.hidden).map(|(i, _)| i).collect();
        if visible.len() <= 1 {
            return Ok(false);
        }
        let Some(cur) = visible.iter().position(|i| *i == self.index) else { return Ok(false); };
        let next = if delta > 0.0 {
            cur.saturating_sub(1)
        } else if delta < 0.0 {
            (cur + 1).min(visible.len() - 1)
        } else {
            cur
        };
        if next == cur {
            return Ok(false);
        }
        self.index = visible[next];
        self.draw(ui)?;
        Ok(true)
    }

    fn open(&self) {
        // Plugins don't have a natural "open" target; actions handle it.
    }
}

fn parse_hex(s: &str) -> Option<Rgb> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 { return None; }
    let r = u8::from_str_radix(&s[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&s[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&s[4..6], 16).ok()? as f32 / 255.0;
    Some((r, g, b))
}
