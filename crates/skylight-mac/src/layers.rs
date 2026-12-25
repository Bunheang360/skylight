//! Keeps a tree of Core Animation layers in step with a tree of visuals.

use crate::cf::{self, CGAffineTransform, CGColorRef, CGImage, CGPathRef, CGPoint, CGRect};
use crate::comp::{CompositionStretchKind, Data, Handle, Kind};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use objc2_foundation::NSString;
use std::collections::HashMap;
use std::sync::OnceLock;

type Object = Retained<AnyObject>;

fn layer(class: &AnyClass) -> Object {
    let made: Object = unsafe { msg_send![class, layer] };
    // Positions are of the top left corner.
    unsafe {
        let _: () = msg_send![&*made, setAnchorPoint: CGPoint::default()];
    }
    made
}

fn name(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

fn colour(c: [f32; 4]) -> CGColorRef {
    let parts = c.map(f64::from);
    unsafe { cf::CGColorCreate(cf::srgb(), parts.as_ptr()) }
}

fn set_colour(layer: &AnyObject, c: [f32; 4], set: impl FnOnce(&AnyObject, CGColorRef)) {
    let made = colour(c);
    set(layer, made);
    unsafe { cf::CGColorRelease(made) }
}

fn array(items: &[*const AnyObject]) -> Object {
    unsafe { msg_send![class!(NSArray), arrayWithObjects: items.as_ptr(), count: items.len()] }
}

fn number(v: f64) -> Object {
    unsafe { msg_send![class!(NSNumber), numberWithDouble: v] }
}

fn bits(v: &[f32]) -> impl Iterator<Item = u64> + '_ {
    v.iter().map(|f| f.to_bits() as u64)
}

/// The layers of one visual.
struct Node {
    layer: Object,
    /// What the layer was last told, so that only changes are sent.
    placed: Option<Placed>,
    blurred: Option<Option<u32>>,
    /// Colour, picture or gradient of a sprite, below its children.
    paint: Option<Object>,
    painted: Vec<u64>,
    shapes: Vec<Object>,
    shaped: Vec<u64>,
    mask: Option<Object>,
    masked: Vec<u64>,
    mask_bounds: CGRect,
    subs: Vec<usize>,
    seen: u64,
}

impl Node {
    fn new() -> Self {
        Self {
            layer: layer(class!(CALayer)),
            placed: None,
            blurred: None,
            paint: None,
            painted: vec![],
            shapes: vec![],
            shaped: vec![],
            mask: None,
            masked: vec![],
            mask_bounds: cf::rect(0.0, 0.0, 0.0, 0.0),
            subs: vec![],
            seen: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Placed {
    bounds: CGRect,
    at: CGPoint,
    turn: CGAffineTransform,
    opacity: f32,
}

/// The corners of a turned box, one after the other.
type Turned = [(f64, f64); 4];

/// What can be seen of a layer, in window coordinates.
#[derive(Clone, Copy)]
struct Crop {
    frame: CGRect,
    radius: f64,
    /// It is also cut to this.
    turned: Option<Turned>,
}

/// A part of the window that shows what is behind it.
#[derive(Clone, Copy, PartialEq, Default)]
struct Glass {
    frame: CGRect,
    radius: f64,
    opacity: f64,
    /// Seen from the upper left corner of the frame.
    turned: Option<Turned>,
}

pub struct Screen {
    /// The view of the window, which this adds its own views to.
    parent: Object,
    view: Object,
    top: Object,
    root: Handle,
    nodes: HashMap<u64, Node>,
    subs: Vec<usize>,
    round: u64,
    panes: Vec<(Object, Glass)>,
}

extern "C-unwind" fn nowhere(_: &AnyObject, _: Sel, _: CGPoint) -> *mut AnyObject {
    std::ptr::null_mut()
}

extern "C-unwind" fn yes(_: &AnyObject, _: Sel) -> Bool {
    Bool::YES
}

/// A view that leaves every click to the one below it, and counts from its top
/// left corner like the one below. AppKit flips the layers of a view that
/// disagrees with its parent, which would draw everything upside down.
fn picture_class() -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    CLASS.get_or_init(|| {
        let mut b = ClassBuilder::new(c"SkylightPicture", class!(NSView)).expect("class name is free");
        unsafe {
            b.add_method(sel!(hitTest:), nowhere as extern "C-unwind" fn(_, _, _) -> _);
            b.add_method(sel!(isFlipped), yes as extern "C-unwind" fn(_, _) -> _);
        }
        b.register()
    })
}

/// Fills its parent view and follows its size.
fn fill(view: &AnyObject, parent: &AnyObject) {
    unsafe {
        let bounds: CGRect = msg_send![parent, bounds];
        let _: () = msg_send![view, setFrame: bounds];
        let _: () = msg_send![view, setAutoresizingMask: 2usize | 16];
    }
}

impl Screen {
    pub fn new(parent: &Object, root: Handle) -> Self {
        unsafe {
            let view: Allocated<AnyObject> = msg_send![picture_class(), alloc];
            let view: Option<Object> = msg_send![view, init];
            let view = view.expect("a view");
            fill(&view, parent);
            let top = layer(class!(CALayer));
            // A layer of its own, set before asking for one, is left to us.
            let _: () = msg_send![&*view, setLayer: &*top];
            let _: () = msg_send![&*view, setWantsLayer: Bool::YES];
            let _: () = msg_send![&*view, setLayerUsesCoreImageFilters: Bool::YES];
            let _: () = msg_send![&**parent, addSubview: &*view];
            Self {
                parent: parent.clone(),
                view,
                top,
                root,
                nodes: HashMap::new(),
                subs: vec![],
                round: 0,
                panes: vec![],
            }
        }
    }

    pub fn remove(self) {
        unsafe {
            let _: () = msg_send![&*self.view, removeFromSuperview];
            for (pane, _) in &self.panes {
                let _: () = msg_send![&**pane, removeFromSuperview];
            }
        }
    }

    pub fn sync(&mut self, scale: f64) {
        self.round += 1;
        unsafe {
            let _: () = msg_send![class!(CATransaction), begin];
            let _: () = msg_send![class!(CATransaction), setDisableActions: Bool::YES];
        }
        let size: CGRect = unsafe { msg_send![&*self.view, bounds] };
        let area = [size.size.width as f32, size.size.height as f32];
        let mut glass = vec![];
        let root = self.root.clone();
        let layer = self.visit(&root, area, cf::IDENTITY, 1.0, None, scale, &mut glass);
        set_subs(&self.top, &mut self.subs, &[layer]);
        self.panes(&glass);
        unsafe {
            let _: () = msg_send![class!(CATransaction), commit];
        }
        let round = self.round;
        self.nodes.retain(|_, n| n.seen == round);
    }

    /// Updates the layers of a visual and its children, and returns its layer.
    /// `clip` is the nearest rounded outline around it, in window coordinates.
    #[allow(clippy::too_many_arguments)]
    fn visit(
        &mut self, visual: &Handle, parent: [f32; 2], above: CGAffineTransform, shown: f64,
        clip: Option<Crop>, scale: f64, glass: &mut Vec<Glass>,
    ) -> *const AnyObject {
        let data = visual.get();
        let mut node = self.nodes.remove(&visual.id).unwrap_or_else(Node::new);
        node.seen = self.round;
        let size = [
            (data.relative[0] * parent[0] + data.size[0]).max(0.0),
            (data.relative[1] * parent[1] + data.size[1]).max(0.0),
        ];
        let bounds = cf::rect(0.0, 0.0, size[0] as f64, size[1] as f64);
        let at = CGPoint { x: data.offset[0] as f64, y: data.offset[1] as f64 };
        let turn = transform(&data);
        let opacity = data.opacity.clamp(0.0, 1.0) as f64;
        let shown = shown * opacity;
        let to_window = {
            let mut t = turn;
            t.tx += at.x;
            t.ty += at.y;
            then(t, above)
        };
        let layer_is = node.layer.clone();
        let now = Placed { bounds, at, turn, opacity: opacity as f32 };
        let was = node.placed.replace(now);
        unsafe {
            if was.is_none_or(|w| w.bounds != bounds) {
                let _: () = msg_send![&*layer_is, setBounds: bounds];
            }
            if was.is_none_or(|w| w.at != at) {
                let _: () = msg_send![&*layer_is, setPosition: at];
            }
            if was.is_none_or(|w| w.turn != turn) {
                let _: () = msg_send![&*layer_is, setAffineTransform: turn];
            }
            if was.is_none_or(|w| w.opacity != now.opacity) {
                let _: () = msg_send![&*layer_is, setOpacity: now.opacity];
            }
        }

        let outline = data.clip.as_ref().map(|c| clip_of(c, size));
        set_mask(&mut node, outline.as_ref(), bounds, scale);
        let clip = match &outline {
            Some(o) if o.turned => {
                let turned = Some(corners(o.rect, then(o.place, to_window)));
                let frame = bounding(o.rect, then(o.place, to_window));
                Some(Crop { turned, ..clip.unwrap_or(Crop { frame, radius: 0.0, turned }) })
            }
            Some(o) => Some(Crop {
                frame: bounding(o.rect, to_window), radius: o.radius, turned: clip.and_then(|c| c.turned),
            }),
            None => clip,
        };

        let mut below: Vec<*const AnyObject> = vec![];
        if data.kind == Kind::Sprite {
            let brush = data.brush.clone();
            if brush.as_ref().is_some_and(behind) {
                if let (Some(Crop { frame, radius, turned }), true) = (clip, shown > 0.01) {
                    let turned = turned.map(|t| t.map(|(x, y)| (x - frame.origin.x, y - frame.origin.y)));
                    glass.push(Glass { frame, radius, opacity: shown, turned });
                }
                node.paint = None;
                node.painted.clear();
            } else {
                paint(&mut node, brush.as_ref(), size, scale);
            }
        }
        if let Some(p) = &node.paint {
            below.push(Retained::as_ptr(p));
        }
        if data.kind == Kind::ShapeVisual {
            shapes(&mut node, &data.shapes, size, scale);
        }
        below.extend(node.shapes.iter().map(Retained::as_ptr));

        if data.kind == Kind::LayerVisual {
            let blur = data.effect.as_ref().map(|e| e.get().blur).filter(|b| *b > 0.05);
            if was.is_none_or(|w| w.bounds != bounds) {
                unsafe {
                    let _: () = msg_send![&*layer_is, setMasksToBounds: Bool::new(size[0] > 0.0 && size[1] > 0.0)];
                }
            }
            if node.blurred.replace(blur.map(f32::to_bits)) != Some(blur.map(f32::to_bits)) {
                set_filters(&layer_is, blur.map(|b| (b, 1.0)));
            }
        }

        let children = data.children.clone();
        drop(data);
        for child in &children {
            below.push(self.visit(child, size, to_window, shown, clip, scale, glass));
        }
        set_subs(&node.layer, &mut node.subs, &below);
        let made = Retained::as_ptr(&node.layer);
        self.nodes.insert(visual.id, node);
        made
    }

    /// Puts views that blur what is behind the window where glass is wanted.
    fn panes(&mut self, wanted: &[Glass]) {
        while self.panes.len() > wanted.len() {
            if let Some((pane, _)) = self.panes.pop() {
                unsafe {
                    let _: () = msg_send![&*pane, removeFromSuperview];
                }
            }
        }
        while self.panes.len() < wanted.len() {
            unsafe {
                let pane: Allocated<AnyObject> = msg_send![class!(NSVisualEffectView), alloc];
                let pane: Option<Object> = msg_send![pane, init];
                let Some(pane) = pane else { return };
                // Behind the window, dark, and also when not the key window.
                let _: () = msg_send![&*pane, setBlendingMode: 0isize];
                let _: () = msg_send![&*pane, setMaterial: 13isize];
                let _: () = msg_send![&*pane, setState: 1isize];
                let _: () = msg_send![&*self.parent, addSubview: &*pane, positioned: -1isize, relativeTo: &*self.view];
                self.panes.push((pane, Glass::default()));
            }
        }
        for ((pane, now), want) in self.panes.iter_mut().zip(wanted) {
            if now == want {
                continue;
            }
            unsafe {
                // The window's view counts from the top, as these do.
                let _: () = msg_send![&**pane, setFrame: want.frame];
                let _: () = msg_send![&**pane, setAlphaValue: want.opacity];
                if (now.radius, now.turned) != (want.radius, want.turned) || now.frame.size != want.frame.size {
                    let mask = mask_image(want.frame, want.radius, want.turned);
                    let _: () = msg_send![&**pane, setMaskImage: &*mask];
                }
            }
            *now = *want;
        }
    }
}

/// A rounded oblong as large as the pane, and what is in a turned box of it.
fn mask_image(frame: CGRect, radius: f64, turned: Option<Turned>) -> Object {
    let (w, h) = (frame.size.width.max(1.0), frame.size.height.max(1.0));
    let radius = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let draw = block2::RcBlock::new(move |area: CGRect| -> Bool {
        unsafe {
            let path: Object =
                msg_send![class!(NSBezierPath), bezierPathWithRoundedRect: area, xRadius: radius, yRadius: radius];
            if let Some(turned) = turned {
                let inner: Object = msg_send![class!(NSBezierPath), bezierPath];
                for (i, (x, y)) in turned.into_iter().enumerate() {
                    // This picture counts from the bottom.
                    let at = CGPoint { x, y: h - y };
                    if i == 0 {
                        let _: () = msg_send![&*inner, moveToPoint: at];
                    } else {
                        let _: () = msg_send![&*inner, lineToPoint: at];
                    }
                }
                let _: () = msg_send![&*inner, closePath];
                let _: () = msg_send![&*inner, addClip];
            }
            let black: Object = msg_send![class!(NSColor), blackColor];
            let _: () = msg_send![&*black, set];
            let _: () = msg_send![&*path, fill];
        }
        Bool::YES
    });
    unsafe {
        msg_send![class!(NSImage), imageWithSize: cf::CGSize { width: w, height: h }, flipped: Bool::NO, drawingHandler: &*draw]
    }
}

fn set_subs(layer: &AnyObject, now: &mut Vec<usize>, wanted: &[*const AnyObject]) {
    if now.iter().copied().eq(wanted.iter().map(|p| *p as usize)) {
        return;
    }
    now.clear();
    now.extend(wanted.iter().map(|p| *p as usize));
    let items = array(wanted);
    unsafe {
        let _: () = msg_send![layer, setSublayers: &*items];
    }
}

/// `a`, then `b`.
fn then(a: CGAffineTransform, b: CGAffineTransform) -> CGAffineTransform {
    CGAffineTransform {
        a: a.a * b.a + a.b * b.c,
        b: a.a * b.b + a.b * b.d,
        c: a.c * b.a + a.d * b.c,
        d: a.c * b.b + a.d * b.d,
        tx: a.tx * b.a + a.ty * b.c + b.tx,
        ty: a.tx * b.b + a.ty * b.d + b.ty,
    }
}

/// Size and turn about the centre point, without the position.
fn transform(data: &Data) -> CGAffineTransform {
    let (cx, cy) = (data.center[0] as f64, data.center[1] as f64);
    let (sx, sy) = (data.scale[0] as f64, data.scale[1] as f64);
    let (sin, cos) = (data.rotation as f64).to_radians().sin_cos();
    let back = CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: -cx, ty: -cy };
    let size = CGAffineTransform { a: sx, b: 0.0, c: 0.0, d: sy, tx: 0.0, ty: 0.0 };
    let turn = CGAffineTransform { a: cos, b: sin, c: -sin, d: cos, tx: cx, ty: cy };
    then(then(back, size), turn)
}

/// The corners of a box once transformed, going round.
fn corners(r: CGRect, t: CGAffineTransform) -> Turned {
    let (w, h) = (r.size.width, r.size.height);
    [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| {
        let (x, y) = (x + r.origin.x, y + r.origin.y);
        (t.a * x + t.c * y + t.tx, t.b * x + t.d * y + t.ty)
    })
}

/// The box around a box once transformed.
fn bounding(r: CGRect, t: CGAffineTransform) -> CGRect {
    let corners = corners(r, t);
    let low = corners.iter().fold((f64::MAX, f64::MAX), |m, p| (m.0.min(p.0), m.1.min(p.1)));
    let high = corners.iter().fold((f64::MIN, f64::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
    cf::rect(low.0, low.1, high.0 - low.0, high.1 - low.1)
}

/// An outline that clips.
struct Outline {
    rect: CGRect,
    radius: f64,
    key: Vec<u64>,
    /// The geometry, or none for plain insets.
    shape: Option<Handle>,
    /// Where the clip puts it, and whether that turns it.
    place: CGAffineTransform,
    turned: bool,
}

struct Path(CGPathRef);

impl Drop for Path {
    fn drop(&mut self) {
        unsafe { cf::CGPathRelease(self.0) }
    }
}

/// Where a geometry is, its corners, and a number for each thing its path
/// depends on. Cheap, so that a path is only made when something changed.
fn measure(g: &Data) -> (CGRect, f64, Vec<u64>) {
    let (x, y) = (g.offset[0] as f64, g.offset[1] as f64);
    let (w, h) = (g.size[0].max(0.0) as f64, g.size[1].max(0.0) as f64);
    let rx = g.radius[0] as f64;
    let mut key = vec![g.kind as u64];
    let mut rect = cf::rect(x, y, w, h);
    let mut radius = 0.0;
    match g.kind {
        Kind::RoundedRect => {
            radius = rx.clamp(0.0, w / 2.0);
            key.extend(bits(&g.offset[..2]).chain(bits(&g.size)).chain(bits(&g.radius)));
        }
        Kind::Ellipse => {
            let (cx, cy) = (g.middle[0] as f64, g.middle[1] as f64);
            let ry = g.radius[1] as f64;
            rect = cf::rect(cx - rx, cy - ry, rx * 2.0, ry * 2.0);
            radius = rx.min(ry);
            key.extend(bits(&g.middle).chain(bits(&g.radius)));
        }
        Kind::Line => key.extend(bits(&g.from).chain(bits(&g.to))),
        _ => key.push(g.path.as_ref().map_or(0, |shape| shape.0 as u64)),
    }
    (rect, radius, key)
}

/// The path of a geometry.
fn outline(g: &Data) -> Path {
    let path = Path(unsafe { cf::CGPathCreateMutable() });
    let p = path.0;
    let none = std::ptr::null();
    match g.kind {
        Kind::RoundedRect => {
            let (rect, radius, _) = measure(g);
            let h = rect.size.height;
            unsafe { cf::CGPathAddRoundedRect(p, none, rect, radius, (g.radius[1] as f64).clamp(0.0, h / 2.0)) };
        }
        Kind::Ellipse => {
            let (cx, cy) = (g.middle[0] as f64, g.middle[1] as f64);
            let (rx, ry) = (g.radius[0] as f64, g.radius[1] as f64);
            let stretch = CGAffineTransform { a: rx, b: 0.0, c: 0.0, d: ry, tx: cx, ty: cy };
            // From the right, clockwise on screen, as trimming expects.
            unsafe { cf::CGPathAddArc(p, &stretch, 0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU, false) };
        }
        Kind::Line => unsafe {
            cf::CGPathMoveToPoint(p, none, g.from[0] as f64, g.from[1] as f64);
            cf::CGPathAddLineToPoint(p, none, g.to[0] as f64, g.to[1] as f64);
        },
        _ => {
            if let Some(shape) = &g.path {
                unsafe { cf::CGPathAddPath(p, none, shape.0) };
            }
        }
    }
    path
}

fn clip_of(clip: &Handle, size: [f32; 2]) -> Outline {
    let c = clip.get();
    match &c.geometry {
        Some(g) => {
            let (rect, radius, mut key) = measure(&g.get());
            key.extend(bits(&c.offset[..2]).chain(bits(&[c.rotation])));
            let (sin, cos) = (c.rotation as f64).to_radians().sin_cos();
            let place = CGAffineTransform { a: cos, b: sin, c: -sin, d: cos, tx: c.offset[0] as f64, ty: c.offset[1] as f64 };
            Outline { rect, radius, key, shape: Some(g.clone()), place, turned: c.rotation != 0.0 }
        }
        None => {
            let [left, top, right, bottom] = c.insets;
            let rect = cf::rect(
                left as f64, top as f64,
                (size[0] - left - right).max(0.0) as f64, (size[1] - top - bottom).max(0.0) as f64,
            );
            let key = bits(&c.insets).chain(bits(&size)).collect();
            Outline { rect, radius: 0.0, key, shape: None, place: cf::IDENTITY, turned: false }
        }
    }
}

impl Outline {
    fn path(&self) -> Path {
        match &self.shape {
            Some(g) if self.turned => {
                let (path, plain) = (Path(unsafe { cf::CGPathCreateMutable() }), outline(&g.get()));
                unsafe { cf::CGPathAddPath(path.0, &self.place, plain.0) };
                path
            }
            Some(g) => outline(&g.get()),
            None => {
                let path = Path(unsafe { cf::CGPathCreateMutable() });
                unsafe { cf::CGPathAddRect(path.0, std::ptr::null(), self.rect) };
                path
            }
        }
    }
}

fn shape_layer(scale: f64) -> Object {
    let made = layer(class!(CAShapeLayer));
    unsafe {
        let _: () = msg_send![&*made, setContentsScale: scale];
    }
    made
}

fn set_path(layer: &AnyObject, path: &Path) {
    unsafe {
        let _: () = msg_send![layer, setPath: path.0];
    }
}

fn set_mask(node: &mut Node, outline: Option<&Outline>, bounds: CGRect, scale: f64) {
    let Some(o) = outline else {
        if node.mask.take().is_some() {
            unsafe {
                let _: () = msg_send![&*node.layer, setMask: std::ptr::null::<AnyObject>()];
            }
            node.masked.clear();
        }
        return;
    };
    let fresh = node.mask.is_none();
    let mask = node.mask.get_or_insert_with(|| {
        let made = shape_layer(scale);
        unsafe {
            let _: () = msg_send![&*node.layer, setMask: &*made];
        }
        made
    });
    if fresh || node.mask_bounds != bounds {
        unsafe {
            let _: () = msg_send![&**mask, setFrame: bounds];
        }
        node.mask_bounds = bounds;
    }
    if fresh || node.masked != o.key {
        set_path(mask, &o.path());
        node.masked = o.key.clone();
    }
}

/// True for a brush that shows what is behind the window.
fn behind(brush: &Handle) -> bool {
    let b = brush.get();
    let Some(source) = b.source.as_ref().filter(|_| b.kind == Kind::EffectBrush && b.backdrop) else {
        return false;
    };
    let window = source.get().surface.as_ref().is_some_and(|s| s.image.is_null());
    window
}

/// Sets the blur and colour strength of a layer.
fn set_filters(layer: &AnyObject, wanted: Option<(f32, f32)>) {
    let mut filters: Vec<Object> = vec![];
    if let Some((blur, saturation)) = wanted {
        unsafe {
            let mut add = |kind: &str, key: &str, v: f32| {
                let made: Option<Object> = msg_send![class!(CIFilter), filterWithName: &*name(kind)];
                if let Some(made) = made {
                    let _: () = msg_send![&*made, setDefaults];
                    let _: () = msg_send![&*made, setValue: &*number(v as f64), forKey: &*name(key)];
                    filters.push(made);
                }
            };
            if blur > 0.05 {
                add("CIGaussianBlur", "inputRadius", blur);
            }
            if (saturation - 1.0).abs() > 0.01 {
                add("CIColorControls", "inputSaturation", saturation);
            }
        }
    }
    let pointers: Vec<*const AnyObject> = filters.iter().map(Retained::as_ptr).collect();
    let items = array(&pointers);
    unsafe {
        let now: Option<Object> = msg_send![layer, filters];
        let count: usize = now.as_ref().map_or(0, |a| msg_send![&**a, count]);
        if count > 0 || !pointers.is_empty() {
            let _: () = msg_send![layer, setFilters: &*items];
        }
    }
}

/// The colour, picture or gradient of a sprite.
fn paint(node: &mut Node, brush: Option<&Handle>, size: [f32; 2], scale: f64) {
    let Some(brush) = brush else {
        node.paint = None;
        node.painted.clear();
        return;
    };
    // A blurred brush draws its source through filters.
    let (mut blur, mut saturation) = (0.0, 1.0);
    let brush = {
        let b = brush.get();
        match (&b.source, b.kind) {
            (Some(source), Kind::EffectBrush) => {
                (blur, saturation) = (b.blur, b.saturation);
                source.clone()
            }
            _ => brush.clone(),
        }
    };
    let b = brush.get();
    let mut key = vec![b.kind as u64];
    key.extend(bits(&size).chain(bits(&[blur, saturation])));
    let stops: Vec<([f32; 4], f32)> = b.stops.iter().map(|s| (s.get().color, s.get().stop)).collect();
    match b.kind {
        Kind::ColorBrush => key.extend(bits(&b.color)),
        Kind::SurfaceBrush => {
            key.push(b.surface.as_ref().map_or(0, |s| s.image as u64));
            key.push(b.stretch as u64);
        }
        Kind::GradientBrush => {
            key.extend(bits(&b.from).chain(bits(&b.to)));
            key.push(b.absolute as u64);
            for (c, at) in &stops {
                key.extend(bits(c).chain(bits(&[*at])));
            }
        }
        _ => {}
    }
    let gradient = b.kind == Kind::GradientBrush;
    let fresh = node.paint.is_none() || node.painted.first() != key.first();
    if fresh {
        let class = if gradient { class!(CAGradientLayer) } else { class!(CALayer) };
        node.paint = Some(layer(class));
    } else if node.painted == key {
        return;
    }
    node.painted = key;
    let Some(to) = &node.paint else { return };
    unsafe {
        let _: () = msg_send![&**to, setFrame: cf::rect(0.0, 0.0, size[0] as f64, size[1] as f64)];
        let _: () = msg_send![&**to, setContentsScale: scale];
    }
    match b.kind {
        Kind::ColorBrush => set_colour(to, b.color, |to, c| unsafe {
            let _: () = msg_send![to, setBackgroundColor: c];
        }),
        Kind::SurfaceBrush => unsafe {
            let image: *const CGImage = b.surface.as_ref().map_or(std::ptr::null(), |s| s.image);
            let _: () = msg_send![&**to, setContents: image.cast::<AnyObject>()];
            let gravity = match b.stretch {
                CompositionStretchKind::Fill => "resize",
                CompositionStretchKind::Uniform => "resizeAspect",
                CompositionStretchKind::UniformToFill => "resizeAspectFill",
            };
            let _: () = msg_send![&**to, setContentsGravity: &*name(gravity)];
            let _: () = msg_send![&**to, setMasksToBounds: Bool::YES];
        },
        Kind::GradientBrush => set_gradient(to, b.from, b.to, b.absolute, &stops, [0.0, 0.0], size),
        _ => {}
    }
    set_filters(to, Some((blur, saturation)));
}

/// Sets up a gradient layer whose frame starts `margin` above and left of the
/// area that `from` and `to` are given in.
fn set_gradient(
    layer: &AnyObject, from: [f32; 2], to: [f32; 2], absolute: bool, stops: &[([f32; 4], f32)], margin: [f32; 2],
    size: [f32; 2],
) {
    let unit = |p: [f32; 2]| {
        let [x, y] = [0, 1].map(|i| {
            let at = if absolute { p[i] } else { p[i] * size[i] };
            ((at + margin[i]) / (size[i] + margin[i] * 2.0).max(1.0)) as f64
        });
        CGPoint { x, y }
    };
    let colours: Vec<CGColorRef> = stops.iter().map(|s| colour(s.0)).collect();
    let pointers: Vec<*const AnyObject> = colours.iter().map(|c| c.cast::<AnyObject>()).collect();
    let places: Vec<Object> = stops.iter().map(|s| number(s.1 as f64)).collect();
    let places: Vec<*const AnyObject> = places.iter().map(Retained::as_ptr).collect();
    let (colors, locations) = (array(&pointers), array(&places));
    unsafe {
        let _: () = msg_send![layer, setColors: &*colors];
        let _: () = msg_send![layer, setLocations: &*locations];
        let _: () = msg_send![layer, setStartPoint: unit(from)];
        let _: () = msg_send![layer, setEndPoint: unit(to)];
        for c in colours {
            cf::CGColorRelease(c);
        }
    }
}

/// The filled and stroked outlines of a shape visual, one or two layers each.
fn shapes(node: &mut Node, shapes: &[Handle], size: [f32; 2], scale: f64) {
    let mut key: Vec<u64> = bits(&size).collect();
    let mut all = vec![];
    for shape in shapes {
        let s = shape.get();
        let Some(geometry) = &s.geometry else { continue };
        let shape_of = geometry.clone();
        let geometry = geometry.get();
        key.extend(measure(&geometry).2);
        key.extend(bits(&[s.thickness, geometry.trim]));
        key.push(s.round_caps as u64);
        for (brush, stroke) in [(&s.fill, false), (&s.stroke, true)] {
            let Some(brush) = brush else { continue };
            let b = brush.get();
            key.push(stroke as u64 + 1);
            key.extend(bits(&b.color).chain(bits(&b.from)).chain(bits(&b.to)));
            for stop in &b.stops {
                let stop = stop.get();
                key.extend(bits(&stop.color).chain(bits(&[stop.stop])));
            }
        }
        all.push((shape_of.clone(), s.fill.clone(), s.stroke.clone(), s.thickness, geometry.trim, s.round_caps));
    }
    if node.shaped == key {
        return;
    }
    node.shaped = key;
    node.shapes.clear();
    for (geometry, fill, stroke, thickness, trim, round) in all {
        let path = outline(&geometry.get());
        for (brush, stroked) in [(fill, false), (stroke, true)] {
            let Some(brush) = brush else { continue };
            let b = brush.get();
            let gradient = b.kind == Kind::GradientBrush;
            let margin = if gradient { [thickness, thickness] } else { [0.0, 0.0] };
            let frame = cf::rect(
                -margin[0] as f64, -margin[1] as f64,
                (size[0] + margin[0] * 2.0) as f64, (size[1] + margin[1] * 2.0) as f64,
            );
            let drawn = shape_layer(scale);
            set_path(&drawn, &path);
            // Behind a gradient, the shape only says where it shows.
            let ink = if gradient { [1.0; 4] } else { b.color };
            unsafe {
                let _: () = msg_send![&*drawn, setFrame: frame];
                if gradient {
                    // Keeps the path where it was inside the wider frame.
                    let shift = cf::rect(-margin[0] as f64, -margin[1] as f64, frame.size.width, frame.size.height);
                    let _: () = msg_send![&*drawn, setFrame: cf::rect(0.0, 0.0, frame.size.width, frame.size.height)];
                    let _: () = msg_send![&*drawn, setBounds: shift];
                }
                let none: CGColorRef = std::ptr::null();
                if stroked {
                    let _: () = msg_send![&*drawn, setFillColor: none];
                    set_colour(&drawn, ink, |l, c| {
                        let _: () = msg_send![l, setStrokeColor: c];
                    });
                    let _: () = msg_send![&*drawn, setLineWidth: thickness as f64];
                    let cap = name(if round { "round" } else { "butt" });
                    let _: () = msg_send![&*drawn, setLineCap: &*cap];
                    let _: () = msg_send![&*drawn, setStrokeEnd: trim.clamp(0.0, 1.0) as f64];
                    // A round cap would still leave a dot.
                    let _: () = msg_send![&*drawn, setHidden: Bool::new(trim <= 0.0)];
                } else {
                    set_colour(&drawn, ink, |l, c| {
                        let _: () = msg_send![l, setFillColor: c];
                    });
                }
            }
            if gradient {
                let holder = layer(class!(CAGradientLayer));
                let stops: Vec<([f32; 4], f32)> = b.stops.iter().map(|s| (s.get().color, s.get().stop)).collect();
                set_gradient(&holder, b.from, b.to, b.absolute, &stops, margin, size);
                unsafe {
                    let _: () = msg_send![&*holder, setFrame: frame];
                    let _: () = msg_send![&*holder, setContentsScale: scale];
                    let _: () = msg_send![&*holder, setMask: &*drawn];
                }
                node.shapes.push(holder);
            } else {
                node.shapes.push(drawn);
            }
        }
    }
}
