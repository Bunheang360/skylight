# Dynamic Islet

A lightweight, native island for the top of your Windows 11 desktop.

**Status:** early development. Music, AI usage and notifications
work. An installer is next.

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

## Notifications

Nothing is shown until you pick apps under "Notifications from" in the
right-click menu. The system may still show its own banner as well.

## Privacy

Synced lyrics send the song title, artist and length to an online lyrics
service. Turn them off in the right-click menu.

## Build

Needs Rust (MSVC toolchain) and the Windows 11 SDK.

    cargo build --release --workspace
    target\release\island.exe
