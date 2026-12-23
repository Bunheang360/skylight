//! What is on screen behind the island, for glass. The desktop lets no program
//! look at the screen without asking each time, so glass here is clear: the
//! window lets through what is below, only without the blur.

use crate::window::RECT;

/// Small opaque BGRA image.
#[derive(Clone, PartialEq)]
pub struct Shot {
    pub pixels: Vec<u8>,
    pub size: (u32, u32),
    /// Pixels on screen it stands for.
    pub real: (u32, u32),
}

#[derive(Clone)]
pub struct Behind;

impl Behind {
    pub fn start() -> Self {
        Self
    }

    pub fn watch(&self, _: Option<RECT>) {}
}
