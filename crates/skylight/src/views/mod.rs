//! One module per activity. Coordinates are DIPs on the shared canvas, where
//! the island hangs from the top and is centred horizontally.

pub mod ai;
pub mod call;
pub mod draft;
pub mod focus;
pub mod lyrics;
pub mod mascot;
pub mod memory;
pub mod menu;
pub mod music;
pub mod notice;
pub mod parts;
pub mod run;
pub mod status;
pub mod tick;
pub mod touch;
pub mod voice;

use crate::ui::{Layer, Ui};
use crate::window::CANVAS;
use windows::core::Result;

/// Height of the resting pill.
pub const PILL: f32 = 36.67;
/// As wide as the bar gets, so opening it only makes it taller.
pub const EXPANDED_WIDTH: f32 = 460.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Hidden,
    Compact,
    /// Part of the wide bar, starting at this canvas x.
    Bar(f32),
    Expanded,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    Down,
    Move,
    Up,
}

pub trait Activity {
    fn size(&self, form: Form) -> (f32, f32);
    /// Moves content to its place for `form`.
    fn arrange(&mut self, ui: &Ui, form: Form) -> Result<()>;
    /// Content of the detached circle.
    fn bubble(&self) -> &Layer;
    /// Width of the detached circle, for one that stretches.
    fn ball(&self) -> f32 {
        PILL
    }
    /// Expanded view only, relative to its top-left. True if used.
    fn pointer(&mut self, ui: &Ui, what: Pointer, x: f32, y: f32) -> Result<bool>;
    /// Moves content that is longer than the view. False when it cannot move.
    fn scroll(&mut self, _: &Ui, _: f32) -> Result<bool> {
        Ok(false)
    }
    /// Opens whatever this activity belongs to.
    fn open(&self);
}

/// Canvas x of the left edge of an island this wide.
pub fn left(width: f32) -> f32 {
    (CANVAS.0 - width) / 2.0
}
