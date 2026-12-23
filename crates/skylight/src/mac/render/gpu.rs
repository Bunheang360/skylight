//! Core Graphics bitmaps that become the contents of layers.

use skylight_mac::{cf, host};
use std::cell::Cell;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;
use windows::UI::Composition::*;

#[path = "../../windows/render/canvas.rs"]
mod canvas;
pub use canvas::Canvas;

pub struct Gpu {
    /// Pixels in a point of the main screen.
    backing: f32,
    drew: Cell<bool>,
}

impl Gpu {
    /// We only draw when content changes, and Core Animation moves it on the
    /// graphics chip.
    pub fn new(_: &Compositor) -> Result<Self> {
        Ok(Self { backing: host::screen().scale as f32, drew: Cell::new(false) })
    }

    /// Draws once into a new surface. `size` and `scale` as on Windows, and
    /// the bitmap is as sharp as the screen on top of that.
    pub fn surface(
        &self,
        size: (f32, f32),
        scale: f32,
        draw: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<CompositionDrawingSurface> {
        self.drew.set(true);
        let zoom = (scale * self.backing) as f64;
        let width = ((size.0 as f64 * zoom).ceil() as usize).max(1);
        let height = ((size.1 as f64 * zoom).ceil() as usize).max(1);
        unsafe {
            let context = cf::CGBitmapContextCreate(
                std::ptr::null_mut(), width, height, 8, 0, cf::srgb(), cf::BGRA,
            );
            if context.is_null() {
                return Err(windows::core::Error::new("no memory for a picture"));
            }
            // From points, with the origin at the top left.
            cf::CGContextTranslateCTM(context, 0.0, height as f64);
            cf::CGContextScaleCTM(context, zoom, -zoom);
            // Surfaces are transparent, where subpixel text would fringe.
            cf::CGContextSetShouldSmoothFonts(context, false);
            cf::CGContextSetInterpolationQuality(context, 3);
            let drawn = draw(&ID2D1DeviceContext::new(context));
            let image = cf::CGBitmapContextCreateImage(context);
            cf::CGContextRelease(context);
            let surface = CompositionDrawingSurface::from_image(image);
            drawn?;
            Ok(surface)
        }
    }

    /// Surface holding a square premultiplied BGRA image.
    pub fn image(&self, pixels: &[u8], side: u32) -> Result<CompositionDrawingSurface> {
        self.picture(pixels, (side, side))
    }

    /// The same for an image of any shape. One of no size stands for what is
    /// behind the window.
    pub fn picture(&self, pixels: &[u8], size: (u32, u32)) -> Result<CompositionDrawingSurface> {
        self.drew.set(true);
        if size == (0, 0) {
            return Ok(CompositionDrawingSurface::behind());
        }
        let image = cf::image_from_bgra(pixels, size.0, size.1);
        if image.is_null() {
            return Err(windows::core::Error::new("not a picture"));
        }
        Ok(CompositionDrawingSurface::from_image(image))
    }

    /// Draws the image cut to a circle.
    pub fn circle(
        &self, dc: &ID2D1DeviceContext, pixels: &[u8], side: u32, (x, y): (f32, f32), radius: f32,
    ) -> Result<()> {
        self.rounded(dc, pixels, side, (x, y), radius * 2.0, radius)
    }

    /// Draws the image `size` wide around `(x, y)` with rounded corners.
    pub fn rounded(
        &self, dc: &ID2D1DeviceContext, pixels: &[u8], side: u32, (x, y): (f32, f32), size: f32, radius: f32,
    ) -> Result<()> {
        let image = cf::image_from_bgra(pixels, side, side);
        if image.is_null() {
            return Ok(());
        }
        let c = dc.context();
        let (size, x, y) = (size as f64, x as f64, y as f64);
        let radius = (radius as f64).clamp(0.0, size / 2.0);
        let area = cf::rect(x - size / 2.0, y - size / 2.0, size, size);
        unsafe {
            cf::CGContextSaveGState(c);
            let outline = cf::CGPathCreateMutable();
            cf::CGPathAddRoundedRect(outline, std::ptr::null(), area, radius, radius);
            cf::CGContextAddPath(c, outline);
            cf::CGContextClip(c);
            cf::CGPathRelease(outline);
            // Pictures are drawn upward, so turn this one over.
            cf::CGContextTranslateCTM(c, area.origin.x, area.origin.y + size);
            cf::CGContextScaleCTM(c, 1.0, -1.0);
            cf::CGContextDrawImage(c, cf::rect(0.0, 0.0, size, size), image);
            cf::CGContextRestoreGState(c);
            cf::CGImageRelease(image);
        }
        Ok(())
    }

    /// True when something was drawn since the last call.
    pub fn drew(&self) -> bool {
        self.drew.replace(false)
    }

    /// Nothing is cached that could be handed back.
    pub fn trim(&self) {}
}
