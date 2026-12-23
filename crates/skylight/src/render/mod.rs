//! Drawing into compositor surfaces: Direct2D on Windows, software on Linux,
//! Core Graphics on a Mac.

#[cfg_attr(windows, path = "../windows/render/blur.rs")]
#[cfg_attr(target_os = "macos", path = "../mac/render/blur.rs")]
#[cfg_attr(target_os = "linux", path = "../linux/render/blur.rs")]
pub mod blur;
pub mod icons;
#[cfg_attr(windows, path = "../windows/render/path.rs")]
#[cfg_attr(target_os = "macos", path = "../mac/render/path.rs")]
#[cfg_attr(target_os = "linux", path = "../linux/render/path.rs")]
pub mod path;
pub mod text;

#[cfg_attr(windows, path = "../windows/render/gpu.rs")]
#[cfg_attr(target_os = "macos", path = "../mac/render/gpu.rs")]
#[cfg_attr(target_os = "linux", path = "../linux/render/gpu.rs")]
mod gpu;
pub use gpu::{Canvas, Gpu};
#[cfg(target_os = "linux")]
pub use gpu::{Brush, Dc};
