//! Master volume and the list of outputs.

use super::pipewire::{change, graph, level, set_default, Change};
use super::{post, Event};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
use windows::core::{Error, Result};

const SINK: &str = "@DEFAULT_AUDIO_SINK@";

pub struct Output {
    id: u32,
    pub name: String,
    pub current: bool,
}

pub struct Volume {
    /// Cleared to stop watching for changes made elsewhere.
    watching: Option<Arc<AtomicBool>>,
}

impl Volume {
    pub fn new() -> Result<Self> {
        level(SINK).map(|_| Self { watching: None }).ok_or_else(|| Error::new("no output"))
    }

    /// Call when the view opens.
    pub fn open(&mut self) {
        self.close();
        let on = Arc::new(AtomicBool::new(true));
        self.watching = Some(on.clone());
        std::thread::spawn(move || {
            let mut before = level(SINK);
            while on.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(600));
                let now = level(SINK);
                if now != before {
                    before = now;
                    post(Event::Volume);
                }
            }
        });
    }

    pub fn close(&mut self) {
        if let Some(on) = self.watching.take() {
            on.store(false, Relaxed);
        }
    }

    pub fn get(&self) -> f32 {
        level(SINK).map_or(0.0, |l| if l.1 { 0.0 } else { l.0.min(1.0) })
    }

    pub fn set(&self, to: f32) {
        change(SINK.into(), Change::Volume, to.clamp(0.0, 1.0));
        change(SINK.into(), Change::Mute, 0.0);
    }

    pub fn outputs(&self) -> Result<Vec<Output>> {
        let all = graph();
        let sinks = all.nodes.iter().filter(|n| n.class == "Audio/Sink");
        Ok(sinks
            .map(|n| Output {
                id: n.id,
                name: if n.description.is_empty() { n.name.clone() } else { n.description.clone() },
                current: n.name == all.sink,
            })
            .collect())
    }

    /// Makes `output` the default.
    pub fn choose(&mut self, output: &Output) -> Result<()> {
        set_default(output.id).then_some(()).ok_or_else(|| Error::new("the output went away"))
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        self.close();
    }
}
