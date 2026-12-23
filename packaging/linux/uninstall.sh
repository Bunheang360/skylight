#!/bin/sh
# Removes the app for the current user. Settings are kept unless --settings.
set -eu
data=${XDG_DATA_HOME:-$HOME/.local/share}
config=${XDG_CONFIG_HOME:-$HOME/.config}
to=$data/Skylight
if [ -x "$to/skylight" ]; then
    "$to/skylight" --quit || true
    sleep 1
    # Takes our entries out of the AI tools' settings, removes the keyboard
    # shortcuts, and ends the voice chat sign-in.
    "$to/skylight" --disconnect || true
fi
rm -f "$config/autostart/skylight.desktop" "$data/applications/skylight.desktop"
[ "$(readlink "$HOME/.local/bin/sky" || true)" != "$to/sky" ] || rm -f "$HOME/.local/bin/sky"
for f in skylight skylight-hook sky logo.svg; do rm -f "$to/$f"; done
rmdir "$to" 2>/dev/null || true
if [ "${1:-}" = "--settings" ]; then
    for f in settings.txt usage.json; do rm -f "$config/Skylight/$f"; done
fi
echo Removed.
