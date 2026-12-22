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

The bar shows the limit closest to running out for each tool. Open it for the
5-hour and weekly limits and a list of sessions. When a session finishes, a
preview of its reply appears. Hover to read it all.

When a session asks for permission, you can allow or deny it from the island or in
the terminal, whichever you reach first. The whole command is shown, and nothing is
ever allowed without your click. Without an answer, the terminal's prompt stays.

Turn on
"Connect AI tools" in the right-click menu to start. This adds a few entries to
the tool's own settings file, after saving a copy, and turning it off removes
them.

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

The reply of a finished session goes from the tool to the island on this PC only.
It is kept in memory, never saved. So do
commands waiting for your permission. Prompts and account tokens are never
passed on. The menu can turn reply text off, or hide the island from screen
sharing.

Synced lyrics send the song title, artist and length to an online lyrics
service. Turn them off in the right-click menu. Titles from a web
browser are not sent unless you made the browser your favourite player.

## Build

Needs Rust (MSVC toolchain) and the Windows 11 SDK.

    cargo build --release --workspace
    target\release\island.exe
