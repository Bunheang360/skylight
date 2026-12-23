//! One Direct2D device feeding compositor surfaces.

use super::text::Text;
use std::cell::Cell;
use windows::core::{Interface, Result};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Win32::Foundation::{HMODULE, POINT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::WinRT::Composition::*;
use windows::UI::Composition::*;

pub struct Gpu {
    device: CompositionGraphicsDevice,
    dxgi: IDXGIDevice3,
    drew: Cell<bool>,
}

impl Gpu {
    /// Uses the software rasteriser on purpose. We only draw when content
    /// changes, while the compositor animates on the GPU in its own process.
    /// Loading a hardware driver here costs about 40 MB; this costs about 2.
    pub fn new(compositor: &Compositor) -> Result<Self> {
        unsafe {
            let mut d3d = None;
            D3D11CreateDevice(
                None::<&IDXGIAdapter>,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )?;
            let dxgi: IDXGIDevice3 = d3d.unwrap().cast()?;
            let d2d = D2D1CreateDevice(&dxgi, None)?;
            let device = compositor
                .cast::<ICompositorInterop>()?
                .CreateGraphicsDevice(&d2d)?;
            Ok(Self {
                device,
                dxgi,
                drew: Cell::new(false),
            })
        }
    }

    /// Draws once into a new surface. `size` is in DIPs, `scale` is DPI / 96.
    pub fn surface(
        &self,
        size: (f32, f32),
        scale: f32,
        draw: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<CompositionDrawingSurface> {
        self.drew.set(true);
        let surface = self.device.CreateDrawingSurface(
            Size {
                Width: (size.0 * scale).ceil(),
                Height: (size.1 * scale).ceil(),
            },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        unsafe {
            let mut origin = POINT::default();
            let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut origin)?;
            dc.SetDpi(96.0 * scale, 96.0 * scale);
            dc.SetTransform(&Matrix3x2::translation(
                origin.x as f32 / scale,
                origin.y as f32 / scale,
            ));
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            // Surfaces are transparent, where subpixel text would fringe.
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let drawn = draw(&dc);
            interop.EndDraw()?;
            drawn?;
        }
        Ok(surface)
    }

    /// Surface holding a square premultiplied BGRA image.
    pub fn image(&self, pixels: &[u8], side: u32) -> Result<CompositionDrawingSurface> {
        self.surface((side as f32, side as f32), 1.0, |dc| unsafe {
            dc.DrawBitmap(&bitmap(dc, pixels, (side, side))?, None, 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            Ok(())
        })
    }

    /// The same for an image of any shape.
    pub fn picture(&self, pixels: &[u8], size: (u32, u32)) -> Result<CompositionDrawingSurface> {
        self.surface((size.0 as f32, size.1 as f32), 1.0, |dc| unsafe {
            dc.DrawBitmap(&bitmap(dc, pixels, size)?, None, 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            Ok(())
        })
    }

    /// Draws the image cut to a circle.
    pub fn circle(
        &self, dc: &ID2D1DeviceContext, pixels: &[u8], side: u32, (x, y): (f32, f32), radius: f32,
    ) -> Result<()> {
        unsafe {
            let brush = dc.CreateBitmapBrush(&bitmap(dc, pixels, (side, side))?, None, None)?;
            brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            let zoom = radius * 2.0 / side as f32;
            brush.SetTransform(&Matrix3x2 {
                m11: zoom, m22: zoom, m31: x - radius, m32: y - radius, ..Default::default()
            });
            let area = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: radius, radiusY: radius };
            dc.FillEllipse(&area, &brush);
        }
        Ok(())
    }

    /// Draws the image `size` wide around `(x, y)` with rounded corners.
    pub fn rounded(
        &self, dc: &ID2D1DeviceContext, pixels: &[u8], side: u32, (x, y): (f32, f32), size: f32, radius: f32,
    ) -> Result<()> {
        unsafe {
            let brush = dc.CreateBitmapBrush(&bitmap(dc, pixels, (side, side))?, None, None)?;
            brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            let (zoom, left, top) = (size / side as f32, x - size / 2.0, y - size / 2.0);
            brush.SetTransform(&Matrix3x2 { m11: zoom, m22: zoom, m31: left, m32: top, ..Default::default() });
            let rect = D2D_RECT_F { left, top, right: left + size, bottom: top + size };
            dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius }, &brush);
        }
        Ok(())
    }

    /// True when something was drawn since the last call.
    pub fn drew(&self) -> bool {
        self.drew.replace(false)
    }

    /// Hands cached driver memory back. Call after drawing settles.
    pub fn trim(&self) {
        unsafe { self.dxgi.Trim() }
    }
}

unsafe fn bitmap(dc: &ID2D1DeviceContext, pixels: &[u8], (w, h): (u32, u32)) -> Result<ID2D1Bitmap> {
    let format = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    let size = D2D_SIZE_U { width: w, height: h };
    unsafe {
        dc.cast::<ID2D1RenderTarget>()?
            .CreateBitmap(size, Some(pixels.as_ptr().cast()), w * 4, &format)
    }
}

/// What a draw callback gets: the target plus text and colour helpers.
pub struct Canvas<'a> {
    pub dc: &'a ID2D1DeviceContext,
    pub text: &'a Text,
}

impl Canvas<'_> {
    /// Covers everything drawn so far with one colour.
    pub fn fill(&self, (r, g, b): (f32, f32, f32)) {
        unsafe { self.dc.Clear(Some(&D2D1_COLOR_F { r, g, b, a: 1.0 })) };
    }
    /// Draws, but nothing outside of a box (x, y, width, height).
    pub fn within(&self, (x, y, w, h): (f32, f32, f32, f32), draw: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        let rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
        unsafe { self.dc.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        let done = draw(self);
        unsafe { self.dc.PopAxisAlignedClip() };
        done
    }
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
