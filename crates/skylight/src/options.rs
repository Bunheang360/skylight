//! What the settings offer, in the quick menu and in the window, and what
//! happens when something is changed.

use super::*;
use crate::settings::Item;
use crate::sources::picture::{self, Picture};
use crate::theme::{from_hsv, to_hsv, Back, BLUR, COVER, LIGHT, PRESETS, ROUND, VIVID};
use crate::render::text::Text;
use crate::shape::Under;
use crate::views::menu::{End, Pick, Row, Slide, Which};
use crate::{autostart, keys};
use crate::config::discord_id;

use os::{FONTS, LIKE_SYSTEM, STARTUP, UNANIMATED};

const MOTIONS: [Motion; 3] = [Motion::Windows, Motion::On, Motion::Off];
const HIDING: [Hide; 3] = [Hide::Off, Hide::Apps, Hide::Always];
const MEMORY: [Shown; 3] = [Shown::Off, Shown::Open, Shown::Bar];

fn switch(label: &str, on: bool, pick: Pick) -> Row {
    Row::new(label, End::Switch(on), pick)
}

/// Where one app is set up on the developer site.
fn app_page(id: &str) -> String {
    format!("{}/{id}/oauth2", sources::voice::DEVELOPERS)
}

/// The Calls page. Most people only need the switch. Whom the built-in app
/// does not let in is taken through making one of their own, a step at a time.
fn talk_rows(chat: &str, calls: bool, on: bool, own: Option<&str>, steps: bool, trouble: Option<String>) -> Vec<Row> {
    let note = trouble.unwrap_or(if on {
        "On. Shows who is talking".into()
    } else {
        format!("Turn on, then approve it in {chat}")
    });
    let mut rows = vec![
        switch("Show calls", calls, Pick::Calls).note("Time, mute and volume while the microphone is used".into()),
        switch(chat, on, Pick::Voice).note(note),
    ];
    let told = |label: &str, end, note: String| Row { label: label.into(), note, end, pick: None };
    if on {
        if own.is_some() {
            let remove = Row::new(&format!("Your own {chat} app"), End::Word("Remove"), Pick::RemoveApp);
            rows.push(remove.note("Signs out and goes back to the built-in one".into()));
        }
    } else if !steps && own.is_none() {
        let help = Row::new("Trouble connecting?", End::More, Pick::Help);
        rows.push(help.note(format!("If {chat} refuses your account")));
    } else if let Some(id) = own {
        rows.push(told(&format!("1. Make a {chat} app"), End::Word("Done"), String::new()));
        let page = Row::new("2. Paste its ID", End::Word("Done"), Pick::AppPage);
        rows.push(page.note("Click to check: redirect http://127.0.0.1, Public Client on".into()));
        let link = Row::new("3. Connect", End::Word("Connect"), Pick::Voice);
        rows.push(link.note(format!("Then approve it in {chat}")));
        let back = Row::new("Use the built-in app instead", End::Word("Remove"), Pick::RemoveApp);
        rows.push(back.note(format!("Forgets the ID {id}")));
    } else {
        let make = Row::new(&format!("1. Make a {chat} app"), End::Word("Open"), Pick::CreateApp);
        rows.push(make.note("Create it, then copy its Application ID".into()));
        let paste = Row::new("2. Paste its ID", End::Word("Paste"), Pick::PasteApp);
        rows.push(paste.note("Then add redirect http://127.0.0.1, turn on Public Client, save".into()));
        rows.push(told("3. Connect", End::Nothing, "After steps 1 and 2".into()));
    }
    rows
}

impl App {
    /// Rows that are the same in the menu and in the window.
    fn rows(&self, page: Page, trouble: Option<String>) -> Vec<Row> {
        let c = &self.config;
        match page {
            Page::Music => vec![
                switch("Synced lyrics", c.lyrics, Pick::Lyrics).note("Sends title and artist to a lyrics service".into()),
                switch("Pause during focus breaks", c.quiet_break, Pick::Hush),
            ],
            Page::Ai => {
                let tools = [
                    (ai::HOOKED, connect::available(0), connect::connected(0)),
                    (ai::LOGGED, ai::logged(), c.logged),
                    (ai::AGENT, connect::available(2), connect::connected(2)),
                ];
                let mut rows = vec![];
                for (i, (tool, found, on)) in tools.into_iter().enumerate() {
                    let heard = self.views.ai.as_ref().is_some_and(|v| v.heard(i));
                    let note = match (found, on, heard) {
                        (false, ..) => if cfg!(target_os = "macos") { "Not found on this Mac" } else { "Not found on this PC" },
                        (_, false, _) => "Off",
                        // It runs nothing of others until the user agrees.
                        (_, true, _) if i == 1 => "On. To answer it here, type /hooks in it and trust Skylight",
                        (_, true, false) if i == 2 => "On. Appears after your next message",
                        (_, true, false) => "On. Appears after your next message in a terminal",
                        (_, true, true) => "On",
                    };
                    let note = trouble.clone().filter(|t| t.contains(&ai::name(tool))).unwrap_or(note.into());
                    let mut row = switch(&ai::name(tool), found && on, Pick::Tool(i)).note(note);
                    row.pick = row.pick.filter(|_| found);
                    rows.push(row);
                    if i == 2 && found && on {
                        let label = format!("Approve {} commands here", ai::name(tool));
                        let note = "Asks before every one, even those it runs by itself";
                        rows.push(switch(&label, c.commands, Pick::Commands).note(note.into()));
                    }
                }
                rows.push(switch("Show AI usage", c.usage, Pick::Usage).note("Finished work and requests still appear".into()));
                if c.usage {
                    rows.push(switch("Show usage as numbers", c.numbers, Pick::Numbers));
                }
                rows.push(switch("Show replies", c.replies, Pick::Replies));
                rows
            }
            Page::Notices => {
                let apps = self.notices.choices();
                let mut rows: Vec<Row> =
                    apps.into_iter().map(|(app, on)| Row::new(&app, End::Switch(on), Pick::App(app.clone()))).collect();
                if rows.is_empty() {
                    let label = if cfg!(target_os = "macos") {
                        "macOS keeps them to itself".into()
                    } else {
                        "Apps appear here after they notify you".into()
                    };
                    rows.push(Row { label, note: String::new(), end: End::Nothing, pick: None });
                }
                rows
            }
            Page::Talk => {
                let own = (!c.discord_app.is_empty()).then_some(c.discord_app.as_str());
                talk_rows(&sources::voice::name(), c.calls, sources::voice::linked(), own, self.steps, trouble)
            }
            _ => vec![],
        }
    }

    fn timing(&self) -> Row {
        switch("Show focus timer", self.config.focus_card, Pick::Focus)
    }

    /// The quick menu on the island. Everything else is in the window.
    pub(super) fn fill_menu(&mut self, page: Page, trouble: Option<String>) -> Result<()> {
        let more = |label, page| Row::new(label, End::More, Pick::Page(page));
        let (title, rows) = match page {
            Page::Look => {
                let now = self.config.theme.preset();
                let all = PRESETS.iter().enumerate();
                let mut rows = vec![Row::new("Customize", End::More, Pick::Window)];
                rows.extend(all.map(|(i, p)| {
                    Row::new(p.0, if now == Some(i) { End::Word("On") } else { End::Nothing }, Pick::Theme(i))
                }));
                ("Themes", rows)
            }
            Page::Music => ("Music", self.rows(page, trouble)),
            Page::Ai => ("AI tools", self.rows(page, trouble)),
            Page::Notices => ("Notifications", self.rows(page, trouble)),
            Page::Talk => ("Calls", self.rows(page, trouble)),
            _ => ("Quick settings", vec![
                self.timing(),
                more("Themes", Page::Look),
                more("Music", Page::Music),
                more("AI tools", Page::Ai),
                more("Notifications", Page::Notices),
                more("Calls", Page::Talk),
                Row::new("All settings", End::More, Pick::Window),
                Row::new("Quit", End::Nothing, Pick::Quit),
            ]),
        };
        if let Some(menu) = &mut self.views.menu {
            menu.fill(&self.ui, page, title, rows)?;
        }
        Ok(())
    }

    /// Everything on one page of the window.
    fn items(&self, page: Page, trouble: Option<String>) -> Vec<Item> {
        let c = &self.config;
        let t = &c.theme;
        let slide = |label, unit, range, at, what| Item::Slide { label, unit, range, at, what };
        let on = |label: &str, on, pick, note: &str| Item::Row(switch(label, on, pick).note(note.into()));
        let mut items = vec![Item::Head("")];
        match page {
            Page::Look => {
                items.push(Item::Themes(t.preset()));
                items.push(Item::Head("Colour"));
                let (h, s, v) = self.hsv;
                items.push(slide("Hue", "\u{b0}", (0, 360), (h * 360.0).round() as u32, Slide::Hue));
                items.push(slide("Richness", "%", (0, 100), (s * 100.0).round() as u32, Slide::Rich));
                items.push(slide("Brightness", "%", (0, 100), (v / LIGHT * 100.0).round().min(100.0) as u32, Slide::Light));
                if t.back != Back::Solid {
                    items.push(Item::Head(if t.back == Back::Glass { "Glass" } else { "Picture" }));
                    items.push(slide("Blur", " px", BLUR, t.blur, Slide::Blur));
                    items.push(slide("Tint", "%", COVER, t.cover, Slide::Cover));
                    items.push(slide("Colour strength", "%", VIVID, t.vivid, Slide::Vivid));
                }
                items.push(Item::Head("Edges"));
                items.push(slide("Outline", "%", (0, 100), t.edge, Slide::Edge));
                items.push(slide("Light from above", "%", (0, 100), t.shine, Slide::Shine));
                items.push(slide("Corners", " px", ROUND, t.round, Slide::Round));
                items.push(Item::Head("Background picture"));
                let name = t.picture.as_deref().map(std::path::Path::new).and_then(|p| p.file_name());
                let note = trouble.or(name.map(|n| n.to_string_lossy().into_owned()));
                let note = note.unwrap_or("Any photo or image. A copy is kept, so you can move the original".into());
                items.push(Item::Row(Row::new("Choose a picture", End::More, Pick::Picture).note(note)));
                if t.picture.is_some() {
                    items.push(Item::Row(Row::new("Remove the picture", End::Nothing, Pick::NoPicture)));
                }
            }
            Page::Island => {
                items.push(Item::Choice {
                    label: "Style", note: "Floating, or joined to the edge of the screen".into(),
                    options: vec!["Island", "Notch"], at: Some(c.notch as usize), what: Which::Style,
                });
                // Only a screen with a camera has the choice.
                let camera = self.windows.camera().is_some();
                if camera {
                    items.push(Item::Choice {
                        label: "Notch layout", note: "Under the camera, or a part on each side of it".into(),
                        options: vec!["Below", "Split"], at: Some(c.notch_split as usize), what: Which::NotchLayout,
                    });
                }
                if camera && c.notch_split {
                    items.push(Item::Choice {
                        label: "Split bar", note: "Short leaves more of the menu bar free".into(),
                        options: vec!["Short", "Long"], at: Some(c.split_long as usize), what: Which::SplitLength,
                    });
                }
                // Split, it is always the wide bar.
                if !(camera && c.notch_split) {
                    items.push(on("Wide bar", c.wide, Pick::Wide, "Music and AI usage side by side"));
                }
                items.push(Item::Head("When it shows"));
                items.push(Item::Choice {
                    label: "Auto hide", note: "Over apps, or until you call it".into(),
                    options: vec!["Off", "Over apps", "Always"], at: HIDING.iter().position(|h| *h == c.hide), what: Which::Hide,
                });
                if c.hide != Hide::Off {
                    let key = if c.shortcuts && !c.keys[0].is_empty() { format!("{} always works", c.keys[0]) } else { "Set a shortcut to call it otherwise".into() };
                    items.push(on("Rest on the top edge to call it", c.edge, Pick::Edge, &key));
                    items.push(on("Alerts while hidden", c.alerts, Pick::Alerts, "Questions from AI tools always show"));
                }
                items.push(on("Show over fullscreen apps", c.fullscreen, Pick::Fullscreen, "Such as games and videos"));
                items.push(on("Hide when nothing is active", c.hide_when_idle, Pick::Idle, ""));
                items.push(Item::Head("Movement"));
                let note = if os::animations_on() { "" } else { UNANIMATED };
                items.push(Item::Choice {
                    label: "Animations", note: note.into(), options: vec![LIKE_SYSTEM, "On", "Off"],
                    at: MOTIONS.iter().position(|m| *m == c.motion), what: Which::Animations,
                });
                items.push(Item::Choice {
                    label: "One swipe moves", note: "Several goes further with a long or strong swipe".into(),
                    options: vec!["One card", "Several"], at: Some(!c.single as usize), what: Which::Swipe,
                });
                items.push(on("Stretch when pulled", c.stretchy, Pick::Stretchy, "Follows your fingers and springs back"));
                items.push(Item::Head("Memory"));
                items.push(Item::Choice {
                    label: "Memory use", note: "Shows by itself when memory runs low".into(),
                    options: vec!["Off", "When open", "Always"], at: MEMORY.iter().position(|m| *m == c.memory), what: Which::Memory,
                });
            }
            Page::Notices => {
                items.push(on("Charging and power mode", c.power, Pick::Power, "Also low battery and energy saver"));
                if c.power {
                    items.push(slide("Low battery at", "%", (5, 50), c.low, Slide::Low));
                }
                items.push(on("Bluetooth devices", c.devices, Pick::Devices, "Headphones, earbuds, keyboards and more"));
                items.push(Item::Head(if cfg!(target_os = "macos") {
                    "Notifications from apps"
                } else {
                    "Apps that may show notifications"
                }));
                items.extend(self.rows(page, trouble).into_iter().map(Item::Row));
            }
            Page::Focus => {
                let add = if c.notch { "Add to notch" } else { "Add to island" };
                let card = switch(add, c.focus_card, Pick::Focus);
                items.push(Item::Row(card.note("Swipe sideways on the open card to find it, then press play".into())));
                items.push(slide("Work", " min", (1, 120), c.focus.min(120), Slide::Work));
                items.push(slide("Break", " min", (1, 60), c.rest.min(60), Slide::Rest));
                items.push(on("Pause music during breaks", c.quiet_break, Pick::Hush, ""));
            }
            Page::Keys => {
                let note = if self.taken.is_empty() { String::new() } else { format!("{} in use elsewhere", self.taken.join(", ")) };
                items.push(on("Keyboard shortcuts", c.shortcuts, Pick::Keys, &note));
                items.push(Item::Head("Click one, then press the keys. Backspace removes it"));
                for (which, label) in ["Open or close", "Next player", "Play or pause"].into_iter().enumerate() {
                    items.push(Item::Key { label, value: c.keys[which].clone(), which });
                }
            }
            Page::General => {
                items.push(on(STARTUP, autostart::enabled(), Pick::Start, ""));
                // Linux has no way to keep a window out of screenshots.
                #[cfg(any(windows, target_os = "macos"))]
                let glass = match (cfg!(windows), t.back == Back::Glass) {
                    (true, true) => "Glass always does this, or it would see itself",
                    (true, false) => "",
                    // A Mac decides itself what recorders may see.
                    (false, _) => "Some screen recorders show it anyway",
                };
                #[cfg(any(windows, target_os = "macos"))]
                items.push(on("Hide from screenshots and sharing", c.private, Pick::Private, glass));
                items.push(Item::Choice {
                    label: "Font", note: String::new(), options: FONTS.iter().map(|f| f.0).collect(),
                    at: FONTS.iter().position(|f| f.1 == c.font.as_deref()), what: Which::Font,
                });
                items.push(Item::Head(""));
                let version = End::Word(env!("CARGO_PKG_VERSION"));
                items.push(Item::Row(Row { label: "Version".into(), note: String::new(), end: version, pick: None }));
                items.push(Item::Row(Row::new("Quit Skylight", End::Nothing, Pick::Quit)));
            }
            _ => items.extend(self.rows(page, trouble).into_iter().map(Item::Row)),
        }
        items
    }

    /// Brings the window up to date, if it is open. With `only`, only when it
    /// shows that page.
    pub(super) fn fill_settings(&mut self, only: Option<Page>, trouble: Option<String>) -> Result<()> {
        let Some(page) = self.settings.as_ref().map(|s| s.page) else { return Ok(()) };
        if only.is_some_and(|p| p != page) { Ok(()) } else { self.turn(page, trouble) }
    }

    fn turn(&mut self, page: Page, trouble: Option<String>) -> Result<()> {
        let items = self.items(page, trouble);
        match &mut self.settings {
            Some(s) => s.fill(&self.ui, page, items, &self.config.theme),
            None => Ok(()),
        }
    }

    pub(super) fn open_settings(&mut self) -> Result<()> {
        match &self.settings {
            Some(s) => s.front(),
            None => self.settings = Some(Settings::open(&self.ui, os::settings_proc())?),
        }
        self.state.close();
        self.state.peek(false);
        self.state.reveal();
        self.state.quiet = false;
        self.look()?;
        self.turn(Page::Look, None)
    }

    pub(super) fn close_settings(&mut self) -> Result<()> {
        if self.settings.as_ref().is_some_and(Settings::listens) {
            self.set_keys();
        }
        self.settings = None;
        self.state.quiet = self.config.hide_when_idle;
        self.start(Timer::Trim, Duration::from_secs(1));
        self.look()?;
        self.refresh()
    }

    /// Something in the settings was clicked, in the window or in the menu.
    pub(super) fn picked(&mut self, pick: Pick, window: bool) -> Result<()> {
        let page = if window { self.settings.as_ref().map(|s| s.page) } else { self.views.menu.as_ref().map(|m| m.page) };
        let mut page = page.unwrap_or_default();
        let mut trouble = None;
        let before = self.config.clone();
        // A slider says so often while it moves, and is saved once let go.
        let save = !matches!(pick, Pick::Slide(_, _, false));
        let let_go = matches!(pick, Pick::Slide(_, _, true));
        let c = &mut self.config;
        match pick {
            Pick::Page(to) => page = to,
            Pick::Window => return self.open_settings(),
            Pick::Theme(i) => {
                c.theme.apply(i);
                self.hsv = to_hsv(c.theme.tint);
                if c.theme.back == Back::Picture && c.theme.picture.is_none() {
                    self.choosing = true;
                    picture::choose();
                }
            }
            Pick::Slide(what, to, _) => {
                let part = to as f32 / 100.0;
                match what {
                    Slide::Cover => c.theme.cover = to,
                    Slide::Blur => c.theme.blur = to,
                    Slide::Vivid => c.theme.vivid = to,
                    Slide::Edge => c.theme.edge = to,
                    Slide::Shine => c.theme.shine = to,
                    Slide::Round => c.theme.round = to,
                    Slide::Low => c.low = to,
                    Slide::Work => c.focus = to,
                    Slide::Rest => c.rest = to,
                    Slide::Hue | Slide::Rich | Slide::Light => {
                        self.hsv = recolour(self.hsv, what, if what == Slide::Hue { to as f32 / 360.0 } else { part });
                        c.theme.tint = from_hsv(self.hsv.0, self.hsv.1, self.hsv.2);
                    }
                }
            }
            Pick::Choose(Which::Style, i) => c.notch = i == 1,
            Pick::Choose(Which::NotchLayout, i) => c.notch_split = i == 1,
            Pick::Choose(Which::SplitLength, i) => c.split_long = i == 1,
            Pick::Choose(Which::Animations, i) => c.motion = MOTIONS[i],
            Pick::Choose(Which::Swipe, i) => c.single = i == 0,
            Pick::Choose(Which::Hide, i) => c.hide = HIDING[i],
            Pick::Choose(Which::Memory, i) => c.memory = MEMORY[i],
            Pick::Choose(Which::Font, i) => c.font = FONTS[i].1.map(Into::into),
            Pick::Picture => {
                self.choosing = true;
                picture::choose();
            }
            Pick::NoPicture => {
                if let Some(path) = c.theme.picture.take() {
                    picture::forget(&path);
                }
                self.loaded = None;
                if c.theme.back == Back::Picture {
                    c.theme.apply(0);
                    self.hsv = to_hsv(c.theme.tint);
                }
            }
            Pick::Key(which, keys) => {
                c.keys[which] = keys;
                self.set_keys();
            }
            // Shortcuts would act instead of being recorded.
            Pick::Listen => keys::clear(self.windows.input, c.keys.len()),
            Pick::Quiet => self.set_keys(),
            Pick::Fullscreen => c.fullscreen ^= true,
            Pick::Edge => c.edge ^= true,
            Pick::Alerts => c.alerts ^= true,
            Pick::Stretchy => c.stretchy ^= true,
            Pick::Power => c.power ^= true,
            Pick::Devices => c.devices ^= true,
            Pick::Focus => c.focus_card ^= true,
            Pick::Hush => c.quiet_break ^= true,
            Pick::Lyrics => c.lyrics ^= true,
            Pick::Wide => {
                c.wide ^= true;
                self.state.wide = c.wide;
            }
            Pick::Idle => {
                c.hide_when_idle ^= true;
                self.state.quiet = c.hide_when_idle && self.settings.is_none();
            }
            Pick::Private => c.private ^= true,
            Pick::Replies => {
                c.replies ^= true;
                if let Some(view) = self.views.ai.as_mut().filter(|_| !c.replies) {
                    view.forget_replies();
                }
            }
            Pick::Usage => {
                c.usage ^= true;
                self.state.no_ai = !c.usage;
            }
            Pick::Numbers => {
                c.numbers ^= true;
                if let Some(view) = &mut self.views.ai {
                    view.numbers = c.numbers;
                }
            }
            Pick::Keys => {
                c.shortcuts ^= true;
                self.set_keys();
            }
            Pick::App(app) => {
                if c.notify.contains(&app) { c.notify.retain(|n| *n != app) } else { c.notify.push(app) }
                self.notices.allow(c.notify.clone());
            }
            Pick::Commands => {
                let failed = connect::set(2, true, !c.commands).err();
                trouble = failed.map(|e| format!("{} was not changed: {e}", ai::name(ai::AGENT)));
                if trouble.is_none() {
                    c.commands ^= true;
                }
            }
            Pick::Tool(i) => {
                let on = if i == 1 { !c.logged } else { !connect::connected(i) };
                let failed = connect::set(i, on, c.commands).err();
                trouble = failed.map(|e| format!("{} was not changed: {e}", ai::name(ai::TOOLS[i])));
                if trouble.is_none() {
                    match i {
                        0 => c.hooked = on,
                        1 => c.logged = on,
                        _ => c.agent = on,
                    }
                    if i == 0 {
                        ai::recall();
                    }
                    ai::follow(c.logged);
                }
                if let Some(view) = self.views.ai.as_mut().filter(|_| !on && trouble.is_none()) {
                    view.disconnect(&self.ui, i)?;
                    self.sync_ai();
                }
            }
            Pick::Calls => {
                c.calls ^= true;
                if !c.calls {
                    self.voice(None)?;
                    self.call(None)?;
                }
            }
            Pick::Voice => {
                if let Some(chat) = &self.chat {
                    if sources::voice::linked() {
                        chat.unlink();
                    } else {
                        chat.link();
                        trouble = Some(format!("Now approve it in {}", sources::voice::name()));
                        // That is where the question appears.
                        let all = sources::calls::running();
                        let pids: Vec<u32> = all.into_iter().filter(|p| sources::voice::is(&p.1)).map(|p| p.0).collect();
                        launch::focus_process(&pids);
                    }
                }
            }
            Pick::PasteApp => {
                let copied = window::clipboard(self.windows.input);
                match copied.and_then(|text| discord_id(&text)) {
                    Some(id) => {
                        // Where the redirect and Public Client are set.
                        launch::web(&app_page(&id));
                        // A sign-in belongs to the app that made it.
                        if let Some(chat) = &self.chat {
                            chat.unlink();
                        }
                        c.discord_app = id;
                    }
                    None => trouble = Some("Copy the Application ID, then click Paste".into()),
                }
            }
            Pick::RemoveApp => {
                if let Some(chat) = &self.chat {
                    chat.unlink();
                }
                c.discord_app.clear();
                self.steps = false;
            }
            Pick::CreateApp => launch::web(&format!("{}?new_application=true", sources::voice::DEVELOPERS)),
            Pick::AppPage => launch::web(&app_page(&c.discord_app)),
            Pick::Help => self.steps = true,
            Pick::Start => {
                c.startup = !autostart::enabled();
                autostart::set(c.startup);
            }
            Pick::Quit => os::quit(),
        }
        self.follow(&before)?;
        // Leaves edits made in the file alone unless something changed here.
        if let_go || (save && self.config != before) {
            let _ = self.config.save();
        }
        if window {
            self.turn(page, trouble)?;
        } else {
            self.fill_menu(page, trouble)?;
            self.fill_settings(None, None)?;
        }
        self.refresh()
    }

    /// Applies what is different from `before`.
    fn follow(&mut self, before: &Config) -> Result<()> {
        let now = self.config.clone();
        if let Some(chat) = self.chat.as_ref().filter(|_| now.discord_app != before.discord_app) {
            chat.use_app(&now.discord_app);
        }
        if now.motion != before.motion {
            self.ui.motion = moves(&now);
        }
        if now.notch != before.notch {
            self.windows.hang(now.notch)?;
        }
        if now.font != before.font {
            self.ui.text = Text::new(now.font.as_deref())?;
            self.shown = None;
        }
        if now.split_long != before.split_long {
            self.shown = None;
        }
        if now.theme != before.theme || now.notch != before.notch || now.private != before.private {
            self.dress()?;
        }
        if now.fullscreen != before.fullscreen {
            self.windows.show(!self.unseen());
        }
        if now.hide != before.hide {
            self.look()?;
        }
        if now.memory != before.memory {
            self.measure()?;
        }
        if now.focus_card != before.focus_card {
            // A timer is not left running where it cannot be seen.
            if let Some(view) = self.views.focus.as_mut().filter(|_| !now.focus_card) {
                view.stop(&self.ui)?;
            }
            self.state.set_ready(Kind::Focus, now.focus_card);
            self.focus_changed();
        }
        if (now.focus, now.rest) != (before.focus, before.rest) {
            if let Some(view) = &mut self.views.focus {
                view.lengths(&self.ui, now.focus, now.rest)?;
            }
        }
        Ok(())
    }

    /// Gives the island the look from the settings.
    pub(super) fn dress(&mut self) -> Result<()> {
        let theme = self.config.theme.clone();
        let glass = theme.back == Back::Glass;
        // Glass looks at the screen, where it must not see itself.
        // A Mac does not photograph the screen for glass.
        self.windows.private(self.config.private || (glass && !cfg!(target_os = "macos")));
        if glass && self.behind.is_none() {
            self.behind = Some(behind::Behind::start());
        }
        if theme.back == Back::Picture && theme.picture.is_some() && self.loaded != theme.picture {
            picture::open(theme.picture.clone().unwrap_or_default());
        }
        let under = match theme.back {
            Back::Glass => Under::Screen(&self.screen),
            Back::Picture if self.loaded.is_some() => Under::Picture(&self.picture),
            _ => Under::Nothing,
        };
        self.main.dress(&self.ui, &theme, self.config.notch, under)?;
        self.bubble.dress(&self.ui, &theme, false, under)?;
        if let Some(size) = self.seen {
            self.main.seen(size)?;
            self.bubble.seen(size)?;
        }
        self.watch();
        Ok(())
    }

    /// Looks at the screen only while glass is on it.
    pub(super) fn watch(&self) {
        let Some(behind) = &self.behind else { return };
        let seen = self.config.theme.back == Back::Glass && self.drawn.2 > 0.0 && !self.unseen();
        // A little more than the island, for springs that overshoot.
        behind.watch(seen.then(|| self.windows.on_screen(0.0, CANVAS.0, self.drawn.2 + 24.0)));
    }

    /// A picture was read, or could not be.
    pub(super) fn pictured(&mut self, got: std::result::Result<Picture, String>) -> Result<()> {
        let chosen = std::mem::take(&mut self.choosing);
        let picture = match got {
            Ok(picture) => picture,
            Err(trouble) => return self.fill_settings(Some(Page::Look), Some(trouble)),
        };
        self.picture.SetSurface(&self.ui.gpu.picture(&picture.pixels, picture.size)?)?;
        self.loaded = Some(picture.path.clone());
        if chosen {
            let theme = &mut self.config.theme;
            if theme.back != Back::Picture {
                theme.apply(PRESETS.iter().position(|p| p.1 == Back::Picture).unwrap_or(0));
                self.hsv = to_hsv(theme.tint);
            }
            if let Some(old) = theme.picture.replace(picture.path.clone()).filter(|old| *old != picture.path) {
                picture::forget(&old);
            }
            let _ = self.config.save();
        }
        self.dress()?;
        self.fill_settings(Some(Page::Look), None)
    }

    pub(super) fn set_keys(&mut self) {
        keys::clear(self.windows.input, self.config.keys.len());
        self.taken = if self.config.shortcuts { keys::set(self.windows.input, &self.config.keys) } else { vec![] };
    }

    /// Passes something on to the window, and does what it asks for.
    pub(super) fn adjust(&mut self, f: impl FnOnce(&mut Settings, &Ui) -> Result<Option<Pick>>) -> Result<()> {
        let Some(settings) = &mut self.settings else { return Ok(()) };
        match f(settings, &self.ui)? {
            Some(pick) => self.picked(pick, true),
            None => Ok(()),
        }
    }
}

/// Moves one part of a colour. Black and grey have no hue to show, so they get
/// some light and richness first.
fn recolour((h, s, v): (f32, f32, f32), what: Slide, to: f32) -> (f32, f32, f32) {
    let lit = if v < 0.04 { 0.22 } else { v };
    match what {
        Slide::Hue => (to.min(0.999), if s < 0.08 { 0.7 } else { s }, lit),
        Slide::Rich => (h, to, lit),
        _ => (h, s, to * LIGHT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discord_asks_for_one_step_at_a_time() {
        let page = |on, own, steps| talk_rows("Discord", true, on, own, steps, None);
        let labels = |rows: &[Row]| rows.iter().map(|r| r.label.clone()).collect::<Vec<_>>();
        // At first only the switch, and where to turn if it does not work.
        assert_eq!(labels(&page(false, None, false)), ["Show calls", "Discord", "Trouble connecting?"]);
        assert_eq!(labels(&page(true, None, true)), ["Show calls", "Discord"]);
        let steps = page(false, None, true);
        assert_eq!(labels(&steps)[2..], ["1. Make a Discord app", "2. Paste its ID", "3. Connect"]);
        assert!(steps[4].pick.is_none(), "there is nothing to connect with yet");
        // With an ID pasted the first two are done, whatever led here.
        let ready = page(false, Some("123456789012345678"), false);
        assert!(matches!(ready[2].end, End::Word("Done")) && matches!(ready[3].end, End::Word("Done")));
        assert!(matches!(ready[4].pick, Some(Pick::Voice)));
    }

    #[test]
    fn hue_shows_even_from_black() {
        let c = recolour((0.0, 0.0, 0.0), Slide::Hue, 0.6);
        let [r, _, b] = from_hsv(c.0, c.1, c.2);
        assert!(b > r + 20);
        // Going dark and back again keeps the colour.
        let dark = recolour(c, Slide::Light, 0.0);
        assert_eq!(recolour(dark, Slide::Light, 0.5).0, c.0);
    }
}
