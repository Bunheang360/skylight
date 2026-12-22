//! Original icons on a 24 x 24 grid, filled and edged with a round pen so
//! corners stay soft at any size.

use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Foundation::Numerics::{Matrix3x2, Vector2};

pub struct Icon {
    /// Absolute `M`, `L`, `C` and `Z` commands.
    fill: &'static str,
    /// Open strokes, same commands.
    line: &'static str,
    /// Edge pen for `fill`, stroke pen for `line`.
    pen: (f32, f32),
}

pub const PLAY: Icon = Icon { fill: "M7.5 5 L19 12 L7.5 19 Z", line: "", pen: (2.6, 0.0) };
pub const PAUSE: Icon = Icon {
    fill: "M7.2 5.2 L8.8 5.2 L8.8 18.8 L7.2 18.8 Z M15.2 5.2 L16.8 5.2 L16.8 18.8 L15.2 18.8 Z",
    line: "", pen: (2.4, 0.0),
};
pub const NEXT: Icon = Icon {
    fill: "M3.4 7 L11.2 12 L3.4 17 Z M12.8 7 L20.6 12 L12.8 17 Z", line: "", pen: (2.0, 0.0),
};
pub const PREVIOUS: Icon = Icon {
    fill: "M20.6 7 L12.8 12 L20.6 17 Z M11.2 7 L3.4 12 L11.2 17 Z", line: "", pen: (2.0, 0.0),
};
pub const SPEAKER: Icon = Icon {
    fill: "M3.5 9.8 L6.5 9.8 L10.8 6 L10.8 18 L6.5 14.2 L3.5 14.2 Z",
    line: "M14.4 9 C16 10.7 16 13.3 14.4 15 M17.2 6.6 C20.3 9.6 20.3 14.4 17.2 17.4",
    pen: (1.6, 1.8),
};
pub const HEADPHONES: Icon = Icon {
    fill: "M5 14 L7 14 L7 18.6 L5 18.6 Z M17 14 L19 14 L19 18.6 L17 18.6 Z",
    line: "M4.4 15 C3.4 1.8 20.6 1.8 19.6 15", pen: (2.2, 1.9),
};
pub const BELL: Icon = Icon {
    fill: "M6.4 16 C7.8 14 7.4 12.4 7.6 10.2 C7.9 4.6 16.1 4.6 16.4 10.2 C16.6 12.4 16.2 14 17.6 16 Z",
    line: "M10.6 19.6 C11.4 20.4 12.6 20.4 13.4 19.6", pen: (1.6, 1.8),
};
pub const CHECK: Icon = Icon { fill: "", line: "M5.5 12.8 L10 17.2 L18.5 7.2", pen: (0.0, 2.6) };
pub const ALERT: Icon = Icon {
    fill: "M12 17.9 L12.01 17.9 L12 17.91 Z", line: "M12 5.6 L12 13.4", pen: (2.8, 2.6),
};
pub const NOTE: Icon = Icon {
    fill: "M9.4 17.4 C9.4 20 4.8 20.4 4.8 17.8 C4.8 15.6 9.4 15 9.4 17.4 Z \
           M18.6 15.4 C18.6 18 14 18.4 14 15.8 C14 13.6 18.6 13 18.6 15.4 Z",
    line: "M9.4 17.4 L9.4 6.4 L18.6 4.4 L18.6 15.4", pen: (0.8, 1.8),
};
/// Three sliders, for the sound list.
pub const MIXER: Icon = Icon {
    fill: "M8.2 5.2 L8.2 7.8 L9 7.8 L9 5.2 Z M15 10.7 L15 13.3 L15.8 13.3 L15.8 10.7 Z M10.2 16.2 L10.2 18.8 L11 18.8 L11 16.2 Z",
    line: "M4 6.5 L20 6.5 M4 12 L20 12 M4 17.5 L20 17.5", pen: (2.6, 1.7),
};
const STAR_SHAPE: &str = "M12 4.4 L14.3 9.3 L19.6 10 L15.7 13.7 L16.7 19 L12 16.4 L7.3 19 L8.3 13.7 L4.4 10 L9.7 9.3 Z";
pub const STAR: Icon = Icon { fill: STAR_SHAPE, line: "", pen: (1.6, 0.0) };
pub const STAR_LINE: Icon = Icon { fill: "", line: STAR_SHAPE, pen: (0.0, 1.6) };
pub const BACK: Icon = Icon { fill: "", line: "M14.6 5.6 L8.2 12 L14.6 18.4", pen: (0.0, 2.4) };
pub const MORE: Icon = Icon { fill: "", line: "M9.4 5.6 L15.8 12 L9.4 18.4", pen: (0.0, 2.2) };
pub const GO: Icon = Icon {
    fill: "", line: "M7 17 L17 7 M9 7 L17 7 L17 15", pen: (0.0, 2.2),
};
pub const CROSS: Icon = Icon { fill: "", line: "M7 7 L17 17 M17 7 L7 17", pen: (0.0, 2.6) };
/// Command prompt, for builds.
pub const PROMPT: Icon = Icon { fill: "", line: "M5.5 7 L10.5 12 L5.5 17 M13 17.5 L19 17.5", pen: (0.0, 2.4) };
/// Four-point spark for AI activity.
pub const SPARK: Icon = Icon {
    fill: "M12 3 C12.7 8.8 15.2 11.3 21 12 C15.2 12.7 12.7 15.2 12 21 \
           C11.3 15.2 8.8 12.7 3 12 C8.8 11.3 11.3 8.8 12 3 Z",
    line: "", pen: (0.8, 0.0),
};

/// Draws `icon` into a square of `size` whose top-left is `(x, y)`.
pub fn draw(
    dc: &ID2D1DeviceContext,
    icon: &Icon,
    (x, y, size): (f32, f32, f32),
    brush: &ID2D1SolidColorBrush,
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
