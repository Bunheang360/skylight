//! The settings window. The app decides what is on each page; this draws it
//! and says what was changed. Changes show on the island at once.

use crate::render::icons::{self, Icon};
use crate::render::text::{style, Align};
use crate::theme::{from_hsv, Back, Theme, LIGHT, PRESETS};
use crate::ui::{Canvas, Layer, Ui};
use crate::views::menu::{End, Page, Pick, Row, Slide, Which};
use crate::views::parts::{icon, tinted};
use std::ops::Range;
use windows::core::{w, Interface, Result, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

const SIZE: (f32, f32) = (820.0, 600.0);
const SIDE: f32 = 196.0;
const TAB: f32 = 38.0;
const TABS_Y: f32 = 62.0;
const PAD: f32 = 26.0;
/// Where the page starts, and how wide it is.
const X: f32 = SIDE + PAD;
const W: f32 = SIZE.0 - SIDE - PAD * 2.0;
const HEAD_Y: f32 = 66.0;
const INSET: f32 = 16.0;
const SLIDER: f32 = 200.0;
const TILES: usize = 5;
const TILE: (f32, f32) = ((W - 2.0 * INSET - 12.0 * 4.0) / 5.0, 92.0);
const GREEN: (f32, f32, f32) = (0.19, 0.82, 0.35);
const BLUE: (f32, f32, f32) = (0.04, 0.52, 1.0);
const RED: (f32, f32, f32) = (1.0, 0.27, 0.23);

/// The colour of the logo.
const SKY: Rgb = (0.25, 0.64, 1.0);

type Rgb = (f32, f32, f32);
type Tab = (Page, &'static str, &'static Icon, Rgb);

const TABS: [Tab; 9] = [
    (Page::Look, "Appearance", &icons::DROP, (0.35, 0.34, 0.84)),
    (Page::Island, "Island", &icons::ISLAND, (0.3, 0.3, 0.33)),
    (Page::Notices, "Alerts", &icons::BELL, (1.0, 0.27, 0.23)),
    (Page::Music, "Music", &icons::NOTE, (0.98, 0.18, 0.38)),
    (Page::Ai, "AI tools", &icons::PROMPT, (0.85, 0.47, 0.2)),
    (Page::Talk, "Calls", &icons::MIC, (0.19, 0.72, 0.35)),
    (Page::Focus, "Focus timer", &icons::TIMER, (1.0, 0.58, 0.0)),
    (Page::Keys, "Shortcuts", &icons::KEYBOARD, (0.2, 0.55, 0.95)),
    (Page::General, "General", &icons::MIXER, (0.45, 0.45, 0.5)),
];

pub enum Item {
    /// Starts a new group, with a small title above it.
    Head(&'static str),
    Row(Row),
    Slide { label: &'static str, unit: &'static str, range: (u32, u32), at: u32, what: Slide },
    Choice { label: &'static str, note: String, options: Vec<&'static str>, at: Option<usize>, what: Which },
    /// All themes, and the one now in use.
    Themes(Option<usize>),
    /// A shortcut, by its place in the settings.
    Key { label: &'static str, value: String, which: usize },
}

impl Item {
    fn height(&self) -> f32 {
        match self {
            Self::Head(title) if title.is_empty() => 16.0,
            Self::Head(_) => 40.0,
            Self::Row(r) if !r.note.is_empty() => 56.0,
            Self::Choice { note, .. } if !note.is_empty() => 58.0,
            Self::Themes(_) => INSET * 2.0 + (TILE.1 + 10.0) * PRESETS.len().div_ceil(TILES) as f32 - 10.0,
            _ => 46.0,
        }
    }
}

/// Widths of the parts of a choice, from the text in them.
fn parts(options: &[&str]) -> Vec<f32> {
    options.iter().map(|o| o.chars().count() as f32 * 7.1 + 22.0).collect()
}

pub struct Settings {
    pub window: HWND,
    pub page: Page,
    title: &'static str,
    items: Vec<Item>,
    theme: Theme,
    scroll: f32,
    at: Option<(f32, f32)>,
    /// Slider being held, by item.
    held: Option<usize>,
    /// Shortcut waiting for its keys.
    listening: Option<usize>,
    trouble: Option<&'static str>,
    layer: Layer,
    _target: DesktopWindowTarget,
}

impl Settings {
    pub fn open(ui: &Ui, proc: WNDPROC) -> Result<Self> {
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: proc,
                hInstance: instance,
                lpszClassName: w!("SkylightSettings"),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hIcon: LoadIconW(Some(instance), windows::core::PCWSTR(1 as _)).unwrap_or_default(),
                ..Default::default()
            });
            let kind = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            let px = |v: f32| (v * ui.scale).round() as i32;
            let mut r = RECT { left: 0, top: 0, right: px(SIZE.0), bottom: px(SIZE.1) };
            AdjustWindowRectEx(&mut r, kind, false, WS_EX_NOREDIRECTIONBITMAP)?;
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let window = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP, w!("SkylightSettings"), w!("Skylight settings"), kind,
                // Lower than the middle, so the island stays in view.
                (sw - w) / 2, ((sh - h) * 2 / 3).max(0), w, h, None, None, Some(instance), None,
            )?;
            let dark = BOOL(1);
            let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&dark as *const BOOL).cast(), 4);
            let bar = COLORREF(0x1c1a1a);
            let _ = DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR, (&bar as *const COLORREF).cast(), 4);
            let target = ui.c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(window, false)?;
            let layer = ui.layer(SIZE, |_| Ok(()))?;
            layer.look(ui, 1.0, 0.0, 1.0, 1)?;
            target.SetRoot(&layer.visual)?;
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
            Ok(Self {
                window, page: Page::Look, title: "", items: vec![], theme: Theme::default(), scroll: 0.0,
                at: None, held: None, listening: None, trouble: None, layer, _target: target,
            })
        }
    }

    pub fn front(&self) {
        unsafe {
            let _ = ShowWindow(self.window, SW_RESTORE);
            let _ = SetForegroundWindow(self.window);
        }
    }

    pub fn fill(&mut self, ui: &Ui, page: Page, items: Vec<Item>, theme: &Theme) -> Result<()> {
        if page != self.page {
            self.scroll = 0.0;
            self.held = None;
            self.listening = None;
        }
        self.page = page;
        self.title = TABS.iter().find(|t| t.0 == page).map_or("", |t| t.1);
        self.items = items;
        self.theme = theme.clone();
        self.scroll = self.scroll.min(self.longest());
        self.draw(ui)
    }

    /// True while the next keys become a shortcut.
    pub fn listens(&self) -> bool {
        self.listening.is_some()
    }

    fn longest(&self) -> f32 {
        let all: f32 = self.items.iter().map(Item::height).sum();
        (HEAD_Y + all + PAD - SIZE.1).max(0.0)
    }

    /// Items with the space each takes from top to bottom.
    fn placed(&self) -> impl Iterator<Item = (usize, &Item, Range<f32>)> {
        let mut y = HEAD_Y - self.scroll;
        self.items.iter().enumerate().map(move |(i, item)| {
            let from = y;
            y += item.height();
            (i, item, from..y)
        })
    }

    pub fn wheel(&mut self, ui: &Ui, delta: f32) -> Result<()> {
        let to = (self.scroll - delta * 0.6).clamp(0.0, self.longest());
        if to == self.scroll || self.held.is_some() {
            return Ok(());
        }
        self.scroll = to;
        self.draw(ui)
    }

    pub fn left(&mut self, ui: &Ui) -> Result<()> {
        if self.at.take().is_some() { self.draw(ui) } else { Ok(()) }
    }

    pub fn moved(&mut self, ui: &Ui, x: f32, y: f32) -> Result<Option<Pick>> {
        self.at = Some((x, y));
        if let Some(i) = self.held {
            return Ok(self.slide(i, x, false));
        }
        self.draw(ui)?;
        Ok(None)
    }

    pub fn up(&mut self, x: f32) -> Option<Pick> {
        let i = self.held.take()?;
        self.slide(i, x, true)
    }

    fn slide(&mut self, i: usize, x: f32, done: bool) -> Option<Pick> {
        let Some(Item::Slide { range, at, what, .. }) = self.items.get_mut(i) else { return None };
        let part = ((x - (X + W - INSET - SLIDER)) / SLIDER).clamp(0.0, 1.0);
        *at = range.0 + ((range.1 - range.0) as f32 * part).round() as u32;
        Some(Pick::Slide(*what, *at, done))
    }

    pub fn down(&mut self, x: f32, y: f32) -> Option<Pick> {
        self.at = Some((x, y));
        self.trouble = None;
        if self.listening.take().is_some() {
            return Some(Pick::Quiet);
        }
        if x < SIDE {
            let i = ((y - TABS_Y) / TAB).floor();
            return TABS.get(i as usize).filter(|_| i >= 0.0).map(|t| Pick::Page(t.0));
        }
        if y < HEAD_Y - 12.0 || !(X..X + W).contains(&x) {
            return None;
        }
        let (i, from) = self.placed().find(|(_, _, r)| r.contains(&y)).map(|(i, _, r)| (i, r.start))?;
        match &self.items[i] {
            Item::Row(row) => row.pick.clone(),
            Item::Slide { .. } if x >= X + W - INSET - SLIDER - 12.0 => {
                self.held = Some(i);
                self.slide(i, x, false)
            }
            Item::Choice { options, what, .. } => {
                let widths = parts(options);
                let mut left = X + W - INSET - widths.iter().sum::<f32>();
                for (n, w) in widths.iter().enumerate() {
                    if (left..left + w).contains(&x) {
                        return Some(Pick::Choose(*what, n));
                    }
                    left += w;
                }
                None
            }
            Item::Themes(_) => {
                let column = ((x - X - INSET) / (TILE.0 + 12.0)).floor();
                let row = ((y - from - INSET) / (TILE.1 + 10.0)).floor();
                let n = row * TILES as f32 + column;
                (column >= 0.0 && column < TILES as f32 && row >= 0.0 && (n as usize) < PRESETS.len()).then_some(Pick::Theme(n as usize))
            }
            Item::Key { which, .. } => {
                self.listening = Some(*which);
                Some(Pick::Listen)
            }
            _ => None,
        }
    }

    /// A key was pressed. Records it if a shortcut waits for one.
    pub fn key(&mut self, key: u32) -> Option<Pick> {
        let which = self.listening?;
        let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let vk = VIRTUAL_KEY(key as u16);
        if vk == VK_ESCAPE {
            self.listening = None;
            return Some(Pick::Quiet);
        }
        if vk == VK_BACK || vk == VK_DELETE {
            self.listening = None;
            return Some(Pick::Key(which, String::new()));
        }
        let name = match key {
            0x30..=0x39 | 0x41..=0x5a => (key as u8 as char).to_string(),
            0x70..=0x87 => format!("F{}", key - 0x6f),
            0x20 => "Space".into(),
            // Only a modifier so far.
            _ => return None,
        };
        let mods = [(VK_CONTROL, "Ctrl"), (VK_MENU, "Alt"), (VK_SHIFT, "Shift"), (VK_LWIN, "Win")];
        let mut all: Vec<&str> = mods.iter().filter(|m| held(m.0)).map(|m| m.1).collect();
        if !all.iter().any(|m| *m != "Shift") {
            self.trouble = Some("Hold Ctrl, Alt or Win as well");
            return Some(Pick::Listen);
        }
        all.push(&name);
        self.listening = None;
        Some(Pick::Key(which, all.join("+")))
    }

    fn draw(&self, ui: &Ui) -> Result<()> {
        self.layer.redraw(ui, |c| {
            unsafe { c.dc.Clear(Some(&D2D1_COLOR_F { r: 0.115, g: 0.115, b: 0.125, a: 1.0 })) };
            self.draw_items(ui, c)?;
            // Covers what scrolled under the title.
            c.card((SIDE, 0.0, SIZE.0 - SIDE, HEAD_Y - 14.0), 0.0, &c.color((0.115, 0.115, 0.125), 1.0)?);
            c.text.draw(c.dc, self.title, style(22.0, 700.0, Align::Left), (X, 18.0, W, 30.0), &c.white(1.0)?)?;
            self.draw_tabs(c)
        })
    }

    fn draw_tabs(&self, c: &Canvas) -> Result<()> {
        c.card((0.0, 0.0, SIDE, SIZE.1), 0.0, &c.color((0.085, 0.085, 0.095), 1.0)?);
        c.card((18.0, 20.0, 25.0, 25.0), 6.5, &c.color(SKY, 1.0)?);
        icon(c, &icons::LOGO, (30.5, 32.5), 18.0, 1.0)?;
        c.text.draw(c.dc, "Skylight", style(16.0, 680.0, Align::Left), (52.0, 19.0, SIDE - 62.0, 27.0), &c.white(0.95)?)?;
        for (i, (page, name, glyph, tint)) in TABS.iter().enumerate() {
            let y = TABS_Y + i as f32 * TAB;
            let over = self.at.is_some_and(|(x, at)| x < SIDE && (y..y + TAB).contains(&at));
            if *page == self.page || over {
                c.card((10.0, y + 2.0, SIDE - 20.0, TAB - 4.0), 9.0, &c.white(if *page == self.page { 0.14 } else { 0.06 })?);
            }
            c.card((19.0, y + 8.0, 22.0, 22.0), 6.0, &c.color(*tint, 1.0)?);
            icon(c, glyph, (30.0, y + TAB / 2.0), 15.0, 1.0)?;
            c.text.draw(c.dc, name, style(14.0, 560.0, Align::Left), (51.0, y, SIDE - 66.0, TAB), &c.white(0.95)?)?;
        }
        Ok(())
    }

    fn draw_items(&self, ui: &Ui, c: &Canvas) -> Result<()> {
        // A card behind each group first.
        let mut group: Option<Range<f32>> = None;
        let mut groups = vec![];
        for (_, item, r) in self.placed() {
            match item {
                Item::Head(_) => groups.extend(group.take()),
                _ => group = Some(group.map_or(r.start, |g| g.start)..r.end),
            }
        }
        groups.extend(group);
        for g in groups {
            c.card((X, g.start, W, g.end - g.start), 12.0, &c.white(0.055)?);
        }
        let mut first = true;
        for (i, item, r) in self.placed() {
            let (y, h) = (r.start, r.end - r.start);
            if matches!(item, Item::Head(_)) {
                first = true;
            } else {
                if !first {
                    c.card((X + INSET, y - 0.5, W - INSET, 1.0), 0.0, &c.white(0.07)?);
                }
                first = false;
            }
            if r.end > 0.0 && y < SIZE.1 {
                self.draw_item(ui, c, i, item, y, h)?;
            }
        }
        Ok(())
    }

    fn label(&self, c: &Canvas, text: &str, note: &str, y: f32, h: f32, w: f32, ink: Rgb, alpha: f32) -> Result<()> {
        let top = if note.is_empty() { y } else { y + h / 2.0 - 20.0 };
        let high = if note.is_empty() { h } else { 22.0 };
        c.text.draw(c.dc, text, style(14.5, 520.0, Align::Left), (X + INSET, top, w, high), &c.color(ink, alpha)?)?;
        if note.is_empty() {
            return Ok(());
        }
        c.text.draw(c.dc, note, style(12.0, 460.0, Align::Left), (X + INSET, top + 21.0, w, 17.0), &c.white(0.5)?)
    }

    fn draw_item(&self, ui: &Ui, c: &Canvas, i: usize, item: &Item, y: f32, h: f32) -> Result<()> {
        let white = (1.0, 1.0, 1.0);
        let right = X + W - INSET;
        let middle = y + h / 2.0;
        let over = self.held.is_none()
            && self.at.is_some_and(|(px, py)| py > HEAD_Y - 14.0 && (X..X + W).contains(&px) && (y..y + h).contains(&py));
        match item {
            Item::Head(title) => {
                let area = (X + INSET, y + h - 26.0, W, 20.0);
                c.text.draw(c.dc, title, style(12.5, 600.0, Align::Left), area, &c.white(0.5)?)
            }
            Item::Row(row) => {
                if over && row.pick.is_some() && !matches!(row.end, End::Switch(_)) {
                    c.card((X + 5.0, y + 3.0, W - 10.0, h - 6.0), 9.0, &c.white(0.06)?);
                }
                let ink = if row.pick == Some(Pick::Quit) { RED } else { white };
                let room = W - INSET * 2.0 - if row.end == End::Nothing { 0.0 } else { 90.0 };
                self.label(c, &row.label, &row.note, y, h, room, ink, if row.pick.is_some() { 1.0 } else { 0.5 })?;
                match row.end {
                    End::Switch(on) => {
                        let (sw, sh) = (42.0, 25.0);
                        let x = right - sw;
                        c.pill((x, middle - sh / 2.0, sw, sh), &if on { c.color(GREEN, 1.0)? } else { c.white(0.2)? });
                        c.disc((if on { x + sw - sh / 2.0 } else { x + sh / 2.0 }, middle), sh / 2.0 - 2.0, &c.white(1.0)?);
                        Ok(())
                    }
                    End::More => icon(c, &icons::MORE, (right - 5.0, middle), 17.0, 0.45),
                    End::Word(word) => {
                        c.text.draw(c.dc, word, style(14.0, 560.0, Align::Right), (right - 90.0, y, 90.0, h), &c.white(0.5)?)
                    }
                    End::Nothing => Ok(()),
                }
            }
            Item::Slide { label, unit, range, at, what } => {
                self.label(c, label, "", y, h, 190.0, white, 1.0)?;
                let x = right - SLIDER;
                let value = format!("{at}{unit}");
                c.text.draw(c.dc, &value, style(13.5, 540.0, Align::Right), (x - 92.0, y, 78.0, h), &c.white(0.55)?)?;
                let part = (at - range.0) as f32 / (range.1 - range.0).max(1) as f32;
                let knob = x + SLIDER * part;
                match what {
                    // Colours show what they lead to.
                    Slide::Hue | Slide::Rich | Slide::Light => {
                        let (hue, rich, _) = crate::theme::to_hsv(self.theme.tint);
                        const STEPS: usize = 40;
                        for n in 0..STEPS {
                            let p = (n as f32 + 0.5) / STEPS as f32;
                            let shown = match what {
                                Slide::Hue => from_hsv(p, 0.75, 0.85),
                                Slide::Rich => from_hsv(hue, p, 0.7),
                                _ => from_hsv(hue, rich, (p * LIGHT * 1.6).min(1.0)),
                            };
                            let [r, g, b] = shown.map(|v| v as f32 / 255.0);
                            let w = SLIDER / STEPS as f32;
                            c.card((x + n as f32 * w, middle - 4.0, w + 0.6, 8.0), 0.0, &c.color((r, g, b), 1.0)?);
                        }
                    }
                    _ => {
                        c.pill((x, middle - 2.5, SLIDER, 5.0), &c.white(0.18)?);
                        c.pill((x, middle - 2.5, (SLIDER * part).max(5.0), 5.0), &c.color(BLUE, 1.0)?);
                    }
                }
                let size = if self.held == Some(i) { 11.0 } else { 9.0 };
                c.disc((knob, middle + 0.8), size + 0.8, &c.color((0.0, 0.0, 0.0), 0.3)?);
                c.disc((knob, middle), size, &c.white(1.0)?);
                Ok(())
            }
            Item::Choice { label, note, options, at, .. } => {
                let widths = parts(options);
                let all: f32 = widths.iter().sum();
                self.label(c, label, note, y, h, W - INSET * 3.0 - all, white, 1.0)?;
                let mut x = right - all;
                c.card((x, middle - 15.0, all, 30.0), 9.0, &c.white(0.1)?);
                for (n, (w, text)) in widths.iter().zip(options).enumerate() {
                    let on = *at == Some(n);
                    if on {
                        c.card((x + 2.0, middle - 13.0, w - 4.0, 26.0), 7.5, &c.white(0.24)?);
                    }
                    let ink = c.white(if on { 1.0 } else { 0.65 })?;
                    c.text.draw(c.dc, text, style(13.0, 560.0, Align::Center), (x, middle - 15.0, *w, 30.0), &ink)?;
                    x += w;
                }
                Ok(())
            }
            Item::Themes(now) => self.draw_themes(ui, c, *now, y),
            Item::Key { label, value, which } => {
                let waits = self.listening == Some(*which);
                self.label(c, label, "", y, h, 260.0, white, 1.0)?;
                let text = match (waits, value.as_str()) {
                    (true, _) => self.trouble.unwrap_or("Press the keys\u{2026}"),
                    (_, "") => "None",
                    (_, v) => v,
                };
                let w = c.text.width(text, style(13.5, 580.0, Align::Center))? + 26.0;
                let area = (right - w, middle - 14.0, w, 28.0);
                c.card(area, 8.0, &if waits { c.color(BLUE, 0.9)? } else { c.white(if over { 0.18 } else { 0.12 })? });
                c.text.draw(c.dc, text, style(13.5, 580.0, Align::Center), area, &c.white(1.0)?)
            }
        }
    }

    fn draw_themes(&self, _: &Ui, c: &Canvas, now: Option<usize>, y: f32) -> Result<()> {
        // Something colourful, so glass can be told from colour.
        const WALL: [Rgb; 5] = [(0.98, 0.45, 0.35), (0.96, 0.7, 0.3), (0.35, 0.75, 0.6), (0.3, 0.55, 0.95), (0.6, 0.4, 0.9)];
        for (n, (name, back, tint, cover, ..)) in PRESETS.iter().enumerate() {
            let x = X + INSET + (n % TILES) as f32 * (TILE.0 + 12.0);
            let top = y + INSET + (n / TILES) as f32 * (TILE.1 + 10.0);
            let area = (x, top, TILE.0, TILE.1 - 24.0);
            let rect = D2D_RECT_F { left: x + 1.0, top: top + 1.0, right: x + TILE.0 - 1.0, bottom: top + area.3 - 1.0 };
            unsafe { c.dc.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
            for (i, wall) in WALL.iter().enumerate() {
                let w = TILE.0 / 3.2;
                c.disc((x + i as f32 * TILE.0 / 4.0, top + if i % 2 == 0 { 14.0 } else { 46.0 }), w, &c.color(*wall, 0.75)?);
            }
            unsafe { c.dc.PopAxisAlignedClip() };
            let body = (x + 13.0, top + 20.0, TILE.0 - 26.0, 27.0);
            let [r, g, b] = tint.map(|v| v as f32 / 255.0);
            let alpha = if *back == Back::Solid { 1.0 } else { (*cover as f32 / 100.0 + 0.12).min(1.0) };
            c.pill(body, &c.color((r, g, b), alpha)?);
            if *back != Back::Solid {
                c.frame((body.0 + 0.5, body.1 + 0.5, body.2 - 1.0, body.3 - 1.0), body.3 / 2.0, 1.0, &c.white(0.5)?);
            }
            if *back == Back::Picture {
                tinted(c, &icons::PHOTO, (x + TILE.0 / 2.0, top + 33.5), 18.0, (1.0, 1.0, 1.0), 1.0)?;
            }
            let on = now == Some(n);
            let edge = if on { c.color(BLUE, 1.0)? } else { c.white(0.12)? };
            c.frame(area, 10.0, if on { 2.4 } else { 1.0 }, &edge);
            let label = (x, top + TILE.1 - 21.0, TILE.0, 18.0);
            c.text.draw(c.dc, name, style(12.5, if on { 640.0 } else { 520.0 }, Align::Center), label, &c.white(if on { 1.0 } else { 0.7 })?)?;
        }
        Ok(())
    }
}

impl Drop for Settings {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_one_tab() {
        for (i, tab) in TABS.iter().enumerate() {
            assert!(TABS[i + 1..].iter().all(|t| t.0 != tab.0));
        }
        assert!(TABS_Y + TABS.len() as f32 * TAB < SIZE.1);
    }
}
