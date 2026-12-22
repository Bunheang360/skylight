//! Ties state, views and windows together on the UI thread.

use crate::config::Config;
use crate::island::state::{Kind, State, View};
use crate::shape::Shape;
use crate::ui::Ui;
use crate::views::{left, Activity, Form, Pointer, PILL};
use crate::window::{self, Windows, CANVAS};
use crate::autostart;
use std::cell::RefCell;
use std::time::Duration;
use windows::core::{w, Interface, Result, BOOL, HSTRING, PCWSTR};
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{ShellExecuteW, ABN_FULLSCREENAPP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::Compositor;

const IDLE: (f32, f32) = (126.0, PILL);
const GAP: f32 = 8.0;
const HOLD: Duration = Duration::from_millis(300);
const ALERT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
#[repr(usize)]
enum Timer {
    Hold = 1,
    Alert,
    Trim,
}

pub struct App {
    ui: Ui,
    windows: Windows,
    main: Shape,
    bubble: Shape,
    views: Views,
    state: State,
    shown: Option<View>,
    config: Config,
    hover: bool,
    pressed: bool,
    /// The current press already did something, so its release must not.
    spent: bool,
    fullscreen: bool,
    _target: DesktopWindowTarget,
    _queue: DispatcherQueueController,
}

/// Every activity the app knows, separate from `App` so views and drawing
/// tools can be borrowed at the same time.
#[derive(Default)]
struct Views {}

impl Views {
    fn get(&mut self, _kind: Kind) -> Option<&mut dyn Activity> {
        None
    }
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

/// Runs `f` unless the app is already busy further up the stack.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn run() -> Result<()> {
    APP.set(Some(App::new()?));
    with(|a| a.refresh());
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
            ui, windows, main, bubble, config,
            views: Views::default(),
            state: State::default(),
            shown: None,
            hover: false,
            pressed: false,
            spent: false,
            fullscreen: false,
            _target: target,
            _queue: queue,
        })
    }

    fn size(&mut self, view: View) -> (f32, f32) {
        match view {
            View::Idle if self.config.hide_when_idle => (IDLE.0, 0.0),
            View::Idle => IDLE,
            View::Compact { main, .. } => self.views.get(main).map_or(IDLE, |a| a.size(Form::Compact)),
            View::Expanded(kind) => self.views.get(kind).map_or(IDLE, |a| a.size(Form::Expanded)),
        }
    }

    /// Brings the screen in line with the state.
    fn refresh(&mut self) -> Result<()> {
        let view = self.state.view();
        let size = self.size(view);
        let changed = self.shown != Some(view);
        if changed {
            self.shown = Some(view);
            let (shown, bubble) = match view {
                View::Idle => (None, None),
                View::Compact { main, bubble } => (Some((main, Form::Compact)), bubble),
                View::Expanded(kind) => (Some((kind, Form::Expanded)), None),
            };
            for kind in [Kind::Music, Kind::Ai, Kind::Notice] {
                if let Some(a) = self.views.get(kind) {
                    let form = shown.filter(|s| s.0 == kind).map_or(Form::Hidden, |s| s.1);
                    a.arrange(&self.ui, form)?;
                    a.bubble().show(&self.ui, bubble == Some(kind))?;
                }
            }
            self.windows.watch_clicks(matches!(view, View::Expanded(_)));
            self.start(Timer::Trim, Duration::from_secs(3));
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
        let out = matches!(view, View::Compact { bubble: Some(_), .. });
        let reach = if out { size.0 / 2.0 + GAP + PILL / 2.0 } else { 0.0 };
        self.bubble.slide(&self.ui, middle + reach)?;
        // Smaller while hidden, so its outline never peeks out.
        let ball = if out { PILL } else { (size.1 - 10.0).clamp(0.0, PILL - 10.0) };
        self.bubble.morph(&self.ui, (ball, ball))?;

        let width = size.0 + if out { GAP + PILL } else { 0.0 };
        // Keep a sliver when hidden so the pointer can still find the island.
        self.windows.fit_input(left(size.0), width, size.1.max(2.0))
    }

    fn start(&self, timer: Timer, after: Duration) {
        unsafe { SetTimer(Some(self.windows.input), timer as usize, after.as_millis() as u32, None) };
    }

    fn stop(&self, timer: Timer) {
        let _ = unsafe { KillTimer(Some(self.windows.input), timer as usize) };
    }

    /// True when input-window x (in DIPs) falls on the bubble.
    fn on_bubble(&mut self, x: f32) -> bool {
        let view = self.state.view();
        matches!(view, View::Compact { bubble: Some(_), .. }) && x > self.size(view).0 + GAP / 2.0
    }

    /// Offers a pointer event to the open view.
    fn offer(&mut self, what: Pointer, x: f32, y: f32) -> Result<bool> {
        let View::Expanded(kind) = self.state.view() else { return Ok(false) };
        self.views.get(kind).map_or(Ok(false), |a| a.pointer(&self.ui, what, x, y))
    }

    fn down(&mut self, x: f32, y: f32) -> Result<()> {
        self.pressed = true;
        self.spent = self.offer(Pointer::Down, x, y)?;
        if !self.spent {
            self.start(Timer::Hold, HOLD);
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
            self.refresh()?;
        }
        Ok(())
    }

    fn up(&mut self, x: f32, y: f32) -> Result<()> {
        self.stop(Timer::Hold);
        self.offer(Pointer::Up, x, y)?;
        let tapped = self.pressed && !self.spent;
        self.pressed = false;
        if tapped {
            let kind = match self.state.view() {
                View::Idle => None,
                View::Expanded(kind) => Some(kind),
                View::Compact { main, bubble } => {
                    if self.on_bubble(x) { bubble } else { Some(main) }
                }
            };
            if let Some(a) = kind.and_then(|k| self.views.get(k)) {
                a.open();
            }
        }
        self.refresh()
    }

    fn timer(&mut self, id: usize) -> Result<()> {
        if id == Timer::Trim as usize {
            self.stop(Timer::Trim);
            self.ui.gpu.trim();
        } else if id == Timer::Hold as usize {
            self.stop(Timer::Hold);
            self.spent = true;
            let bubble = self.cursor().is_some_and(|x| self.on_bubble(x));
            self.state.expand(bubble);
            self.pressed = false;
            self.refresh()?;
        } else if id == Timer::Alert as usize {
            self.stop(Timer::Alert);
            if self.hover {
                // Being read: look again shortly.
                self.start(Timer::Alert, Duration::from_secs(1));
            } else {
                self.state.alert_over();
                self.refresh()?;
            }
        }
        Ok(())
    }

    #[allow(dead_code)]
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

    fn collapse(&mut self) -> Result<()> {
        self.state.collapse();
        self.refresh()
    }

    fn wheel(&mut self, delta: f32, sideways: bool) -> Result<()> {
        match (sideways, delta > 0.0) {
            (true, right) => self.state.swipe(right),
            (false, true) => self.state.collapse(),
            (false, false) => self.state.expand(false),
        }
        self.refresh()
    }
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

/// Runs outside any `with`, because the menu pumps messages itself.
fn menu(window: HWND) -> Result<()> {
    let Some(config) = with(|a| a.config.clone()) else { return Ok(()) };
    let picked = unsafe {
        let menu = CreatePopupMenu()?;
        let add = |id: usize, text: PCWSTR, on: bool| {
            AppendMenuW(menu, if on { MF_CHECKED } else { MF_STRING }, id, text)
        };
        add(MENU_IDLE, w!("Hide when nothing is active"), config.hide_when_idle)?;
        add(MENU_LYRICS, w!("Synced lyrics"), config.lyrics)?;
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
        MENU_START => autostart::set(!autostart::enabled()),
        MENU_QUIT => unsafe { PostQuitMessage(0) },
        MENU_IDLE | MENU_LYRICS => {
            with(|a| {
                if picked == MENU_IDLE {
                    a.config.hide_when_idle ^= true;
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
        WM_MOUSELEAVE => with(|a| { a.hover = false; a.refresh() }),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let delta = (w.0 >> 16) as i16 as f32;
            with(|a| a.wheel(delta, m == WM_MOUSEHWHEEL))
        }
        WM_RBUTTONUP => Some(menu(h)),
        WM_TIMER => with(|a| a.timer(w.0)),
        WM_INPUT if window::is_click(l) => {
            with(|a| if a.cursor().is_none() { a.collapse() } else { Ok(()) });
            // The system still needs to free the input data.
            return unsafe { DefWindowProcW(h, m, w, l) };
        }
        window::WM_SHELL if w.0 as u32 == ABN_FULLSCREENAPP => with(|a| {
            a.fullscreen = l.0 != 0;
            a.windows.show(!a.fullscreen);
            Ok(())
        }),
        WM_DISPLAYCHANGE => with(|a| { a.windows.place()?; a.refresh() }),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE | WM_ENDSESSION => { unsafe { PostQuitMessage(0) }; None }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    };
    if let Some(Err(_e)) = done {
        #[cfg(debug_assertions)]
        eprintln!("{_e:?}");
    }
    LRESULT(0)
}
