//! Shared drawing and motion helpers. Every size here is in DIPs.

use crate::render::{blur, text::Text, Gpu};
use std::time::Duration;
use windows::core::{Interface, Param, Result, HSTRING};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{IReference, TimeSpan};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::UI::Composition::*;

const HIDDEN_BLUR: f32 = 10.0;
const PERIOD: u64 = 62;
const DAMPING: f32 = 0.76;

pub struct Ui {
    pub c: Compositor,
    pub gpu: Gpu,
    pub text: Text,
    pub scale: f32,
    /// False when the user turned animations off in Windows.
    pub motion: bool,
    blur: CompositionEffectFactory,
}

impl Ui {
    pub fn new(c: Compositor, scale: f32, motion: bool, font: Option<&str>) -> Result<Self> {
        Ok(Self {
            gpu: Gpu::new(&c)?,
            text: Text::new(font)?,
            blur: blur::factory(&c)?,
            c,
            scale,
            motion,
        })
    }

    pub fn v2(&self, s: (f32, f32)) -> Vector2 {
        Vector2 { x: s.0 * self.scale, y: s.1 * self.scale }
    }

    pub fn v3(&self, s: (f32, f32)) -> Vector3 {
        Vector3 { x: s.0 * self.scale, y: s.1 * self.scale, z: 0.0 }
    }

    pub fn spring<T: Param<CompositionObject>>(&self, on: T, what: &str, to: f32) -> Result<()> {
        let s = self.c.CreateSpringScalarAnimation()?;
        s.SetPeriod(ms(if self.motion { PERIOD } else { 10 }))?;
        s.SetDampingRatio(if self.motion { DAMPING } else { 1.0 })?;
        s.SetFinalValue(&IReference::from(to))?;
        start(on, what, &s)
    }

    pub fn spring_v2<T: Param<CompositionObject>>(&self, on: T, what: &str, to: Vector2) -> Result<()> {
        let s = self.c.CreateSpringVector2Animation()?;
        s.SetPeriod(ms(if self.motion { PERIOD } else { 10 }))?;
        s.SetDampingRatio(if self.motion { DAMPING } else { 1.0 })?;
        s.SetFinalValue(&IReference::from(to))?;
        start(on, what, &s)
    }

    pub fn spring_v3<T: Param<CompositionObject>>(&self, on: T, what: &str, to: Vector3) -> Result<()> {
        let s = self.c.CreateSpringVector3Animation()?;
        s.SetPeriod(ms(if self.motion { PERIOD } else { 10 }))?;
        s.SetDampingRatio(if self.motion { DAMPING } else { 1.0 })?;
        s.SetFinalValue(&IReference::from(to))?;
        start(on, what, &s)
    }

    /// Like `spring`, but starting with a speed, in pixels a second.
    pub fn spring_on<T: Param<CompositionObject>>(&self, on: T, what: &str, to: f32, speed: f32) -> Result<()> {
        let s = self.c.CreateSpringScalarAnimation()?;
        s.SetPeriod(ms(if self.motion { PERIOD } else { 10 }))?;
        s.SetDampingRatio(if self.motion { 0.62 } else { 1.0 })?;
        s.SetInitialVelocity(if self.motion { speed } else { 0.0 })?;
        s.SetFinalValue(&IReference::from(to))?;
        start(on, what, &s)
    }

    /// Blur for a whole layer of visuals.
    pub fn haze(&self) -> Result<CompositionEffectBrush> {
        blur::whole(&self.blur)
    }

    /// Eases a scalar to `to` over `time` milliseconds.
    pub fn ease<T: Param<CompositionObject>>(&self, on: T, what: &str, to: f32, time: u64) -> Result<()> {
        let a = self.c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(1.0, to)?;
        a.SetDuration(ms(time))?;
        start(on, what, &a)
    }

    /// Hidden layer of `size` with its content drawn once.
    pub fn layer(
        &self,
        size: (f32, f32),
        draw: impl FnOnce(&Canvas) -> Result<()>,
    ) -> Result<Layer> {
        let brush = self.c.CreateSurfaceBrush()?;
        let blur = blur::brush(&self.blur, &brush)?;
        blur.Properties()?.InsertScalar(&blur::AMOUNT.into(), HIDDEN_BLUR * self.scale)?;
        let visual = self.c.CreateSpriteVisual()?;
        visual.SetSize(self.v2(size))?;
        visual.SetCenterPoint(self.v3((size.0 / 2.0, size.1 / 2.0)))?;
        visual.SetBrush(&blur)?;
        visual.SetOpacity(0.0)?;
        let layer = Layer { visual, brush, blur, size };
        layer.redraw(self, draw)?;
        Ok(layer)
    }
}

fn start<T: Param<CompositionObject>, A: Interface>(on: T, what: &str, a: &A) -> Result<()> {
    let on = unsafe { on.param() };
    let on = on.borrow().ok()?.clone();
    on.StartAnimation(&HSTRING::from(what), &a.cast::<CompositionAnimation>()?)
}

pub fn ms(v: u64) -> TimeSpan {
    Duration::from_millis(v).try_into().unwrap()
}

/// What a draw callback gets: the target plus text and colour helpers.
pub struct Canvas<'a> {
    pub dc: &'a ID2D1DeviceContext,
    pub text: &'a Text,
}

impl Canvas<'_> {
    pub fn color(&self, (r, g, b): (f32, f32, f32), a: f32) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.dc.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None) }
    }
    pub fn white(&self, a: f32) -> Result<ID2D1SolidColorBrush> {
        self.color((1.0, 1.0, 1.0), a)
    }
    /// A spot of colour that fades out towards `radius`.
    pub fn glow(&self, (x, y): (f32, f32), radius: f32, (r, g, b): (f32, f32, f32), a: f32) -> Result<ID2D1RadialGradientBrush> {
        let stop = |position, a| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r, g, b, a } };
        let spot = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
            center: Vector2 { x, y },
            radiusX: radius,
            radiusY: radius,
            ..Default::default()
        };
        unsafe {
            let base: &ID2D1RenderTarget = self.dc;
            let stops = base.CreateGradientStopCollection(
                &[stop(0.0, a), stop(0.35, a * 0.85), stop(1.0, 0.0)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP,
            )?;
            base.CreateRadialGradientBrush(&spot, None, &stops)
        }
    }
    pub fn disc(&self, (x, y): (f32, f32), radius: f32, brush: &ID2D1SolidColorBrush) {
        let area = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: radius, radiusY: radius };
        unsafe { self.dc.FillEllipse(&area, brush) };
    }
    /// Box (x, y, width, height) with fully round ends.
    pub fn pill(&self, (x, y, w, h): (f32, f32, f32, f32), brush: &ID2D1SolidColorBrush) {
        let rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
        let shape = D2D1_ROUNDED_RECT { rect, radiusX: h / 2.0, radiusY: h / 2.0 };
        unsafe { self.dc.FillRoundedRectangle(&shape, brush) };
    }
    /// Box with corners of any radius.
    pub fn card(&self, (x, y, w, h): (f32, f32, f32, f32), radius: f32, brush: &ID2D1SolidColorBrush) {
        let rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
        unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius }, brush) };
    }
    /// Its outline.
    pub fn frame(&self, (x, y, w, h): (f32, f32, f32, f32), radius: f32, pen: f32, brush: &ID2D1SolidColorBrush) {
        let rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
        unsafe { self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius }, brush, pen, None) };
    }
    /// Straight line with round ends.
    pub fn line(&self, a: (f32, f32), b: (f32, f32), pen: f32, brush: &ID2D1SolidColorBrush) -> Result<()> {
        unsafe { self.dc.DrawLine(Vector2 { x: a.0, y: a.1 }, Vector2 { x: b.0, y: b.1 }, brush, pen, &self.round()?) };
        Ok(())
    }
    fn round(&self) -> Result<ID2D1StrokeStyle> {
        let ends = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            ..Default::default()
        };
        unsafe { self.dc.GetFactory()?.CreateStrokeStyle(&ends, None) }
    }
    /// Clockwise from the top, `part` of a full circle, with round ends.
    pub fn arc(
        &self, (x, y): (f32, f32), radius: f32, pen: f32, part: f32, brush: &ID2D1SolidColorBrush,
    ) -> Result<()> {
        unsafe {
            if part >= 0.999 {
                let area = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: radius, radiusY: radius };
                self.dc.DrawEllipse(&area, brush, pen, None);
                return Ok(());
            }
            let factory = self.dc.GetFactory()?;
            let path = factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            let (sin, cos) = (part * std::f32::consts::TAU).sin_cos();
            sink.BeginFigure(Vector2 { x, y: y - radius }, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2 { x: x + radius * sin, y: y - radius * cos },
                size: D2D_SIZE_F { width: radius, height: radius },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if part > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            self.dc.DrawGeometry(&path, brush, pen, &self.round()?);
        }
        Ok(())
    }
}

/// A drawn surface that can fade, blur and scale in or out.
pub struct Layer {
    pub visual: SpriteVisual,
    brush: CompositionSurfaceBrush,
    blur: CompositionEffectBrush,
    size: (f32, f32),
}

impl Layer {
    pub fn redraw(&self, ui: &Ui, draw: impl FnOnce(&Canvas) -> Result<()>) -> Result<()> {
        let surface = ui.gpu.surface(self.size, ui.scale, |dc| {
            draw(&Canvas { dc, text: &ui.text })
        })?;
        self.brush.SetSurface(&surface)
    }

    pub fn show(&self, ui: &Ui, show: bool) -> Result<()> {
        let (opacity, blur, zoom) = if show { (1.0, 0.0, 1.0) } else { (0.0, HIDDEN_BLUR, 0.85) };
        let time = if show { 320 } else { 160 };
        ui.ease(&self.visual, "Opacity", opacity, time)?;
        ui.ease(&self.blur.Properties()?, blur::AMOUNT, blur * ui.scale, time)?;
        ui.spring_v3(&self.visual, "Scale", Vector3 { x: zoom, y: zoom, z: 1.0 })
    }

    /// Eases to any look. `blur` is in DIPs.
    pub fn look(&self, ui: &Ui, opacity: f32, blur: f32, zoom: f32, time: u64) -> Result<()> {
        ui.ease(&self.visual, "Opacity", opacity, time)?;
        ui.ease(&self.blur.Properties()?, blur::AMOUNT, blur * ui.scale, time)?;
        ui.spring_v3(&self.visual, "Scale", Vector3 { x: zoom, y: zoom, z: 1.0 })
    }

    /// Like `show`, but smaller and quicker, for signs that replace each other.
    pub fn swap(&self, ui: &Ui, show: bool) -> Result<()> {
        let (opacity, blur, zoom) = if show { (1.0, 0.0, 1.0) } else { (0.0, HIDDEN_BLUR * 0.6, 0.4) };
        ui.ease(&self.visual, "Opacity", opacity, 170)?;
        ui.ease(&self.blur.Properties()?, blur::AMOUNT, blur * ui.scale, 170)?;
        ui.spring_v3(&self.visual, "Scale", Vector3 { x: zoom, y: zoom, z: 1.0 })
    }

    /// Quick blur-through for content that changed in place.
    pub fn pulse(&self, ui: &Ui) -> Result<()> {
        let run = |on: &CompositionObject, what: &str, from: f32, to: f32| -> Result<()> {
            let a = ui.c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, from)?;
            a.InsertKeyFrame(1.0, to)?;
            a.SetDuration(ms(260))?;
            on.StartAnimation(&HSTRING::from(what), &a)
        };
        run(&self.visual.cast()?, "Opacity", 0.2, 1.0)?;
        run(&self.blur.Properties()?.cast()?, blur::AMOUNT, 6.0 * ui.scale, 0.0)
    }
}
