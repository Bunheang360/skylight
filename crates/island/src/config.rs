//! Settings: a plain `key = value` file the user can also edit by hand.

use std::{fs, path::PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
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
}

impl Default for Config {
    fn default() -> Self {
        Self { hide_when_idle: false, wide: true, lyrics: true, replies: true, private: false, calls: true, numbers: false, offered: false, hooked: true, logged: true, usage: true, startup: true, focus: 25, rest: 5, quiet_break: false, shortcuts: true,
            keys: ["Ctrl+Alt+I", "Ctrl+Alt+M", "Ctrl+Alt+P"].map(Into::into), font: None, favourite: None, notify: vec![] }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Dynamic Islet").join("settings.txt")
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
            match key.trim() {
                "hide_when_idle" => c.hide_when_idle = on,
                "wide" => c.wide = on,
                "lyrics" => c.lyrics = on,
                "replies" => c.replies = on,
                "private" => c.private = on,
                "connect_ai_tool" => c.hooked = on,
                "logged_ai_tool" => c.logged = on,
                "usage" => c.usage = on,
                "start_with_windows" => c.startup = on,
                "usage_numbers" => c.numbers = on,
                "calls" => c.calls = on,
                "voice_chat_offered" => c.offered = on,
                "focus_minutes" => c.focus = value.parse().unwrap_or(25).clamp(1, 600),
                "break_minutes" => c.rest = value.parse().unwrap_or(5).clamp(1, 600),
                "pause_music_on_break" => c.quiet_break = on,
                "shortcuts" => c.shortcuts = on,
                "key_open" => c.keys[0] = value.into(),
                "key_next_player" => c.keys[1] = value.into(),
                "key_play" => c.keys[2] = value.into(),
                "font" => c.font = (!value.is_empty()).then(|| value.into()),
                "favourite" => c.favourite = (!value.is_empty()).then(|| value.into()),
                "notify" => {
                    c.notify = value.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
                }
                _ => {}
            }
        }
        c
    }

    fn text(&self) -> String {
        let yes = |b| if b { "yes" } else { "no" };
        format!(
            "# Dynamic Islet settings. Restart the app after editing.\n\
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
             # Show AI usage in the bar. Finished work and requests still appear.\n\
             usage = {}\n\
             # AI usage in the bar as numbers instead of circles.\n\
             usage_numbers = {}\n\
             # Show apps that are using the microphone, such as in a call.\n\
             calls = {}\n\
             # Already shown once that the voice chat app can be connected.\n\
             voice_chat_offered = {}\n\
             focus_minutes = {}\n\
             break_minutes = {}\n\
             pause_music_on_break = {}\n\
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
             notify = {}\n",
            yes(self.hide_when_idle),
            yes(self.wide),
            yes(self.lyrics),
            yes(self.replies),
            yes(self.private),
            yes(self.startup),
            yes(self.hooked),
            yes(self.logged),
            yes(self.usage),
            yes(self.numbers), yes(self.calls), yes(self.offered), self.focus, self.rest, yes(self.quiet_break), yes(self.shortcuts),
            self.keys[0], self.keys[1], self.keys[2],
            self.font.as_deref().unwrap_or(""),
            self.favourite.as_deref().unwrap_or(""),
            self.notify.join(", "),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip() {
        let c = Config {
            hide_when_idle: true,
            wide: false,
            lyrics: false,
            replies: false,
            private: true,
            calls: false,
            numbers: true,
            hooked: false,
            logged: false,
            usage: false,
            startup: false,
            offered: true,
            focus: 50,
            rest: 10,
            quiet_break: true,
            shortcuts: false,
            keys: ["Win+F5".into(), String::new(), "Ctrl+Alt+P".into()],
            font: Some("Some Font".into()),
            favourite: Some("Player.exe".into()),
            notify: vec!["Mail".into(), "Team Chat".into()],
        };
        assert_eq!(Config::parse(&c.text()), c);
        assert_eq!(Config::parse(&Config::default().text()), Config::default());
    }

    #[test]
    fn ignores_junk() {
        assert_eq!(Config::parse("hello\n=\nunknown = 1\n# lyrics = no"), Config::default());
    }
}
