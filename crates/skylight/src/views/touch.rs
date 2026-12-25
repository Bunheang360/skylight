//! How buttons answer a press. The compositor runs every motion here.

use super::parts::icon;
use crate::render::icons::{self, Icon};
use crate::ui::{ms, Kept, Layer, Ui};
use windows::core::{Interface, Result};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::UI::Composition::*;

fn even(zoom: f32) -> Vector3 {
    Vector3 { x: zoom, y: zoom, z: 1.0 }
}

fn ease(ui: &Ui) -> Result<CubicBezierEasingFunction> {
    ui.c.CreateCubicBezierEasingFunction(Vector2 { x: 0.3, y: 0.0 }, Vector2 { x: 0.2, y: 1.0 })
}

/// Moves `what` of a visual through `steps` of (time from 0 to 1, value).
fn run3(ui: &Ui, on: &Visual, what: &str, steps: &[(f32, Vector3)], time: u64) -> Result<()> {
    let a = ui.c.CreateVector3KeyFrameAnimation()?;
    let ease = ease(ui)?;
    for (at, to) in steps {
        a.InsertKeyFrameWithEasingFunction(*at, *to, &ease)?;
    }
    a.SetDuration(ms(time))?;
    on.StartAnimation(&what.into(), &a)
}

fn run1(ui: &Ui, on: &Visual, what: &str, steps: &[(f32, f32)], time: u64) -> Result<()> {
    let a = ui.c.CreateScalarKeyFrameAnimation()?;
    for (at, to) in steps {
        a.InsertKeyFrame(*at, *to)?;
    }
    a.SetDuration(ms(time))?;
    on.StartAnimation(&what.into(), &a)
}

/// Shrinks something for a moment and lets it spring back.
pub fn pop(ui: &Ui, on: &Visual, low: f32) -> Result<()> {
    if !ui.motion {
        return Ok(());
    }
    run3(ui, on, "Scale", &[(0.0, even(1.0)), (0.3, even(low)), (0.7, even(1.03)), (1.0, even(1.0))], 420)
}

/// Brings changed text in from the right, or from the left when `way` is -1.
pub fn slide(ui: &Ui, on: &Visual, home: (f32, f32), way: f32) -> Result<()> {
    if !ui.motion {
        return Ok(());
    }
    let from = ui.v3((home.0 + 26.0 * way, home.1));
    run3(ui, on, "Offset", &[(0.0, from), (1.0, ui.v3(home))], 380)
}

/// Soft circle behind whatever was pressed.
pub struct Ripple(SpriteVisual, #[allow(dead_code)] Kept);

impl Ripple {
    pub fn new(ui: &Ui, put: &ContainerVisual) -> Result<Self> {
        const SIDE: f32 = 48.0;
        let v = ui.c.CreateSpriteVisual()?;
        v.SetSize(ui.v2((SIDE, SIDE)))?;
        v.SetCenterPoint(ui.v3((SIDE / 2.0, SIDE / 2.0)))?;
        let (brush, ink) = ui.ink_brush(1.0)?;
        v.SetBrush(&brush)?;
        let round = ui.c.CreateEllipseGeometry()?;
        round.SetCenter(ui.v2((SIDE / 2.0, SIDE / 2.0)))?;
        round.SetRadius(ui.v2((SIDE / 2.0, SIDE / 2.0)))?;
        v.SetClip(&ui.c.CreateGeometricClipWithGeometry(&round)?)?;
        v.SetOpacity(0.0)?;
        put.Children()?.InsertAtBottom(&v)?;
        Ok(Self(v, ink))
    }

    pub fn remove(&self, put: &VisualCollection) -> Result<()> {
        put.Remove(&self.0)
    }

    /// `at` is the centre, in the space of the parent.
    pub fn press(&self, ui: &Ui, at: (f32, f32), radius: f32) -> Result<()> {
        if !ui.motion {
            return Ok(());
        }
        let zoom = radius / 24.0;
        self.0.SetOffset(ui.v3((at.0 - 24.0, at.1 - 24.0)))?;
        let v: Visual = self.0.cast()?;
        run1(ui, &v, "Opacity", &[(0.0, 0.0), (0.2, 0.2), (0.45, 0.16), (1.0, 0.0)], 480)?;
        run3(ui, &v, "Scale", &[(0.0, even(zoom * 0.7)), (0.35, even(zoom)), (1.0, even(zoom * 1.08))], 480)
    }
}

/// Skip button: its arrows move along, one leaves and a new one comes in.
pub struct Skip {
    pub root: ContainerVisual,
    arrows: Vec<Layer>,
    way: f32,
}

/// Size of a skip button, of one arrow, and from one arrow to the next.
const SKIP: f32 = 32.0;
const ARROW: f32 = 22.0;
const APART: f32 = 12.5;

impl Skip {
    /// `way` is 1 for forward and -1 for back.
    pub fn new(ui: &Ui, way: f32) -> Result<Self> {
        let root = ui.c.CreateContainerVisual()?;
        root.SetSize(ui.v2((SKIP, SKIP)))?;
        root.SetCenterPoint(ui.v3((SKIP / 2.0, SKIP / 2.0)))?;
        let mut arrows = vec![];
        for _ in 0..3 {
            let arrow = ui.still((ARROW, ARROW), |c| icon(c, &icons::PLAY, (ARROW / 2.0 - 1.15, ARROW / 2.0), ARROW, 1.0))?;
            // The layer's own fade is not needed: its parent is shown or not.
            arrow.show(ui, true)?;
            let holder = ui.c.CreateContainerVisual()?;
            holder.SetSize(ui.v2((ARROW, ARROW)))?;
            holder.SetCenterPoint(ui.v3((ARROW / 2.0, ARROW / 2.0)))?;
            if way < 0.0 {
                holder.SetRotationAngleInDegrees(180.0)?;
            }
            holder.Children()?.InsertAtTop(&arrow.visual)?;
            root.Children()?.InsertAtTop(&holder)?;
            arrows.push(arrow);
        }
        let me = Self { root, arrows, way };
        for i in 0..3 {
            let holder = me.holder(i)?;
            holder.SetOffset(me.slot(ui, i))?;
            holder.SetScale(even(if i == 0 { 0.0 } else { 1.0 }))?;
        }
        Ok(me)
    }

    fn holder(&self, i: usize) -> Result<Visual> {
        self.arrows[i].visual.Parent()?.cast()
    }

    /// Places in the direction of travel. 0 and 3 are where arrows are gone.
    fn slot(&self, ui: &Ui, i: usize) -> Vector3 {
        let along = (i as f32 - 1.5) * APART * self.way;
        ui.v3((SKIP / 2.0 + along - ARROW / 2.0, SKIP / 2.0 - ARROW / 2.0))
    }

    pub fn play(&self, ui: &Ui) -> Result<()> {
        if !ui.motion {
            return Ok(());
        }
        for i in 0..3 {
            let holder = self.holder(i)?;
            // Ends looking as it began, so nothing has to be put back but the
            // last arrow, which starts over from the first place next time.
            let zoom = |slot: usize| even(if slot == 0 || slot == 3 { 0.0 } else { 1.0 });
            run3(ui, &holder, "Offset", &[(0.0, self.slot(ui, i)), (1.0, self.slot(ui, i + 1))], 360)?;
            run3(ui, &holder, "Scale", &[(0.0, zoom(i)), (1.0, zoom(i + 1))], 360)?;
        }
        Ok(())
    }
}

/// Play and pause in one place, turning into each other.
pub struct Toggle {
    pub root: ContainerVisual,
    play: Layer,
    pause: Layer,
    pub playing: bool,
}

const TOGGLE: f32 = 48.0;

impl Toggle {
    pub fn new(ui: &Ui, playing: bool) -> Result<Self> {
        let root = ui.c.CreateContainerVisual()?;
        root.SetSize(ui.v2((TOGGLE, TOGGLE)))?;
        root.SetCenterPoint(ui.v3((TOGGLE / 2.0, TOGGLE / 2.0)))?;
        let glyph = |what: &'static Icon| {
            ui.still((TOGGLE, TOGGLE), move |c| icon(c, what, (TOGGLE / 2.0, TOGGLE / 2.0), 40.0, 1.0))
        };
        let me = Self { play: glyph(&icons::PLAY)?, pause: glyph(&icons::PAUSE)?, root, playing };
        me.root.Children()?.InsertAtTop(&me.play.visual)?;
        me.root.Children()?.InsertAtTop(&me.pause.visual)?;
        me.play.show(ui, !playing)?;
        me.pause.show(ui, playing)?;
        Ok(me)
    }

    pub fn set(&mut self, ui: &Ui, playing: bool) -> Result<()> {
        if self.playing == playing {
            return Ok(());
        }
        self.playing = playing;
        self.play.swap(ui, !playing)?;
        self.pause.swap(ui, playing)
    }
}
