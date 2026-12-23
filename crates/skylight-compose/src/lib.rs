//! The part of the `windows` crate that the views draw with, for Linux. The
//! island's views and state are written against the Windows compositor; this
//! provides the same calls so they build and behave the same here. Empty on
//! Windows, where the real crate is used.

#![cfg(not(windows))]
#![allow(non_snake_case)] // The names are the Windows ones.

pub mod core;
mod expression;
mod raster;
mod scene;

#[allow(non_snake_case)]
pub mod Foundation {
    use std::time::Duration;

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct TimeSpan(pub Duration);

    impl From<Duration> for TimeSpan {
        fn from(d: Duration) -> Self {
            Self(d)
        }
    }

    pub struct IReference<T>(pub T);

    impl<T> From<T> for IReference<T> {
        fn from(v: T) -> Self {
            Self(v)
        }
    }

    pub mod Numerics {
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct Vector2 {
            pub x: f32,
            pub y: f32,
        }

        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct Vector3 {
            pub x: f32,
            pub y: f32,
            pub z: f32,
        }
    }
}

#[allow(non_snake_case)]
pub mod UI {
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Color {
        pub A: u8,
        pub R: u8,
        pub G: u8,
        pub B: u8,
    }

    pub mod Composition {
        pub use crate::scene::*;
    }
}
