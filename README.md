<img src="crates/skylight/assets/logo.svg" alt="" width="88">

# Skylight

A lightweight, native island for the top of your Windows 11, macOS or Linux desktop.

One bar shows your music with a live waveform, and your AI usage limits. It opens
for synced lyrics, AI sessions and replies, builds, a focus timer, and
notifications from the apps you pick. Uses about 5 MB of memory at rest,
and 10 to 20 MB while you use it.

## Install

Download `SkylightSetup.exe` from the [latest release](https://github.com/COPPSARY/skylight/releases/latest) and open it. Do the same with a newer one
to update. To remove it, use "Installed apps" in the Windows settings. Windows may warn you,
because the programs are not signed.

Skylight was called Dynamic Islet before. Installing it replaces that version and keeps your
settings. The command for builds and tests is now `sky`.

The island then opens when you sign in. Turn that off in its settings, under General, or
install with `install.ps1 -NoStartup`. If you build it yourself, the scripts are in `packaging\windows`.
The zip does the same with scripts: unpack all of it and double-click `Install`. Keep the folder, as `uninstall.ps1` in it
removes the island again. Either way, what it added to other tools' settings goes too.

### Linux

Download `skylight-linux-x86_64.tar.gz` from the [latest release](https://github.com/COPPSARY/skylight/releases/latest),
for Ubuntu 22.04 or newer, and install it for your user. No root needed:

    tar -xzf skylight-linux-x86_64.tar.gz
    ./skylight-linux-x86_64/install.sh

Or build it yourself:

    cargo build --release --workspace
    ./packaging/linux/install.sh

It looks and works the same as on Windows, and opens when you sign in unless you add
`--no-startup`. `./packaging/linux/uninstall.sh` removes it again, with what it added to other tools' settings.

It is made for GNOME on Wayland, where it runs through XWayland, and needs PipeWire for sound
(`pw-dump`, `pw-record` and `wpctl`). The keyboard shortcuts are added to those of the desktop.
The desktop keeps some things from it:

- It cannot see the windows of native Wayland apps. So it only hides by itself over X apps, and
  only for those in full screen. To keep it out of the way everywhere, choose "Always" for "Auto hide"
  under Island in the settings.
- Glass is clear instead of blurred, as no app may look at the screen.
- It cannot be left out of screenshots and screen sharing.
- The sign-in of the voice chat app is kept in a file only you can read, but not encrypted.

### macOS

For macOS 13 or later. Download `skylight-macos.dmg` from the [latest release](https://github.com/COPPSARY/skylight/releases/latest),
open it, drag Skylight onto Applications and open it there. Apple has not checked the app, so macOS stops it
the first time: allow it in System Settings, under Privacy & Security, with "Open Anyway".

To build it yourself you need Rust and the Xcode command line tools (`xcode-select --install`).
Build the app, then move `dist/Skylight.app` to Applications and open it:

    packaging/macos/package.sh

`package.sh universal` builds for both Apple silicon and Intel, after
`rustup target add x86_64-apple-darwin aarch64-apple-darwin`. The app is signed for the Mac that
built it. To give it to others, set `SIGN` to a Developer ID identity and have Apple notarize the
result. `sky` is inside the app: add `Skylight.app/Contents/MacOS` to your `PATH`.

To remove it, run `Skylight.app/Contents/MacOS/skylight --disconnect`, which takes its entries out
of the AI tools' settings and turns off starting at login. Then quit it, delete the app, and delete
`~/Library/Application Support/Skylight`.

It is built from the same code, and looks and works the same, apart from this:

| | On macOS |
|---|---|
| Where it sits | On a Mac with a notch: below the menu bar in Island style, hanging from the camera in Notch style. At the top edge otherwise |
| Auto hide | Off at first, as app windows are nearly always under it |
| Shortcuts | Control+Option+I, M and P |
| Settings | Click the gear, or open the app again from Finder or Spotlight |
| Notifications from other apps | Not available. macOS does not let an app read them |
| Volume for each app | Not available. The main volume and the output can be changed |
| Players | The one macOS names as "now playing", not a list of all of them |
| Mute in a call | Mutes the microphone for every app |
| Glass | Uses the system's blur, so the blur and colour strength sliders do not change it |
| Hide from screenshots | Newer screen recorders may show the island anyway |
| Memory | A click opens Activity Monitor |
| Its own memory use | About 10 to 20 MB, and 4 MB more while there is a song to show |

macOS asks before the app may see Bluetooth devices, and may ask before it listens to what is
playing to draw the level bars (macOS 14.2 or later). Saying no only turns that part off. The
chat app sign-in is kept in your keychain.

Apple offers no public way to read what another app is playing. Skylight reads it through a
private system interface, with a small library run by `/usr/bin/perl`. A future macOS may
close this, and the music card would then stay empty.

To save memory, that reader runs only while something is playing sound or there is a song to
show.

## Use

| Do this | To |
|---|---|
| Hover | Open it. Move away to close |
| Two fingers up, or wheel up, while over it | Close it. Again hides it |
| Touch the top edge of the screen where it was | Bring it back |
| Scroll sideways, or drag it, while it is open | Switch activity, back and forth |
| Click the song title | Go to the app that is playing |
| Click the gear beside the open island, or open the app again from the Start menu | All settings |
| Right-click | Quick settings, all settings, and quit |

The island hides while an app window is where it sits, such as a maximized browser, and
clicks go to the app. To call it back, rest the pointer on the middle of the top edge for a moment, or
press Ctrl+Alt+I. Under Island in the settings you can turn this off, keep it hidden
always, use only the shortcut, or silence alerts while it is hidden.

## Look

Open the island and click the gear beside it. Everything you change shows on the island at once.

- **Themes:** plain colours, three kinds of glass, or your own picture. Each has its own
  colour, blur, tint, outline, light and corners to adjust.
- **Style:** a floating island, or a notch joined to the edge of the screen.
- **Movement:** it stretches when you pull it and springs back. One swipe moves one card, or
  several if you choose so. If animations are switched
  off in Windows, turn them on here for the island only.

Glass blurs what is behind the island. To see that without seeing itself, the island is
left out of screenshots and screen sharing while a glass theme is on.

## On a Mac with a notch

Choose **Settings → Island → Style → Notch** and Skylight hangs from the camera housing, with the
same cards as on Windows. At rest only the camera shows. **Notch layout** says where the closed
bar goes:

- **Below** (the default): the same bar as on Windows, moved down to sit under the camera.
- **Split:** music on the left of the camera and AI usage on the right, in the menu bar row,
  both sides the same length. It opens into one card with the player on the left and the AI
  tools on the right, and never gets narrower than the bar. A question from a tool, or news
  from one, takes the whole card. **Split bar** says how long the closed bar is:
  - **Short** (the default): the small pill spread round the camera, with the artwork and level
    bars on one side and the mark of one AI tool, with how much it has used, on the other.
  - **Long:** the song's name, and each AI tool by name.

So that it reads as one with the camera, the island is black there whatever theme is chosen:
all over while closed, and at the top while open, fading into the theme below.

The black body reaches the top of the screen, so where a bar or card is wider than the camera
it covers that part of the menu bar while it shows. Split covers more of that row, and Long
more than Short, so it can hide the ends of long menus and some status icons.

With the **Island** style, or on a screen without a notch, none of this applies.

## Alerts

A short alert shows when you plug in or unplug, when the battery is low, when energy saver
or the power mode changes, and when a Bluetooth device connects or leaves, with its
battery level if it tells one.

## Memory

Swipe to it in the open island for the total and the four largest apps. It shows beside the
bar, as a chip and how full it is, only when memory runs low, or always if you prefer. Click it
for the task manager.

## Lyrics

When a song has synced lyrics, a speech bubble appears beside its title. Click it, or
the two lines at the bottom, for the whole song. On a Mac's split card the words go beside
the player, in place of the AI tools until you close them. Scroll to read ahead and it
returns to the song by itself. Click a line to jump there.

## AI usage

The bar shows how much of the 5-hour limit each tool has used, as a percentage, or as a
ring if you turn **Show usage as numbers** off. Open it for the
weekly limit and a list of sessions. When a session finishes, a preview of its
reply appears. Hover to read it all.

### Answer from the island

- **Questions:** when a tool gives you choices, they appear as buttons. Click one, tick several
  where that is allowed, or write something else.
- **Permission:** allow or deny a command, or approve a plan. The whole text is shown, and the
  island never allows anything without your click.
- **Replies:** open a finished session, click "Reply", write, and press Enter. Esc stops writing.

You can always answer in the tool itself instead. Some tools show their own prompt only after the
island lets go, which it does when you switch to that window, close the island, or wait a while.

What works depends on the tool:

| | Hooked tool | Tool that keeps logs | Third tool |
|---|---|---|---|
| Usage limits | Yes | Yes | No |
| Questions | Yes | Yes | Yes |
| Permission | Yes | Yes | Commands, if you turn it on |
| Replies | For an hour | While it is open | For 20 seconds, longer once you open the reply |

The third tool does not tell when it needs permission. "Approve commands here" under "AI tools" therefore
asks before every command, even those it would run by itself. It is off until you turn it on.

The third tool counts as busy while the island waits for your reply, which is why that time is short.

### Connecting

The island connects to every tool it finds when it opens. It adds a few entries to that tool's own
settings, after saving a copy of the file. "AI tools" in the settings shows each tool by name.

The tool that keeps logs runs nothing of others until you agree: type `/hooks` in it once and trust
Skylight. Its usage and replies work without that. The hooked tool's usage appears after your next
message in a terminal.

To disconnect a tool, right-click, then "AI tools", and turn it off. That removes the entries, and
it stays off.

"Show AI usage" on the same page takes usage out of the bar.

## Players and sound

Music apps win over web browsers, so a video does not replace your song. Under
the controls is an icon for every player: click one to switch to it. The last
button lists everything that makes sound, with a volume for each app. The star
marks your favourite, which wins whenever it plays. A browser counts as one
player, however many tabs are playing.

## Builds and tests

Put `sky` in front of a command:

    sky cargo test

It runs as usual, with the same output and exit code, and the island shows when it
passes or fails. Only the program and one plain word after it are shown, since
arguments can hold secrets.

## Focus timer

Its card is on the island to start it from: open the island, swipe to it and press play, for
25 minutes of work, then a 5 minute break, and round again. **Add to island** (or **Add to
notch**) under Focus timer in settings takes the card off or puts it back, as does **Show focus
timer** in the right-click menu. Settings can change both lengths, and pause your music during breaks.

## Shortcuts

| Press | To |
|---|---|
| Ctrl+Alt+I | Open or close |
| Ctrl+Alt+M | Show the next player |
| Ctrl+Alt+P | Play or pause |

Change them under "Shortcuts" in settings, which also says when another app already
uses one.

## Calls

While an app uses your microphone, a small microphone sits beside the bar. Open it
for the time, the app's volume, and a mute button. Mute turns off the microphone
itself, so the calling app may still show you as unmuted. It is turned on again when
the call ends. Settings can turn this off.

### Who is talking

If your voice chat app supports it, the island can show the server's picture instead of
the microphone, and the face of whoever talks, for as long as they do. A red mark shows
that you are muted or deafened. Open it for everyone in the call, with mute and deafen.

Your first call shows a Connect button; click it, then click Authorize in the chat app. It is also
under "Calls" in settings. It needs the chat app's desktop version, not the one in a browser.
Without it, calls look as described above.

Discord gives apps it has not approved to their testers only. If it does not let you in, the island
shows **Set up**. That opens a guide with moving drawings of where to click, which takes a few
minutes, once, and is free:

1. **Make a Discord app** on the [developer site](https://discord.com/developers/applications).
2. **Copy its ID.** Come back to the settings, and it is filled in by itself.
3. **Change two settings** on the app's **OAuth2** page: turn on **Public Client** and add the
   redirect `http://127.0.0.1`, then save.
4. **Connect**, and click Authorize in Discord.

The app belongs to your account, so you should be let in as it is. If you are not, add yourself
under **App Testers** on the developer site.

## Notifications

Nothing from other apps is shown until you pick them under "Alerts" in
settings. The system may still show its own banner as well.

### Messages from a chat app

Of a supported chat app the island shows the photo, the name and "Sent a message", never the text.
It reads what the app hands to Windows, so notifications have to stay on, without their pop-up:

1. In the chat app's notification settings, turn on **Desktop notifications** and
   **Use Windows notifications**.
2. Turn the app on under "Alerts" in settings.
3. Click **Hide the pop-up** below it. In the Windows settings that open, click the app, turn off
   **Show notification banners** and leave **Show notifications in notification center** on.

On Linux there is no photo, and the desktop decides whether it shows a pop-up. macOS does not allow it.

## Privacy

Replies of finished sessions, questions, and commands waiting for your permission, go from the
tool to the island on this PC only. What you write back goes only to the tool you answer. All of it
is kept in memory, never saved. Prompts and account tokens are never passed on. Settings can turn reply text off, or hide
the island from screen sharing.

The voice chat app tells the island who is in your channel and who is talking. This is
never saved, and the island does not hear or record the call. Pictures come from the
chat service. The sign-in is kept encrypted for your Windows account, or in your keychain on a
Mac, until you turn this off or uninstall. On Linux it is a file only you can read, not
encrypted.

While the second step of its setup guide is open, coming back to the settings window looks at the
clipboard once for an app ID, which is a long number. Anything else is ignored and never kept.

For glass, the island looks at the part of the screen behind it. That picture is blurred, kept
in memory only, and replaced many times a second.

The text of a chat message is dropped as its notification is read, and is neither shown nor saved.
The photo of who wrote comes from a file of the chat app on this PC, which the list of
notifications that Windows keeps points to. Nothing is sent anywhere.

Synced lyrics send the song title, artist and length to an online lyrics
service. Turn them off in settings. Titles from a web
browser are not sent unless you made the browser your favourite player.

## Build

On Windows it needs Rust (MSVC toolchain) and the Windows 11 SDK. On Linux it needs Rust and a C
compiler. On a Mac it needs Rust and the Xcode command line tools.

    cargo build --release --workspace
    target\release\skylight.exe

What differs between the systems has its own folder, with the same file names in each. All else is shared:

| Folder | For |
|---|---|
| `crates/skylight/src/windows`, `src/linux`, `src/mac` | Windows, drawing, sound, keys and start-up of the island |
| `crates/skylight-hook/src/windows`, `src/linux`, `src/mac` | How the helper programs reach the island |
| `packaging/windows`, `packaging/linux`, `packaging/macos` | Installing, removing and packing |
| `crates/skylight-compose` | Linux only: does the part of the Windows compositor that the island uses |
| `crates/skylight-mac` | macOS only: offers the Windows calls that the island uses, on Core Animation and AppKit |

## Contributing

Bug reports, ideas and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) tells how.
Report security problems privately, as [SECURITY.md](SECURITY.md) describes.

## License

[MIT](LICENSE). The fonts, Inter and Noto Sans Khmer, are under the SIL Open Font License, whose text is
beside them in `crates/skylight/assets`.

Names and marks of other products belong to their owners. Skylight is not made or endorsed by them.
