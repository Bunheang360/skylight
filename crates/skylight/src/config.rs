//! Settings: a plain `key = value` file the user can also edit by hand.

use crate::theme::{hex, unhex, Back, Corner, Kit, Spot, Theme};
use std::{fs, path::{Path, PathBuf}};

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
    /// The full lyrics open beside the player instead of over it.
    pub lyrics_beside: bool,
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
    /// The to-do card is on the island.
    pub todo_card: bool,
    /// An emoji, or the path of a picture, shown on the bar. Empty for none.
    pub bar_icon: String,
    /// AI usage and work in progress on the closed island.
    pub bar_ai: bool,
    pub bar_date: bool,
    pub bar_clock: bool,
    pub bar_battery: bool,
    /// Tasks left, while the to-do card is on.
    pub bar_tasks: bool,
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
            hide_when_idle: false, wide: true, lyrics: true, lyrics_beside: false, replies: true, private: false, calls: true, numbers: true, offered: false, hooked: true, logged: true, agent: true, commands: false, usage: true, startup: true, focus: 25, rest: 5, quiet_break: false, focus_card: true, todo_card: false, bar_icon: String::new(), bar_ai: true, bar_date: false, bar_clock: false, bar_battery: false, bar_tasks: false, shortcuts: true,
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

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, self.text())
    }

    fn parse(text: &str) -> Self {
        let mut c = Self::default();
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
                "theme_tree" => c.theme.tree = on,
                "theme_ribbon" => c.theme.ribbon = on,
                "theme_angel" => c.theme.angel = on,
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
                "lyrics_beside" => c.lyrics_beside = on,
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
                "todo_on_island" => c.todo_card = on,
                "bar_icon" => c.bar_icon = value.into(),
                "bar_ai" => c.bar_ai = on,
                "bar_date" => c.bar_date = on,
                "bar_clock" => c.bar_clock = on,
                "bar_battery" => c.bar_battery = on,
                "bar_tasks" => c.bar_tasks = on,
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
             # Restart the app after editing them here.\n\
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
             # Snow, and Christmas trees with lights, inside the island with any theme.\n\
             theme_snow = {}\n\
             theme_tree = {}\n\
             # A bow on the corner, with a pattern inside.\n\
             theme_ribbon = {}\n\
             # Wings at the sides, with a pearly inside.\n\
             theme_angel = {}\n\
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
            hex(t.tint), t.cover, t.blur, t.vivid, t.edge, t.shine, hex(t.line), t.pen, yes(t.snow), yes(t.tree), yes(t.ribbon), yes(t.angel), t.round, corner_name(t.corner),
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
             # The full lyrics beside the player, or over it.\n\
             lyrics_beside = {}\n\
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
             # The to-do card on the island. Its tasks are in todo.txt, beside this file.\n\
             todo_on_island = {}\n\
             # On the wide bar, left of the music. The icon is an emoji or the path of a picture.\n\
             bar_icon = {}\n\
             bar_ai = {}\n\
             bar_date = {}\n\
             bar_clock = {}\n\
             bar_battery = {}\n\
             bar_tasks = {}\n\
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
            yes(self.lyrics_beside),
            yes(self.replies),
            yes(self.private),
            yes(self.startup),
            yes(self.hooked),
            yes(self.logged),
            yes(self.agent),
            yes(self.commands),
            yes(self.usage),
            yes(self.numbers), yes(self.calls), yes(self.offered), self.focus, self.rest, yes(self.quiet_break), yes(self.focus_card), yes(self.todo_card), self.bar_icon, yes(self.bar_ai), yes(self.bar_date), yes(self.bar_clock), yes(self.bar_battery), yes(self.bar_tasks), yes(self.shortcuts),
            self.keys[0], self.keys[1], self.keys[2],
            self.font.as_deref().unwrap_or(""),
            self.favourite.as_deref().unwrap_or(""),
            self.notify.join(", "),
            self.discord_app,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip() {
        let c = Config {
            theme: Theme {
                back: Back::Picture, tint: [1, 2, 3], blur: 9, line: [250, 9, 7], pen: 3, snow: true, tree: true, ribbon: true, angel: true, corner: Corner::Slash, round: 8,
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
            lyrics_beside: true,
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
            todo_card: true,
            bar_icon: "\u{1f338}".into(),
            bar_ai: false,
            bar_date: true,
            bar_clock: true,
            bar_battery: true,
            bar_tasks: true,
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
}
