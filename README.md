# Dynamic Islet

A lightweight, native island for the top of your Windows 11 desktop.

Shows your music with a live waveform and synced lyrics, AI usage limits, and
notifications from the apps you pick. Uses about 10 MB of memory.

## Install

Build it as described below, then:

    powershell -ExecutionPolicy Bypass -File packaging\install.ps1

Add `-StartWithWindows` to open it at sign-in. `packaging\uninstall.ps1`
removes it again, including anything it added to other tools' settings.

## Use

| Do this | To |
|---|---|
| Hover | Open it. Move away to close |
| Two fingers up, or wheel up, while over it | Hide it |
| Touch the top edge of the screen where it was | Bring it back |
| Scroll sideways | Switch activity |
| Click | Go to the app that is playing |
| Right-click | Settings and quit |

## AI usage

Rings show how much of the 5-hour and weekly limits is used. The island also
tells you when a session needs permission or finishes a long task. Turn on
"Connect AI tools" in the right-click menu to start. This adds a few entries to
the tool's own settings file, after saving a copy, and turning it off removes
them. Prompts and code are never stored or passed on, and account tokens are never
read.

## Players and sound

Music apps win over web browsers, so a video does not replace your song. Under
the controls is an icon for every player: click one to switch to it. The last
button lists everything that makes sound, with a volume for each app. The star
marks your favourite, which wins whenever it plays. A browser counts as one
player, however many tabs are playing.

## Notifications

Nothing is shown until you pick apps under "Notifications from" in the
right-click menu. The system may still show its own banner as well.

## Privacy

Lyrics are looked up online by title and artist. Titles from a web browser are
not sent unless you made the browser your favourite player.

Synced lyrics send the song title, artist and length to an online lyrics
service. Turn them off in the right-click menu.

## Build

Needs Rust (MSVC toolchain) and the Windows 11 SDK.

    cargo build --release --workspace
    target\release\island.exe
