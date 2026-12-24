//! Settings: a plain `key = value` file the user can also edit by hand.

use crate::theme::{hex, unhex, Back, Corner, Kit, Spot, Theme};
use notify::{EventKind, RecursiveMode, Watcher};
use std::{fs, path::{Path, PathBuf}, sync::{mpsc, Mutex, OnceLock}, thread};

static LAST_SAVE: OnceLock<Mutex<Option<String>>> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// Like the rest of the system, which may have animations switched off.
    Windows,
    On,
    Off,
}

/// When the island gets out of the way by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hide {
    Off,
    /// While an app window is where the island is.
    Apps,
    /// Until it is called.
    Always,
}

/// Where memory use appears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Memory {
    Off,
    /// Only in the open island, until memory runs low.
    Open,
    /// Always beside the bar as well.
    Bar,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub theme: Theme,
    /// Hangs from the edge of the screen instead of floating below it.
    pub notch: bool,
    /// In the notch style on a Mac with a camera housing, the closed bar has a
    /// part on each side of it instead of hanging below.
    pub notch_split: bool,
    /// Split, names and titles on the bar in place of the small pill's signs.
    pub split_long: bool,
    /// Stay visible over fullscreen apps.
    pub fullscreen: bool,
    pub hide: Hide,
    /// Resting on the top edge of the screen calls it back.
    pub edge: bool,
    /// Alerts show even while it is out of the way.
    pub alerts: bool,
    pub motion: Motion,
    /// Bend and stretch when pulled, and lean towards the pointer.
    pub stretchy: bool,
    /// One swipe moves one card, however strong it is.
    pub single: bool,
    /// Say when the charger, the power mode or the battery changes.
    pub power: bool,
    /// Say when a Bluetooth device comes or goes.
    pub devices: bool,
    /// Battery level to warn at.
    pub low: u32,
    pub memory: Memory,
    /// Slide away when nothing is active instead of leaving an empty pill.
    pub hide_when_idle: bool,
    /// Wide bar instead of the small pill.
    pub wide: bool,
    /// Look up synced lyrics online (sends title and artist).
    pub lyrics: bool,
    /// Show the text of AI replies, not only that they are finished.
    pub replies: bool,
    /// Keep the island out of screenshots and screen sharing.
    pub private: bool,
    /// Connect to the AI tool that needs it when the island opens.
    pub hooked: bool,
    /// Follow the AI tool that keeps logs.
    pub logged: bool,
    /// Connect to the third AI tool.
    pub agent: bool,
    /// Ask on the island before each command of that tool.
    pub commands: bool,
    /// AI usage in the bar at all.
    pub usage: bool,
    /// Open when the user signs in. The installer goes by this.
    pub startup: bool,
    /// AI usage in the bar as numbers instead of circles.
    pub numbers: bool,
    /// Show apps that are using the microphone.
    pub calls: bool,
    /// The first call already pointed out that the chat app can be connected.
    pub offered: bool,
    /// Lengths of the focus timer in minutes.
    pub focus: u32,
    pub rest: u32,
    /// Pause music when a break starts and continue after it.
    pub quiet_break: bool,
    /// The focus timer's card is on the island.
    pub focus_card: bool,
    /// Keyboard shortcuts on or off, and what they are: open, next player,
    /// play or pause.
    pub shortcuts: bool,
    pub keys: [String; 3],
    /// Installed font family to use instead of the bundled one.
    pub font: Option<String>,
    /// App id of the player that wins over others.
    pub favourite: Option<String>,
    /// Apps whose notifications may appear.
    pub notify: Vec<String>,
    /// The ID of the user's own app at the voice chat service, or empty for
    /// the one built in.
    pub discord_app: String,
}

/// `text` as the ID of an app at the voice chat service, which is a long number.
pub fn discord_id(text: &str) -> Option<String> {
    let id = text.trim();
    ((17..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.into())
}

/// Moves the settings over from when the app was called Dynamic Islet.
pub fn adopt() {
    let path = Config::path();
    let new = path.parent().unwrap();
    let _ = take_over(&new.with_file_name("Dynamic Islet"), new);
}

fn take_over(old: &Path, new: &Path) -> std::io::Result<()> {
    if new.exists() || !old.is_dir() {
        return Ok(());
    }
    fs::rename(old, new)?;
    // The background picture is kept in the same folder.
    let file = new.join("settings.txt");
    let text = fs::read_to_string(&file)?;
    fs::write(file, text.replace(&*old.to_string_lossy(), &new.to_string_lossy()))
}

impl Default for Config {
    fn default() -> Self {
        Self { theme: Theme::default(), notch: false, notch_split: false, split_long: false, fullscreen: false,
            // A Mac keeps the island below the camera or the menu bar, where an
            // app window is nearly always under it.
            hide: if cfg!(target_os = "macos") { Hide::Off } else { Hide::Apps }, edge: true, alerts: true, motion: Motion::Windows, stretchy: true, single: true, power: true, devices: true, low: 20, memory: Memory::Open,
            hide_when_idle: false, wide: true, lyrics: true, replies: true, private: false, calls: true, numbers: true, offered: false, hooked: true, logged: true, agent: true, commands: false, usage: true, startup: true, focus: 25, rest: 5, quiet_break: false, focus_card: true, shortcuts: true,
            keys: ["Ctrl+Alt+I", "Ctrl+Alt+M", "Ctrl+Alt+P"].map(Into::into), font: None, favourite: None, notify: vec![], discord_app: String::new() }
    }
}

/// Names of the kits in the file, which also start the names of what belongs to
/// them there.
fn kit_name(kit: Kit) -> &'static str {
    match kit {
        Kit::Edgerunners => "edgerunners",
        Kit::Spider => "spider",
        Kit::Hunter => "hunter",
    }
}

const CORNERS: [(&str, Corner); 3] = [("round", Corner::Round), ("cut", Corner::Cut), ("slash", Corner::Slash)];

fn corner_name(corner: Corner) -> &'static str {
    CORNERS.iter().find(|c| c.1 == corner).map_or("", |c| c.0)
}

fn corner(name: &str) -> Option<Corner> {
    CORNERS.iter().find(|c| c.0 == name).map(|c| c.1)
}

/// The slot a line about a picture is for, and what else its name says.
fn slot(key: &str) -> Option<(usize, &str)> {
    if let Some(rest) = key.strip_prefix("theme_picture") {
        return Some((0, rest));
    }
    Kit::ALL.into_iter().enumerate().find_map(|(i, kit)| {
        Some((i + 1, key.strip_prefix(kit_name(kit))?.strip_prefix("_picture")?))
    })
}

impl Config {
    pub fn path() -> PathBuf {
        #[cfg(windows)]
        let base = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default());
        #[cfg(target_os = "macos")]
        let base = crate::boot::folder();
        #[cfg(target_os = "linux")]
        let base = crate::boot::folder("XDG_CONFIG_HOME", ".config");
        base.join("Skylight").join("settings.txt")
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::path()).map(|s| Self::parse(&s)).unwrap_or_default()
    }

    /// Watches the containing directory so atomic editor saves (rename over
    /// the old file) are observed too. The thread sleeps in the OS-backed
    /// notification receiver while the file is idle.
    pub fn watch() {
        let path = Self::path();
        let Some(parent) = path.parent().map(Path::to_path_buf) else { return };
        if fs::create_dir_all(&parent).is_err() { return; }
        let target = path.clone();
        thread::spawn(move || {
            let (send, receive) = mpsc::channel();
            let Ok(mut watcher) = notify::recommended_watcher(send) else { return };
            if watcher.watch(&parent, RecursiveMode::NonRecursive).is_err() { return; }
            // Keep the watcher alive for as long as this receiver is used.
            let _watcher = watcher;
            while let Ok(result) = receive.recv() {
                let Ok(event) = result else { continue };
                if !matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_))
                    || !event.paths.iter().any(|p| p == &target) { continue; }
                // Editors often write in several chunks. Wait for the burst
                // of notifications to settle, without polling while idle.
                while let Ok(Ok(next)) = receive.recv_timeout(std::time::Duration::from_millis(100)) {
                    if !matches!(next.kind, EventKind::Create(_) | EventKind::Modify(_))
                        || !next.paths.iter().any(|p| p == &target) { break; }
                }
                let Ok(text) = fs::read_to_string(&target) else { continue };
                let last = LAST_SAVE.get_or_init(|| Mutex::new(None));
                if last.lock().is_ok_and(|mut own| take_save_marker(&mut own, &text)) {
                    continue;
                }
                crate::sources::post(crate::sources::Event::Config(text));
            }
        });
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        fs::create_dir_all(path.parent().unwrap())?;
        Self::write(&path, &self.text())
    }

    /// Saves only the settings changed since `before`, keeping any external
    /// edits that arrived before the watcher event was handled.
    pub fn save_changes(&self, before: &Self) -> std::io::Result<()> {
        let path = Self::path();
        fs::create_dir_all(path.parent().unwrap())?;
        let before_text = before.text();
        let own_text = self.text();
        let text = match fs::read_to_string(&path) {
            Ok(latest) => merge_changes(&before_text, &own_text, &latest).ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, "settings file is malformed")
            })?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => own_text,
            Err(error) => return Err(error),
        };
        Self::write(&path, &text)
    }

    fn write(path: &Path, text: &str) -> std::io::Result<()> {
        let temporary = path.with_extension(format!("txt.{}.tmp", std::process::id()));
        fs::write(&temporary, text)?;
        *LAST_SAVE.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(text.to_owned());
        fs::rename(&temporary, path)?;
        Ok(())
    }

    /// Parses a file as an update to the live settings. Older files may omit
    /// newer keys, so those retain their current values. A malformed line
    /// rejects the whole update instead of applying a partial prefix.
    pub fn update(text: &str, current: &Self) -> Option<Self> {
        if text.lines().any(|line| {
            let line = line.trim();
            !line.is_empty() && !line.starts_with('#') && !line.contains('=')
        }) || !text.lines().any(|line| line.contains('='))
            || text.lines().filter(|line| !line.trim_start().starts_with('#')).any(|line| {
                let Some((key, value)) = line.split_once('=') else { return true };
                !valid_value(key.trim(), value.trim())
            }) { return None; }
        Some(Self::parse_over(text, current.clone()))
    }

    fn parse(text: &str) -> Self {
        Self::parse_over(text, Self::default())
    }

    fn parse_over(text: &str, mut c: Self) -> Self {
        for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            let on = matches!(value, "yes" | "true" | "on" | "1");
            let number = |or: u32| value.parse().unwrap_or(or);
            match key.trim() {
                "theme" => {
                    c.theme.back = match value {
                        "glass" => Back::Glass,
                        "picture" => Back::Picture,
                        _ => Back::Solid,
                    }
                }
                "theme_colour" => c.theme.tint = unhex(value).unwrap_or(c.theme.tint),
                "theme_cover" => c.theme.cover = number(c.theme.cover),
                "theme_blur" => c.theme.blur = number(c.theme.blur),
                "theme_vivid" => c.theme.vivid = number(c.theme.vivid),
                "theme_edge" => c.theme.edge = number(c.theme.edge),
                "theme_shine" => c.theme.shine = number(c.theme.shine),
                "theme_corners" => c.theme.round = number(c.theme.round),
                "theme_corner_style" => c.theme.corner = corner(value).unwrap_or(c.theme.corner),
                "theme_corners_before" => {
                    c.theme.kept = value.split_once(' ').and_then(|(style, size)| Some((corner(style)?, size.parse().ok()?)))
                }
                "theme_line_colour" => c.theme.line = unhex(value).unwrap_or(c.theme.line),
                "theme_line_width" => c.theme.pen = number(c.theme.pen),
                "theme_snow" => c.theme.snow = on,
                "theme_kit" => c.theme.kit = Kit::ALL.into_iter().find(|k| kit_name(*k) == value),
                "notch" => c.notch = on,
                "notch_split" => c.notch_split = on,
                "split_long" => c.split_long = on,
                "show_in_fullscreen" => c.fullscreen = on,
                "stretchy" => c.stretchy = on,
                "swipe_moves_one" => c.single = on,
                "auto_hide" => {
                    c.hide = match value {
                        "off" => Hide::Off,
                        "always" => Hide::Always,
                        _ => Hide::Apps,
                    }
                }
                "top_edge" => c.edge = on,
                "alerts_while_hidden" => c.alerts = on,
                "animations" => {
                    c.motion = match value {
                        "on" => Motion::On,
                        "off" => Motion::Off,
                        _ => Motion::Windows,
                    }
                }
                "power_alerts" => c.power = on,
                "bluetooth_alerts" => c.devices = on,
                "low_battery" => c.low = number(20).clamp(5, 50),
                "memory" => {
                    c.memory = match value {
                        "off" => Memory::Off,
                        "bar" => Memory::Bar,
                        _ => Memory::Open,
                    }
                }
                "hide_when_idle" => c.hide_when_idle = on,
                "wide" => c.wide = on,
                "lyrics" => c.lyrics = on,
                "replies" => c.replies = on,
                "private" => c.private = on,
                "connect_ai_tool" => c.hooked = on,
                "logged_ai_tool" => c.logged = on,
                "third_ai_tool" => c.agent = on,
                "third_ai_tool_commands" => c.commands = on,
                "usage" => c.usage = on,
                "start_with_windows" => c.startup = on,
                "usage_percent" => c.numbers = on,
                "calls" => c.calls = on,
                "voice_chat_offered" => c.offered = on,
                "focus_minutes" => c.focus = value.parse().unwrap_or(25).clamp(1, 600),
                "break_minutes" => c.rest = value.parse().unwrap_or(5).clamp(1, 600),
                "pause_music_on_break" => c.quiet_break = on,
                "focus_on_island" => c.focus_card = on,
                "shortcuts" => c.shortcuts = on,
                "key_open" => c.keys[0] = value.into(),
                "key_next_player" => c.keys[1] = value.into(),
                "key_play" => c.keys[2] = value.into(),
                "font" => c.font = (!value.is_empty()).then(|| value.into()),
                "favourite" => c.favourite = (!value.is_empty()).then(|| value.into()),
                "notify" => {
                    c.notify = value.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
                }
                "discord_app" => c.discord_app = discord_id(value).unwrap_or_default(),
                other => match slot(other) {
                    Some((i, "")) => c.theme.pictures[i] = (!value.is_empty()).then(|| value.into()),
                    Some((i, "_place")) => {
                        let all: Vec<u32> = value.split(' ').filter_map(|v| v.parse().ok()).collect();
                        if let [zoom, across, down] = all[..] {
                            c.theme.spots[i] = Spot { zoom, across, down };
                        }
                    }
                    _ => {}
                },
            }
        }
        c.theme = c.theme.tidy();
        c
    }

    fn text(&self) -> String {
        let yes = |b| if b { "yes" } else { "no" };
        let t = &self.theme;
        let names = std::iter::once("theme").chain(Kit::ALL.into_iter().map(kit_name));
        let pictures: String = names.zip(&t.pictures).zip(&t.spots).map(|((name, file), s)| {
            let file = file.as_deref().unwrap_or("");
            format!("{name}_picture = {file}\n{name}_picture_place = {} {} {}\n", s.zoom, s.across, s.down)
        }).collect();
        let looks = format!(
            "# Skylight settings. The settings window changes all of these.\n\
             # solid, glass or picture, and its colour.\n\
             theme = {}\n\
             theme_colour = {}\n\
             # Percent of the colour over glass or a picture, blur in pixels, and\n\
             # percent of colour strength, outline and light.\n\
             theme_cover = {}\n\
             theme_blur = {}\n\
             theme_vivid = {}\n\
             theme_edge = {}\n\
             theme_shine = {}\n\
             theme_line_colour = {}\n\
             theme_line_width = {}\n\
             # Snow inside the island, with any theme.\n\
             theme_snow = {}\n\
             # Size of the corners, and their style: round, cut or slash.\n\
             theme_corners = {}\n\
             theme_corner_style = {}\n\
             # A theme with a picture and corners of its own: edgerunners, spider or hunter,\n\
             # and the corners to go back to after it.\n\
             theme_kit = {}\n\
             theme_corners_before = {}\n\
             # Your picture for each theme that has one, and how it sits: zoom, from the\n\
             # left and from the top, in percent.\n\
             {}\
             # Hang from the edge of the screen like a notch.\n\
             notch = {}\n\
             # On a Mac with a camera notch: a part of the bar on each side of it.\n\
             notch_split = {}\n\
             split_long = {}\n\
             show_in_fullscreen = {}\n\
             # Hide by itself: off, apps (while an app window is in the way) or always.\n\
             auto_hide = {}\n\
             # Resting on the top edge of the screen calls it back.\n\
             top_edge = {}\n\
             alerts_while_hidden = {}\n\
             # windows (like the system), on or off.\n\
             animations = {}\n\
             # Bend when pulled and lean towards the pointer.\n\
             stretchy = {}\n\
             # One swipe moves one card, or several if it is long or strong.\n\
             swipe_moves_one = {}\n\
             # Say when charging, power mode or battery change, and at which percent it is low.\n\
             power_alerts = {}\n\
             low_battery = {}\n\
             bluetooth_alerts = {}\n\
             # Memory use: off, open (in the open island), or bar (always).\n\
             memory = {}\n",
            match t.back {
                Back::Solid => "solid",
                Back::Glass => "glass",
                Back::Picture => "picture",
            },
            hex(t.tint), t.cover, t.blur, t.vivid, t.edge, t.shine, hex(t.line), t.pen, yes(t.snow), t.round, corner_name(t.corner),
            t.kit.map_or("", kit_name),
            t.kept.map_or(String::new(), |(corner, size)| format!("{} {size}", corner_name(corner))),
            pictures,
            yes(self.notch), yes(self.notch_split), yes(self.split_long), yes(self.fullscreen),
            match self.hide {
                Hide::Off => "off",
                Hide::Apps => "apps",
                Hide::Always => "always",
            },
            yes(self.edge), yes(self.alerts),
            match self.motion {
                Motion::Windows => "windows",
                Motion::On => "on",
                Motion::Off => "off",
            },
            yes(self.stretchy), yes(self.single), yes(self.power), self.low, yes(self.devices),
            match self.memory {
                Memory::Off => "off",
                Memory::Open => "open",
                Memory::Bar => "bar",
            },
        );
        looks + &format!(
            "\
             hide_when_idle = {}\n\
             # Wide bar with music and AI usage, or the small pill.\n\
             wide = {}\n\
             # Sends song title and artist to an online lyrics service.\n\
             lyrics = {}\n\
             # Show the text of AI replies. It is never saved.\n\
             replies = {}\n\
             # Leave the island out of screenshots and screen sharing.\n\
             private = {}\n\
             # Open the island when you sign in to Windows.\n\
             start_with_windows = {}\n\
             # Connect the other AI tool when the island opens, through its settings file.\n\
             connect_ai_tool = {}\n\
             # Follow the AI tool that needs no connection.\n\
             logged_ai_tool = {}\n\
             # Show the third AI tool, and connect to it.\n\
             third_ai_tool = {}\n\
             # Ask on the island before each of its commands, even ones it runs by itself.\n\
             third_ai_tool_commands = {}\n\
             # Show AI usage in the bar. Finished work and requests still appear.\n\
             usage = {}\n\
             # AI usage in the bar as numbers instead of circles.\n\
             usage_percent = {}\n\
             # Show apps that are using the microphone, such as in a call.\n\
             calls = {}\n\
             # Already shown once that the voice chat app can be connected.\n\
             voice_chat_offered = {}\n\
             focus_minutes = {}\n\
             break_minutes = {}\n\
             pause_music_on_break = {}\n\
             # The focus timer's card on the island, to start it from.\n\
             focus_on_island = {}\n\
             # Such as Ctrl+Alt+I or Win+Shift+F5. Leave empty for none.\n\
             shortcuts = {}\n\
             key_open = {}\n\
             key_next_player = {}\n\
             key_play = {}\n\
             # Name of an installed font, or empty for the built-in one.\n\
             font = {}\n\
             # App id of your favourite player. Set it with the star in the sound list.\n\
             favourite = {}\n\
             # App names whose notifications may appear, separated by commas.\n\
             notify = {}\n\
             # ID of your own Discord app, or empty for the built-in one.\n\
             discord_app = {}\n",
            yes(self.hide_when_idle),
            yes(self.wide),
            yes(self.lyrics),
            yes(self.replies),
            yes(self.private),
            yes(self.startup),
            yes(self.hooked),
            yes(self.logged),
            yes(self.agent),
            yes(self.commands),
            yes(self.usage),
            yes(self.numbers), yes(self.calls), yes(self.offered), self.focus, self.rest, yes(self.quiet_break), yes(self.focus_card), yes(self.shortcuts),
            self.keys[0], self.keys[1], self.keys[2],
            self.font.as_deref().unwrap_or(""),
            self.favourite.as_deref().unwrap_or(""),
            self.notify.join(", "),
            self.discord_app,
        )
    }
}

fn values(text: &str) -> std::collections::HashMap<&str, &str> {
    text.lines().filter_map(|line| {
        if line.trim_start().starts_with('#') { return None; }
        let (key, value) = line.split_once('=')?;
        Some((key.trim(), value.trim()))
    }).collect()
}

fn take_save_marker(own: &mut Option<String>, text: &str) -> bool {
    if own.as_deref() == Some(text) {
        *own = None;
        true
    } else {
        false
    }
}

fn valid_value(key: &str, value: &str) -> bool {
    const BOOLS: &[&str] = &[
        "theme_snow", "notch", "notch_split", "split_long", "show_in_fullscreen", "stretchy", "swipe_moves_one",
        "top_edge", "alerts_while_hidden", "power_alerts", "bluetooth_alerts", "hide_when_idle", "wide", "lyrics",
        "replies", "private", "connect_ai_tool", "logged_ai_tool", "third_ai_tool", "third_ai_tool_commands", "usage",
        "start_with_windows", "usage_percent", "calls", "voice_chat_offered", "pause_music_on_break", "focus_on_island", "shortcuts",
    ];
    if BOOLS.contains(&key) { return matches!(value, "yes" | "true" | "on" | "1" | "no" | "false" | "off" | "0"); }
    match key {
        "theme" => matches!(value, "solid" | "glass" | "picture"),
        "theme_colour" | "theme_line_colour" => unhex(value).is_some(),
        "theme_cover" | "theme_blur" | "theme_vivid" | "theme_edge" | "theme_shine" | "theme_corners" | "theme_line_width" => value.parse::<u32>().is_ok(),
        "theme_corner_style" => corner(value).is_some(),
        "theme_corners_before" => value.is_empty() || value.split_once(' ').is_some_and(|(style, size)| corner(style).is_some() && size.parse::<u32>().is_ok()),
        "theme_kit" => value.is_empty() || Kit::ALL.into_iter().any(|kit| kit_name(kit) == value),
        "auto_hide" => matches!(value, "off" | "apps" | "always"),
        "animations" => matches!(value, "windows" | "on" | "off"),
        "low_battery" | "focus_minutes" | "break_minutes" => value.parse::<u32>().is_ok(),
        "memory" => matches!(value, "off" | "open" | "bar"),
        "discord_app" => value.is_empty() || discord_id(value).is_some(),
        _ => match slot(key) {
            Some((_, "_place")) => value.split_whitespace().count() == 3 && value.split_whitespace().all(|v| v.parse::<u32>().is_ok()),
            Some((_, "")) => true,
            _ => true,
        },
    }
}

fn merge_changes(before: &str, own: &str, latest: &str) -> Option<String> {
    Config::update(latest, &Config::parse(before))?;
    let mut lines = latest.lines().map(str::to_owned).collect::<Vec<_>>();
    let old = values(before);
    for line in own.lines().filter(|line| !line.trim_start().starts_with('#')) {
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        if old.get(key).is_some_and(|old| *old == value.trim()) { continue; }
        if let Some(existing) = lines.iter_mut().find(|candidate| candidate.split_once('=').is_some_and(|(k, _)| k.trim() == key)) {
            *existing = line.to_owned();
        } else {
            lines.push(line.to_owned());
        }
    }
    Some(lines.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip() {
        let c = Config {
            theme: Theme {
                back: Back::Picture, tint: [1, 2, 3], blur: 9, line: [250, 9, 7], pen: 3, snow: true, corner: Corner::Slash, round: 8,
                kept: Some((Corner::Cut, 31)), kit: Some(Kit::Spider),
                pictures: [Some("C:\\a b\\c.png".into()), None, Some("C:\\d = e.png".into()), Some("/f.png".into())],
                spots: [Spot { zoom: 120, across: 1, down: 2 }, Spot { zoom: 300, across: 100, down: 0 }, Spot::default(), Spot { zoom: 101, across: 3, down: 4 }],
                ..Default::default()
            },
            notch: true,
            notch_split: true,
            split_long: true,
            fullscreen: true,
            stretchy: false,
            single: false,
            hide: Hide::Always,
            edge: false,
            alerts: false,
            motion: Motion::On,
            power: false,
            devices: false,
            low: 15,
            memory: Memory::Bar,
            hide_when_idle: true,
            wide: false,
            lyrics: false,
            replies: false,
            private: true,
            calls: false,
            numbers: false,
            hooked: false,
            logged: false,
            agent: false,
            commands: true,
            usage: false,
            startup: false,
            offered: true,
            focus: 50,
            rest: 10,
            quiet_break: true,
            focus_card: false,
            shortcuts: false,
            keys: ["Win+F5".into(), String::new(), "Ctrl+Alt+P".into()],
            font: Some("Some Font".into()),
            favourite: Some("Player.exe".into()),
            notify: vec!["Mail".into(), "Team Chat".into()],
            discord_app: "123456789012345678".into(),
        };
        assert_eq!(Config::parse(&c.text()), c);
        assert_eq!(Config::parse(&Config::default().text()), Config::default());
    }

    #[test]
    fn a_file_from_an_older_version_keeps_the_old_look() {
        let c = Config::parse("wide = no\nlyrics = no");
        assert_eq!((c.theme, c.notch, c.wide), (Theme::default(), false, false));
        // One that has a picture still shows it, in the middle.
        let c = Config::parse("theme = picture\ntheme_corners = 20\ntheme_picture = /a/b.png");
        assert_eq!((c.theme.art(), c.theme.spot()), (Some(crate::theme::Art::File("/a/b.png".into())), Spot::default()));
        assert_eq!((c.theme.corner, c.theme.round, c.theme.line), (Corner::Round, 20, [255; 3]));
    }

    #[test]
    fn settings_move_over_from_the_old_name_once() {
        let base = std::env::temp_dir().join(format!("skylight-test-move-{}", std::process::id()));
        let (old, new) = (base.join("Dynamic Islet"), base.join("Skylight"));
        let settings = |at: &Path| format!("notch = yes\ntheme_picture = {}\n", at.join("backgrounds").join("a.png").display());
        fs::create_dir_all(old.join("backgrounds")).unwrap();
        fs::write(old.join("backgrounds").join("a.png"), "picture").unwrap();
        fs::write(old.join("settings.txt"), settings(&old)).unwrap();
        take_over(&old, &new).unwrap();
        assert!(!old.exists() && new.join("backgrounds").join("a.png").exists());
        assert_eq!(fs::read_to_string(new.join("settings.txt")).unwrap(), settings(&new));
        // Never over settings that are already there.
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("settings.txt"), "notch = no").unwrap();
        take_over(&old, &new).unwrap();
        assert_eq!(fs::read_to_string(new.join("settings.txt")).unwrap(), settings(&new));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn only_a_long_number_is_an_app_id() {
        assert_eq!(discord_id(" 1584995111119355997\n"), Some("1584995111119355997".into()));
        for junk in ["", "1234", "123456789012345678901", "15849951111193559a7", "https://discord.com/1584995111119355997"] {
            assert_eq!(discord_id(junk), None, "{junk}");
        }
        assert_eq!(Config::parse("discord_app = hello").discord_app, "");
    }

    #[test]
    fn ignores_junk() {
        assert_eq!(Config::parse("hello\n=\nunknown = 1\n# lyrics = no"), Config::default());
    }

    #[test]
    fn external_settings_update_the_live_config_without_resetting_omitted_keys() {
        let current = Config { notch: true, wide: false, ..Config::default() };
        let updated = Config::update("wide = yes\n", &current).unwrap();
        assert!(updated.wide);
        assert!(updated.notch);
    }

    #[test]
    fn malformed_and_partial_lines_reject_the_whole_update() {
        let current = Config { notch: true, ..Config::default() };
        assert!(Config::update("notch = no\nwide", &current).is_none());
        assert!(Config::update("notch = no\nthis line is half-written", &current).is_none());
        assert!(Config::update("notch = perhaps\n", &current).is_none());
        assert!(Config::update("", &current).is_none());
        assert!(current.notch);
    }

    #[test]
    fn settings_window_save_keeps_an_external_edit() {
        let before = Config::default();
        let changed = Config { wide: false, ..before.clone() };
        let latest = before.text().replace("theme_snow = no", "theme_snow = yes");
        let merged = merge_changes(&before.text(), &changed.text(), &latest).unwrap();
        let result = Config::parse(&merged);
        assert!(!result.wide);
        assert!(result.theme.snow);
    }

    #[test]
    fn malformed_external_file_is_not_overwritten_by_a_settings_save() {
        let before = Config::default();
        assert!(merge_changes(&before.text(), &before.text(), "notch = yes\nunfinished").is_none());
    }

    #[test]
    fn own_save_text_is_recorded_for_the_watcher_to_ignore() {
        let saved = Config::default().text();
        let mut own = Some(saved.clone());
        assert!(take_save_marker(&mut own, &saved));
        assert!(own.is_none());
        assert!(!take_save_marker(&mut own, &saved));
    }
}
