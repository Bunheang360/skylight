# Skylight on Linux

[← Back to the README](../README.md) · [Windows](windows.md) · [macOS](macos.md) · [User guide](guide.md)

- [What it needs](#what-it-needs)
- [Install](#install)
- [Update](#update)
- [Open at sign-in](#open-at-sign-in)
- [Remove](#remove)
- [What is different](#what-is-different)
- [Where things are](#where-things-are)
- [Problems](#problems)
- [Build it yourself](#build-it-yourself)

## What it needs

- A 64-bit Intel or AMD computer. For others, [build it yourself](#build-it-yourself).
- Ubuntu 22.04 or newer, or another system with glibc 2.35 or newer (`ldd --version` tells).
- An X11 session, or Wayland with XWayland. It is made for GNOME on Wayland.

It was tried on Ubuntu 22.04 and 24.04. Other systems and desktops may work, but are not tested.

These are optional. The installer names the missing ones, and the rest works without them:

| Program | For | Package on Ubuntu |
|---|---|---|
| `pw-dump`, `pw-record` | The waveform, calls and app volumes, through PipeWire | `pipewire-bin` |
| `wpctl` | Volume and mute | `wireplumber` |
| `gsettings` | Keyboard shortcuts | `libglib2.0-bin` |
| `zenity` or `kdialog` | Choosing a background picture | `zenity` or `kdialog` |

## Install

Download [skylight-linux-x86_64.tar.gz](https://github.com/COPPSARY/skylight/releases/latest/download/skylight-linux-x86_64.tar.gz),
then run this where you saved it. It installs for your user only, so no root is needed:

```sh
tar -xzf skylight-linux-x86_64.tar.gz
./skylight-linux-x86_64/install.sh
```

| Option | Does |
|---|---|
| `--no-startup` | Does not open it when you sign in |
| `--no-launch` | Does not open it now |

To check the download first:

```sh
curl -LO https://github.com/COPPSARY/skylight/releases/latest/download/SHA256SUMS.txt
sha256sum --check --ignore-missing SHA256SUMS.txt
```

## Update

Download the newer file and install it the same way. Your settings stay, and a running island
is replaced by the new one.

## Open at sign-in

It does, unless you turn off **Start when you sign in** in the settings, under **General**, or
install with `--no-startup`.

## Remove

```sh
./skylight-linux-x86_64/uninstall.sh
```

This also removes its keyboard shortcuts, and what it added to other tools' settings. Your own
settings are kept: add `--settings` to remove them too. If you no longer have the folder, download
and unpack the file again.

## What is different

It looks and works the same as on Windows, but the desktop keeps some things from it:

| | On Linux |
|---|---|
| Auto hide | It cannot see the windows of native Wayland apps. So it only hides by itself over X apps, and only for those in full screen. To keep it out of the way everywhere, choose **Always** for **Auto hide**, under **Island** |
| Glass | Clear instead of blurred, as no app may look at the screen |
| Screenshots | It cannot be left out of screenshots and screen sharing |
| Shortcuts | Added to the custom shortcuts of GNOME, and set there while Skylight is installed |
| Chat messages | No photo, and the desktop decides whether it shows a pop-up |
| Voice chat sign-in | Kept in a file only you can read, but not encrypted |
| Its own memory use | About 15 to 25 MB |

## Where things are

| What | Where |
|---|---|
| Programs | `~/.local/share/Skylight` |
| The `sky` command | `~/.local/bin/sky` |
| Entry in the app list | `~/.local/share/applications/skylight.desktop` |
| Opening at sign-in | `~/.config/autostart/skylight.desktop` |
| Settings | `~/.config/Skylight/settings.txt` |

`XDG_DATA_HOME` and `XDG_CONFIG_HOME` are followed if you set them.

## Problems

| What you see | What to do |
|---|---|
| `GLIBC_2.35 not found` | Your system is older than the download. [Build it yourself](#build-it-yourself) |
| The island is gone | Rest the pointer on the middle of the top edge, or press Ctrl+Alt+I. If that does not help, open Skylight from your apps |
| It covers a window or the clock | Set **Auto hide** to **Always**, under **Island** |
| The waveform is flat, or volume and calls do not work | Install the programs [above](#what-it-needs). Your sound has to run through PipeWire |
| Shortcuts do nothing | They need GNOME and `gsettings`. On another desktop, add a shortcut that runs `~/.local/share/Skylight/skylight --key 1`: 1 opens or closes, 2 is the next player, 3 plays or pauses |
| `sky` is not found | Sign out and in again, or add `~/.local/bin` to your `PATH` |

Something else? [Open an issue](https://github.com/COPPSARY/skylight/issues/new/choose), and say which
desktop you use and whether it runs on Wayland or X11.

## Build it yourself

You need a recent [Rust](https://rustup.rs) and a C compiler (`sudo apt install build-essential` on
Ubuntu). The Rust that comes with your system may be too old.

```sh
git clone https://github.com/COPPSARY/skylight.git
cd skylight
cargo build --release --workspace
./packaging/linux/install.sh
```

`./packaging/linux/uninstall.sh` removes it again. More in [Building](building.md).
