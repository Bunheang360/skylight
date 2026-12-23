//! Drawing into compositor surfaces: Direct2D on Windows, software on Linux.

#[cfg_attr(windows, path = "../windows/render/blur.rs")]
#[cfg_attr(not(windows), path = "../linux/render/blur.rs")]
pub mod blur;
pub mod icons;
#[cfg_attr(windows, path = "../windows/render/path.rs")]
#[cfg_attr(not(windows), path = "../linux/render/path.rs")]
pub mod path;
pub mod text;

#[cfg_attr(windows, path = "../windows/render/gpu.rs")]
#[cfg_attr(not(windows), path = "../linux/render/gpu.rs")]
mod gpu;
pub use gpu::{Canvas, Gpu};
#[cfg(not(windows))]
pub use gpu::{Brush, Dc};
