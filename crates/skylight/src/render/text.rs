//! Text in the bundled UI font, with system fallback for other scripts.

#[cfg_attr(windows, path = "../windows/render/text.rs")]
#[cfg_attr(target_os = "macos", path = "../mac/render/text.rs")]
#[cfg_attr(target_os = "linux", path = "../linux/render/text.rs")]
mod engine;
pub use engine::Text;

pub(super) static FONT: &[u8] = include_bytes!("../../assets/ui.ttf");
/// The bundled UI font has no Khmer.
pub(super) static KHMER: &[u8] = include_bytes!("../../assets/khmer.ttf");

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub struct Style {
    pub size: f32,
    pub weight: f32,
    pub align: Align,
}

pub const fn style(size: f32, weight: f32, align: Align) -> Style {
    Style { size, weight, align }
}
