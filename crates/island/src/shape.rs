//! Black rounded bodies morphed by compositor springs.

use crate::ui::Ui;
use crate::views::PILL;
use windows::core::Result;
use windows::UI::Color;
use windows::UI::Composition::*;

const EXPANDED_RADIUS: f32 = 42.0;

pub struct Shape {
    geometry: CompositionRoundedRectangleGeometry,
    /// Horizontal centre, animated separately from the size.
    place: CompositionPropertySet,
    pub root: ShapeVisual,
    /// Children here are clipped to the outline.
    pub content: ContainerVisual,
    /// Pill-sized box that stays centred on the shape as it slides.
    pub pinned: ContainerVisual,
}

impl Shape {
    /// All sizes in DIPs; `center` is measured from the canvas left edge.
    pub fn new(ui: &Ui, canvas: (f32, f32), center: f32, size: (f32, f32)) -> Result<Self> {
        let c = &ui.c;
        let geometry = c.CreateRoundedRectangleGeometry()?;
        geometry.SetSize(ui.v2(size))?;
        let place = c.CreatePropertySet()?;
        place.InsertScalar(&"x".into(), center * ui.scale)?;

        // Position and corner radius follow the animated values every frame.
        let offset = c.CreateExpressionAnimationWithExpression(
            &"Vector2(p.x - g.Size.X / 2, 0)".into(),
        )?;
        offset.SetReferenceParameter(&"p".into(), &place)?;
        offset.SetReferenceParameter(&"g".into(), &geometry)?;
        geometry.StartAnimation(&"Offset".into(), &offset)?;
        let radius = c.CreateExpressionAnimationWithExpression(
            &"Vector2(Min(g.Size.Y / 2, r), Min(g.Size.Y / 2, r))".into(),
        )?;
        radius.SetScalarParameter(&"r".into(), EXPANDED_RADIUS * ui.scale)?;
        radius.SetReferenceParameter(&"g".into(), &geometry)?;
        geometry.StartAnimation(&"CornerRadius".into(), &radius)?;

        let body = c.CreateSpriteShapeWithGeometry(&geometry)?;
        body.SetFillBrush(&c.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 })?)?;
        // Hairline that separates the island from dark windows behind it.
        body.SetStrokeBrush(&c.CreateColorBrushWithColor(Color { A: 34, R: 255, G: 255, B: 255 })?)?;
        body.SetStrokeThickness(ui.scale)?;
        let root = c.CreateShapeVisual()?;
        root.SetSize(ui.v2(canvas))?;
        root.Shapes()?.Append(&body)?;

        let content = c.CreateContainerVisual()?;
        content.SetSize(ui.v2(canvas))?;
        content.SetClip(&c.CreateGeometricClipWithGeometry(&geometry)?)?;
        root.Children()?.InsertAtTop(&content)?;
        let pinned = c.CreateContainerVisual()?;
        pinned.SetSize(ui.v2((PILL, PILL)))?;
        let follow = c.CreateExpressionAnimationWithExpression(&"Vector3(p.x - half, 0, 0)".into())?;
        follow.SetReferenceParameter(&"p".into(), &place)?;
        follow.SetScalarParameter(&"half".into(), PILL / 2.0 * ui.scale)?;
        pinned.StartAnimation(&"Offset".into(), &follow)?;
        content.Children()?.InsertAtTop(&pinned)?;
        Ok(Self { geometry, place, root, content, pinned })
    }

    /// Box that stays at the left end while the shape stretches.
    pub fn left_box(&self, ui: &Ui) -> Result<ContainerVisual> {
        let v = ui.c.CreateContainerVisual()?;
        let follow = ui.c.CreateExpressionAnimationWithExpression(&"Vector3(p.x - g.Size.X / 2, 0, 0)".into())?;
        follow.SetReferenceParameter(&"p".into(), &self.place)?;
        follow.SetReferenceParameter(&"g".into(), &self.geometry)?;
        v.StartAnimation(&"Offset".into(), &follow)?;
        self.content.Children()?.InsertAtTop(&v)?;
        Ok(v)
    }

    /// Makes room for a taller or shorter canvas.
    pub fn reach(&self, ui: &Ui, canvas: (f32, f32)) -> Result<()> {
        self.root.SetSize(ui.v2(canvas))?;
        self.content.SetSize(ui.v2(canvas))
    }

    pub fn morph(&self, ui: &Ui, size: (f32, f32)) -> Result<()> {
        ui.spring_v2(&self.geometry, "Size", ui.v2(size))
    }

    pub fn slide(&self, ui: &Ui, center: f32) -> Result<()> {
        ui.spring(&self.place, "x", center * ui.scale)
    }
}
