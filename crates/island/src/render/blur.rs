//! Gaussian blur description the compositor can animate by itself.

use windows::core::{implement, w, Error, Interface, Result, GUID, HSTRING, PCWSTR};
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::*;
use windows::Win32::Foundation::{E_BOUNDS, E_INVALIDARG};
use windows::Win32::Graphics::Direct2D::CLSID_D2D1GaussianBlur;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::UI::Composition::*;

/// Property path to animate on the brush, in physical pixels.
pub const AMOUNT: &str = "Blur.BlurAmount";
const SOURCE: &str = "source";

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Blur {
    // The compositor matches sources by identity, so always return this one.
    source: UiThread<IGraphicsEffectSource>,
}

/// COM pointer only ever touched on the compositor's own (UI) thread.
struct UiThread<T>(T);
unsafe impl<T> Send for UiThread<T> {}
unsafe impl<T> Sync for UiThread<T> {}

impl IGraphicsEffectSource_Impl for Blur_Impl {}

impl IGraphicsEffect_Impl for Blur_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok("Blur".into())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for Blur_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(CLSID_D2D1GaussianBlur)
    }
    fn GetNamedPropertyMapping(
        &self,
        name: &PCWSTR,
        index: *mut u32,
        mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> Result<()> {
        unsafe {
            if name.as_wide() != w!("BlurAmount").as_wide() {
                return Err(Error::from_hresult(E_INVALIDARG));
            }
            *index = 0;
            *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
        }
        Ok(())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(3)
    }
    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingle(0.0)?.cast(), // standard deviation
            1 => PropertyValue::CreateUInt32(1)?.cast(),   // balanced quality
            2 => PropertyValue::CreateUInt32(0)?.cast(),   // soft border
            _ => Err(Error::from_hresult(E_BOUNDS)),
        }
    }
    fn GetSource(&self, _: u32) -> Result<IGraphicsEffectSource> {
        Ok(self.source.0.clone())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}

pub fn factory(compositor: &Compositor) -> Result<CompositionEffectFactory> {
    let effect: IGraphicsEffect = Blur {
        source: UiThread(CompositionEffectSourceParameter::Create(&SOURCE.into())?.cast()?),
    }
    .into();
    let animatable = windows::Foundation::Collections::IIterable::from(vec![HSTRING::from(AMOUNT)]);
    compositor.CreateEffectFactoryWithProperties(&effect, &animatable)
}

pub fn brush(
    factory: &CompositionEffectFactory,
    source: &CompositionSurfaceBrush,
) -> Result<CompositionEffectBrush> {
    let brush = factory.CreateBrush()?;
    brush.SetSourceParameter(&SOURCE.into(), source)?;
    Ok(brush)
}
