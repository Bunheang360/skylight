//! Draws the shared icons through Direct2D.

use super::Icon;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Foundation::Numerics::{Matrix3x2, Vector2};

/// Draws `icon` into a square of `size` whose top-left is `(x, y)`.
pub fn draw(
    dc: &ID2D1DeviceContext,
    icon: &Icon,
    (x, y, size): (f32, f32, f32),
    brush: &ID2D1Brush,
) -> Result<()> {
    unsafe {
        let factory = dc.GetFactory()?;
        let round = factory.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                ..Default::default()
            },
            None,
        )?;
        let mut before = Matrix3x2::default();
        dc.GetTransform(&mut before);
        let zoom = size / 24.0;
        dc.SetTransform(&(Matrix3x2 { m11: zoom, m22: zoom, m31: x, m32: y, ..Default::default() } * before));
        if !icon.fill.is_empty() {
            let shape = path(&factory, icon.fill)?;
            dc.FillGeometry(&shape, brush, None);
            dc.DrawGeometry(&shape, brush, icon.pen.0, &round);
        }
        if !icon.line.is_empty() {
            dc.DrawGeometry(&path(&factory, icon.line)?, brush, icon.pen.1, &round);
        }
        dc.SetTransform(&before);
    }
    Ok(())
}

fn path(factory: &ID2D1Factory, source: &str) -> Result<ID2D1PathGeometry> {
    unsafe {
        let geometry = factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        let mut open = false;
        let mut words = source.split_whitespace().peekable();
        while let Some(word) = words.next() {
            let (command, first) = word.split_at(1);
            let mut numbers = vec![];
            if !first.is_empty() {
                numbers.push(first.parse::<f32>().unwrap_or(0.0));
            }
            while let Some(n) = words.peek().and_then(|w| w.parse::<f32>().ok()) {
                numbers.push(n);
                words.next();
            }
            let p = |i: usize| Vector2 { x: numbers[i * 2], y: numbers[i * 2 + 1] };
            match command {
                "M" => {
                    if open {
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    sink.BeginFigure(p(0), D2D1_FIGURE_BEGIN_FILLED);
                    open = true;
                }
                "L" => sink.AddLine(p(0)),
                "C" => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p(0), point2: p(1), point3: p(2) }),
                _ => {
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false;
                }
            }
        }
        if open {
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
        }
        sink.Close()?;
        Ok(geometry)
    }
}
