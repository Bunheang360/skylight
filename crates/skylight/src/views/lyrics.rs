//! The tall lyrics view: lines that glide with the song over blurred artwork.

use crate::render::text::{style, Align, Style};
use crate::sources::lyrics::Line;
use crate::sources::media::Art;
use crate::ui::{ms, Layer, Ui};
use std::time::{Duration, Instant};
use windows::core::{Interface, Result};
use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::*;

const TEXT: Style = style(24.0, 720.0, Align::Left);
/// Room for the blur beside the first letters.
const EDGE: f32 = 8.0;
const GAP: f32 = 16.0;
/// Free space above the first and below the last line, where lines fade.
const ENDS: f32 = 26.0;
/// The current line rests this far down the view.
const REST: f32 = 0.3;
/// Browsing ends this long after the last scroll.
const BROWSE: Duration = Duration::from_secs(3);
/// Lines this close to the view are kept drawn.
const NEAR: f32 = 80.0;

struct Row {
    text: String,
    y: f32,
    h: f32,
    drawn: Option<(ContainerVisual, Layer)>,
}

pub struct Sheet {
    root: ContainerVisual,
    roll: ContainerVisual,
    rows: Vec<Row>,
    width: f32,
    high: f32,
    total: f32,
    now: Option<usize>,
    /// How far the lines are rolled up.
    from: f32,
    browsing: Option<Instant>,
}

/// How far to roll so that a line at `y` rests well, without empty ends.
fn target(y: f32, total: f32, high: f32) -> f32 {
    (y - high * REST).clamp(0.0, (total - high).max(0.0))
}

impl Sheet {
    /// `at` is the top left on the canvas.
    pub fn new(ui: &Ui, put: &VisualCollection, at: (f32, f32), width: f32) -> Result<Self> {
        let root = ui.c.CreateContainerVisual()?;
        root.SetOffset(ui.v3((at.0 - EDGE, at.1)))?;
        root.SetOpacity(0.0)?;
        root.SetClip(&ui.c.CreateInsetClip()?)?;
        let roll = ui.c.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&roll)?;
        put.InsertAtTop(&root)?;
        Ok(Self { root, roll, rows: vec![], width, high: 0.0, total: 0.0, now: None, from: 0.0, browsing: None })
    }

    /// Replaces the lines and gives the height they need.
    pub fn fill(&mut self, ui: &Ui, lines: &[Line]) -> Result<f32> {
        self.clear()?;
        let mut y = ENDS;
        for line in lines {
            // Silence between verses.
            let text = if line.text.is_empty() { "\u{2022} \u{2022} \u{2022}" } else { &line.text };
            let h = ui.text.height(text, TEXT, self.width)?.ceil();
            self.rows.push(Row { text: text.into(), y, h, drawn: None });
            y += h + GAP;
        }
        self.total = y - GAP + ENDS;
        Ok(self.total)
    }

    /// Forgets everything drawn, to free its memory.
    pub fn clear(&mut self) -> Result<()> {
        self.roll.Children()?.RemoveAll()?;
        self.rows.clear();
        (self.now, self.from, self.browsing) = (None, 0.0, None);
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn show(&self, ui: &Ui, on: bool) -> Result<()> {
        ui.ease(&self.root, "Opacity", if on { 1.0 } else { 0.0 }, if on { 380 } else { 140 })
    }

    /// Sets the height of the view and goes to line `now` at once.
    pub fn open(&mut self, ui: &Ui, high: f32, now: Option<usize>) -> Result<()> {
        self.high = high;
        self.root.SetSize(ui.v2((self.width + EDGE * 2.0, high)))?;
        self.browsing = None;
        self.now = now;
        // Lines drawn for another height would fade in the wrong place.
        self.roll.Children()?.RemoveAll()?;
        self.rows.iter_mut().for_each(|r| r.drawn = None);
        self.from = self.rest();
        self.jump(ui, self.from)?;
        self.draw(ui, self.from)?;
        self.light(ui, 1)
    }

    fn rest(&self) -> f32 {
        self.now.and_then(|i| self.rows.get(i)).map_or(0.0, |r| target(r.y, self.total, self.high))
    }

    /// Lights line `now` and glides to it, unless the user is reading elsewhere.
    pub fn follow(&mut self, ui: &Ui, now: Option<usize>) -> Result<()> {
        let back = self.browsing.is_some_and(|b| b.elapsed() >= BROWSE);
        if now == self.now && !back {
            return Ok(());
        }
        self.now = now;
        if back {
            self.browsing = None;
        }
        if self.browsing.is_none() {
            self.glide(ui, self.rest(), 520)?;
        }
        self.light(ui, 380)
    }

    /// Ends browsing, after a line was picked. The next `follow` glides there.
    pub fn picked(&mut self) {
        self.browsing = None;
        self.now = None;
    }

    pub fn browse(&mut self, ui: &Ui, by: f32) -> Result<bool> {
        let to = (self.from + by).clamp(0.0, (self.total - self.high).max(0.0));
        if to == self.from {
            return Ok(false);
        }
        let first = self.browsing.replace(Instant::now()).is_none();
        self.glide(ui, to, 130)?;
        self.light(ui, if first { 200 } else { 1 })?;
        Ok(true)
    }

    /// Line at `y` in the view.
    pub fn line_at(&self, y: f32) -> Option<usize> {
        let y = (0.0..self.high).contains(&y).then_some(y + self.from)?;
        self.rows.iter().position(|r| y >= r.y - GAP / 2.0 && y < r.y + r.h + GAP / 2.0)
    }

    /// Shrinks a line for a moment.
    pub fn press(&self, ui: &Ui, line: usize) -> Result<()> {
        match self.rows.get(line).and_then(|r| r.drawn.as_ref()) {
            Some((holder, _)) => super::touch::pop(ui, &holder.cast()?, 0.97),
            None => Ok(()),
        }
    }

    fn jump(&self, ui: &Ui, to: f32) -> Result<()> {
        self.roll.StopAnimation(&"Offset.Y".into())?;
        self.roll.SetOffset(ui.v3((0.0, -to)))
    }

    fn glide(&mut self, ui: &Ui, to: f32, time: u64) -> Result<()> {
        let far = to - self.from;
        if far.abs() > self.high {
            // A seek: come in from nearby instead of racing past everything.
            self.from = to - 90.0 * far.signum();
            self.jump(ui, self.from)?;
        }
        self.draw(ui, to)?;
        self.from = to;
        if !ui.motion {
            return self.jump(ui, to);
        }
        let a = ui.c.CreateScalarKeyFrameAnimation()?;
        let ease = ui.c.CreateCubicBezierEasingFunction(Vector2 { x: 0.3, y: 0.0 }, Vector2 { x: 0.15, y: 1.0 })?;
        a.InsertKeyFrameWithEasingFunction(1.0, -to * ui.scale, &ease)?;
        a.SetDuration(ms(time))?;
        self.roll.StartAnimation(&"Offset.Y".into(), &a)
    }

    /// Draws the lines seen on the way to `to` and drops all others.
    fn draw(&mut self, ui: &Ui, to: f32) -> Result<()> {
        let (top, end) = (self.from.min(to) - NEAR, self.from.max(to) + self.high + NEAR);
        for i in 0..self.rows.len() {
            let row = &self.rows[i];
            let near = row.y + row.h > top && row.y < end;
            if near == row.drawn.is_some() {
                continue;
            }
            if !near {
                if let Some((holder, _)) = self.rows[i].drawn.take() {
                    self.roll.Children()?.Remove(&holder)?;
                }
                continue;
            }
            let size = (self.width + EDGE * 2.0, row.h);
            let layer = ui.layer(size, |c| {
                c.text.wrap(c.dc, &row.text, TEXT, (EDGE, 0.0, self.width, row.h + 1.0), &c.white(1.0)?)
            })?;
            // Lines grow from their first letters.
            layer.visual.SetCenterPoint(ui.v3((EDGE, row.h / 2.0)))?;
            let holder = ui.c.CreateContainerVisual()?;
            holder.SetSize(ui.v2(size))?;
            holder.SetCenterPoint(ui.v3((EDGE, row.h / 2.0)))?;
            holder.SetOffset(ui.v3((0.0, row.y)))?;
            holder.Children()?.InsertAtTop(&layer.visual)?;
            let fade = ui.c.CreateExpressionAnimationWithExpression(
                &"Clamp((roll.Offset.Y + y) / f, 0, 1) * Clamp((high - roll.Offset.Y - y - h) / f, 0, 1)".into(),
            )?;
            fade.SetReferenceParameter(&"roll".into(), &self.roll)?;
            for (name, v) in [("y", row.y), ("h", row.h), ("high", self.high), ("f", ENDS - 2.0)] {
                fade.SetScalarParameter(&name.into(), v * ui.scale)?;
            }
            holder.StartAnimation(&"Opacity".into(), &fade)?;
            self.roll.Children()?.InsertAtTop(&holder)?;
            let (opacity, blur, zoom) = self.look(i);
            layer.look(ui, opacity, blur, zoom, 1)?;
            self.rows[i].drawn = Some((holder, layer));
        }
        Ok(())
    }

    /// Opacity, blur and size of a line.
    fn look(&self, i: usize) -> (f32, f32, f32) {
        if self.now == Some(i) {
            return (1.0, 0.0, 1.0);
        }
        if self.browsing.is_some() {
            return (0.6, 0.0, 0.95);
        }
        let far = self.now.map_or(i, |n| n.abs_diff(i)) as f32;
        (0.42, (far * 0.35).min(1.4), 0.95)
    }

    fn light(&self, ui: &Ui, time: u64) -> Result<()> {
        for (i, row) in self.rows.iter().enumerate() {
            if let Some((_, layer)) = &row.drawn {
                let (opacity, blur, zoom) = self.look(i);
                layer.look(ui, opacity, blur, zoom, time)?;
            }
        }
        Ok(())
    }
}

/// Side of the small blurred picture, in pixels.
const SMALL: usize = 48;

/// Blurred, darkened copy of the artwork, `SMALL` pixels wide.
fn soften(art: &[u8], side: usize) -> Vec<u8> {
    let mut p = vec![[0f32; 3]; SMALL * SMALL];
    for (i, to) in p.iter_mut().enumerate() {
        let at = |v: usize| (v * side + side / 2) / SMALL;
        let from = (at(i / SMALL) * side + at(i % SMALL)) * 4;
        *to = std::array::from_fn(|c| art[from + c] as f32);
    }
    // A few box blurs are as good as a true one.
    const R: usize = 5;
    for turn in 0..6 {
        let (step, line) = if turn % 2 == 0 { (1, SMALL) } else { (SMALL, 1) };
        let old = p.clone();
        for a in 0..SMALL {
            for b in 0..SMALL {
                p[a * line + b * step] = std::array::from_fn(|c| {
                    let near = |d: usize| old[a * line + (b + d).saturating_sub(R).min(SMALL - 1) * step][c];
                    (0..=R * 2).map(near).sum::<f32>() / (R * 2 + 1) as f32
                });
            }
        }
    }
    p.iter()
        .flat_map(|c| {
            let grey = (c[0] + c[1] + c[2]) / 3.0;
            // Richer, then never brighter than white text can stand.
            let rich = c.map(|v| (grey + (v - grey) * 2.0).max(0.0));
            let top = rich.iter().copied().fold(1.0, f32::max);
            let dim = (92.0 / top).min(0.6);
            [rich[0] * dim, rich[1] * dim, rich[2] * dim, 255.0].map(|v| v as u8)
        })
        .collect()
}

/// The artwork's colours, drifting slowly behind the lyrics.
pub struct Glass {
    root: ContainerVisual,
    brush: CompositionSurfaceBrush,
    turning: [SpriteVisual; 2],
}

impl Glass {
    pub fn new(ui: &Ui, put: &VisualCollection, middle: f32, size: (f32, f32)) -> Result<Self> {
        let root = ui.c.CreateContainerVisual()?;
        root.SetOpacity(0.0)?;
        let brush = ui.c.CreateSurfaceBrush()?;
        brush.SetStretch(CompositionStretch::Fill)?;
        // Covers the view at any angle, also when turning around a point that
        // is off by `shift`: side * (0.5 - 2 * shift) must reach the corners.
        let side = size.0.hypot(size.1) * 1.5;
        let turning = [(0.0, 1.0, 1.0), (-0.08, 0.5, -1.0)].map(|(shift, alpha, way)| -> Result<_> {
            let v = ui.c.CreateSpriteVisual()?;
            v.SetSize(ui.v2((side, side)))?;
            v.SetCenterPoint(ui.v3((side * (0.5 + shift), side * 0.5)))?;
            v.SetOffset(ui.v3((middle - side / 2.0, size.1 / 2.0 - side / 2.0)))?;
            v.SetBrush(&brush)?;
            v.SetOpacity(alpha)?;
            v.SetRotationAngleInDegrees(if way > 0.0 { 0.0 } else { 140.0 })?;
            if ui.motion {
                let a = ui.c.CreateScalarKeyFrameAnimation()?;
                let from = if way > 0.0 { 0.0 } else { 140.0 };
                let even = ui.c.CreateLinearEasingFunction()?;
                a.InsertKeyFrame(0.0, from)?;
                a.InsertKeyFrameWithEasingFunction(1.0, from + 360.0 * way, &even)?;
                a.SetDuration(ms(if way > 0.0 { 70_000 } else { 95_000 }))?;
                a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
                v.StartAnimation(&"RotationAngleInDegrees".into(), &a)?;
            }
            root.Children()?.InsertAtTop(&v)?;
            Ok(v)
        });
        let [a, b] = turning;
        put.InsertAtBottom(&root)?;
        Ok(Self { root, brush, turning: [a?, b?] })
    }

    pub fn paint(&self, ui: &Ui, art: Option<&Art>) -> Result<()> {
        let pixels = match art {
            Some(art) if art.side > 0 => soften(&art.pixels, art.side as usize),
            _ => [38, 34, 32, 255].repeat(SMALL * SMALL),
        };
        self.brush.SetSurface(&ui.gpu.image(&pixels, SMALL as u32)?)
    }

    pub fn show(&self, ui: &Ui, on: bool) -> Result<()> {
        ui.ease(&self.root, "Opacity", if on { 1.0 } else { 0.0 }, if on { 600 } else { 200 })
    }

    /// Drifts only while the song plays.
    pub fn drift(&self, on: bool) -> Result<()> {
        for v in &self.turning {
            if let Ok(run) = v.TryGetAnimationController(&"RotationAngleInDegrees".into()) {
                if on { run.Resume()? } else { run.Pause()? }
            }
        }
        Ok(())
    }

    pub fn remove(&self, put: &VisualCollection) -> Result<()> {
        put.Remove(&self.root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_current_line_rests_without_empty_ends() {
        // Near the start and the end the sheet stops at its edge.
        assert_eq!(target(20.0, 2000.0, 600.0), 0.0);
        assert_eq!(target(1000.0, 2000.0, 600.0), 820.0);
        assert_eq!(target(1950.0, 2000.0, 600.0), 1400.0);
        // Everything fits, so nothing moves.
        assert_eq!(target(300.0, 500.0, 600.0), 0.0);
    }

    #[test]
    fn artwork_becomes_dark_enough_for_white_text() {
        let white = soften(&[255u8; 60 * 60 * 4], 60);
        assert_eq!(white.len(), SMALL * SMALL * 4);
        assert!(white.chunks(4).all(|p| p[..3].iter().all(|v| *v <= 93) && p[3] == 255));
        let blue = soften(&[200, 60, 40, 255].repeat(90 * 90), 90);
        assert!(blue[0] > blue[1] && blue[1] > blue[2]);
    }
}
