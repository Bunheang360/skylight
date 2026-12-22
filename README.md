# Dynamic Islet

A lightweight, native island for the top of your Windows 11 desktop.

**Status:** early development. Music works; AI usage limits and notifications
from the apps you choose are next.

## Use

| Do this | To |
|---|---|
| Hover | Open it. Move away to close |
| Two fingers up, or wheel up, while over it | Hide it |
| Touch the top edge of the screen where it was | Bring it back |
| Scroll sideways | Switch activity |
| Click | Go to the app that is playing |
| Right-click | Settings and quit |

Synced lyrics send the song title, artist and length to an online lyrics
service. Turn them off in the right-click menu.

## Build

Needs Rust (MSVC toolchain) and the Windows 11 SDK.

    cargo run --release -p island
