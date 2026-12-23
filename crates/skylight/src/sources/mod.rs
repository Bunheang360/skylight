//! Where activities get their data. Workers post events to the UI thread.

pub mod ai;
pub mod apps;
pub mod behind;
pub mod bluetooth;
pub mod calls;
pub mod levels;
pub mod lyrics;
pub mod media;
pub mod memory;
pub mod mixer;
pub mod notices;
pub mod picture;
pub mod power;
pub mod run;
pub mod voice;
pub mod volume;
pub mod web;

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub enum Event {
    /// Song on show, every player, and the favourite's id.
    Media(Option<Box<media::Track>>, Vec<media::Player>, Option<String>),
    Levels([f32; levels::BANDS]),
    Lyrics(String, Vec<lyrics::Line>),
    /// Tool index and what changed.
    Ai(usize, ai::Update),
    /// A tool call waiting for the user's answer.
    Ask(Box<ai::Ask>),
    /// A finished session waits for a reply.
    Desk(ai::Desk),
    /// A reply that did not arrive: its session and the text.
    Unsent(String, String),
    Run(run::Run),
    /// An app opened or closed the microphone.
    Call(Option<Box<calls::Call>>),
    /// The voice channel the user is in, whenever anything in it changes.
    Voice(Option<Box<voice::Room>>),
    /// Connecting to the voice chat app ended, with what went wrong.
    Linked(Option<String>),
    Notice(Box<notices::Notice>),
    /// Master volume or output device changed.
    Volume,
    /// A Bluetooth device came or went, or told its battery level.
    Device(bluetooth::Device),
    /// The system's number for the power mode now in effect.
    PowerMode(i32),
    /// Apps that use most memory.
    Memory(Vec<memory::App>),
    /// A picture for the background was chosen, or why that failed.
    Picture(std::result::Result<Box<picture::Picture>, String>),
    /// The screen behind the island changed.
    Behind(Box<behind::Shot>),
}

static OUT: OnceLock<(Sender<Event>, isize)> = OnceLock::new();

/// Call once. `window` receives `WM_APP` when events are waiting.
pub fn connect(window: HWND) -> Receiver<Event> {
    let (send, receive) = channel();
    let _ = OUT.set((send, window.0 as isize));
    receive
}

pub fn post(event: Event) {
    if let Some((send, window)) = OUT.get() {
        if send.send(event).is_ok() {
            let _ = unsafe { PostMessageW(Some(HWND(*window as _)), WM_APP, WPARAM(0), LPARAM(0)) };
        }
    }
}
