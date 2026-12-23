//! Draws the shared icons with `tiny-skia`.

use super::Icon;
use crate::render::{Brush, Dc};
use tiny_skia::{FillRule, Path, PathBuilder, Transform};
use windows::core::Result;

/// Draws `icon` into a square of `size` whose top-left is `(x, y)`.
pub fn draw(dc: &Dc, icon: &Icon, (x, y, size): (f32, f32, f32), brush: &Brush) -> Result<()> {
    let zoom = size / 24.0;
    let at = Transform::from_translate(x, y).pre_scale(zoom, zoom);
    if !icon.fill.is_empty() {
        if let Some(shape) = path(icon.fill) {
            // Direct2D leaves overlapping figures open, and the marks need that.
            dc.fill(&shape, &brush.paint(at), FillRule::EvenOdd, at, None);
            dc.stroke(&shape, brush, icon.pen.0, at);
        }
    }
    if !icon.line.is_empty() {
        if let Some(line) = path(icon.line) {
            dc.stroke(&line, brush, icon.pen.1, at);
        }
    }
    Ok(())
}

/// Reads absolute `M`, `L`, `C` and `Z` commands.
fn path(source: &str) -> Option<Path> {
    let mut out = PathBuilder::new();
    let mut words = source.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let (command, first) = word.split_at(1);
        let mut n = vec![];
        if !first.is_empty() {
            n.push(first.parse::<f32>().unwrap_or(0.0));
        }
        while let Some(v) = words.peek().and_then(|w| w.parse::<f32>().ok()) {
            n.push(v);
            words.next();
        }
        match command {
            "M" => out.move_to(n[0], n[1]),
            "L" => out.line_to(n[0], n[1]),
            "C" => out.cubic_to(n[0], n[1], n[2], n[3], n[4], n[5]),
            _ => out.close(),
        }
    }
    out.finish()
}
