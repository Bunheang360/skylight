//! Errors, strings and the casting the callers rely on.

use std::fmt;

/// What went wrong, as text. Not itself a `std::error::Error`, so that every
/// other error converts into it with `?`.
pub struct Error(String);

impl Error {
    pub fn new(what: impl fmt::Display) -> Self {
        Self(what.to_string())
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<E: std::error::Error> From<E> for Error {
    fn from(e: E) -> Self {
        Self(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// A property or parameter name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HSTRING(pub String);

impl From<&str> for HSTRING {
    fn from(s: &str) -> Self {
        Self(s.into())
    }
}

pub use crate::scene::{Interface, Param};
