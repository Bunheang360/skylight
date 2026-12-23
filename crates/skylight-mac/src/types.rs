//! Small value types with the Windows names.

use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl Error {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Turns one kind of compositor object into another. All of them are handles
/// to the same sort of thing, so this never fails.
pub trait Interface {
    fn cast<T: crate::comp::Wrap>(&self) -> Result<T>;
}

/// What a generic "any compositor object" argument accepts.
pub trait Param<T> {
    unsafe fn param(self) -> ParamValue<T>;
}

pub struct ParamValue<T>(pub Option<T>);

impl<T> ParamValue<T> {
    pub fn borrow(&self) -> ParamRef<'_, T> {
        ParamRef(&self.0)
    }
}

pub struct ParamRef<'a, T>(&'a Option<T>);

impl<'a, T> ParamRef<'a, T> {
    pub fn ok(&self) -> Result<&'a T> {
        self.0.as_ref().ok_or_else(|| Error::new("no object"))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct BOOL(pub i32);

impl BOOL {
    pub fn as_bool(self) -> bool {
        self.0 != 0
    }
}

impl From<bool> for BOOL {
    fn from(v: bool) -> Self {
        Self(v as i32)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HSTRING(pub String);

impl From<&str> for HSTRING {
    fn from(s: &str) -> Self {
        Self(s.into())
    }
}

impl From<String> for HSTRING {
    fn from(s: String) -> Self {
        Self(s)
    }
}

/// A zero-ended UTF-16 text, as `w!` makes it.
#[derive(Clone, Copy)]
pub struct PCWSTR(pub *const u16);

impl PCWSTR {
    /// The text must be zero-ended and still alive.
    pub unsafe fn text(self) -> String {
        if self.0.is_null() {
            return String::new();
        }
        let mut len = 0;
        unsafe {
            while *self.0.add(len) != 0 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(self.0, len))
        }
    }
}

/// UTF-16 at compile time. `N` is at least the UTF-8 length plus one, so
/// the rest stays zero.
pub const fn utf16<const N: usize>(s: &str) -> [u16; N] {
    let b = s.as_bytes();
    let mut out = [0u16; N];
    let (mut i, mut n) = (0, 0);
    while i < b.len() {
        let (mut c, len) = match b[i] {
            x if x < 0x80 => (x as u32, 1),
            x if x < 0xe0 => ((x & 0x1f) as u32, 2),
            x if x < 0xf0 => ((x & 0x0f) as u32, 3),
            x => ((x & 0x07) as u32, 4),
        };
        let mut k = 1;
        while k < len {
            c = c << 6 | (b[i + k] & 0x3f) as u32;
            k += 1;
        }
        if c >= 0x10000 {
            c -= 0x10000;
            out[n] = 0xd800 | (c >> 10) as u16;
            out[n + 1] = 0xdc00 | (c & 0x3ff) as u16;
            n += 2;
        } else {
            out[n] = c as u16;
            n += 1;
        }
        i += len;
    }
    out
}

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

/// Row vectors, as Direct2D has them: `a * b` applies `a` first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix3x2 {
    pub m11: f32,
    pub m12: f32,
    pub m21: f32,
    pub m22: f32,
    pub m31: f32,
    pub m32: f32,
}

impl Default for Matrix3x2 {
    fn default() -> Self {
        Self { m11: 0.0, m12: 0.0, m21: 0.0, m22: 0.0, m31: 0.0, m32: 0.0 }
    }
}

impl std::ops::Mul for Matrix3x2 {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        Self {
            m11: self.m11 * b.m11 + self.m12 * b.m21,
            m12: self.m11 * b.m12 + self.m12 * b.m22,
            m21: self.m21 * b.m11 + self.m22 * b.m21,
            m22: self.m21 * b.m12 + self.m22 * b.m22,
            m31: self.m31 * b.m11 + self.m32 * b.m21 + b.m31,
            m32: self.m31 * b.m12 + self.m32 * b.m22 + b.m32,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub A: u8,
    pub R: u8,
    pub G: u8,
    pub B: u8,
}

#[derive(Clone, Copy)]
pub struct TimeSpan(pub Duration);

impl TryFrom<Duration> for TimeSpan {
    type Error = Error;
    fn try_from(d: Duration) -> Result<Self> {
        Ok(Self(d))
    }
}

pub struct IReference<T>(pub T);

impl<T> From<T> for IReference<T> {
    fn from(v: T) -> Self {
        Self(v)
    }
}
