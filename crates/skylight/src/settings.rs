//! The settings window. The app decides what is on each page; this draws it
//! and says what was changed. Changes show on the island at once.

use crate::custom::{CustomStore, CustomTheme, CustomTile};
use crate::guide::{Button, Shown, Step};
use crate::i18n::{fill, tr};
use crate::pets::{Animal, COLUMNS, ROWS};
use crate::render::icons::{self, Icon};
use crate::render::text::{style, Align};
use crate::sources::picture;
use crate::sources::plugins::Listed;
use crate::theme::{from_hsv, rgb, to_hsv, Back, Corner, Kit, Theme, LIGHT, PRESETS};
use crate::angel;
use crate::ribbon;
use crate::theme;
use crate::tree;
use crate::ui::{Canvas, Layer, Ui};
use crate::views::call::AMBER;
use crate::views::guide::{Guide, SIZE as ART};
use crate::views::menu::{End, Page, Pick, Row, Slide, Which};
use crate::views::pet::dot;
use crate::views::parts::{self, icon, tinted};
use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::UI::Composition::ContainerVisual;

#[cfg_attr(windows, path = "windows/settings.rs")]
#[cfg_attr(target_os = "macos", path = "mac/settings.rs")]
#[cfg_attr(target_os = "linux", path = "linux/settings.rs")]
mod frame;
pub use frame::{Frame, Proc};

/// Keys as Windows numbers them.
pub const ESCAPE: u32 = 0x1b;
const ENTER: u32 = 0x0d;
const BACK: u32 = 0x08;
const DELETE: u32 = 0x2e;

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
/// The same for the pets.
const PETS: usize = 6;
const PET: (f32, f32) = ((W - 2.0 * INSET - 10.0 * 5.0) / 6.0, 80.0);
const GREEN: (f32, f32, f32) = (0.19, 0.82, 0.35);
const BLUE: (f32, f32, f32) = (0.04, 0.52, 1.0);
const RED: (f32, f32, f32) = (1.0, 0.27, 0.23);
/// Red-400 (#F87171) and Red-600 (#DC2626) for custom-theme deletion UI.
const RED_400: Rgb = (0.973, 0.443, 0.443);
const RED_600: Rgb = (0.863, 0.149, 0.149);
const MODAL: (f32, f32) = (380.0, 224.0);
const PREVIEW_H: f32 = 148.0;
const CUSTOM_ROW_H: f32 = 72.0;
const SHAPE_H: f32 = 76.0;

/// The colour of the logo.
const SKY: Rgb = (0.25, 0.64, 1.0);

type Rgb = (f32, f32, f32);
/// A box: x, y, width and height.
type Area = (f32, f32, f32, f32);

/// The guide, from its top: way back, warning, title, text, drawing, buttons.
const WARN: f32 = 42.0;
const TITLE_Y: f32 = 32.0;
const DRAWING_Y: f32 = 94.0;
const MAIN_H: f32 = 42.0;
const GUIDE: f32 = 500.0;
const LINK: f32 = 68.0;
/// The logo of a plugin, and the switch beside it.
const BADGE: f32 = 38.0;
const SWITCH: (f32, f32) = (42.0, 25.0);
/// A click this soon after the page turned by itself was meant for the page
/// before. Coming back to the window turns it, often with that same click.
const SETTLE: Duration = Duration::from_millis(350);
type Tab = (Page, &'static str, &'static Icon, Rgb);

const TABS: [Tab; 13] = [
    (Page::Look, "Appearance", &icons::DROP, (0.35, 0.34, 0.84)),
    (Page::Island, "Island", &icons::ISLAND, (0.3, 0.3, 0.33)),
    (Page::Bar, "Bar", &icons::STAR, (0.93, 0.42, 0.62)),
    (Page::Pet, "Pet", &icons::PAW, (0.72, 0.48, 0.3)),
    (Page::Notices, "Alerts", &icons::BELL, (1.0, 0.27, 0.23)),
    (Page::Music, "Music", &icons::NOTE, (0.98, 0.18, 0.38)),
    (Page::Ai, "AI tools", &icons::PROMPT, (0.85, 0.47, 0.2)),
    (Page::Talk, "Calls", &icons::MIC, (0.19, 0.72, 0.35)),
    (Page::Focus, "Focus timer", &icons::TIMER, (1.0, 0.58, 0.0)),
    (Page::Todo, "To-do", &icons::CHECK, (0.0, 0.6, 0.65)),
    (Page::Plugins, "Plugins", &icons::BOLT, (0.55, 0.36, 0.9)),
    (Page::Keys, "Shortcuts", &icons::KEYBOARD, (0.2, 0.55, 0.95)),
    (Page::General, "General", &icons::MIXER, (0.45, 0.45, 0.5)),
];

pub enum Item {
    /// Starts a new group, with a small title above it.
    Head(&'static str),
    Row(Row),
    Slide { label: &'static str, unit: &'static str, range: (u32, u32), at: u32, what: Slide },
    Choice { label: &'static str, note: String, options: Vec<&'static str>, at: Option<usize>, what: Which },
    /// Built-in themes, followed by user-created custom themes, followed by the
    /// special `Custom` tile (always last).
    Themes {
        active_preset: Option<usize>,
        active_custom: Option<String>,
        custom: Vec<CustomTile>,
    },
    /// The shapes, drawn, to click on one.
    Shapes { options: Vec<(Corner, Pick)>, at: Corner },
    /// Top navigation bar for Custom Theme Studio library and editor.
    StudioBar {
        back: Page,
        action: Option<(&'static str, Pick)>,
    },
    /// One custom theme entry inside the Studio library.
    CustomRow {
        theme: CustomTheme,
        active: bool,
    },
    /// Live preview card inside the Custom Theme Studio editor.
    Preview(CustomTheme),
    /// Inline rename input (None = editor draft, Some(id) = library theme).
    RenameField {
        target: Option<String>,
        name: String,
    },
    /// All pets, and the one on the bar.
    Pets(Option<Animal>),
    /// A shortcut, by its place in the settings.
    Key { label: &'static str, value: String, which: usize },
    /// Something to connect: its name, how that is going, and the button.
    Link { label: String, note: String, good: Option<bool>, button: Button },
    /// A plugin: what it says about itself, its command, and its switch.
    Plugin(Box<Listed>),
    /// One step of the guide. It has the page to itself.
    Guide(Box<Shown>),
}

impl Item {
    fn height(&self) -> f32 {
        match self {
            Self::Head(title) if title.is_empty() => 16.0,
            Self::Head(_) => 40.0,
            Self::Row(r) if !r.note.is_empty() => 56.0,
            Self::Choice { note, .. } if !note.is_empty() => 58.0,
            Self::Link { .. } => LINK,
            Self::Plugin(p) => if p.about.text.is_empty() { 66.0 } else { 85.0 },
            Self::Guide(_) => GUIDE,
            Self::Themes { custom, .. } => {
                let total = PRESETS.len() + custom.len() + 1;
                INSET * 2.0 + (TILE.1 + 10.0) * total.div_ceil(TILES) as f32 - 10.0
            }
            Self::StudioBar { .. } => 44.0,
            Self::Shapes { .. } => SHAPE_H,
            Self::CustomRow { .. } => CUSTOM_ROW_H,
            Self::Preview(_) => PREVIEW_H,
            Self::RenameField { .. } => 54.0,
            Self::Pets(_) => INSET * 2.0 + (PET.1 + 10.0) * (Animal::ALL.len() + 1).div_ceil(PETS) as f32 + 12.0,
            _ => 46.0,
        }
    }
}

/// Top-left area of tile `index` inside `Item::Themes` starting at `y`.
fn theme_tile_area(y: f32, index: usize) -> Area {
    let x = X + INSET + (index % TILES) as f32 * (TILE.0 + 12.0);
    let top = y + INSET + (index / TILES) as f32 * (TILE.1 + 10.0);
    (x, top, TILE.0, TILE.1 - 24.0)
}

/// Hitbox for the top-right delete icon on a user-created custom theme tile.
fn delete_icon_area(tile: Area) -> Area {
    let s = 22.0;
    (tile.0 + tile.2 - s - 3.0, tile.1 + 3.0, s, s)
}

/// Centered delete confirmation modal card and its Cancel / Delete buttons.
fn modal_layout() -> (Area, Area, Area) {
    let card = ((SIZE.0 - MODAL.0) / 2.0, (SIZE.1 - MODAL.1) / 2.0, MODAL.0, MODAL.1);
    let btn_w = 112.0;
    let btn_h = 36.0;
    let gap = 14.0;
    let row_x = card.0 + (card.2 - (btn_w * 2.0 + gap)) / 2.0;
    let row_y = card.1 + card.3 - 52.0;
    let cancel = (row_x, row_y, btn_w, btn_h);
    let delete = (row_x + btn_w + gap, row_y, btn_w, btn_h);
    (card, cancel, delete)
}

/// Width of a button, from the text in it.
fn wide(text: &str) -> f32 {
    units(text) * 7.6 + 36.0
}

/// Character count where CJK and full-width glyphs count for almost two Latin ones.
pub fn units(text: &str) -> f32 {
    text.chars().map(|c| if fullwidth(c) { 1.85 } else { 1.0 }).sum()
}

fn fullwidth(c: char) -> bool {
    matches!(c as u32,
        0x2e80..=0x303f | 0x3040..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff
        | 0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x20000..=0x3ffff)
}

fn inside((x, y, w, h): Area, (px, py): (f32, f32)) -> bool {
    (x..x + w).contains(&px) && (y..y + h).contains(&py)
}

/// Where the main button of a guide is, with the quiet one under it.
fn under(s: &Shown, y: f32) -> (Area, Area) {
    let top = y + drawing(s) + ART.1 + 14.0;
    let centred = |w: f32, y, h| (X + (W - w) / 2.0, y, w, h);
    (centred(wide(&s.main.text).max(250.0), top, MAIN_H), centred(s.other.as_ref().map_or(0.0, |b| wide(&b.text)), top + MAIN_H + 5.0, 28.0))
}

fn drawing(s: &Shown) -> f32 {
    DRAWING_Y + if s.warn.is_some() { WARN } else { 0.0 }
}

/// Action buttons inside a `CustomRow` item starting at `y`.
fn custom_row_buttons(theme: &CustomTheme, active: bool, y: f32) -> Vec<(Area, Pick, &'static str, bool)> {
    let h = 28.0;
    let by = y + (CUSTOM_ROW_H - h) / 2.0;
    let mut right = X + W - INSET;
    let mut out = vec![];
    // Trash delete icon button (red).
    let del = (right - 30.0, by, 30.0, h);
    out.push((del, Pick::AskDeleteCustom(theme.id.clone(), theme.name.clone()), "", true));
    right -= 38.0;
    for (label, pick) in [
        ("Copy", Pick::DuplicateCustom(theme.id.clone())),
        ("Rename", Pick::RenameCustom(theme.id.clone())),
        ("Edit", Pick::EditCustom(theme.id.clone())),
    ] {
        let w = units(tr(label)) * 7.2 + 20.0;
        let area = (right - w, by, w, h);
        out.push((area, pick, label, false));
        right -= w + 6.0;
    }
    if !active {
        let label = "Apply";
        let w = units(tr(label)) * 7.2 + 22.0;
        let area = (right - w, by, w, h);
        out.push((area, Pick::CustomTheme(theme.id.clone()), label, false));
    }
    out
}

/// The buttons of an item that starts at `y`, and what each one does.
fn buttons(item: &Item, y: f32) -> Vec<(Area, Pick)> {
    match item {
        Item::Link { button, .. } => {
            let w = wide(&button.text);
            vec![((X + W - INSET - w, y + LINK / 2.0 - 17.0, w, 34.0), button.pick.clone())]
        }
        Item::Plugin(p) => {
            // The command has the whole width below, so that all of it is seen.
            let right = X + W - INSET - if p.command.is_some() { SWITCH.0 + 10.0 } else { 0.0 };
            let site = p.about.website.clone().map(|w| ((right - 28.0, y + 10.0, 28.0, 28.0), Pick::PluginSite(w)));
            let turn = p.command.clone().map(|c| ((X, y, W, item.height()), Pick::Plugin(p.id.clone(), c)));
            site.into_iter().chain(turn).collect()
        }
        Item::Guide(s) => {
            let back = s.step.before().map_or(Pick::Unguide, Pick::Guide);
            let (main, other) = under(s, y);
            let mut all = vec![((X - 8.0, y - 6.0, 76.0, 30.0), back), (main, s.main.pick.clone())];
            all.extend(s.other.as_ref().map(|b| (other, b.pick.clone())));
            all
        }
        Item::Shapes { options, .. } => {
            let gap = 6.0;
            let n = options.len() as f32;
            let w = (W - INSET * 2.0 - gap * (n - 1.0)) / n;
            options.iter().enumerate()
                .map(|(i, o)| ((X + INSET + i as f32 * (w + gap), y + 6.0, w, SHAPE_H - 12.0), o.1.clone()))
                .collect()
        }
        Item::StudioBar { back, action } => {
            let mut all = vec![((X + 6.0, y + 7.0, 82.0, 30.0), Pick::Page(*back))];
            if let Some((label, pick)) = action {
                let w = wide(label);
                all.push(((X + W - INSET - w, y + 6.0, w, 32.0), pick.clone()));
            }
            all
        }
        Item::CustomRow { theme, active } => {
            custom_row_buttons(theme, *active, y)
                .into_iter()
                .map(|(a, p, _, _)| (a, p))
                .collect()
        }
        Item::RenameField { target, .. } => {
            let w = 84.0;
            let btn = (X + W - INSET - w, y + 12.0, w, 30.0);
            let pick = match target {
                Some(id) => Pick::RenameCustom(id.clone()),
                None => Pick::RenameDraft,
            };
            vec![(btn, pick)]
        }
        _ => vec![],
    }
}

/// Widths of the parts of a choice, from the text in them.
fn parts(options: &[&str]) -> Vec<f32> {
    options.iter().map(|o| units(o) * 7.1 + 22.0).collect()
}

pub struct Settings {
    pub frame: Frame,
    root: ContainerVisual,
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
    /// The moving drawing of a step, only while it is seen.
    art: Option<Guide>,
    /// The page turned without a click.
    turned: Option<Instant>,
    /// Pieces of the pictures that come with themes, and their size.
    samples: [Option<(Vec<u8>, u32)>; Kit::ALL.len()],
    /// What the other themes are shown on.
    sky: Option<(Vec<u8>, u32)>,
    /// Cached square thumbnails for custom theme images, keyed by theme ID.
    custom_thumbs: HashMap<String, (Option<String>, crate::theme::Spot, (Vec<u8>, u32))>,
    /// Centered delete confirmation modal: (theme_id, theme_name).
    pub delete_modal: Option<(String, String)>,
    /// Active inline rename input: (target_id or None for draft, edited text).
    pub rename_edit: Option<(Option<String>, String)>,
    /// Whether the entire inline rename text is selected (auto Ctrl+A on focus).
    pub rename_all_selected: bool,
    /// The first half of a character that comes in two.
    half: Option<u16>,
    /// The draft's image, read once while its sliders move.
    draft_source: Option<(String, Vec<u8>, (u32, u32))>,
}

impl Settings {
    pub fn open(ui: &Ui, proc: Proc) -> Result<Self> {
        let layer = ui.layer(SIZE, |_| Ok(()))?;
        layer.look(ui, 1.0, 0.0, 1.0, 1)?;
        let root = ui.c.CreateContainerVisual()?;
        root.SetSize(ui.v2(SIZE))?;
        root.Children()?.InsertAtTop(&layer.visual)?;
        let frame = Frame::open(ui, proc, SIZE, &root)?;
        let tile = |piece| picture::cut(piece, (TILE.1 - 24.0) / TILE.0, 10.0 / TILE.0);
        Ok(Self {
            frame, root, page: Page::Look, title: "", items: vec![], theme: Theme::default(), scroll: 0.0,
            at: None, held: None, listening: None, trouble: None, layer, art: None, turned: None,
            samples: Kit::ALL.map(|kit| picture::sample(kit).map(tile)),
            sky: picture::sky().map(tile),
            custom_thumbs: HashMap::new(),
            delete_modal: None,
            rename_edit: None,
            rename_all_selected: false,
            half: None,
            draft_source: None,
        })
    }

    pub fn front(&self) {
        self.frame.front();
    }

    pub fn open_delete_modal(&mut self, ui: &Ui, id: String, name: String) -> Result<()> {
        self.rename_edit = None;
        self.rename_all_selected = false;
        self.delete_modal = Some((id, name));
        self.draw(ui)
    }

    pub fn start_rename(&mut self, ui: &Ui, target: Option<String>, current: String) -> Result<()> {
        self.delete_modal = None;
        self.rename_edit = Some((target, current));
        self.rename_all_selected = true;
        self.draw(ui)
    }

    pub fn sync_custom_thumbs(&mut self, store: &CustomStore, draft: Option<&CustomTheme>) {
        let tile = |piece| picture::cut(piece, (TILE.1 - 24.0) / TILE.0, 10.0 / TILE.0);
        let mut active_keys = std::collections::HashSet::new();
        for t in &store.themes {
            active_keys.insert(t.id.clone());
            let wants = t.image.clone();
            let needs_load = self
                .custom_thumbs
                .get(&t.id)
                .is_none_or(|(cached, spot, _)| *cached != wants || *spot != t.spot);
            if needs_load {
                self.custom_thumbs.remove(&t.id);
                if let Some(filename) = wants.as_deref() {
                    if let Some(path) = store.image_path(filename) {
                        if let Some(sample) = picture::custom_sample(&path, t.spot).map(tile) {
                            self.custom_thumbs.insert(t.id.clone(), (wants, t.spot, sample));
                        }
                    }
                }
            }
        }
        if let Some(d) = draft {
            let key = "__draft__".to_owned();
            active_keys.insert(key.clone());
            let wants = d.image.clone();
            let needs_load = self
                .custom_thumbs
                .get(&key)
                .is_none_or(|(cached, spot, _)| *cached != wants || *spot != d.spot);
            if needs_load {
                self.custom_thumbs.remove(&key);
                if let Some(filename) = wants.as_deref() {
                    if self.draft_source.as_ref().is_none_or(|s| s.0 != filename) {
                        self.draft_source = store
                            .image_path(filename)
                            .and_then(|path| picture::custom_source(&path))
                            .map(|(pixels, size)| (filename.to_owned(), pixels, size));
                    }
                    if let Some((_, pixels, size)) = &self.draft_source {
                        let sample = picture::custom_crop(pixels, *size, d.spot);
                        self.custom_thumbs.insert(key, (wants, d.spot, sample));
                    }
                }
            }
        }
        self.custom_thumbs.retain(|k, _| active_keys.contains(k));
        if draft.is_none() {
            self.draft_source = None;
        }
    }

    pub fn fill(&mut self, ui: &Ui, page: Page, items: Vec<Item>, theme: &Theme) -> Result<()> {
        if page != self.page {
            self.scroll = 0.0;
            self.held = None;
            self.listening = None;
            self.rename_edit = None;
            self.rename_all_selected = false;
        }
        self.page = page;
        self.title = match page {
            Page::Studio => tr("Custom Theme Studio"),
            Page::Editor => tr("Edit Custom Theme"),
            _ => TABS.iter().find(|t| t.0 == page).map_or("", |t| tr(t.1)),
        };
        self.items = items;
        self.theme = theme.clone();
        self.scroll = self.scroll.min(self.longest());
        self.illustrate(ui)?;
        self.draw(ui)
    }

    /// Puts the drawing that belongs to the page into it, or takes it away.
    fn illustrate(&mut self, ui: &Ui) -> Result<()> {
        theme::in_the_dark(|| self.sketch(ui))
    }

    fn sketch(&mut self, ui: &Ui) -> Result<()> {
        let step = self.items.iter().find_map(|i| if let Item::Guide(s) = i { Some(s.step) } else { None });
        let put = self.root.Children()?;
        if self.art.as_ref().map(|a| a.step) != step {
            if let Some(old) = self.art.take() {
                put.Remove(&old.root)?;
            }
            if let Some(step) = step {
                let art = Guide::new(ui, step)?;
                put.InsertAtTop(&art.root)?;
                self.art = Some(art);
            }
        }
        let Some(art) = &self.art else { return Ok(()) };
        let y = self.placed().find_map(|(_, i, r)| if let Item::Guide(s) = i { Some(r.start + drawing(s)) } else { None });
        art.root.SetOffset(ui.v3((X, y.unwrap_or(0.0))))
    }

    /// The page is about to turn by itself.
    pub fn turning(&mut self) {
        self.turned = Some(Instant::now());
    }

    /// The step of the guide on show.
    pub fn step(&self) -> Option<Step> {
        self.art.as_ref().map(|a| a.step)
    }

    /// True while the next keys go to a shortcut, the delete modal, or rename input.
    pub fn listens(&self) -> bool {
        self.listening.is_some() || self.delete_modal.is_some() || self.rename_edit.is_some()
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
        self.illustrate(ui)?;
        self.draw(ui)
    }

    pub fn left(&mut self, ui: &Ui) -> Result<()> {
        if self.at.take().is_some() { self.draw(ui) } else { Ok(()) }
    }

    pub fn moved(&mut self, ui: &Ui, x: f32, y: f32) -> Result<Option<Pick>> {
        let was = self.lit();
        self.at = Some((x, y));
        if let Some(i) = self.held {
            return Ok(self.slide(i, x, false));
        }
        // Drawing the whole window costs on a Mac, and most moves change
        // nothing.
        if !cfg!(target_os = "macos") || self.lit() != was {
            self.draw(ui)?;
        }
        Ok(None)
    }

    /// What the pointer lights up: a tab, a row, or a button in it.
    fn lit(&self) -> (Option<usize>, Option<usize>, Option<usize>) {
        let Some((x, y)) = self.at else { return (None, None, None) };
        let tab = (x < SIDE && y >= TABS_Y).then(|| ((y - TABS_Y) / TAB) as usize).filter(|i| *i < TABS.len());
        let over = self.held.is_none() && y > HEAD_Y - 14.0 && (X..X + W).contains(&x);
        let row = over.then(|| self.placed().find(|(_, _, r)| r.contains(&y)).map(|p| p.0)).flatten();
        let button = self.placed().find_map(|(_, i, r)| buttons(i, r.start).iter().position(|b| inside(b.0, (x, y))));
        (tab, row, button)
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
        if let Some((id, _)) = self.delete_modal.clone() {
            let (card, cancel, delete) = modal_layout();
            if inside(cancel, (x, y)) || !inside(card, (x, y)) {
                self.delete_modal = None;
                return Some(Pick::CancelDeleteCustom);
            }
            if inside(delete, (x, y)) {
                self.delete_modal = None;
                return Some(Pick::ConfirmDeleteCustom(id));
            }
            // Swallow clicks inside the modal so they never hit underlying tiles.
            return None;
        }
        if self.turned.take().is_some_and(|t| t.elapsed() < SETTLE) {
            return None;
        }
        if self.listening.take().is_some() {
            return Some(Pick::Quiet);
        }
        if let Some((target, name)) = self.rename_edit.take() {
            let save_hit = self.placed().find_map(|(_, item, r)| {
                if let Item::StudioBar { action: Some((_, Pick::SaveCustom)), .. } = item {
                    buttons(item, r.start)
                        .into_iter()
                        .find(|(area, pick)| *pick == Pick::SaveCustom && inside(*area, (x, y)))
                        .map(|_| Pick::SaveCustom)
                } else {
                    None
                }
            });
            self.rename_all_selected = false;
            if save_hit.is_some() {
                // Put it back temporarily so SaveCustom can validate and commit it.
                self.rename_edit = Some((target, name));
                return Some(Pick::SaveCustom);
            }
            return Some(Pick::SetCustomName(target, name));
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
            item @ (Item::Link { .. } | Item::Plugin(_) | Item::Guide(_) | Item::StudioBar { .. } | Item::CustomRow { .. } | Item::RenameField { .. } | Item::Shapes { .. }) => {
                buttons(item, from).into_iter().find(|b| inside(b.0, (x, y))).map(|b| b.1)
            }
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
            Item::Themes { custom, .. } => {
                let total = PRESETS.len() + custom.len() + 1;
                for n in 0..total {
                    let tile = theme_tile_area(from, n);
                    let full = (tile.0, tile.1, tile.2, TILE.1);
                    if !inside(full, (x, y)) {
                        continue;
                    }
                    if n < PRESETS.len() {
                        return Some(Pick::Theme(n));
                    }
                    let custom_idx = n - PRESETS.len();
                    if let Some(ct) = custom.get(custom_idx) {
                        if inside(delete_icon_area(tile), (x, y)) {
                            return Some(Pick::AskDeleteCustom(ct.id.clone(), ct.name.clone()));
                        }
                        return Some(Pick::CustomTheme(ct.id.clone()));
                    }
                    return Some(Pick::OpenStudio);
                }
                None
            }
            Item::Pets(_) => {
                let column = ((x - X - INSET) / (PET.0 + 10.0)).floor();
                let row = ((y - from - INSET) / (PET.1 + 10.0)).floor();
                let n = row * PETS as f32 + column;
                (column >= 0.0 && column < PETS as f32 && row >= 0.0 && (n as usize) <= Animal::ALL.len()).then(|| Pick::Pet(pet(n as usize)))
            }
            Item::Key { which, .. } => {
                self.listening = Some(*which);
                Some(Pick::Listen)
            }
            _ => None,
        }
    }

    /// A character was typed, as the keyboard layout or input method has it.
    pub fn typed(&mut self, unit: u16) -> Option<Pick> {
        self.rename_edit.as_ref()?;
        // Ctrl+V.
        if unit == 22 {
            return Some(Pick::PasteName);
        }
        if (0xd800..0xdc00).contains(&unit) {
            self.half = Some(unit);
            return None;
        }
        let units = self.half.take().into_iter().chain([unit]);
        let text: String = char::decode_utf16(units).filter_map(|c| c.ok()).collect();
        self.insert(&text);
        Some(Pick::Quiet)
    }

    /// Adds to the name being typed, in the place of all that is selected.
    pub fn insert(&mut self, text: &str) {
        let Some((_, name)) = &mut self.rename_edit else { return };
        let mut new = text.chars().filter(|c| !c.is_control()).peekable();
        if new.peek().is_none() {
            return;
        }
        if std::mem::take(&mut self.rename_all_selected) {
            name.clear();
        }
        let room = 48usize.saturating_sub(name.chars().count());
        name.extend(new.take(room));
    }

    /// A key was pressed. Handles delete modal Escape, inline rename keys,
    /// and shortcut recording.
    pub fn key(&mut self, key: u32) -> Option<Pick> {
        if self.delete_modal.is_some() {
            if key == ESCAPE {
                self.delete_modal = None;
                return Some(Pick::CancelDeleteCustom);
            }
            return None;
        }
        if let Some((target, mut name)) = self.rename_edit.take() {
            let [ctrl, ..] = self.frame.held();
            if key == ESCAPE {
                self.rename_all_selected = false;
                return Some(Pick::Quiet);
            }
            if key == ENTER {
                self.rename_all_selected = false;
                return Some(Pick::SetCustomName(target, name));
            }
            if ctrl && key == 0x41 {
                // Ctrl+A selects the entire name.
                self.rename_all_selected = true;
                self.rename_edit = Some((target, name));
                return Some(Pick::Quiet);
            }
            if key == BACK || key == DELETE {
                if self.rename_all_selected {
                    name.clear();
                    self.rename_all_selected = false;
                } else {
                    name.pop();
                }
            }
            self.rename_edit = Some((target, name));
            return Some(Pick::Quiet);
        }
        let which = self.listening?;
        if key == ESCAPE {
            self.listening = None;
            return Some(Pick::Quiet);
        }
        if key == BACK || key == DELETE {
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
        let mods = self.frame.held().into_iter().zip(["Ctrl", "Alt", "Shift", "Win"]);
        let mut all: Vec<&str> = mods.filter(|m| m.0).map(|m| m.1).collect();
        if !all.iter().any(|m| *m != "Shift") {
            self.trouble = Some(if cfg!(target_os = "macos") {
                tr("Hold Control, Option or Command as well")
            } else {
                tr("Hold Ctrl, Alt or Win as well")
            });
            return Some(Pick::Listen);
        }
        all.push(&name);
        self.listening = None;
        Some(Pick::Key(which, all.join("+")))
    }

    fn draw(&self, ui: &Ui) -> Result<()> {
        theme::in_the_dark(|| self.paint(ui))
    }

    fn paint(&self, ui: &Ui) -> Result<()> {
        self.layer.redraw(ui, |c| {
            c.fill((0.115, 0.115, 0.125));
            self.draw_items(ui, c)?;
            // Covers what scrolled under the title.
            c.card((SIDE, 0.0, SIZE.0 - SIDE, HEAD_Y - 14.0), 0.0, &c.color((0.115, 0.115, 0.125), 1.0)?);
            c.text.draw(c.dc, self.title, style(22.0, 700.0, Align::Left), (X, 18.0, W, 30.0), &c.white(1.0)?)?;
            self.draw_tabs(c)?;
            if self.delete_modal.is_some() {
                self.draw_delete_modal(c)?;
            }
            Ok(())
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
            c.text.draw(c.dc, tr(name), style(14.0, 560.0, Align::Left), (51.0, y, SIDE - 66.0, TAB), &c.white(0.95)?)?;
        }
        Ok(())
    }

    fn draw_items(&self, ui: &Ui, c: &Canvas) -> Result<()> {
        // A card behind each group first.
        let mut group: Option<Range<f32>> = None;
        let mut groups = vec![];
        for (_, item, r) in self.placed() {
            match item {
                Item::Head(_) | Item::Guide(_) => groups.extend(group.take()),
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
                        draw_switch(c, on, right, middle)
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
                    Slide::Hue | Slide::Rich | Slide::Light | Slide::LineHue | Slide::LineRich => {
                        let (hue, rich, _) = to_hsv(self.theme.tint);
                        let (line, ..) = to_hsv(self.theme.line);
                        const STEPS: usize = 40;
                        for n in 0..STEPS {
                            let p = (n as f32 + 0.5) / STEPS as f32;
                            let shown = match what {
                                Slide::Hue => from_hsv(p, 0.75, 0.85),
                                Slide::Rich => from_hsv(hue, p, 0.7),
                                Slide::LineHue => from_hsv(p, 0.9, 1.0),
                                Slide::LineRich => from_hsv(line, p, 1.0),
                                _ => from_hsv(hue, rich, (p * LIGHT * 1.6).min(1.0)),
                            };
                            let w = SLIDER / STEPS as f32;
                            c.card((x + n as f32 * w, middle - 4.0, w + 0.6, 8.0), 0.0, &c.color(rgb(shown), 1.0)?);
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
            Item::Themes { active_preset, active_custom, custom } => {
                self.draw_themes(ui, c, *active_preset, active_custom.as_deref(), custom, y)
            }
            Item::Shapes { options, at } => {
                for ((area, _), (corner, _)) in buttons(item, y).into_iter().zip(options) {
                    let on = corner == at;
                    let over = self.at.is_some_and(|p| inside(area, p));
                    c.card(area, 9.0, &c.white(if on { 0.16 } else if over { 0.12 } else { 0.06 })?);
                    if on {
                        c.frame(area, 9.0, 2.0, &c.color(BLUE, 1.0)?);
                    }
                    let mid = (area.0 + area.2 / 2.0, area.1 + 24.0);
                    match corner {
                        Corner::Round => c.pill((mid.0 - 17.0, mid.1 - 9.0, 34.0, 18.0), &c.white(0.85)?),
                        _ => {
                            let drawn = match corner {
                                Corner::Cut => &icons::CUT,
                                Corner::Slash => &icons::SLASH,
                                Corner::Backslash => &icons::BACKSLASH,
                                Corner::Hex => &icons::HEX,
                                // Only the ends of a bracket are lined.
                                Corner::Bracket => &icons::BRACKET_LINE,
                                _ => &icons::SHARP,
                            };
                            tinted(c, drawn, mid, 40.0, (1.0, 1.0, 1.0), 0.85)?;
                        }
                    }
                    let name = (area.0, area.1 + area.3 - 20.0, area.2, 16.0);
                    c.text.draw(c.dc, tr(crate::custom::corner_label(*corner)), style(11.5, 560.0, Align::Center), name, &c.white(if on { 1.0 } else { 0.65 })?)?;
                }
                Ok(())
            }
            Item::StudioBar { back, action } => self.draw_studio_bar(c, *back, action.as_ref(), y),
            Item::CustomRow { theme, active } => self.draw_custom_row(ui, c, theme, *active, y),
            Item::Preview(theme) => self.draw_preview(ui, c, theme, y),
            Item::RenameField { target, name } => self.draw_rename_field(c, target.as_deref(), name, y),
            Item::Pets(now) => draw_pets(ui, c, *now, y),
            Item::Link { label, note, good, button } => {
                let (area, _) = buttons(item, y).remove(0);
                let mut x = X + INSET;
                if let Some(good) = good {
                    let (tint, glyph, ink) = if *good { (GREEN, &icons::CHECK, white) } else { (AMBER, &icons::ALERT, (0.0, 0.0, 0.0)) };
                    c.disc((x + 13.0, middle), 13.0, &c.color(tint, 1.0)?);
                    tinted(c, glyph, (x + 13.0, middle), 20.0, ink, 1.0)?;
                    x += 40.0;
                }
                let w = area.0 - x - 12.0;
                c.text.draw(c.dc, label, style(15.0, 620.0, Align::Left), (x, middle - 22.0, w, 22.0), &c.white(1.0)?)?;
                c.text.draw(c.dc, note, style(13.0, 480.0, Align::Left), (x, middle, w, 20.0), &c.white(0.65)?)?;
                self.draw_button(c, button, area, 13.5)
            }
            Item::Plugin(p) => self.draw_plugin(ui, c, p, buttons(item, y), y),
            Item::Guide(shown) => self.draw_guide(c, shown, y),
            Item::Key { label, value, which } => {
                let waits = self.listening == Some(*which);
                self.label(c, label, "", y, h, 260.0, white, 1.0)?;
                let text = match (waits, value.as_str()) {
                    (true, _) => self.trouble.unwrap_or(tr("Press the keys\u{2026}")),
                    (_, "") => tr("None"),
                    (_, v) => v,
                };
                // Stored as on Windows; named as the Mac names them.
                #[cfg(target_os = "macos")]
                let text = &text.replace("Alt", "Option").replace("Win", "Cmd");
                let w = c.text.width(text, style(13.5, 580.0, Align::Center))? + 26.0;
                let area = (right - w, middle - 14.0, w, 28.0);
                c.card(area, 8.0, &if waits { c.color(BLUE, 0.9)? } else { c.white(if over { 0.18 } else { 0.12 })? });
                c.text.draw(c.dc, text, style(13.5, 580.0, Align::Center), area, &c.white(1.0)?)
            }
        }
    }

    fn draw_plugin(&self, ui: &Ui, c: &Canvas, p: &Listed, buttons: Vec<(Area, Pick)>, y: f32) -> Result<()> {
        let alpha = if p.command.is_some() { 1.0 } else { 0.5 };
        let at = (X + INSET + BADGE / 2.0, y + 14.0 + BADGE / 2.0);
        if let Some(logo) = &p.logo {
            parts::logo(ui, c, logo, at, BADGE)?;
        } else {
            c.card((at.0 - BADGE / 2.0, at.1 - BADGE / 2.0, BADGE, BADGE), 9.0, &c.white(0.1)?);
            icon(c, &icons::BOLT, at, 22.0, 0.7)?;
        }
        let (x, right) = (X + INSET + BADGE + 12.0, X + W - INSET);
        let mut room = right - x;
        let site = buttons.iter().find(|b| matches!(b.1, Pick::PluginSite(_))).map(|b| b.0);
        if p.command.is_some() {
            draw_switch(c, p.on, right, y + 24.0)?;
            room -= SWITCH.0 + 10.0;
        }
        if let Some(area) = site {
            let over = self.at.is_some_and(|at| inside(area, at));
            icon(c, &icons::GO, (area.0 + area.2 / 2.0, area.1 + area.3 / 2.0), 20.0, if over { 1.0 } else { 0.5 })?;
            room -= area.2 + 6.0;
        }
        let name = style(14.5, 560.0, Align::Left);
        c.text.draw(c.dc, &p.name, name, (x, y + 11.0, room, 22.0), &c.white(alpha)?)?;
        let by = if p.about.author.is_empty() { String::new() } else { fill(tr("by {author}"), &[("author", &p.about.author)]) };
        let from = [by.as_str(), &p.about.version].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" \u{b7} ");
        let start = c.text.width(&p.name, name)? + 9.0;
        if start + 40.0 < room {
            c.text.draw(c.dc, &from, style(12.5, 460.0, Align::Left), (x + start, y + 11.5, room - start, 22.0), &c.white(0.45)?)?;
        }
        let mut top = y + 33.0;
        if !p.about.text.is_empty() {
            c.text.draw(c.dc, &p.about.text, style(13.0, 480.0, Align::Left), (x, top, room, 19.0), &c.white(0.75 * alpha)?)?;
            top += 20.0;
        }
        // The user agrees to this command, so none of it is cut off.
        let how = c.text.fit(&p.note, style(12.0, 460.0, Align::Left), right - x)?;
        c.text.draw(c.dc, &p.note, how, (x, top, right - x, 17.0), &c.white(0.5)?)
    }

    fn draw_button(&self, c: &Canvas, button: &Button, area: Area, size: f32) -> Result<()> {
        let over = self.at.is_some_and(|at| inside(area, at));
        c.pill(area, &match (button.main, over) {
            (true, false) => c.color(BLUE, 1.0)?,
            (true, true) => c.color((0.2, 0.61, 1.0), 1.0)?,
            (false, over) => c.white(if over { 0.2 } else { 0.13 })?,
        });
        c.text.draw(c.dc, &button.text, style(size, 620.0, Align::Center), area, &c.white(1.0)?)
    }

    fn draw_guide(&self, c: &Canvas, s: &Shown, y: f32) -> Result<()> {
        let over = |area| self.at.is_some_and(|at| inside(area, at));
        let back = buttons(&self.items[0], y).first().map_or((0.0, 0.0, 0.0, 0.0), |b| b.0);
        let ink = if over(back) { 1.0 } else { 0.65 };
        icon(c, &icons::BACK, (X + 5.0, y + 9.0), 16.0, ink)?;
        c.text.draw(c.dc, tr("Back"), style(13.5, 560.0, Align::Left), (X + 17.0, y - 2.0, 50.0, 22.0), &c.white(ink)?)?;
        let (now, all) = (s.step.number(), s.step.all().len());
        let text = fill(tr("Step {now} of {all}"), &[("now", &now), ("all", &all)]);
        c.text.draw(c.dc, &text, style(13.0, 540.0, Align::Right), (X + W - 90.0, y - 2.0, 90.0, 22.0), &c.white(0.6)?)?;
        for i in 0..all {
            // The step of now is a longer dot.
            let (w, x) = if i + 1 == now { (18.0, 0.0) } else { (7.0, if i + 1 > now { 11.0 } else { 0.0 }) };
            let area = (X + W / 2.0 - 27.0 + i as f32 * 13.0 + x, y + 5.5, w, 7.0);
            c.pill(area, &if i < now { c.color(BLUE, 1.0)? } else { c.white(0.2)? });
        }

        let mut top = y + TITLE_Y;
        if let Some(warn) = &s.warn {
            c.card((X, top, W, 32.0), 9.0, &c.color(AMBER, 0.15)?);
            c.disc((X + 18.0, top + 16.0), 9.0, &c.color(AMBER, 1.0)?);
            tinted(c, &icons::ALERT, (X + 18.0, top + 16.0), 15.0, (0.0, 0.0, 0.0), 1.0)?;
            c.text.draw(c.dc, warn, style(13.0, 540.0, Align::Left), (X + 36.0, top, W - 46.0, 32.0), &c.color(AMBER, 1.0)?)?;
            top += WARN;
        }
        c.text.draw(c.dc, &s.title, style(20.0, 680.0, Align::Left), (X, top, W, 26.0), &c.white(1.0)?)?;
        // One line where it fits, however wide the font is.
        let how = c.text.fit(&s.text, style(14.5, 480.0, Align::Left), W)?;
        c.text.draw(c.dc, &s.text, how, (X, top + 27.0, W, 22.0), &c.white(0.75)?)?;

        let (main, other) = under(s, y);
        self.draw_button(c, &s.main, main, 15.0)?;
        if let Some(b) = &s.other {
            let ink = c.white(if over(other) { 1.0 } else { 0.6 })?;
            c.text.draw(c.dc, &b.text, style(13.0, 540.0, Align::Center), other, &ink)?;
        }
        Ok(())
    }

    fn draw_themes(
        &self,
        ui: &Ui,
        c: &Canvas,
        active_preset: Option<usize>,
        active_custom: Option<&str>,
        custom: &[CustomTile],
        y: f32,
    ) -> Result<()> {
        for (n, p) in PRESETS.iter().enumerate() {
            let area = theme_tile_area(y, n);
            let (x, top) = (area.0, area.1);
            let sample = p.kit.and_then(|k| self.samples[k as usize].as_ref()).or(self.sky.as_ref());
            if p.tree {
                c.within((x + 1.0, top + 1.0, TILE.0 - 2.0, area.3 - 2.0), |c| winter(c, (x, top)))?;
            } else if p.ribbon {
                // Its own colour, with the pattern in white.
                let (r, g, b) = rgb(p.line);
                c.card(area, 10.0, &c.color((r * 0.75, g * 0.75, b * 0.75), 1.0)?);
                c.within((x + 3.0, top + 3.0, TILE.0 - 6.0, area.3 - 6.0), |c| ribbon::pattern(c, area, 17.0, (1.0, 1.0, 1.0)))?;
            } else if p.angel {
                c.card(area, 10.0, &c.color((1.0, 1.0, 1.0), 1.0)?);
                c.within((x + 3.0, top + 3.0, TILE.0 - 6.0, area.3 - 6.0), |c| angel::word(c, (area.0 + area.2 / 2.0, area.1 + 17.0), area.2 * 0.55, rgb(p.line)))?;
            } else if let Some((pixels, side)) = sample {
                ui.gpu.rounded(c.dc, pixels, *side, (x + TILE.0 / 2.0, top + area.3 / 2.0), TILE.0, 0.0)?;
            }
            // Smaller for Angel, to have room for the word and the wings.
            let body = if p.angel {
                (x + 20.0, top + 34.0, TILE.0 - 40.0, 24.0)
            } else {
                (x + 13.0, top + 20.0, TILE.0 - 26.0, 27.0)
            };
            let alpha = if p.back == Back::Solid { 1.0 } else { (p.cover as f32 / 100.0 + 0.12).min(1.0) };
            if p.kit.is_some() {
                let (fill, line) = match p.corner() {
                    Corner::Slash => (&icons::SLASH, &icons::SLASH_LINE),
                    Corner::Backslash => (&icons::BACKSLASH, &icons::BACKSLASH_LINE),
                    Corner::Sharp => (&icons::SHARP, &icons::SHARP_LINE),
                    Corner::Hex => (&icons::HEX, &icons::HEX_LINE),
                    Corner::Bracket => (&icons::BRACKET, &icons::BRACKET_LINE),
                    _ => (&icons::CUT, &icons::CUT_LINE),
                };
                let middle = (x + TILE.0 / 2.0, top + 34.0);
                tinted(c, fill, middle, 72.0, rgb(p.tint), 0.85)?;
                tinted(c, line, middle, 72.0, rgb(p.line), 1.0)?;
            } else {
                c.pill(body, &c.color(rgb(p.tint), alpha)?);
                if p.back != Back::Solid {
                    c.frame((body.0 + 0.5, body.1 + 0.5, body.2 - 1.0, body.3 - 1.0), body.3 / 2.0, 1.0, &c.white(0.5)?);
                }
            }
            if p.tree {
                snowed_in(c, (x, top), body, rgb(p.line))?;
            }
            if p.angel {
                c.frame(body, body.3 / 2.0, 2.0, &c.color(rgb(p.line), 1.0)?);
                for (x, way) in [(body.0, -1.0), (body.0 + body.2, 1.0)] {
                    angel::wing(c, (x, body.1 - 3.0), way, 0.26, rgb(p.line))?;
                }
            }
            if p.ribbon {
                c.frame(body, body.3 / 2.0, 2.0, &c.color(rgb(p.line), 1.0)?);
                ribbon::pattern(c, (body.0 + 18.0, body.1 + 2.0, body.2 - 30.0, body.3 - 4.0), 11.0, rgb(p.line))?;
                ribbon::bow(c, (body.0 + 10.0, body.1 + 3.0), 30.0, rgb(p.line))?;
            }
            if p.back == Back::Picture && p.kit.is_none() {
                tinted(c, &icons::PHOTO, (x + TILE.0 / 2.0, top + 33.5), 18.0, (1.0, 1.0, 1.0), 1.0)?;
            }
            let on = active_custom.is_none() && active_preset == Some(n);
            let edge = if on { c.color(BLUE, 1.0)? } else { c.white(0.12)? };
            c.frame(area, 10.0, if on { 2.4 } else { 1.0 }, &edge);
            let label = (x, top + TILE.1 - 21.0, TILE.0, 18.0);
            c.text.draw(c.dc, tr(p.name), style(12.5, if on { 640.0 } else { 520.0 }, Align::Center), label, &c.white(if on { 1.0 } else { 0.7 })?)?;
        }

        // User-created custom theme tiles, always before the special Custom tile.
        for (idx, ct) in custom.iter().enumerate() {
            let n = PRESETS.len() + idx;
            let area = theme_tile_area(y, n);
            let (x, top) = (area.0, area.1);
            let thumb = self
                .custom_thumbs
                .get(&ct.id)
                .map(|(_, _, sample)| sample)
                .or(self.sky.as_ref());
            if let Some((pixels, side)) = thumb {
                c.within(area, |c| {
                    ui.gpu.rounded(c.dc, pixels, *side, (x + TILE.0 / 2.0, top + area.3 / 2.0), TILE.0, 0.0)
                })?;
            } else {
                c.card(area, 10.0, &c.color(rgb(ct.tint), 1.0)?);
            }
            let body = (x + 13.0, top + 20.0, TILE.0 - 26.0, 27.0);
            self.draw_custom_badge(
                c,
                area,
                body,
                ct.back,
                ct.tint,
                ct.cover,
                ct.line,
                ct.pen,
                ct.corner,
                ct.snow,
                ct.tree,
                ct.ribbon,
                ct.angel,
                ct.has_image,
            )?;
            let on = active_custom == Some(ct.id.as_str());
            let edge = if on { c.color(BLUE, 1.0)? } else { c.white(0.12)? };
            c.frame(area, 10.0, if on { 2.4 } else { 1.0 }, &edge);

            // Top-right red delete icon (user-created themes only).
            let del = delete_icon_area(area);
            let hover_del = self.at.is_some_and(|at| inside(del, at));
            let del_bg = if hover_del { RED_600 } else { (0.08, 0.08, 0.1) };
            c.disc((del.0 + del.2 / 2.0, del.1 + del.3 / 2.0), del.2 / 2.0, &c.color(del_bg, if hover_del { 0.95 } else { 0.72 })?);
            let trash_color = if hover_del { (1.0, 1.0, 1.0) } else { RED_400 };
            tinted(c, &icons::TRASH, (del.0 + del.2 / 2.0, del.1 + del.3 / 2.0), 13.0, trash_color, 1.0)?;

            let label = (x, top + TILE.1 - 21.0, TILE.0, 18.0);
            c.text.draw(c.dc, &ct.name, style(12.5, if on { 640.0 } else { 520.0 }, Align::Center), label, &c.white(if on { 1.0 } else { 0.7 })?)?;
        }

        // Special Custom tile — ALWAYS LAST.
        let last = PRESETS.len() + custom.len();
        let area = theme_tile_area(y, last);
        let over = self.at.is_some_and(|at| inside((area.0, area.1, area.2, TILE.1), at));
        c.card(area, 10.0, &c.white(if over { 0.14 } else { 0.08 })?);
        c.frame(area, 10.0, 1.2, &c.white(if over { 0.35 } else { 0.18 })?);
        tinted(c, &icons::PLUS, (area.0 + area.2 / 2.0, area.1 + area.3 / 2.0), 22.0, (1.0, 1.0, 1.0), if over { 1.0 } else { 0.75 })?;
        let label = (area.0, area.1 + TILE.1 - 21.0, TILE.0, 18.0);
        c.text.draw(c.dc, tr("Custom"), style(12.5, 580.0, Align::Center), label, &c.white(if over { 1.0 } else { 0.8 })?)?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_custom_badge(
        &self,
        c: &Canvas,
        tile: Area,
        body: Area,
        back: Back,
        tint: [u8; 3],
        cover: u32,
        line: [u8; 3],
        pen: u32,
        corner: Corner,
        snow: bool,
        tree: bool,
        ribbon: bool,
        angel: bool,
        has_image: bool,
    ) -> Result<()> {
        let alpha = if back == Back::Solid { 1.0 } else { (cover as f32 / 100.0 + 0.12).min(1.0) };
        let mid = (body.0 + body.2 / 2.0, body.1 + body.3 / 2.0);
        match corner {
            Corner::Round => {
                c.pill(body, &c.color(rgb(tint), alpha)?);
                c.frame(body, body.3 / 2.0, (pen as f32).clamp(1.0, 2.5), &c.color(rgb(line), 0.9)?);
            }
            Corner::Cut | Corner::Slash | Corner::Backslash | Corner::Sharp | Corner::Hex | Corner::Bracket => {
                let (fill, stroke) = match corner {
                    Corner::Cut => (&icons::CUT, &icons::CUT_LINE),
                    Corner::Slash => (&icons::SLASH, &icons::SLASH_LINE),
                    Corner::Backslash => (&icons::BACKSLASH, &icons::BACKSLASH_LINE),
                    Corner::Hex => (&icons::HEX, &icons::HEX_LINE),
                    Corner::Bracket => (&icons::BRACKET, &icons::BRACKET_LINE),
                    _ => (&icons::SHARP, &icons::SHARP_LINE),
                };
                tinted(c, fill, mid, body.2 + 8.0, rgb(tint), alpha)?;
                tinted(c, stroke, mid, body.2 + 8.0, rgb(line), 0.95)?;
            }
        }
        if tree {
            snowed_in(c, (tile.0, tile.1), body, rgb(line))?;
        } else if snow {
            for (dx, dy, r) in [(16.0_f32, 9.0_f32, 1.0_f32), (29.0, 15.0, 0.9), (44.0, 8.0, 1.1), (56.0, 16.0, 0.9)] {
                c.disc((body.0 + dx.min(body.2 - 8.0), body.1 + dy.min(body.3 - 4.0)), r, &c.white(0.85)?);
            }
        }
        if ribbon {
            ribbon::bow(c, (body.0 + 10.0, body.1 + 3.0), 22.0, rgb(line))?;
        }
        if angel {
            for (wx, way) in [(body.0, -1.0), (body.0 + body.2, 1.0)] {
                angel::wing(c, (wx, body.1 - 2.0), way, 0.2, rgb(line))?;
            }
        }
        if back == Back::Picture && !has_image {
            tinted(c, &icons::PHOTO, mid, 16.0, (1.0, 1.0, 1.0), 0.9)?;
        }
        Ok(())
    }

    fn draw_studio_bar(&self, c: &Canvas, back: Page, action: Option<&(&'static str, Pick)>, y: f32) -> Result<()> {
        let back_area = (X + 6.0, y + 7.0, 82.0, 30.0);
        let over_back = self.at.is_some_and(|at| inside(back_area, at));
        let ink = if over_back { 1.0 } else { 0.72 };
        icon(c, &icons::BACK, (back_area.0 + 10.0, back_area.1 + 15.0), 15.0, ink)?;
        let back_label = if back == Page::Studio { tr("Library") } else { tr("Themes") };
        c.text.draw(c.dc, back_label, style(13.5, 560.0, Align::Left), (back_area.0 + 22.0, back_area.1, 60.0, 30.0), &c.white(ink)?)?;
        if let Some((label, _)) = action {
            let w = wide(label);
            let area = (X + W - INSET - w, y + 6.0, w, 32.0);
            let over = self.at.is_some_and(|at| inside(area, at));
            c.pill(area, &c.color(if over { (0.2, 0.61, 1.0) } else { BLUE }, 1.0)?);
            c.text.draw(c.dc, label, style(13.5, 620.0, Align::Center), area, &c.white(1.0)?)?;
        }
        Ok(())
    }

    fn draw_custom_row(&self, ui: &Ui, c: &Canvas, theme: &CustomTheme, active: bool, y: f32) -> Result<()> {
        let thumb_area = (X + INSET, y + 10.0, 74.0, 52.0);
        let thumb = self
            .custom_thumbs
            .get(&theme.id)
            .map(|(_, _, sample)| sample)
            .or(self.sky.as_ref());
        if let Some((pixels, side)) = thumb {
            c.within(thumb_area, |c| {
                ui.gpu.rounded(c.dc, pixels, *side, (thumb_area.0 + thumb_area.2 / 2.0, thumb_area.1 + thumb_area.3 / 2.0), thumb_area.2, 8.0)
            })?;
        } else {
            c.card(thumb_area, 8.0, &c.color(rgb(theme.tint), 1.0)?);
        }
        let body = (thumb_area.0 + 9.0, thumb_area.1 + 14.0, thumb_area.2 - 18.0, 24.0);
        self.draw_custom_badge(
            c,
            thumb_area,
            body,
            theme.back,
            theme.tint,
            theme.cover,
            theme.line,
            theme.pen,
            theme.corner,
            theme.snow,
            theme.tree,
            theme.ribbon,
            theme.angel,
            theme.image.is_some(),
        )?;
        c.frame(thumb_area, 8.0, if active { 2.0 } else { 1.0 }, &if active { c.color(BLUE, 1.0)? } else { c.white(0.15)? });

        let text_x = thumb_area.0 + thumb_area.2 + 14.0;
        let sub = if active { format!("{} \u{b7} {}", theme.summary(), tr("Active")) } else { theme.summary() };
        c.text.draw(c.dc, &theme.name, style(14.5, 620.0, Align::Left), (text_x, y + 14.0, 190.0, 22.0), &c.white(1.0)?)?;
        c.text.draw(c.dc, &sub, style(12.0, 480.0, Align::Left), (text_x, y + 36.0, 190.0, 18.0), &c.white(if active { 0.78 } else { 0.52 })?)?;

        for (area, _, label, is_delete) in custom_row_buttons(theme, active, y) {
            let over = self.at.is_some_and(|at| inside(area, at));
            if is_delete {
                c.card(area, 7.0, &c.color(if over { RED_600 } else { RED_400 }, if over { 0.95 } else { 0.18 })?);
                tinted(c, &icons::TRASH, (area.0 + area.2 / 2.0, area.1 + area.3 / 2.0), 14.0, if over { (1.0, 1.0, 1.0) } else { RED_400 }, 1.0)?;
            } else {
                let bg = if label == "Apply" {
                    c.color(if over { (0.2, 0.61, 1.0) } else { BLUE }, 0.92)?
                } else {
                    c.white(if over { 0.2 } else { 0.11 })?
                };
                c.card(area, 7.0, &bg);
                c.text.draw(c.dc, tr(label), style(12.0, 580.0, Align::Center), area, &c.white(1.0)?)?;
            }
        }
        Ok(())
    }

    fn draw_preview(&self, ui: &Ui, c: &Canvas, theme: &CustomTheme, y: f32) -> Result<()> {
        let box_area = (X + INSET, y + 12.0, W - INSET * 2.0, PREVIEW_H - 24.0);
        let bg = self
            .custom_thumbs
            .get("__draft__")
            .or_else(|| self.custom_thumbs.get(&theme.id))
            .map(|(_, _, sample)| sample)
            .or(self.sky.as_ref());
        // Always clip strictly to box_area so large imported images never overflow
        // into the Save button, header, or controls below.
        c.within(box_area, |c| {
            if let Some((pixels, side)) = bg.filter(|_| theme.back != Back::Solid) {
                let size = box_area.2.max(box_area.3);
                ui.gpu.rounded(
                    c.dc,
                    pixels,
                    *side,
                    (box_area.0 + box_area.2 / 2.0, box_area.1 + box_area.3 / 2.0),
                    size,
                    0.0,
                )?;
            } else {
                c.card(box_area, 12.0, &c.color((0.08, 0.09, 0.12), 1.0)?);
            }

            let body_w = 248.0;
            let body_h = 60.0;
            let body = (
                box_area.0 + (box_area.2 - body_w) / 2.0,
                box_area.1 + (box_area.3 - body_h) / 2.0,
                body_w,
                body_h,
            );
            let alpha = if theme.back == Back::Solid { 1.0 } else { (theme.cover as f32 / 100.0 + 0.12).min(1.0) };
            let radius = (theme.round as f32).min(body_h / 2.0);
            match theme.corner {
                Corner::Round => {
                    c.card(body, radius, &c.color(rgb(theme.tint), alpha)?);
                    c.frame(body, radius, theme.pen as f32, &c.color(rgb(theme.line), theme.edge as f32 / 100.0)?);
                }
                Corner::Cut | Corner::Slash | Corner::Backslash | Corner::Sharp | Corner::Hex | Corner::Bracket => {
                    let (fill, stroke) = match theme.corner {
                        Corner::Cut => (&icons::CUT, &icons::CUT_LINE),
                        Corner::Slash => (&icons::SLASH, &icons::SLASH_LINE),
                        Corner::Backslash => (&icons::BACKSLASH, &icons::BACKSLASH_LINE),
                        Corner::Hex => (&icons::HEX, &icons::HEX_LINE),
                        Corner::Bracket => (&icons::BRACKET, &icons::BRACKET_LINE),
                        _ => (&icons::SHARP, &icons::SHARP_LINE),
                    };
                    let mid = (body.0 + body.2 / 2.0, body.1 + body.3 / 2.0);
                    tinted(c, fill, mid, body.2 + 28.0, rgb(theme.tint), alpha)?;
                    tinted(c, stroke, mid, body.2 + 28.0, rgb(theme.line), (theme.edge as f32 / 100.0).max(0.25))?;
                }
            }
            if theme.snow {
                for (dx, dy, r) in [(32.0, 14.0, 1.5), (70.0, 24.0, 1.2), (118.0, 12.0, 1.6), (170.0, 20.0, 1.3), (212.0, 15.0, 1.4)] {
                    c.disc((body.0 + dx, body.1 + dy), r, &c.white(0.85)?);
                }
            }
            if theme.tree {
                tree::plant(c, (body.0 + 36.0, body.1 + body.3 - 6.0), 22.0, true)?;
                tree::plant(c, (body.0 + body.2 - 36.0, body.1 + body.3 - 6.0), 18.0, false)?;
            }
            if theme.ribbon {
                ribbon::bow(c, (body.0 + 18.0, body.1 + 8.0), 34.0, rgb(theme.line))?;
            }
            if theme.angel {
                for (wx, way) in [(body.0, -1.0), (body.0 + body.2, 1.0)] {
                    angel::wing(c, (wx, body.1 + 2.0), way, 0.34, rgb(theme.line))?;
                }
            }
            let ink = if theme.back == Back::Solid && theme.tint == theme::PAPER {
                (0.17, 0.09, 0.11)
            } else {
                (1.0, 1.0, 1.0)
            };
            c.text.draw(c.dc, &theme.name, style(14.5, 640.0, Align::Center), body, &c.color(ink, 0.95)?)?;
            Ok(())
        })?;
        c.frame(box_area, 12.0, 1.0, &c.white(0.14)?);
        Ok(())
    }

    fn draw_rename_field(&self, c: &Canvas, target: Option<&str>, name: &str, y: f32) -> Result<()> {
        let editing = self.rename_edit.as_ref().filter(|(t, _)| t.as_deref() == target);
        let shown = editing.map_or(name, |(_, s)| s.as_str());
        let field = (X + INSET, y + 10.0, W - INSET * 2.0 - 96.0, 34.0);
        let field_bg = if editing.is_some() { (0.06, 0.07, 0.1) } else { (0.09, 0.09, 0.11) };
        c.card(field, 8.0, &c.color(field_bg, 1.0)?);
        let border = if editing.is_some() { c.color(BLUE, 0.95)? } else { c.white(0.16)? };
        c.frame(field, 8.0, if editing.is_some() { 1.6 } else { 1.0 }, &border);

        let text_x = field.0 + 10.0;
        let text_style = style(14.0, 520.0, Align::Left);
        let text_w = c.text.width(shown, text_style).unwrap_or(0.0).min(field.2 - 22.0);
        if editing.is_some() && self.rename_all_selected && !shown.is_empty() {
            c.card((text_x - 2.0, field.1 + 7.0, text_w + 4.0, 20.0), 4.0, &c.color(BLUE, 0.42)?);
        }
        c.text.draw(c.dc, shown, text_style, (text_x, field.1, field.2 - 20.0, field.3), &c.white(1.0)?)?;
        if editing.is_some() {
            // Visible caret at the end of the editable text.
            let cx = (text_x + text_w + 2.0).min(field.0 + field.2 - 8.0);
            c.card((cx, field.1 + 8.0, 1.8, 18.0), 0.9, &c.color((1.0, 1.0, 1.0), 0.95)?);
        }

        let btn = (X + W - INSET - 84.0, y + 12.0, 84.0, 30.0);
        let over = self.at.is_some_and(|at| inside(btn, at));
        c.card(btn, 8.0, &if editing.is_some() { c.color(BLUE, 0.9)? } else { c.white(if over { 0.2 } else { 0.12 })? });
        c.text.draw(c.dc, if editing.is_some() { tr("Editing") } else { tr("Rename") }, style(13.0, 580.0, Align::Center), btn, &c.white(1.0)?)?;
        Ok(())
    }

    fn draw_delete_modal(&self, c: &Canvas) -> Result<()> {
        // Backdrop dims the underlying settings UI.
        c.card((0.0, 0.0, SIZE.0, SIZE.1), 0.0, &c.color((0.0, 0.0, 0.0), 0.58)?);
        let (card, cancel, delete) = modal_layout();
        c.card((card.0, card.1 + 6.0, card.2, card.3), 18.0, &c.color((0.0, 0.0, 0.0), 0.4)?);
        c.card(card, 16.0, &c.color((0.145, 0.145, 0.16), 1.0)?);
        c.frame(card, 16.0, 1.0, &c.white(0.14)?);

        // 1. Centered trash-can icon at the top.
        let cx = card.0 + card.2 / 2.0;
        let icon_y = card.1 + 42.0;
        c.disc((cx, icon_y), 22.0, &c.color(RED_400, 0.16)?);
        tinted(c, &icons::TRASH, (cx, icon_y), 22.0, RED_400, 1.0)?;

        // 2. Centered heading.
        c.text.draw(
            c.dc,
            tr("Are you sure you want to delete this theme?"),
            style(15.5, 680.0, Align::Center),
            (card.0 + 18.0, card.1 + 78.0, card.2 - 36.0, 30.0),
            &c.white(1.0)?,
        )?;

        // 3. Centered warning.
        c.text.draw(
            c.dc,
            tr("This action cannot be undone."),
            style(13.0, 460.0, Align::Center),
            (card.0 + 18.0, card.1 + 114.0, card.2 - 36.0, 24.0),
            &c.white(0.65)?,
        )?;

        // 4. Centered horizontal row: Cancel (neutral) | Delete (red).
        let over_cancel = self.at.is_some_and(|at| inside(cancel, at));
        c.card(cancel, 9.0, &c.white(if over_cancel { 0.22 } else { 0.13 })?);
        c.text.draw(c.dc, tr("Cancel"), style(13.5, 600.0, Align::Center), cancel, &c.white(1.0)?)?;

        let over_delete = self.at.is_some_and(|at| inside(delete, at));
        c.card(delete, 9.0, &c.color(if over_delete { (0.93, 0.2, 0.2) } else { RED_600 }, 1.0)?);
        c.text.draw(c.dc, tr("Delete"), style(13.5, 620.0, Align::Center), delete, &c.white(1.0)?)?;
        Ok(())
    }
}

/// The pet on this tile. The first has none.
fn pet(tile: usize) -> Option<Animal> {
    Some(Animal::ALL[tile.checked_sub(1)?])
}

fn draw_pets(ui: &Ui, c: &Canvas, now: Option<Animal>, y: f32) -> Result<()> {
    // As large as on the bar, and on whole pixels like there.
    let dot = dot(ui.scale) / ui.scale;
    let whole = |v: f32| (v * ui.scale).round() / ui.scale;
    for n in 0..=Animal::ALL.len() {
        let (pet, on) = (pet(n), pet(n) == now);
        let x = X + INSET + (n % PETS) as f32 * (PET.0 + 10.0);
        let top = y + INSET + (n / PETS) as f32 * (PET.1 + 10.0);
        let area = (x, top, PET.0, PET.1 - 24.0);
        c.card(area, 10.0, &c.color((0.0, 0.0, 0.0), 0.55)?);
        if let Some(pet) = pet {
            let corner = (x + (PET.0 - dot * COLUMNS as f32) / 2.0, top + (area.3 - dot * ROWS as f32) / 2.0);
            pet.portrait().paint(c, (whole(corner.0), whole(corner.1)), dot)?;
        }
        let edge = if on { c.color(BLUE, 1.0)? } else { c.white(0.12)? };
        c.frame(area, 10.0, if on { 2.4 } else { 1.0 }, &edge);
        let label = (x - 4.0, top + PET.1 - 21.0, PET.0 + 8.0, 18.0);
        let style = style(12.5, if on { 640.0 } else { 520.0 }, Align::Center);
        c.text.draw(c.dc, tr(pet.map_or("None", Animal::name)), style, label, &c.white(if on { 1.0 } else { 0.7 })?)?;
    }
    let below = y + INSET + (PET.1 + 10.0) * (Animal::ALL.len() + 1).div_ceil(PETS) as f32;
    let note = tr("Dances to music, cares about your builds, and plays by itself when nothing happens");
    c.text.draw(c.dc, note, style(12.5, 500.0, Align::Left), (X + INSET, below, W - INSET * 2.0, 18.0), &c.white(0.55)?)
}

/// A switch that ends at `right`.
fn draw_switch(c: &Canvas, on: bool, right: f32, middle: f32) -> Result<()> {
    let ((w, h), x) = (SWITCH, right - SWITCH.0);
    c.pill((x, middle - h / 2.0, w, h), &if on { c.color(GREEN, 1.0)? } else { c.white(0.2)? });
    c.disc((if on { x + w - h / 2.0 } else { x + h / 2.0 }, middle), h / 2.0 - 2.0, &c.white(1.0)?);
    Ok(())
}

/// What is behind the sample of the Christmas theme: hills at night.
fn winter(c: &Canvas, (x, top): (f32, f32)) -> Result<()> {
    let middle = (x + TILE.0 / 2.0, top + 34.0);
    c.card((x + 1.0, top + 1.0, TILE.0 - 2.0, TILE.1 - 26.0), 9.0, &c.color((0.09, 0.15, 0.33), 1.0)?);
    tinted(c, &icons::HILL_BACK, middle, TILE.0, (0.45, 0.57, 0.8), 1.0)?;
    for (across, down, side) in [(8.0, 22.0, 1.0), (30.0, 14.5, 0.8), (52.0, 16.0, 1.1), (74.0, 14.0, 0.8), (91.0, 24.0, 1.1), (6.0, 38.0, 0.8), (92.0, 41.0, 0.9)] {
        c.disc((x + across, top + down), side, &c.white(0.85)?);
    }
    // A string of lights in two bows.
    let half = TILE.0 / 2.0;
    let string = |i: usize| {
        let bow = (i % 12) as f32 / 12.0;
        (x + i as f32 / 12.0 * half, top + 2.5 + 20.0 * bow * (1.0 - bow))
    };
    let wire = c.color((0.05, 0.3, 0.17), 1.0)?;
    for i in 0..24 {
        c.line(string(i), string(i + 1), 1.0, &wire)?;
    }
    for (n, i) in [2, 4, 6, 8, 10, 14, 16, 18, 20, 22].into_iter().enumerate() {
        let (at, ink) = (string(i), tree::INKS[n % tree::INKS.len()]);
        c.disc((at.0, at.1 + 1.6), 3.4, &c.color(ink, 0.22)?);
        c.disc((at.0, at.1 + 1.6), 1.7, &c.color(ink, 1.0)?);
    }
    Ok(())
}

/// Snow in that sample's island, and trees in front of it.
fn snowed_in(c: &Canvas, (x, top): (f32, f32), body: (f32, f32, f32, f32), line: Rgb) -> Result<()> {
    let snow = c.color((0.95, 0.97, 1.0), 1.0)?;
    c.within((body.0, body.1 + body.3 - 5.0, body.2, 5.0), |c| {
        c.pill(body, &snow);
        Ok(())
    })?;
    c.frame((body.0 + 0.5, body.1 + 0.5, body.2 - 1.0, body.3 - 1.0), body.3 / 2.0, 1.0, &c.color(line, 1.0)?);
    for (across, down, side) in [(15.0, 9.0, 1.1), (25.0, 16.0, 0.9), (34.0, 7.0, 1.3), (43.0, 14.0, 1.0), (52.0, 8.0, 0.9), (60.0, 15.0, 1.2)] {
        c.disc((body.0 + across, body.1 + down), side, &c.white(0.9)?);
    }
    tinted(c, &icons::HILL, (x + TILE.0 / 2.0, top + 34.0), TILE.0, (0.95, 0.97, 1.0), 1.0)?;
    tree::plant(c, (x + TILE.0 - 30.0, top + 63.0), 18.0, false)?;
    tree::plant(c, (x + TILE.0 - 16.0, top + 62.0), 26.0, false)?;
    let (ground, size) = ((x + 19.0, top + 63.0), 37.0);
    tree::plant(c, ground, size, true)?;
    for (i, at) in [(12.6, 7.0), (10.2, 9.3), (14.6, 13.6), (9.2, 13.2), (7.2, 18.4), (12.0, 17.6), (16.6, 18.4)].into_iter().enumerate() {
        let on = (ground.0 + (at.0 - 12.0) * size / 24.0, ground.1 + (at.1 - 24.0) * size / 24.0);
        c.disc(on, 1.2, &c.color(tree::INKS[(i + 1) % tree::INKS.len()], 1.0)?);
    }
    Ok(())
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

    #[test]
    fn a_step_fits_without_scrolling() {
        use crate::guide::{shown, Stage};
        assert!(HEAD_Y + GUIDE + PAD <= SIZE.1);
        for step in Step::CALLS.into_iter().chain(Step::MESSAGES) {
            for gone in [false, true] {
                let s = shown(step, gone, &Stage::Offer, Some("Something is wrong".into()));
                for (area, _) in buttons(&Item::Guide(Box::new(s)), 0.0) {
                    assert!(area.1 + area.3 <= GUIDE && area.0 >= X - 8.0 && area.0 + area.2 <= X + W);
                }
            }
        }
    }

    #[test]
    fn custom_tile_is_always_last_and_delete_icon_sits_top_right() {
        for count in [0usize, 1, 7] {
            let custom: Vec<CustomTile> = (0..count)
                .map(|i| CustomTile {
                    id: format!("custom-{i}"),
                    name: format!("Theme {i}"),
                    back: crate::theme::Back::Solid,
                    tint: [20, 30, 40],
                    cover: 50,
                    line: [255, 255, 255],
                    pen: 1,
                    corner: crate::theme::Corner::Round,
                    snow: false,
                    tree: false,
                    ribbon: false,
                    angel: false,
                    has_image: false,
                })
                .collect();
            let item = Item::Themes { active_preset: None, active_custom: None, custom };
            let total = PRESETS.len() + count + 1;
            let expected_rows = total.div_ceil(TILES);
            let h = item.height();
            let min_h = INSET * 2.0 + expected_rows as f32 * TILE.1 + (expected_rows - 1) as f32 * 10.0;
            assert!(h >= min_h, "height {h} too small for {count} custom themes (expected >= {min_h})");
            let custom_btn = theme_tile_area(0.0, total - 1);
            for i in 0..count {
                let tile = theme_tile_area(0.0, PRESETS.len() + i);
                assert!(tile.1 < custom_btn.1 || (tile.1 == custom_btn.1 && tile.0 < custom_btn.0));
                let del = delete_icon_area(tile);
                assert!(del.0 >= tile.0 + tile.2 / 2.0);
                assert!(del.1 >= tile.1 && del.1 + del.3 <= tile.1 + tile.3);
                assert!(del.0 + del.2 <= tile.0 + tile.2);
            }
        }
    }

    #[test]
    fn delete_modal_is_centered_with_side_by_side_buttons() {
        let (card, cancel, delete) = modal_layout();
        assert!(((card.0 + card.2 / 2.0) - SIZE.0 / 2.0).abs() < 0.01);
        assert!(((card.1 + card.3 / 2.0) - SIZE.1 / 2.0).abs() < 0.01);
        assert!((cancel.1 - delete.1).abs() < 0.01);
        assert!(cancel.0 + cancel.2 < delete.0);
        assert!(cancel.0 >= card.0 && delete.0 + delete.2 <= card.0 + card.2);
        assert!(cancel.1 + cancel.3 <= card.1 + card.3);
    }

    #[test]
    fn a_plugin_that_cannot_run_has_no_switch() {
        use crate::sources::plugins::About;
        let item = |command: Option<&str>, website: Option<&str>| Item::Plugin(Box::new(Listed {
            id: "p".into(), name: "P".into(), on: false, note: String::new(), logo: None, command: command.map(|c| vec![c.into()]),
            about: About { website: website.map(Into::into), ..Default::default() },
        }));
        let site = Pick::PluginSite("https://a".into());
        let turn = Pick::Plugin("p".into(), vec!["c".into()]);
        let picks = |item: &Item| buttons(item, 0.0).into_iter().map(|b| b.1).collect::<Vec<_>>();
        assert!(picks(&item(None, None)) == []);
        assert!(picks(&item(None, Some("https://a"))) == std::slice::from_ref(&site));
        // The link comes first, as the switch takes the whole row.
        assert!(picks(&item(Some("c"), Some("https://a"))) == [site, turn]);
        let (link, _) = buttons(&item(Some("c"), Some("https://a")), 0.0).remove(0);
        assert!(link.0 + link.2 <= X + W - INSET - SWITCH.0);
    }

    #[test]
    fn chinese_buttons_and_choices_are_sized_wider_than_latin() {
        assert_eq!(wide("Allow"), 5.0 * 7.6 + 36.0);
        assert!(wide("连接 Discord") >= "连接 Discord".chars().filter(|c| !c.is_ascii()).count() as f32 * 14.0 + 20.0);
        let ws = parts(&["关闭", "跟随系统", "English"]);
        assert!(ws[0] >= 2.0 * 13.0 + 16.0);
        assert!(ws[1] >= 4.0 * 13.0 + 16.0);
        assert_eq!(ws[2], 7.0 * 7.1 + 22.0);
    }
}
