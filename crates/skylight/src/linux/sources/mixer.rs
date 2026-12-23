//! Apps making sound, and a volume for each.

use super::apps::{exe, stem};
use super::pipewire::{change, graph, Change, Node};

pub struct Sound {
    /// Program name; one app can own several streams.
    pub stem: String,
    pub path: String,
    pub volume: f32,
    /// Playing right now.
    pub active: bool,
    streams: Vec<u32>,
}

impl Sound {
    pub fn set(&mut self, to: f32) {
        self.volume = to.clamp(0.0, 1.0);
        for s in &self.streams {
            change(s.to_string(), Change::Volume, self.volume);
            change(s.to_string(), Change::Mute, 0.0);
        }
    }
}

/// Streams that play, with the program behind each.
fn playing() -> Vec<(Node, u32, String)> {
    let all = graph().nodes.into_iter();
    all.filter(|n| n.class == "Stream/Output/Audio")
        .filter_map(|n| {
            let pid = n.pid.filter(|p| *p != std::process::id())?;
            Some((n, pid, exe(pid)?))
        })
        .collect()
}

pub fn sounds() -> Vec<Sound> {
    let mut found: Vec<Sound> = vec![];
    for (node, _, path) in playing() {
        let level = if node.muted { 0.0 } else { node.volume };
        let stem = stem(&path);
        match found.iter_mut().find(|f| f.stem == stem) {
            Some(f) => {
                if node.running && !f.active {
                    f.volume = level;
                }
                f.active |= node.running;
                f.streams.push(node.id);
            }
            None => found.push(Sound { stem, path, volume: level, active: node.running, streams: vec![node.id] }),
        }
    }
    found
}
