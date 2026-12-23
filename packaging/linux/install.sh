#!/bin/sh
# Installs for the current user on Linux. No root needed.
# Uses the programs beside this script, or else the ones just built.
# When it opens, the island connects to your AI tools by adding entries to
# their settings files. Its settings can undo that.
# Opens at sign-in, unless that was turned off in the island or with --no-startup.
set -eu
startup=yes launch=yes
for a in "$@"; do
    case $a in
        --no-startup) startup=no ;;
        --no-launch) launch=no ;;
        *) echo "Usage: install.sh [--no-startup] [--no-launch]" >&2; exit 2 ;;
    esac
done
here=$(cd "$(dirname "$0")" && pwd)
from=$here
[ -x "$from/skylight" ] || from=$here/../../target/release
for f in skylight skylight-hook sky; do
    [ -x "$from/$f" ] || { echo "$f is missing. Run: cargo build --release --workspace" >&2; exit 1; }
done
for tool in pw-dump pw-record wpctl gsettings; do
    command -v "$tool" >/dev/null || echo "Note: $tool is not installed, so what needs it will not work."
done
data=${XDG_DATA_HOME:-$HOME/.local/share}
config=${XDG_CONFIG_HOME:-$HOME/.config}
to=$data/Skylight
autostart=$config/autostart/skylight.desktop
mkdir -p "$to" "$data/applications" "$HOME/.local/bin"
# Ask a running island to leave, so it starts again as the new one.
"$from/skylight" --quit || true
sleep 1
for f in skylight skylight-hook sky; do
    # Replaced, not written over: an old copy may still be running.
    rm -f "$to/$f"
    cp "$from/$f" "$to/$f"
done
# The drawing, as many desktops cannot read the Windows icon.
icon=$here/logo.svg
[ -f "$icon" ] || icon=$here/../../crates/skylight/assets/logo.svg
cp "$icon" "$to/logo.svg"
ln -sf "$to/sky" "$HOME/.local/bin/sky"
entry() {
    printf '[Desktop Entry]\nType=Application\nName=Skylight\nComment=An island for the top of the desktop\nExec="%s"\nIcon=%s\nStartupWMClass=Skylight\nCategories=Utility;\n' "$to/skylight" "$to/logo.svg"
}
entry > "$data/applications/skylight.desktop"
settings=$config/Skylight/settings.txt
[ -f "$settings" ] || settings="$config/Dynamic Islet/settings.txt"
if [ -f "$settings" ] && grep -Eq '^[[:space:]]*start_with_windows[[:space:]]*=[[:space:]]*no' "$settings"; then
    startup=no
fi
if [ $startup = yes ]; then
    mkdir -p "$config/autostart"
    { entry; echo "X-GNOME-Autostart-enabled=true"; } > "$autostart"
else
    rm -f "$autostart"
fi
if [ $launch = yes ]; then
    # On its own, so closing this terminal does not close the island.
    systemd-run --user --quiet --collect --slice=app.slice -p KillMode=process "$to/skylight" 2>/dev/null ||
        nohup "$to/skylight" >/dev/null 2>&1 &
fi
echo "It connects to your AI tools through their settings files. Turn that off under AI tools."
echo "Installed to $to. The sky command is in ~/.local/bin."
[ $startup = no ] || echo "It opens when you sign in. Turn that off in its settings, under General."
