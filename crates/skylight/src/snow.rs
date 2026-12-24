//! Snow inside the island, behind what is written on it. It falls while the
//! island is open and lies still while it is closed, as endless motion has to
//! be drawn all the time on Linux and a Mac.

use crate::ui::{ms, Ui};
use crate::views::EXPANDED_WIDTH;
use windows::core::Result;
use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::*;

/// Flakes in an open island of the usual size.
const MOST: usize = 44;
/// And how much room each has, in square DIPs.
const ROOM: f32 = 2600.0;
/// The same for a closed one, which is low, so it needs more to look like snow.
const CLOSE: f32 = 700.0;
/// Sides of the drawn flakes, which are shown at this size or smaller.
const DOT: f32 = 6.0;
const STAR: f32 = 13.0;
/// Wide enough for a spring that overshoots.
const WIDE: f32 = EXPANDED_WIDTH + 40.0;
/// Height of the snow on the ground. Text ends above it.
pub const DEEP: f32 = 8.0;
const WHITE: (f32, f32, f32) = (0.95, 0.97, 1.0);
/// An even layer on the ground, and the hills on it: middle, radius and height.
const LAYER: f32 = 1.8;
const HILLS: [(f32, f32, f32); 9] = [
    (10.0, 90.0, 6.5), (74.0, 120.0, 4.0), (138.0, 80.0, 6.0), (196.0, 130.0, 4.5), (256.0, 110.0, 6.0),
    (318.0, 120.0, 4.0), (372.0, 70.0, 5.5), (430.0, 130.0, 4.5), (492.0, 80.0, 7.0),
];

pub struct Snow {
    pub root: ContainerVisual,
    /// Has to be kept at the bottom.
    pub ground: SpriteVisual,
    /// Hangs from the top middle of the island.
    pub sky: ContainerVisual,
    dot: CompositionSurfaceBrush,
    star: CompositionSurfaceBrush,
}

/// One flake, in an island of a given size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Flake {
    star: bool,
    side: f32,
    alpha: f32,
    /// From the middle, and from the top.
    x: f32,
    y: f32,
    /// How far it swings to each side, and for how long, in milliseconds.
    swing: f32,
    sway: u64,
    /// Time from top to bottom.
    fall: u64,
}

fn flakes((w, h): (f32, f32), open: bool) -> Vec<Flake> {
    let many = (w * h / if open { ROOM } else { CLOSE }).ceil() as usize;
    // Far apart from each other, however many there are, and always the same.
    let part = |i: usize, step: f32| (0.5 + i as f32 * step).fract();
    (0..many.min(MOST)).map(|i| {
        let star = i % 6 == 4;
        // Near ones are larger and faster.
        let near = part(i, 0.413);
        let side = if star { STAR * (0.75 + near * 0.25) } else { 2.6 + near * (DOT - 2.6) };
        Flake {
            star, side,
            alpha: if star { 0.7 } else { 0.4 + near * 0.45 },
            x: (part(i, 0.754_877_7) - 0.5) * w,
            y: part(i, 0.569_840_3) * h,
            swing: 3.0 + near * 5.0,
            sway: 3200 + (part(i, 0.271) * 2600.0) as u64,
            fall: ((h + side) / (16.0 + near * 16.0) * 1000.0) as u64,
        }
    }).collect()
}

/// When a flake is where, from its place over the bottom and the top back to
/// its place, so it repeats without a jump that shows.
fn way(f: &Flake, h: f32) -> [(f32, f32); 4] {
    let out = (h - f.y) / (h + f.side);
    [(0.0, f.y), (out, h), (out + 0.0005, -f.side), (1.0, f.y)]
}

impl Snow {
    pub fn new(ui: &Ui) -> Result<Self> {
        let c = &ui.c;
        let brush = |size: (f32, f32), draw: &dyn Fn(&crate::ui::Canvas) -> Result<()>| -> Result<CompositionSurfaceBrush> {
            let brush = c.CreateSurfaceBrush()?;
            brush.SetSurface(&ui.gpu.surface(size, ui.scale, |dc| draw(&crate::ui::Canvas { dc, text: &ui.text }))?)?;
            Ok(brush)
        };
        let dot = brush((DOT, DOT), &|c| {
            c.disc((DOT / 2.0, DOT / 2.0), DOT / 2.0 - 0.5, &c.color(WHITE, 1.0)?);
            Ok(())
        })?;
        let star = brush((STAR, STAR), &|c| {
            let ink = c.color(WHITE, 1.0)?;
            let (m, arm) = (STAR / 2.0, STAR / 2.0 - 0.7);
            for i in 0..6 {
                let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
                // Along the arm, and to its side.
                let at = |a: f32, b: f32| (m + sin * a + cos * b, m - cos * a + sin * b);
                c.line((m, m), at(arm, 0.0), 0.9, &ink)?;
                for side in [-1.0, 1.0] {
                    c.line(at(arm * 0.5, 0.0), at(arm * 0.82, side * arm * 0.3), 0.8, &ink)?;
                }
            }
            Ok(())
        })?;
        let hills = brush((WIDE, DEEP), &|c| {
            let ink = c.color(WHITE, 1.0)?;
            c.card((0.0, DEEP - LAYER, WIDE, LAYER), 0.0, &ink);
            for (x, radius, high) in HILLS {
                c.disc((x, DEEP + radius - high), radius, &ink);
            }
            Ok(())
        })?;
        let (root, sky, ground) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateSpriteVisual()?);
        root.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        ground.SetSize(ui.v2((WIDE, DEEP)))?;
        ground.SetBrush(&hills)?;
        ground.SetOpacity(0.92)?;
        root.Children()?.InsertAtTop(&sky)?;
        root.Children()?.InsertAtTop(&ground)?;
        Ok(Self { root, ground, sky, dot, star })
    }

    /// How far left of the middle the ground starts.
    pub fn half() -> f32 {
        WIDE / 2.0
    }

    /// Lets it snow in an island of this size.
    pub fn fall(&self, ui: &Ui, size: (f32, f32), open: bool) -> Result<()> {
        let c = &ui.c;
        let put = self.sky.Children()?;
        put.RemoveAll()?;
        for f in flakes(size, open) {
            let v = c.CreateSpriteVisual()?;
            v.SetSize(ui.v2((f.side, f.side)))?;
            v.SetBrush(if f.star { &self.star } else { &self.dot })?;
            v.SetOpacity(f.alpha)?;
            let x = f.x - f.side / 2.0;
            v.SetOffset(ui.v3((x, f.y)))?;
            put.InsertAtTop(&v)?;
            if !(open && ui.motion) {
                continue;
            }
            let steady = c.CreateLinearEasingFunction()?;
            let a = c.CreateScalarKeyFrameAnimation()?;
            for (at, y) in way(&f, size.1) {
                a.InsertKeyFrameWithEasingFunction(at, y * ui.scale, &steady)?;
            }
            a.SetDuration(ms(f.fall))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            v.StartAnimation(&"Offset.Y".into(), &a)?;
            let b = c.CreateScalarKeyFrameAnimation()?;
            for (at, by) in [(0.0, 0.0), (0.25, f.swing), (0.75, -f.swing), (1.0, 0.0)] {
                b.InsertKeyFrame(at, (x + by) * ui.scale)?;
            }
            b.SetDuration(ms(f.sway))?;
            b.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            v.StartAnimation(&"Offset.X".into(), &b)?;
        }
        // Hides that they start over in another place.
        self.sky.SetOpacity(0.0)?;
        ui.ease(&self.sky, "Opacity", 1.0, 420)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flakes_start_inside_and_come_back() {
        for (size, open) in [((460.0, 250.0), true), ((460.0, 480.0), true), ((238.0, 33.0), false), ((0.0, 0.0), false)] {
            let all = flakes(size, open);
            assert!(all.len() <= MOST && all.is_empty() == (size.0 == 0.0));
            for f in all {
                assert!(f.x.abs() <= size.0 / 2.0 && (0.0..size.1).contains(&f.y) && f.side <= STAR, "{f:?}");
                let way = way(&f, size.1);
                assert!(way.windows(2).all(|w| w[0].0 < w[1].0), "{way:?}");
                assert_eq!(way[0].1, way[3].1);
            }
        }
    }

    #[test]
    fn the_ground_stays_below_the_text() {
        assert!(HILLS.iter().all(|(x, _, high)| (0.0..WIDE).contains(x) && *high > LAYER && *high < DEEP));
    }
}
