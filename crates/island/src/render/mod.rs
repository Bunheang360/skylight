//! Drawing: one Direct2D device feeding compositor surfaces.

pub mod blur;

use windows::core::{Interface, Result};
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Win32::Foundation::{HMODULE, POINT};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::WinRT::Composition::*;
use windows::UI::Composition::*;

pub struct Gpu {
    pub dwrite: IDWriteFactory,
    device: CompositionGraphicsDevice,
    dxgi: IDXGIDevice3,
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
                dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                device,
                dxgi,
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
            dc.SetTransform(&windows::Foundation::Numerics::Matrix3x2::translation(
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

    /// Hands cached driver memory back. Call after drawing settles.
    pub fn trim(&self) {
        unsafe { self.dxgi.Trim() }
    }
}
