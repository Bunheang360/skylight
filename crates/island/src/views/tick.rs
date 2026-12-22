//! A tick that draws itself: first a ring, then both strokes, then a small
//! bounce. The compositor runs all of it.

use super::parts::color;
use crate::ui::{ms, Ui};
use windows::core::{Interface, Result};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::UI::Composition::*;

const GREEN: (f32, f32, f32) = (0.19, 0.82, 0.35);
/// Start, corner and end as parts of the size, with and without a ring.
const INSIDE: [(f32, f32); 3] = [(0.30, 0.52), (0.44, 0.66), (0.71, 0.36)];
const ALONE: [(f32, f32); 3] = [(0.20, 0.54), (0.40, 0.74), (0.81, 0.28)];
const RING: u64 = 380;
const SHORT: u64 = 110;
const LONG: u64 = 190;

struct Stroke {
    geometry: CompositionGeometry,
    shape: CompositionSpriteShape,
    from: u64,
    time: u64,
}

pub struct Tick {
    root: ShapeVisual,
    strokes: Vec<Stroke>,
    size: f32,
    pen: f32,
    shown: bool,
    replay: bool,
}

impl Tick {
    pub fn new(ui: &Ui, main: &ContainerVisual, size: f32, ring: bool) -> Result<Self> {
        let pen = size * if ring { 0.075 } else { 0.13 };
        let root = ui.c.CreateShapeVisual()?;
        root.SetSize(ui.v2((size, size)))?;
        root.SetCenterPoint(ui.v3((size / 2.0, size / 2.0)))?;
        root.SetOpacity(0.0)?;
        let brush = ui.c.CreateColorBrushWithColor(color(GREEN, 1.0))?;
        let mut strokes = vec![];
        let mut add = |geometry: CompositionGeometry, from, time| -> Result<()> {
            let shape = ui.c.CreateSpriteShapeWithGeometry(&geometry)?;
            shape.SetStrokeBrush(&brush)?;
            shape.SetStrokeStartCap(CompositionStrokeCap::Round)?;
            shape.SetStrokeEndCap(CompositionStrokeCap::Round)?;
            root.Shapes()?.Append(&shape)?;
            strokes.push(Stroke { geometry, shape, from, time });
            Ok(())
        };
        let first = if ring { RING * 2 / 3 } else { 0 };
        if ring {
            let circle = ui.c.CreateEllipseGeometry()?;
            circle.SetCenter(ui.v2((size / 2.0, size / 2.0)))?;
            circle.SetRadius(ui.v2(((size - pen) / 2.0, (size - pen) / 2.0)))?;
            add(circle.cast()?, 0, RING)?;
        }
        let at = if ring { INSIDE } else { ALONE }.map(|(x, y)| ui.v2((x * size, y * size)));
        for (i, (from, time)) in [(first, SHORT), (first + SHORT, LONG)].into_iter().enumerate() {
            let line = ui.c.CreateLineGeometry()?;
            line.SetStart(at[i])?;
            line.SetEnd(at[i + 1])?;
            add(line.cast()?, from, time)?;
        }
        main.Children()?.InsertAtTop(&root)?;
        Ok(Self { root, strokes, size, pen: pen * ui.scale, shown: false, replay: false })
    }

    /// Centre, relative to the canvas.
    pub fn place(&self, ui: &Ui, (x, y): (f32, f32)) -> Result<()> {
        self.root.SetOffset(ui.v3((x - self.size / 2.0, y - self.size / 2.0)))
    }

    /// Draws the tick after `wait` milliseconds, once, or takes it away.
    pub fn show(&mut self, ui: &Ui, on: bool, wait: u64) -> Result<()> {
        if on == self.shown && !(on && self.replay) {
            return Ok(());
        }
        self.shown = on;
        self.replay = false;
        if !on {
            return ui.ease(&self.root, "Opacity", 0.0, 160);
        }
        self.root.StopAnimation(&"Opacity".into())?;
        self.root.SetOpacity(1.0)?;
        let mut end = 0;
        for s in &self.strokes {
            if !ui.motion {
                s.shape.SetStrokeThickness(self.pen)?;
                continue;
            }
            let run = |on: &CompositionObject, what: &str, to: f32, time: u64| -> Result<()> {
                let a = ui.c.CreateScalarKeyFrameAnimation()?;
                let curve = ui.c.CreateCubicBezierEasingFunction(Vector2 { x: 0.4, y: 0.0 }, Vector2 { x: 0.3, y: 1.0 })?;
                a.InsertKeyFrame(0.0, 0.0)?;
                a.InsertKeyFrameWithEasingFunction(1.0, to, &curve)?;
                a.SetDuration(ms(time))?;
                a.SetDelayTime(ms(wait + s.from))?;
                a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
                on.StartAnimation(&what.into(), &a)
            };
            // Without this a round end would show as a dot before its turn.
            run(&s.shape.cast()?, "StrokeThickness", self.pen, 30)?;
            run(&s.geometry.cast()?, "TrimEnd", 1.0, s.time)?;
            end = end.max(s.from + s.time);
        }
        if ui.motion {
            let a = ui.c.CreateVector3KeyFrameAnimation()?;
            for (at, zoom) in [(0.0, 1.0), (0.35, 1.16), (0.7, 0.96), (1.0, 1.0)] {
                a.InsertKeyFrame(at, Vector3 { x: zoom, y: zoom, z: 1.0 })?;
            }
            a.SetDuration(ms(420))?;
            a.SetDelayTime(ms(wait + end - 60))?;
            self.root.StartAnimation(&"Scale".into(), &a)?;
        }
        Ok(())
    }

    /// Draws it again next time, even if it is on screen now.
    pub fn again(&mut self) {
        self.replay = true;
    }
}
