//! Ties state, views and windows together on the UI thread.

use crate::config::Config;
use crate::island::state::{Kind, State, View};
use crate::shape::Shape;
use crate::sources::levels::Levels;
use crate::sources::{self, ai, lyrics, media, notices, Event};
use crate::ui::Ui;
use crate::views::ai::Ai;
use crate::views::music::Music;
use crate::views::notice::{Notice, ICON};
use crate::views::{left, Activity, Form, Pointer, PILL};
use crate::window::{self, Windows, CANVAS};
use crate::{autostart, connect, launch};
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, Result, BOOL, HSTRING, PCWSTR};
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{ShellExecuteW, ABN_FULLSCREENAPP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::Compositor;

/// Argument that lets a new process wait for the old one.
pub const AGAIN: &str = "--again";
const IDLE: (f32, f32) = (126.0, PILL);
const GAP: f32 = 8.0;
/// Pause before opening, so passing over does not count.
const OPEN: Duration = Duration::from_millis(110);
/// Pause before closing, so slipping off the edge does not count.
const CLOSE: Duration = Duration::from_millis(300);
/// Quiet time between two swipes.
const PAUSE: Duration = Duration::from_millis(220);
/// Scroll distance that counts as a deliberate swipe (a wheel notch is 120).
const SWIPE: f32 = 80.0;
/// Paused music leaves the island after this long.
const REST: Duration = Duration::from_secs(90);
const ALERT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
#[repr(usize)]
enum Timer {
    Open = 1,
    Close,
    Alert,
    Trim,
    /// Clock and lyrics while music is open.
    Tick,
    /// Music paused for a while.
    Rest,
    /// Clears finished AI sessions.
    Tidy,
    /// Watches questions waiting for an answer.
    Asks,
    /// Keeps limits and their age honest while nothing happens.
    Minute,
}

pub struct App {
    ui: Ui,
    windows: Windows,
    main: Shape,
    bubble: Shape,
    views: Views,
    state: State,
    shown: Option<(View, (f32, f32))>,
    config: Config,
    events: Receiver<Event>,
    player: Sender<media::Command>,
    levels: Levels,
    notices: notices::Notices,
    hover: bool,
    pressed: bool,
    /// The current press already did something, so its release must not.
    spent: bool,
    fullscreen: bool,
    /// Scroll distance gathered during this hover: sideways, up.
    scroll: (f32, f32),
    scrolled: Option<Instant>,
    /// This gesture already hid or switched something.
    swiped: bool,
    _target: DesktopWindowTarget,
    _queue: DispatcherQueueController,
}

/// Every activity the app knows, separate from `App` so views and drawing
/// tools can be borrowed at the same time.
#[derive(Default)]
struct Views {
    music: Option<Music>,
    ai: Option<Ai>,
    notice: Option<Notice>,
}

impl Views {
    fn get(&mut self, kind: Kind) -> Option<&mut dyn Activity> {
        match kind {
            Kind::Music => self.music.as_mut().map(|v| v as _),
            Kind::Ai => self.ai.as_mut().map(|v| v as _),
            Kind::Notice => self.notice.as_mut().map(|v| v as _),
        }
    }
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

/// Runs `f` unless the app is already busy further up the stack.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn run() -> Result<()> {
    APP.set(Some(App::new()?));
    with(|a| {
        a.start(Timer::Minute, Duration::from_secs(60));
        a.refresh()
    });
    // After the island is up, so the first readings have somewhere to go.
    ai::start();
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    APP.set(None);
    Ok(())
}

impl App {
    fn new() -> Result<Self> {
        let queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let config = Config::load();
        let windows = Windows::create(Some(input_proc))?;
        windows.private(config.private);
        let compositor = Compositor::new()?;
        let target = unsafe {
            compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(windows.visual, true)?
        };
        let ui = Ui::new(compositor, windows.scale, animations_on(), config.font.as_deref())?;
        let middle = CANVAS.0 / 2.0;
        let main = Shape::new(&ui, CANVAS, middle, IDLE)?;
        let bubble = Shape::new(&ui, CANVAS, middle, (PILL, PILL))?;
        let root = ui.c.CreateContainerVisual()?;
        root.SetSize(ui.v2(CANVAS))?;
        // The bubble waits behind the main pill and slides out from under it.
        root.Children()?.InsertAtTop(&bubble.root)?;
        root.Children()?.InsertAtTop(&main.root)?;
        target.SetRoot(&root)?;
        Ok(Self {
            events: sources::connect(windows.input),
            player: media::start((60.0 * windows.scale) as u32, (26.0 * windows.scale) as u32, config.favourite.clone()),
            levels: Levels::start(),
            notices: notices::Notices::start(config.notify.clone(), (ICON * windows.scale) as u32),
            ui, windows, main, bubble,
            views: Views::default(),
            state: State::new(config.wide, config.hide_when_idle),
            config,
            shown: None,
            hover: false,
            pressed: false,
            spent: false,
            fullscreen: false,
            scroll: (0.0, 0.0),
            scrolled: None,
            swiped: false,
            _target: target,
            _queue: queue,
        })
    }

    /// Widths of the music and AI parts of the wide bar.
    fn parts(&mut self, view: View) -> (f32, f32) {
        let View::Bar { music, ai, .. } = view else { return (0.0, 0.0) };
        let mut wide = |on: bool, kind| {
            let part = self.views.get(kind).filter(|_| on);
            part.map_or(0.0, |a| a.size(Form::Bar(0.0)).0)
        };
        (wide(music, Kind::Music), wide(ai, Kind::Ai))
    }

    fn size(&mut self, view: View) -> (f32, f32) {
        match view {
            View::Hidden => (IDLE.0, 0.0),
            View::Idle if self.config.hide_when_idle => (IDLE.0, 0.0),
            View::Idle => IDLE,
            View::Compact { main, .. } => self.views.get(main).map_or(IDLE, |a| a.size(Form::Compact)),
            View::Bar { .. } => {
                let (music, ai) = self.parts(view);
                if music + ai > 0.0 { (music + ai, PILL) } else { IDLE }
            }
            View::Expanded(kind) => self.views.get(kind).map_or(IDLE, |a| a.size(Form::Expanded)),
        }
    }

    /// Brings the screen in line with the state.
    fn refresh(&mut self) -> Result<()> {
        let view = self.state.view();
        let size = self.size(view);
        let parts = self.parts(view);
        let changed = self.shown != Some((view, parts));
        if changed {
            self.shown = Some((view, parts));
            let (shown, bubble) = match view {
                View::Hidden | View::Idle => (None, None),
                View::Compact { main, bubble } => (Some((main, Form::Compact)), bubble),
                View::Expanded(kind) => (Some((kind, Form::Expanded)), None),
                View::Bar { bubble, .. } => (None, bubble),
            };
            for kind in [Kind::Music, Kind::Ai, Kind::Notice] {
                if let Some(a) = self.views.get(kind) {
                    let form = match (view, kind) {
                        (View::Bar { music: true, .. }, Kind::Music) => Form::Bar(left(size.0)),
                        (View::Bar { ai: true, .. }, Kind::Ai) => Form::Bar(left(size.0) + parts.0),
                        _ => shown.filter(|s| s.0 == kind).map_or(Form::Hidden, |s| s.1),
                    };
                    a.arrange(&self.ui, form)?;
                    a.bubble().show(&self.ui, bubble == Some(kind))?;
                }
            }
            self.start(Timer::Trim, Duration::from_secs(3));
            // Come back above anything else that claimed the top.
            self.windows.place()?;
        }

        let grow = match (view, self.pressed, self.hover) {
            (View::Expanded(_), ..) => 0.0,
            (_, true, _) => -4.0,
            (_, _, true) => 6.0,
            _ => 0.0,
        };
        let drawn = if size.1 > 0.0 { (size.0 + grow, size.1 + grow / 2.0) } else { size };
        self.main.morph(&self.ui, drawn)?;
        let middle = CANVAS.0 / 2.0;
        let out = matches!(view, View::Compact { bubble: Some(_), .. } | View::Bar { bubble: Some(_), .. });
        let reach = if out { size.0 / 2.0 + GAP + PILL / 2.0 } else { 0.0 };
        self.bubble.slide(&self.ui, middle + reach)?;
        // Smaller while hidden, so its outline never peeks out.
        let ball = if out { PILL } else { (size.1 - 10.0).clamp(0.0, PILL - 10.0) };
        self.bubble.morph(&self.ui, (ball, ball))?;

        self.follow_music();

        let width = size.0 + if out { GAP + PILL } else { 0.0 };
        self.windows.fit_input(left(size.0), width, size.1)
    }

    /// Runs the clock and the audio meter only while they are visible.
    fn follow_music(&self) {
        let music = self.views.music.as_ref();
        let heard = music.filter(|m| !self.fullscreen && m.wants_levels());
        self.levels.set(heard.map(|m| m.track().app.as_str()));
        match music.and_then(Music::next_tick) {
            Some(after) if !self.fullscreen => self.start(Timer::Tick, after),
            _ => self.stop(Timer::Tick),
        }
    }

    fn drain(&mut self) -> Result<()> {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Media(track, players, favourite) => self.media(track.map(|t| *t), players, favourite)?,
                Event::Levels(levels) => {
                    if let Some(m) = &self.views.music {
                        m.levels(&self.ui, &levels)?;
                    }
                }
                Event::Lyrics(key, lines) => {
                    if let Some(m) = &mut self.views.music {
                        if lyrics_key(m.track()) == key {
                            m.set_lyrics(&self.ui, lines)?;
                            self.refresh()?;
                        }
                    }
                }
                Event::Notice(n) => self.notice(*n)?,
                Event::Ai(tool, update) => self.ai(tool, update)?,
                Event::Ask(ask) => self.ask(*ask)?,
                Event::Volume => {
                    if let Some(m) = &self.views.music {
                        m.volume_changed(&self.ui)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn ai(&mut self, tool: usize, mut update: ai::Update) -> Result<()> {
        if let ai::Update::Activity(a) = &mut update {
            a.reply = a.reply.take().filter(|_| self.config.replies);
        }
        if self.views.ai.is_none() {
            self.views.ai = Some(Ai::new(&self.ui, &self.main, &self.bubble)?);
        }
        let Some(view) = &mut self.views.ai else { return Ok(()) };
        let news = view.apply(&self.ui, tool, update)?;
        self.sync_ai();
        // No need to announce what the user is already looking at.
        if let Some(news) = news.filter(|n| !launch::in_front(&n.pids)) {
            if let Some(view) = &mut self.views.ai {
                view.announce(&self.ui, Some(news))?;
            }
            return self.alert(Kind::Ai);
        }
        if self.views.ai.as_ref().is_some_and(Ai::answered) {
            return self.end_alert();
        }
        self.shown = None;
        self.refresh()
    }

    fn ask(&mut self, ask: ai::Ask) -> Result<()> {
        // With its window in front the tool's own prompt is right there.
        // Not keeping the question leaves the decision to that prompt.
        if launch::in_front(&ask.pids) {
            return Ok(());
        }
        let Some(view) = &mut self.views.ai else { return Ok(()) };
        view.ask(&self.ui, ask)?;
        self.start(Timer::Asks, Duration::from_secs(1));
        self.alert(Kind::Ai)
    }

    /// Follows questions that were answered here or elsewhere.
    fn asked(&mut self) -> Result<()> {
        let Some(view) = &mut self.views.ai else { return Ok(()) };
        let changed = view.sort_asks(&self.ui)?;
        if !view.has_asks() {
            self.stop(Timer::Asks);
            return self.end_alert();
        }
        if changed {
            self.shown = None;
            self.refresh()?;
        }
        Ok(())
    }

    fn notice(&mut self, notice: notices::Notice) -> Result<()> {
        // A permission request matters more and must stay up.
        if self.views.ai.as_ref().is_some_and(|a| a.asking() || a.has_asks()) {
            return Ok(());
        }
        match &mut self.views.notice {
            Some(view) => view.replace(&self.ui, notice)?,
            None => self.views.notice = Some(Notice::new(&self.ui, &self.main, notice)?),
        }
        self.alert(Kind::Notice)
    }

    fn sync_ai(&mut self) {
        let Some(view) = &self.views.ai else { return };
        let (live, ready) = (view.live(), view.ready());
        self.state.set_ready(Kind::Ai, ready);
        self.state.set_live(Kind::Ai, live);
        if live { self.start(Timer::Tidy, Duration::from_secs(5)) } else { self.stop(Timer::Tidy) }
    }

    /// Ends an alert and whatever it was showing.
    fn end_alert(&mut self) -> Result<()> {
        self.stop(Timer::Alert);
        self.state.alert_over();
        if let Some(view) = &mut self.views.ai {
            view.announce(&self.ui, None)?;
        }
        self.shown = None;
        self.refresh()
    }

    fn media(
        &mut self, track: Option<media::Track>, players: Vec<media::Player>, favourite: Option<String>,
    ) -> Result<()> {
        if self.config.favourite != favourite {
            self.config.favourite = favourite;
            let _ = self.config.save();
        }
        let track = track.filter(|t| !t.title.is_empty());
        // Paused players stay reachable by hovering.
        self.state.set_ready(Kind::Music, track.is_some());
        let Some(track) = track else {
            self.state.set_live(Kind::Music, false);
            return self.refresh();
        };
        let (playing, key) = (track.playing, lyrics_key(&track));
        let known = self.views.music.as_ref().is_some_and(|m| lyrics_key(m.track()) == key);
        if self.config.lyrics && track.public && !known && track.length > 0.0 && !track.artist.is_empty() {
            lyrics::find(key, track.title.clone(), track.artist.clone(), track.length);
        }
        match &mut self.views.music {
            Some(m) => m.update(&self.ui, track)?,
            None => {
                let m = Music::new(&self.ui, &self.main, &self.bubble, track, self.player.clone())?;
                self.views.music = Some(m);
                self.shown = None;
            }
        }
        if let Some(m) = &mut self.views.music {
            m.set_players(&self.ui, players)?;
        }
        if playing {
            self.stop(Timer::Rest);
            self.rest(false);
            self.state.set_live(Kind::Music, true);
        } else {
            self.start(Timer::Rest, REST);
        }
        self.start(Timer::Trim, Duration::from_secs(3));
        self.refresh()
    }

    fn rest(&mut self, resting: bool) {
        if let Some(m) = &mut self.views.music {
            m.rest(resting);
        }
        self.shown = None;
    }

    /// New resolution, scale or wake from sleep.
    fn display_changed(&mut self) -> Result<()> {
        self.windows.place()?;
        if (self.windows.real_scale() - self.ui.scale).abs() > 0.01 {
            // Everything is drawn for one scale, so begin afresh.
            if let Ok(exe) = std::env::current_exe() {
                if std::process::Command::new(exe).arg(AGAIN).spawn().is_ok() {
                    unsafe { PostQuitMessage(0) };
                }
            }
            return Ok(());
        }
        self.refresh()
    }

    fn start(&self, timer: Timer, after: Duration) {
        unsafe { SetTimer(Some(self.windows.input), timer as usize, after.as_millis() as u32, None) };
    }

    fn stop(&self, timer: Timer) {
        let _ = unsafe { KillTimer(Some(self.windows.input), timer as usize) };
    }

    /// Activity at input-window x (in DIPs) while closed.
    fn under(&mut self, x: f32) -> Option<Kind> {
        let view = self.state.view();
        let beyond = x > self.size(view).0 + GAP / 2.0;
        match view {
            View::Compact { bubble: Some(kind), .. } | View::Bar { bubble: Some(kind), .. } if beyond => Some(kind),
            View::Compact { main, .. } => Some(main),
            View::Bar { music, ai, .. } => match self.parts(view).0 {
                edge if music && (x < edge || !ai) => Some(Kind::Music),
                _ => ai.then_some(Kind::Ai),
            },
            _ => None,
        }
    }

    /// Offers a pointer event to the open view.
    fn offer(&mut self, what: Pointer, x: f32, y: f32) -> Result<bool> {
        let View::Expanded(kind) = self.state.view() else { return Ok(false) };
        self.views.get(kind).map_or(Ok(false), |a| a.pointer(&self.ui, what, x, y))
    }

    fn down(&mut self, x: f32, y: f32) -> Result<()> {
        self.pressed = true;
        let asked = self.views.ai.as_ref().is_some_and(Ai::has_asks);
        self.spent = self.offer(Pointer::Down, x, y)?;
        if asked && !self.views.ai.as_ref().is_some_and(Ai::has_asks) {
            // That was the last question.
            return self.asked();
        }
        self.refresh()
    }

    fn moved(&mut self, x: f32, y: f32) -> Result<()> {
        if self.pressed {
            self.offer(Pointer::Move, x, y)?;
        }
        if !self.hover {
            self.hover = true;
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.windows.input,
                dwHoverTime: 0,
            };
            unsafe { TrackMouseEvent(&mut track)? };
            self.stop(Timer::Close);
            self.start(Timer::Open, OPEN);
            self.refresh()?;
        }
        Ok(())
    }

    fn left_island(&mut self) -> Result<()> {
        self.hover = false;
        self.swiped = false;
        self.scroll = (0.0, 0.0);
        self.stop(Timer::Open);
        self.start(Timer::Close, CLOSE);
        self.refresh()
    }

    fn up(&mut self, x: f32, y: f32) -> Result<()> {
        self.offer(Pointer::Up, x, y)?;
        let tapped = self.pressed && !self.spent;
        self.pressed = false;
        if tapped {
            let kind = match self.state.view() {
                View::Expanded(kind) => Some(kind),
                _ => self.under(x),
            };
            if let Some(a) = kind.and_then(|k| self.views.get(k)) {
                a.open();
                return self.end_alert();
            }
        }
        self.refresh()
    }

    fn timer(&mut self, id: usize) -> Result<()> {
        if id == Timer::Trim as usize {
            self.stop(Timer::Trim);
            self.ui.gpu.trim();
        } else if id == Timer::Tick as usize {
            self.stop(Timer::Tick);
            if let Some(m) = &mut self.views.music {
                m.tick(&self.ui)?;
            }
            self.follow_music();
        } else if id == Timer::Rest as usize {
            self.stop(Timer::Rest);
            // Keep it while the user is looking at it.
            if self.state.view() == View::Expanded(Kind::Music) {
                self.start(Timer::Rest, REST);
            } else {
                self.state.set_live(Kind::Music, false);
                self.rest(true);
                self.refresh()?;
            }
        } else if id == Timer::Open as usize {
            self.stop(Timer::Open);
            if self.state.view() == View::Hidden {
                self.state.reveal();
            }
            // Hovering a preview opens the whole reply.
            if self.state.view() == View::Expanded(Kind::Ai) {
                if let Some(view) = &mut self.views.ai {
                    if view.read_news(&self.ui)? {
                        self.stop(Timer::Alert);
                        self.state.adopt();
                        self.shown = None;
                        return self.refresh();
                    }
                }
            }
            let under = self.cursor().and_then(|x| self.under(x));
            self.state.expand(under);
            self.refresh()?;
        } else if id == Timer::Close as usize {
            // A slider being dragged keeps the island open.
            if !self.pressed && !self.hover {
                self.stop(Timer::Close);
                self.state.close();
                self.refresh()?;
            }
        } else if id == Timer::Asks as usize {
            self.asked()?;
        } else if id == Timer::Alert as usize {
            // While being read or waiting for an answer, look again shortly.
            if self.hover || self.views.ai.as_ref().is_some_and(Ai::has_asks) {
                self.start(Timer::Alert, Duration::from_secs(1));
            } else {
                self.end_alert()?;
            }
        } else if id == Timer::Tidy as usize || id == Timer::Minute as usize {
            if let Some(view) = &mut self.views.ai {
                view.expire(&self.ui)?;
            }
            self.sync_ai();
            self.refresh()?;
        }
        Ok(())
    }

    fn alert(&mut self, kind: Kind) -> Result<()> {
        self.state.alert(kind);
        self.start(Timer::Alert, ALERT);
        self.shown = None;
        self.refresh()
    }

    /// Pointer x inside the input window in DIPs, if it is over it.
    fn cursor(&self) -> Option<f32> {
        let (mut p, mut r) = (POINT::default(), RECT::default());
        unsafe {
            GetCursorPos(&mut p).ok()?;
            GetWindowRect(self.windows.input, &mut r).ok()?;
        }
        let inside = p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
        inside.then(|| (p.x - r.left) as f32 / self.ui.scale)
    }

    /// Two fingers or the wheel: up hides, sideways switches activity.
    fn wheel(&mut self, delta: f32, sideways: bool) -> Result<()> {
        // A pause means a new gesture.
        if self.scrolled.replace(Instant::now()).is_none_or(|t| t.elapsed() > PAUSE) {
            self.swiped = false;
            self.scroll = (0.0, 0.0);
        }
        if !sideways && self.scroll.1 == 0.0 {
            if let View::Expanded(kind) = self.state.view() {
                let moved = self.views.get(kind).map_or(Ok(false), |a| a.scroll(&self.ui, -delta * 0.4))?;
                if moved {
                    // The rest of this gesture must not hide the island.
                    self.swiped = true;
                    return Ok(());
                }
            }
        }
        if self.swiped {
            // Ignore the rest of the gesture and its inertia.
            return Ok(());
        }
        if sideways {
            self.scroll.0 += delta;
        } else {
            // Touchpads send fine steps and may be set to move content with
            // the fingers, which flips the sign. Wheels send whole notches.
            let touchpad = delta % 120.0 != 0.0;
            self.scroll.1 += if touchpad && touchpad_flipped() { -delta } else { delta };
        }
        if self.scroll.1 >= SWIPE {
            self.stop(Timer::Open);
            if let Some(view) = &mut self.views.ai {
                view.drop_asks();
            }
            self.state.hide();
            self.swiped = true;
            return self.end_alert();
        } else if self.scroll.0.abs() >= SWIPE {
            self.state.swipe(self.scroll.0 > 0.0);
        } else {
            return Ok(());
        }
        self.swiped = true;
        self.refresh()
    }
}

/// True when two fingers up scrolls down, the system default.
fn touchpad_flipped() -> bool {
    let mut value = 0u32;
    let mut size = 4;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\PrecisionTouchPad"),
            w!("ScrollDirection"), RRF_RT_REG_DWORD, None,
            Some(&mut value as *mut _ as _), Some(&mut size),
        )
    };
    read.is_err() || value == 0
}

/// Identifies a song across updates. Length matters because it arrives late.
fn lyrics_key(t: &media::Track) -> String {
    format!("{}\n{}\n{}", t.title, t.artist, t.length.round())
}

/// Message the shell broadcasts after it restarts.
fn shell_restarted() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn animations_on() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    on.as_bool()
}

const WM_MOUSELEAVE: u32 = 0x02A3;
const MENU_IDLE: usize = 1;
const MENU_START: usize = 2;
const MENU_LYRICS: usize = 3;
const MENU_FILE: usize = 4;
const MENU_QUIT: usize = 5;
const MENU_AI: usize = 6;
const MENU_WIDE: usize = 7;
const MENU_REPLIES: usize = 8;
const MENU_PRIVATE: usize = 9;
/// First of the notification apps.
const MENU_APPS: usize = 100;

/// Runs outside any `with`, because the menu pumps messages itself.
fn menu(window: HWND) -> Result<()> {
    let Some((config, apps)) = with(|a| (a.config.clone(), a.notices.choices())) else { return Ok(()) };
    let picked = unsafe {
        let menu = CreatePopupMenu()?;
        let add = |id: usize, text: PCWSTR, on: bool| {
            AppendMenuW(menu, if on { MF_CHECKED } else { MF_STRING }, id, text)
        };
        add(MENU_WIDE, w!("Wide bar"), config.wide)?;
        add(MENU_IDLE, w!("Hide when nothing is active"), config.hide_when_idle)?;
        add(MENU_LYRICS, w!("Synced lyrics"), config.lyrics)?;
        if connect::available() {
            add(MENU_AI, w!("Connect AI tools"), connect::connected())?;
        }
        add(MENU_REPLIES, w!("Show AI reply text"), config.replies)?;
        add(MENU_PRIVATE, w!("Hide from screen sharing"), config.private)?;
        let list = CreatePopupMenu()?;
        for (i, (app, on)) in apps.iter().enumerate() {
            let flags = if *on { MF_CHECKED } else { MF_STRING };
            // A single & would be read as a keyboard hint.
            AppendMenuW(list, flags, MENU_APPS + i, &HSTRING::from(app.replace('&', "&&")))?;
        }
        if apps.is_empty() {
            AppendMenuW(list, MF_GRAYED, 0, w!("Apps appear here after they notify you"))?;
        }
        AppendMenuW(menu, MF_POPUP, list.0 as usize, w!("Notifications from"))?;
        add(MENU_START, w!("Start with Windows"), autostart::enabled())?;
        AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
        add(MENU_FILE, w!("Open settings file"), false)?;
        add(MENU_QUIT, w!("Quit"), false)?;
        let mut at = POINT::default();
        GetCursorPos(&mut at)?;
        // Without this the menu would not close on an outside click.
        let _ = SetForegroundWindow(window);
        let picked = TrackPopupMenu(
            menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_TOPALIGN, at.x, at.y, None, window, None,
        );
        let _ = DestroyMenu(menu);
        picked.0 as usize
    };
    match picked {
        MENU_AI => {
            if let Err(e) = connect::set(!connect::connected()) {
                let text = HSTRING::from(format!("Nothing was changed.\n\n{e}"));
                unsafe { MessageBoxW(Some(window), &text, w!("Could not connect AI tools"), MB_ICONWARNING) };
            }
        }
        _ if picked >= MENU_APPS => {
            let Some((app, on)) = apps.get(picked - MENU_APPS) else { return Ok(()) };
            with(|a| {
                a.config.notify.retain(|n| n != app);
                if !on {
                    a.config.notify.push(app.clone());
                }
                let _ = a.config.save();
                a.notices.allow(a.config.notify.clone());
            });
        }
        MENU_START => autostart::set(!autostart::enabled()),
        MENU_QUIT => unsafe { PostQuitMessage(0) },
        MENU_IDLE | MENU_LYRICS | MENU_WIDE | MENU_REPLIES | MENU_PRIVATE => {
            with(|a| {
                if picked == MENU_IDLE {
                    a.config.hide_when_idle ^= true;
                    a.state.quiet = a.config.hide_when_idle;
                } else if picked == MENU_WIDE {
                    a.config.wide ^= true;
                    a.state.wide = a.config.wide;
                } else if picked == MENU_REPLIES {
                    a.config.replies ^= true;
                    if let Some(view) = a.views.ai.as_mut().filter(|_| !a.config.replies) {
                        view.forget_replies();
                    }
                } else if picked == MENU_PRIVATE {
                    a.config.private ^= true;
                    a.windows.private(a.config.private);
                } else {
                    a.config.lyrics ^= true;
                }
                let _ = a.config.save();
                a.refresh()
            });
        }
        MENU_FILE => {
            let path = Config::path();
            if !path.exists() {
                let _ = config.save();
            }
            let path = HSTRING::from(path.as_os_str());
            unsafe { ShellExecuteW(None, w!("open"), &path, None, None, SW_SHOWNORMAL) };
        }
        _ => {}
    }
    Ok(())
}

unsafe extern "system" fn input_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = |a: &App| {
        let (x, y) = (l.0 as i16 as f32, (l.0 >> 16) as i16 as f32);
        (x / a.ui.scale, y / a.ui.scale)
    };
    let done = match m {
        WM_MOUSEMOVE => with(|a| { let (x, y) = at(a); a.moved(x, y) }),
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(h) };
            with(|a| { let (x, y) = at(a); a.down(x, y) })
        }
        WM_LBUTTONUP => {
            let done = with(|a| { let (x, y) = at(a); a.up(x, y) });
            let _ = unsafe { ReleaseCapture() };
            done
        }
        WM_MOUSELEAVE => with(App::left_island),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let delta = (w.0 >> 16) as i16 as f32;
            with(|a| a.wheel(delta, m == WM_MOUSEHWHEEL))
        }
        WM_APP => with(App::drain),
        WM_RBUTTONUP => Some(menu(h)),
        WM_TIMER => with(|a| a.timer(w.0)),
        window::WM_SHELL if w.0 as u32 == ABN_FULLSCREENAPP => with(|a| {
            a.fullscreen = l.0 != 0;
            a.windows.show(!a.fullscreen);
            a.follow_music();
            Ok(())
        }),
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_POWERBROADCAST => with(App::display_changed),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE | WM_ENDSESSION => { unsafe { PostQuitMessage(0) }; None }
        _ if m == shell_restarted() => with(|a| {
            a.windows.join();
            a.windows.place()?;
            a.refresh()
        }),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    };
    if let Some(Err(_e)) = done {
        #[cfg(debug_assertions)]
        eprintln!("{_e:?}");
    }
    LRESULT(0)
}
