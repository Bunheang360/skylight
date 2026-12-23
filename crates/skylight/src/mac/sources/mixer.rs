//! A volume for each app. macOS has no such thing, so the list stays empty and
//! the island shows the master volume and outputs only.

pub struct Sound {
    /// Program name; one app can own several streams.
    pub stem: String,
    pub path: String,
    pub volume: f32,
    /// Playing right now.
    pub active: bool,
}

impl Sound {
    pub fn set(&mut self, to: f32) {
        self.volume = to.clamp(0.0, 1.0);
    }
}

pub fn sounds() -> Vec<Sound> {
    vec![]
}
