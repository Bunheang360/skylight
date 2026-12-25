# Plugins

[← Back to the README](../README.md) · [User guide](guide.md) · [Windows](windows.md) · [macOS](macos.md) · [Linux](linux.md)

A plugin adds a card of its own to the island. It is a folder with a small program in any language.
Skylight runs the program now and then, reads the card it prints, and draws it in your theme.

- [Use one](#use-one)
- [Is it safe?](#is-it-safe)
- [Make one](#make-one)
- [plugin.json](#pluginjson)
- [Its logo](#its-logo)
- [The card](#the-card)
- [Buttons](#buttons)
- [An app as its own plugin](#an-app-as-its-own-plugin)
- [Limits](#limits)
- [Problems](#problems)

## Use one

1. In the settings, under **Plugins**, click **Open the plugins folder**.
2. Put the folder of the plugin in it.
3. Come back to that page and turn the plugin on.
4. Open the island and swipe sideways to find its card. With several plugins, scroll up or down on it for the others.

| System | Plugins folder |
|---|---|
| Windows | `%APPDATA%\Skylight\plugins` |
| macOS | `~/Library/Application Support/Skylight/plugins` |
| Linux | `~/.config/Skylight/plugins` |

Two to try are in [examples/plugins](../examples/plugins). Both need [Python](https://www.python.org).

## Is it safe?

A plugin is a program made by someone else, and **can do all that you can**: read your files, and use the
internet. Skylight does not check or limit it. Read it, or trust who made it, before you turn it on.

- Every plugin is off until you turn it on. The switch shows the command it runs.
- If that command changes, the plugin is off again until you agree to the new one. Skylight does **not** notice
  when the files of the plugin change.
- Its card always says "Plugin" and the plugin's name at the top. One that asks for a password or for
  permission does not speak for Skylight.

## Make one

Make a folder `my-plugin` in the plugins folder, with two files. `plugin.json`:

```json
{ "name": "My plugin", "command": ["python", "main.py"], "interval": 30 }
```

And `main.py`:

```python
import json
print(json.dumps({"title": "It works", "text": "My first card"}))
```

Turn it on in the settings, and swipe to it on the open island.

## plugin.json

| Name | What | |
|---|---|---|
| `command` | The program and its arguments, as a list. It is not run through a shell | Needed |
| `name` | What it is called on its card and in the settings | The name of the folder |
| `interval` | Seconds from one run to the next, from 5 to 86400 | 60 |
| `description` | What it does, in one short line | |
| `author` | Who made it | |
| `version` | Such as `1.0` | |
| `website` | An address that starts with `https://`. The arrow in the settings opens it | |

The last four are only shown in the settings. Nobody checks that they are true.

The program starts in the folder of the plugin. If it has a `/` in it, such as `./run.sh`, it is looked for
there, and otherwise where your system looks for programs. On macOS that includes the folders of Homebrew.

Python is often `python` on Windows and `python3` elsewhere, so `command` can also be one list for each system:

```json
"command": {
  "windows": ["python", "main.py"],
  "macos": ["python3", "main.py"],
  "linux": ["python3", "main.py"]
}
```

On a system that is left out, the plugin cannot be turned on. The command has to fit on its line in the
settings, about 60 characters. Put more than that in a script.

## Its logo

Put a `logo.png` in the folder of the plugin. It is shown in the settings and on the card. Make it square, such
as 256 by 256 pixels. Up to 1024 pixels on a side and 1 MB are read. Where it is see-through, a dark tile shows.

If the card has an `icon` as well, that sits on the corner of the logo, to tell how things are.

## The card

The program prints one JSON object and ends. All of these can be left out:

| Name | What |
|---|---|
| `title` | The large line |
| `text` | A line in colour below it |
| `lines` | Up to 2 smaller lines |
| `icon` | `alert`, `bell`, `bolt`, `check`, `cross`, `drop`, `gauge`, `leaf`, `note`, `phone`, `photo`, `repeat`, `star` or `timer` |
| `color` | Such as `"#30d158"`. Dark ones are made lighter |
| `actions` | Up to 3 [buttons](#buttons) |
| `live` | `true` puts it on the closed island too. Use it only while something is going on |
| `bar` | What the closed island says in its small form, in place of the title |
| `hidden` | `true` when there is nothing to show now |

## Buttons

```json
"actions": [{ "id": "open", "label": "Open" }]
```

When one is clicked, the program runs at once, with the button's `id` in the environment variable
`SKYLIGHT_ACTION`. It can print a new card. If it prints nothing, it is run again without the button, to
see what changed.

These are always set as well: `SKYLIGHT_PLUGIN_ID`, the name of the folder, and `SKYLIGHT_PLUGIN_DIR`, where it is.

## An app as its own plugin

An app that is installed anyway can print its card itself. Its plugin is then a `plugin.json` and a logo, and
needs no Python:

```json
{ "name": "Skylight Control", "command": ["../../../../Local/SkylightControl/skylight-control.exe", "card"], "interval": 10 }
```

[Skylight Control](https://github.com/COPPSARY/skylight-control), a control panel for ASUS laptops, does this:

- `skylight-control card` asks the Skylight Control that runs, prints the card and ends.
- With `SKYLIGHT_ACTION` set to `set mode silent`, the same command does that and prints nothing, so Skylight asks for a new card.
- When it is not running, it prints `{"hidden": true}`, and there is no card.
- A switch in its own settings writes the `plugin.json`. The user still has to turn the plugin on in Skylight.

The card then changes along with the app, and updates come the way the app gets them. As long as the command
stays the same, the plugin stays on.

### Alerts

A card is only asked for now and then. An app that runs can also tell something at once, as a short alert on the
island. It writes one line of JSON to the pipe `\\.\pipe\skylight`, or on macOS and Linux to the socket that
`skylight-hook` uses:

```json
{ "kind": "alert", "from": "skylight-control", "about": "mode", "title": "Silent", "text": "Mode", "icon": "moon" }
```

| Name | What | |
|---|---|---|
| `from` | The folder of its plugin, which has to be turned on | Needed |
| `title` | What happened, in a word or two | Needed |
| `text` | A few more words | |
| `about` | What it is about. The next one about the same takes its place | |
| `icon`, `color` | As on a card. Also `balance`, `battery`, `download`, `keyboard`, `mic`, `mic-off`, `moon`, `plug`, `screen` and `sun` | |
| `level` | 0 to 100, as a bar | |
| `action` | What a click does, as the `id` of a button | |

Skylight answers `shown`. With no answer the plugin is off, or Skylight is not there or too old, so the app shows it
by itself. With `power` as `about`, its `text` joins the alert of the charger. With `mode`, Skylight does not tell of the
power mode as well.

## Limits

- A run is stopped after 10 seconds, or 64 KB of output.
- What a run starts ends with it. Only what a button opened, such as a browser, stays.
- If it fails, it is tried again later and later, up to 10 minutes. After 3 failures in a row its card goes away.
- Long text is cut, and characters that hide or reorder text show as □.

## Problems

The settings say below its name why a plugin failed. To see more, run its command yourself in its folder.

| It says | What to do |
|---|---|
| Could not start | The program is not installed, or not found. Try its command in a new terminal |
| Failed with code … | The program ended with an error. Code 9009 on Windows means Python is not installed |
| What it printed is not a card | It has to print one JSON object and nothing else |
| Its command is too long to show here | Put the command in a script, and run that |
