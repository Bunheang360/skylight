//! The island's body, morphed by compositor springs, and what it is made of.

use crate::island::pull::Bend;
use crate::render::{blur, path};
use crate::theme::{Back, Theme};
use crate::ui::Ui;
use crate::views::parts::color;
use crate::views::{EXPANDED_WIDTH, PILL};
use windows::core::{Interface, Result, HSTRING};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::UI::Composition::*;

/// Curve from the edge of the screen into the side of the notch.
pub const EAR: f32 = 9.0;
/// Part of a notch above the edge of the screen, which hides its round top.
const ABOVE: f32 = 60.0;
/// How far below a camera the black of an open island fades out.
const FADE: f32 = 56.0;
/// Smallest area a picture fills, so it does not zoom while the island opens.
const PICTURE: (f32, f32) = (EXPANDED_WIDTH, 252.0);
const WHITE: (f32, f32, f32) = (1.0, 1.0, 1.0);

pub struct Shape {
    /// Size at rest, which the springs move.
    size: CompositionPropertySet,
    /// Horizontal centre, what a pull adds, and what the style asks for.
    place: CompositionPropertySet,
    body: CompositionRoundedRectangleGeometry,
    pub root: ContainerVisual,
    /// Everything below the views.
    skin: ContainerVisual,
    paint: Option<Paint>,
    layer: LayerVisual,
    haze: CompositionEffectBrush,
    /// Children here are clipped to the outline.
    pub content: ContainerVisual,
    /// Pill-sized box that stays centred on the shape as it slides.
    pub pinned: ContainerVisual,
    /// How far the content sits below its usual place.
    low: f32,
    /// Corner radius of the theme, and the one in use.
    corners: (f32, f32),
    /// Height of the camera housing it hangs against, and whether it is black
    /// all over to match, as it is while closed.
    camera: Option<f32>,
    sealed: bool,
}

/// What lies under the colour, if anything does.
#[derive(Clone, Copy)]
pub enum Under<'a> {
    Nothing,
    /// The screen behind the island. Windows has a brush for this, but it
    /// stays black on some computers and its blur cannot be changed.
    Screen(&'a CompositionSurfaceBrush),
    Picture(&'a CompositionSurfaceBrush),
}

/// What can be changed without building the skin again.
struct Paint {
    back: Back,
    notch: bool,
    /// These show the screen behind the island.
    screens: Vec<SpriteVisual>,
    tints: Vec<CompositionColorBrush>,
    /// Blurs the picture or what is behind the glass.
    behind: Option<CompositionEffectBrush>,
    /// Outline from top to bottom, and the light from above.
    edge: [CompositionColorGradientStop; 2],
    ears: Vec<CompositionColorBrush>,
    shine: Vec<SpriteVisual>,
    /// Against a camera: the black that covers it all while closed, and the
    /// outline that shows only when open.
    camera: Option<f32>,
    black: Vec<SpriteVisual>,
    lines: Vec<ShapeVisual>,
}

/// Which part of the skin a stack of layers is for.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Body,
    Left,
    Right,
}

impl Shape {
    /// All sizes in DIPs; `center` is measured from the canvas left edge.
    pub fn new(ui: &Ui, canvas: (f32, f32), center: f32, size: (f32, f32)) -> Result<Self> {
        let c = &ui.c;
        let (to, place) = (c.CreatePropertySet()?, c.CreatePropertySet()?);
        to.InsertVector2(&"to".into(), ui.v2(size))?;
        for (name, value) in [("x", center), ("wide", 0.0), ("tall", 0.0), ("up", 0.0), ("round", 42.0)] {
            place.InsertScalar(&name.into(), value * ui.scale)?;
        }
        let body = c.CreateRoundedRectangleGeometry()?;
        let root = c.CreateContainerVisual()?;
        root.SetSize(ui.v2(canvas))?;
        let (skin, frame) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let layer = c.CreateLayerVisual()?;
        let content: ContainerVisual = layer.cast()?;
        for v in [&skin, &frame] {
            v.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
            root.Children()?.InsertAtTop(v)?;
        }
        content.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        frame.Children()?.InsertAtTop(&content)?;
        frame.SetClip(&c.CreateGeometricClipWithGeometry(&body)?)?;
        let pinned = c.CreateContainerVisual()?;
        pinned.SetSize(ui.v2((PILL, PILL)))?;
        content.Children()?.InsertAtTop(&pinned)?;
        let haze = ui.haze()?;
        let me = Self {
            size: to, place, body, root, skin, paint: None, layer, haze, content, pinned,
            low: 0.0, corners: (42.0, 42.0), camera: None, sealed: false,
        };

        // Everything follows the animated values every frame.
        let size = "Vector2(Max(0, m.to.X + p.wide), Max(0, m.to.Y + p.tall) + p.up)";
        me.follow(ui, &me.body, "Size", size)?;
        me.follow(ui, &me.body, "Offset", "Vector2(p.x - b.Size.X / 2, -p.up)")?;
        let round = "Min((b.Size.Y - p.up) / 2, p.round)";
        me.follow(ui, &me.body, "CornerRadius", &format!("Vector2({round}, {round})"))?;
        me.follow(ui, &me.skin, "Opacity", "Clamp((b.Size.Y - p.up) / 8, 0, 1)")?;
        let half = PILL / 2.0 * ui.scale;
        me.follow(ui, &me.pinned, "Offset", &format!("Vector3(p.x - {half}, 0, 0)"))?;
        Ok(me)
    }

    /// Ties a property to the animated values: `m.to` is the size at rest, `p`
    /// the placement and `b` the body as it is drawn.
    fn follow<T: Interface>(&self, ui: &Ui, on: &T, what: &str, how: &str) -> Result<()> {
        let e = ui.c.CreateExpressionAnimationWithExpression(&how.into())?;
        e.SetReferenceParameter(&"m".into(), &self.size)?;
        e.SetReferenceParameter(&"p".into(), &self.place)?;
        e.SetReferenceParameter(&"b".into(), &self.body)?;
        on.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from(what), &e)
    }

    /// Box that stays at the left end while the shape stretches.
    pub fn left_box(&self, ui: &Ui) -> Result<ContainerVisual> {
        let v = ui.c.CreateContainerVisual()?;
        self.follow(ui, &v, "Offset", "Vector3(p.x - b.Size.X / 2, 0, 0)")?;
        self.content.Children()?.InsertAtTop(&v)?;
        Ok(v)
    }

    /// Makes room for a taller or shorter canvas.
    pub fn reach(&self, ui: &Ui, canvas: (f32, f32)) -> Result<()> {
        self.root.SetSize(ui.v2(canvas))
    }

    pub fn morph(&self, ui: &Ui, size: (f32, f32)) -> Result<()> {
        ui.spring_v2(&self.size, "to", ui.v2(size))
    }

    pub fn slide(&self, ui: &Ui, center: f32) -> Result<()> {
        ui.spring(&self.place, "x", center * ui.scale)
    }

    /// Follows the fingers. `ms` is how quickly.
    pub fn bend(&self, ui: &Ui, to: Bend, ms: u64) -> Result<()> {
        if to.blur > 0.0 {
            self.layer.SetEffect(&self.haze)?;
        }
        ui.ease(&self.root, "Offset.X", to.shift * ui.scale, ms)?;
        ui.ease(&self.place, "wide", to.wide * ui.scale, ms)?;
        ui.ease(&self.place, "tall", to.tall * ui.scale, ms)?;
        ui.ease(&self.haze.Properties()?, blur::AMOUNT, to.blur * ui.scale, ms)
    }

    /// Springs back from a pull. `speed` is what it had, in DIPs a second.
    pub fn relax(&self, ui: &Ui, speed: f32) -> Result<()> {
        ui.spring_on(&self.root, "Offset.X", 0.0, speed * ui.scale)?;
        ui.spring(&self.place, "wide", 0.0)?;
        ui.spring(&self.place, "tall", 0.0)?;
        ui.ease(&self.haze.Properties()?, blur::AMOUNT, 0.0, 240)
    }

    /// Leans to the side, for a pointer that only hovers.
    pub fn lean(&self, ui: &Ui, to: f32) -> Result<()> {
        ui.ease(&self.root, "Offset.X", to * ui.scale, 180)
    }

    /// Brings the next view in from the right, or from the left with -1.
    pub fn enter(&self, ui: &Ui, way: f32) -> Result<()> {
        if !ui.motion {
            return Ok(());
        }
        self.content.StopAnimation(&"Offset.X".into())?;
        self.content.SetOffset(Vector3 { x: way * 54.0 * ui.scale, y: self.low * ui.scale, z: 0.0 })?;
        ui.spring(&self.content, "Offset.X", 0.0)
    }

    /// Blurring the whole view costs a little even at zero, so end it.
    pub fn rest(&self) -> Result<()> {
        self.layer.SetEffect(None::<&CompositionEffectBrush>)
    }

    /// Fades a body that hides behind another one, which glass would show.
    pub fn appear(&self, ui: &Ui, on: bool) -> Result<()> {
        ui.ease(&self.root, "Opacity", if on { 1.0 } else { 0.0 }, if on { 90 } else { 260 })
    }

    /// Moves the content down, or up with less than zero.
    pub fn lower(&mut self, ui: &Ui, by: f32) -> Result<()> {
        if self.low == by {
            return Ok(());
        }
        self.low = by;
        ui.spring(&self.content, "Offset.Y", by * ui.scale)
    }

    /// Moves the whole shape down.
    pub fn hang(&self, ui: &Ui, by: f32) -> Result<()> {
        ui.spring(&self.root, "Offset.Y", by * ui.scale)
    }

    /// Tighter corners than the theme's, or the theme's again.
    pub fn tighten(&mut self, ui: &Ui, to: Option<f32>) -> Result<()> {
        let round = to.map_or(self.corners.0, |r| r.min(self.corners.0));
        if self.corners.1 == round {
            return Ok(());
        }
        self.corners.1 = round;
        ui.ease(&self.place, "round", round * ui.scale, 180)
    }

    /// Takes on a look. Small changes happen in place, so sliders stay smooth.
    pub fn dress(&mut self, ui: &Ui, theme: &Theme, notch: bool, under: Under) -> Result<()> {
        self.place.InsertScalar(&"up".into(), if notch { ABOVE * ui.scale } else { 0.0 })?;
        self.place.InsertScalar(&"round".into(), theme.round as f32 * ui.scale)?;
        self.corners = (theme.round as f32, theme.round as f32);
        // Without its picture that theme is a plain colour.
        let back = match under {
            Under::Nothing => Back::Solid,
            Under::Screen(_) => Back::Glass,
            Under::Picture(_) => Back::Picture,
        };
        // The brush stays the same when its picture changes.
        let same = self.paint.as_ref().is_some_and(|p| p.back == back && p.notch == notch && p.camera == self.camera);
        if !same {
            self.skin.Children()?.RemoveAll()?;
            let paint = self.build(ui, back, notch, under)?;
            paint.seal(ui, self.sealed, None)?;
            self.paint = Some(paint);
        }
        match &self.paint {
            Some(paint) => paint.tune(ui, theme),
            None => Ok(()),
        }
    }

    /// Takes note of the camera housing it hangs against, by its height. True
    /// when it has to be dressed again for that.
    pub fn meet(&mut self, camera: Option<f32>) -> bool {
        let changed = self.camera != camera;
        self.camera = camera;
        changed
    }

    /// Against a camera it is black while closed, whatever it is made of, so
    /// that the two read as one. Open, only its top stays black.
    pub fn seal(&mut self, ui: &Ui, closed: bool) -> Result<()> {
        if self.sealed == closed {
            return Ok(());
        }
        self.sealed = closed;
        self.paint.as_ref().map_or(Ok(()), |p| p.seal(ui, closed, Some(220)))
    }

    /// What was seen of the screen covers this many pixels.
    pub fn seen(&self, size: (u32, u32)) -> Result<()> {
        for v in self.paint.iter().flat_map(|p| &p.screens) {
            v.SetSize(Vector2 { x: size.0 as f32, y: size.1 as f32 })?;
        }
        Ok(())
    }

    fn build(&self, ui: &Ui, back: Back, notch: bool, under: Under) -> Result<Paint> {
        let c = &ui.c;
        let behind = match under {
            Under::Nothing => None,
            Under::Screen(image) | Under::Picture(image) => Some(blur::brush(&blur::backdrop(c)?, image)?),
        };
        let stop = |at| c.CreateColorGradientStopWithOffsetAndColor(at, color(WHITE, 0.0));
        let mut paint = Paint {
            back, notch, behind,
            screens: vec![],
            tints: vec![], ears: vec![], shine: vec![],
            edge: [stop(0.0)?, stop(1.0)?],
            camera: self.camera, black: vec![], lines: vec![],
        };
        let put = self.skin.Children()?;
        let fill = c.CreateContainerVisual()?;
        fill.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        put.InsertAtTop(&fill)?;
        self.stack(ui, &fill, &self.body.cast()?, Part::Body, &mut paint)?;

        // Outline, fading downwards like light from above.
        let line = c.CreateLinearGradientBrush()?;
        line.SetMappingMode(CompositionMappingMode::Absolute)?;
        line.SetStartPoint(Vector2 { x: 0.0, y: 0.0 })?;
        line.SetEndPoint(Vector2 { x: 0.0, y: 130.0 * ui.scale })?;
        for stop in &paint.edge {
            line.ColorStops()?.Append(stop)?;
        }
        let shape = c.CreateSpriteShapeWithGeometry(&self.body)?;
        shape.SetStrokeBrush(&line)?;
        shape.SetStrokeThickness(ui.scale)?;
        let outline = c.CreateShapeVisual()?;
        outline.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        outline.Shapes()?.Append(&shape)?;
        put.InsertAtTop(&outline)?;
        paint.lines.push(outline.clone());
        if !notch {
            return Ok(paint);
        }

        // The sides start below the ears.
        let ear = EAR * ui.scale;
        outline.SetClip(&c.CreateInsetClipWithInsets(0.0, ear, 0.0, 0.0)?)?;
        for part in [Part::Left, Part::Right] {
            let left = part == Part::Left;
            let holder = c.CreateContainerVisual()?;
            holder.SetSize(Vector2 { x: ear, y: ear })?;
            holder.SetCenterPoint(Vector3 { x: if left { ear } else { 0.0 }, y: 0.0, z: 0.0 })?;
            // Plain colour may overlap the body, which hides the seam.
            let lap = if back == Back::Solid { 1.0 } else { 0.0 };
            let at = if left { format!("- b.Size.X / 2 - {}", ear - lap) } else { format!("+ b.Size.X / 2 - {lap}") };
            self.follow(ui, &holder, "Offset", &format!("Vector3(p.x {at}, 0, 0)"))?;
            let zoom = format!("Clamp((b.Size.Y - p.up) / {}, 0, 1)", 22.0 * ui.scale);
            self.follow(ui, &holder, "Scale", &format!("Vector3({zoom}, {zoom}, 1)"))?;
            put.InsertAtTop(&holder)?;
            let fill = c.CreateContainerVisual()?;
            fill.SetSize(Vector2 { x: ear, y: ear })?;
            holder.Children()?.InsertAtTop(&fill)?;
            self.stack(ui, &fill, &path::corner(c, ear, left, false)?.cast()?, part, &mut paint)?;

            let brush = c.CreateColorBrush()?;
            let curve = c.CreateSpriteShapeWithGeometry(&path::corner(c, ear, left, true)?)?;
            curve.SetStrokeBrush(&brush)?;
            curve.SetStrokeThickness(ui.scale)?;
            let line = c.CreateShapeVisual()?;
            line.SetSize(Vector2 { x: ear, y: ear })?;
            line.Shapes()?.Append(&curve)?;
            holder.Children()?.InsertAtTop(&line)?;
            paint.ears.push(brush);
        }
        Ok(paint)
    }

    /// Layers of one part: what is behind, the colour over it, and the light.
    fn stack(&self, ui: &Ui, on: &ContainerVisual, outline: &CompositionGeometry, part: Part, paint: &mut Paint) -> Result<()> {
        let c = &ui.c;
        let all = Vector2 { x: 1.0, y: 1.0 };
        let tint = c.CreateColorBrush()?;
        if paint.back == Back::Solid {
            // A filled shape has smoother edges than a clip.
            let shape = c.CreateSpriteShapeWithGeometry(outline)?;
            shape.SetFillBrush(&tint)?;
            let v = c.CreateShapeVisual()?;
            v.SetRelativeSizeAdjustment(all)?;
            v.Shapes()?.Append(&shape)?;
            on.Children()?.InsertAtTop(&v)?;
        }
        let clipped = c.CreateContainerVisual()?;
        clipped.SetRelativeSizeAdjustment(all)?;
        clipped.SetClip(&c.CreateGeometricClipWithGeometry(outline)?)?;
        on.Children()?.InsertAtTop(&clipped)?;
        let put = clipped.Children()?;
        if let Some(behind) = &paint.behind {
            let v = c.CreateSpriteVisual()?;
            v.SetBrush(behind)?;
            if paint.back == Back::Glass {
                // Stays where the screen is while the parts move over it.
                match part {
                    Part::Body => {}
                    Part::Left => self.follow(ui, &v, "Offset", &format!("Vector3(b.Size.X / 2 + {} - p.x, 0, 0)", EAR * ui.scale))?,
                    Part::Right => self.follow(ui, &v, "Offset", "Vector3(-b.Size.X / 2 - p.x, 0, 0)")?,
                }
                paint.screens.push(v.clone());
            } else {
                let (w, h, ear) = (PICTURE.0 * ui.scale, PICTURE.1 * ui.scale, EAR * ui.scale);
                let size = format!("Vector2(Max(b.Size.X, {w}) + {}, Max(b.Size.Y - p.up, {h}))", ear * 2.0);
                self.follow(ui, &v, "Size", &size)?;
                // Middle of the body, seen from this part.
                let middle = match part {
                    Part::Body => "p.x".into(),
                    Part::Left => format!("{ear} + b.Size.X / 2"),
                    Part::Right => "-b.Size.X / 2".into(),
                };
                let at = format!(
                    "Vector3({middle} - this.Target.Size.X / 2, (b.Size.Y - p.up - this.Target.Size.Y) / 2, 0)"
                );
                self.follow(ui, &v, "Offset", &at)?;
            }
            put.InsertAtTop(&v)?;
            let v = c.CreateSpriteVisual()?;
            v.SetRelativeSizeAdjustment(all)?;
            v.SetBrush(&tint)?;
            put.InsertAtTop(&v)?;
        }
        paint.tints.push(tint);

        let light = c.CreateSpriteVisual()?;
        if part == Part::Body {
            let fade = c.CreateLinearGradientBrush()?;
            fade.SetEndPoint(Vector2 { x: 0.0, y: 1.0 })?;
            for (at, alpha) in [(0.0, 0.34), (0.45, 0.07), (1.0, 0.0)] {
                fade.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color(WHITE, alpha))?)?;
            }
            light.SetBrush(&fade)?;
            self.follow(ui, &light, "Size", "Vector2(b.Size.X, b.Size.Y - p.up)")?;
            self.follow(ui, &light, "Offset", "Vector3(p.x - b.Size.X / 2, 0, 0)")?;
        } else {
            light.SetBrush(&c.CreateColorBrushWithColor(color(WHITE, 0.32))?)?;
            light.SetRelativeSizeAdjustment(all)?;
        }
        put.InsertAtTop(&light)?;
        paint.shine.push(light);

        let Some(camera) = paint.camera else { return Ok(()) };
        let black = |alpha| color((0.0, 0.0, 0.0), alpha);
        let whole = c.CreateSpriteVisual()?;
        whole.SetRelativeSizeAdjustment(all)?;
        whole.SetBrush(&c.CreateColorBrushWithColor(black(1.0))?)?;
        put.InsertAtTop(&whole)?;
        // The ears are at the very top, so they stay black.
        if part != Part::Body {
            return Ok(());
        }
        paint.black.push(whole);
        // Open, the top stays black and fades into the theme below.
        let deep = camera + FADE;
        let fade = c.CreateLinearGradientBrush()?;
        fade.SetEndPoint(Vector2 { x: 0.0, y: 1.0 })?;
        for (at, alpha) in [(0.0, 1.0), (camera / deep, 1.0), (1.0, 0.0)] {
            fade.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, black(alpha))?)?;
        }
        let top = c.CreateSpriteVisual()?;
        top.SetBrush(&fade)?;
        self.follow(ui, &top, "Size", &format!("Vector2(b.Size.X, {})", deep * ui.scale))?;
        self.follow(ui, &top, "Offset", "Vector3(p.x - b.Size.X / 2, 0, 0)")?;
        put.InsertAtTop(&top)?;
        Ok(())
    }
}

impl Paint {
    /// Black all over, or back to the theme. `ms` is how quickly, if not at once.
    fn seal(&self, ui: &Ui, closed: bool, ms: Option<u64>) -> Result<()> {
        if self.camera.is_none() {
            return Ok(());
        }
        let (black, rest) = if closed { (1.0, 0.0) } else { (0.0, 1.0) };
        for v in &self.black {
            match ms {
                Some(ms) => ui.ease(v, "Opacity", black, ms)?,
                None => v.SetOpacity(black)?,
            }
        }
        // Glass that nobody sees is not worth the blur, and would fringe the edge.
        for v in &self.screens {
            match ms {
                Some(ms) => ui.ease(v, "Opacity", rest, ms)?,
                None => v.SetOpacity(rest)?,
            }
        }
        for v in &self.lines {
            match ms {
                Some(ms) => ui.ease(v, "Opacity", rest, ms)?,
                None => v.SetOpacity(rest)?,
            }
        }
        Ok(())
    }

    fn tune(&self, ui: &Ui, theme: &Theme) -> Result<()> {
        let cover = if self.back == Back::Solid { 1.0 } else { theme.cover as f32 / 100.0 };
        for brush in &self.tints {
            brush.SetColor(color(theme.rgb(), cover))?;
        }
        if let Some(behind) = &self.behind {
            let set = behind.Properties()?;
            set.InsertScalar(&blur::AMOUNT.into(), theme.blur as f32 * ui.scale)?;
            set.InsertScalar(&blur::COLOUR.into(), theme.vivid as f32 / 100.0)?;
        }
        let edge = theme.edge as f32 / 100.0;
        // Nothing outlines it where it meets a camera.
        let top = if self.camera.is_some() { 0.0 } else { edge };
        self.edge[0].SetColor(color(WHITE, top))?;
        self.edge[1].SetColor(color(WHITE, edge * if self.back == Back::Solid { 1.0 } else { 0.4 }))?;
        for brush in &self.ears {
            brush.SetColor(color(WHITE, top))?;
        }
        for light in &self.shine {
            light.SetOpacity(theme.shine as f32 / 100.0)?;
        }
        Ok(())
    }
}
