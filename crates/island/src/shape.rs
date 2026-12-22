//! The black island body: one rounded shape morphed by compositor springs.

use std::time::Duration;
use windows::core::{Interface, Result, HSTRING};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{IReference, TimeSpan};
use windows::UI::Color;
use windows::UI::Composition::*;

const EXPANDED_RADIUS: f32 = 42.0;
/// Blur on hidden content, in DIPs.
pub const HIDDEN_BLUR: f32 = 10.0;

pub struct Shape {
    compositor: Compositor,
    geometry: CompositionRoundedRectangleGeometry,
    pub root: ShapeVisual,
    /// Children here are clipped to the island outline.
    pub content: ContainerVisual,
}

impl Shape {
    /// `canvas` is the full window size and `size` the starting island, in pixels.
    pub fn new(c: &Compositor, canvas: Vector2, size: Vector2, scale: f32) -> Result<Self> {
        let geometry = c.CreateRoundedRectangleGeometry()?;
        geometry.SetSize(size)?;

        // Centring and corner radius follow the animated size every frame.
        let center = c.CreateExpressionAnimationWithExpression(
            &"Vector2((width - g.Size.X) / 2, 0)".into(),
        )?;
        center.SetScalarParameter(&"width".into(), canvas.x)?;
        center.SetReferenceParameter(&"g".into(), &geometry)?;
        geometry.StartAnimation(&"Offset".into(), &center)?;
        let radius = c.CreateExpressionAnimationWithExpression(
            &"Vector2(Min(g.Size.Y / 2, r), Min(g.Size.Y / 2, r))".into(),
        )?;
        radius.SetScalarParameter(&"r".into(), EXPANDED_RADIUS * scale)?;
        radius.SetReferenceParameter(&"g".into(), &geometry)?;
        geometry.StartAnimation(&"CornerRadius".into(), &radius)?;

        let body = c.CreateSpriteShapeWithGeometry(&geometry)?;
        body.SetFillBrush(&c.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 })?)?;
        let root = c.CreateShapeVisual()?;
        root.SetSize(canvas)?;
        root.Shapes()?.Append(&body)?;

        let content = c.CreateContainerVisual()?;
        content.SetSize(canvas)?;
        content.SetClip(&c.CreateGeometricClipWithGeometry(&geometry)?)?;
        root.Children()?.InsertAtTop(&content)?;
        Ok(Self { compositor: c.clone(), geometry, root, content })
    }

    pub fn morph(&self, size: Vector2) -> Result<()> {
        let s = self.compositor.CreateSpringVector2Animation()?;
        s.SetPeriod(ms(62))?;
        s.SetDampingRatio(0.74)?;
        s.SetFinalValue(&IReference::from(size))?;
        self.geometry.StartAnimation(&"Size".into(), &s)
    }
}

/// Fades a layer in or out together with blur and a slight scale.
pub fn reveal(
    c: &Compositor,
    visual: &SpriteVisual,
    blur: &CompositionEffectBrush,
    scale: f32,
    show: bool,
) -> Result<()> {
    let (opacity, amount, zoom) = if show { (1.0, 0.0, 1.0) } else { (0.0, HIDDEN_BLUR * scale, 0.85) };
    let time = ms(if show { 320 } else { 160 });

    let fade = c.CreateScalarKeyFrameAnimation()?;
    fade.InsertKeyFrame(1.0, opacity)?;
    fade.SetDuration(time)?;
    visual.StartAnimation(&"Opacity".into(), &fade)?;

    let soften = c.CreateScalarKeyFrameAnimation()?;
    soften.InsertKeyFrame(1.0, amount)?;
    soften.SetDuration(time)?;
    blur.Properties()?
        .cast::<CompositionObject>()?
        .StartAnimation(&HSTRING::from(crate::render::blur::AMOUNT), &soften)?;

    let grow = c.CreateSpringVector3Animation()?;
    grow.SetPeriod(ms(62))?;
    grow.SetDampingRatio(0.8)?;
    grow.SetFinalValue(&IReference::from(Vector3 { x: zoom, y: zoom, z: 1.0 }))?;
    visual.StartAnimation(&"Scale".into(), &grow)
}

fn ms(v: u64) -> TimeSpan {
    Duration::from_millis(v).try_into().unwrap()
}
