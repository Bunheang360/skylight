//! "Start when you sign in" through a desktop entry in the autostart folder.

use std::path::PathBuf;

fn entry() -> PathBuf {
    crate::boot::folder("XDG_CONFIG_HOME", ".config").join("autostart/skylight.desktop")
}

pub fn enabled() -> bool {
    std::fs::read_to_string(entry()).is_ok_and(|t| {
        !t.lines().any(|l| matches!(l.trim(), "Hidden=true" | "X-GNOME-Autostart-enabled=false"))
    })
}

/// Only called when the user clicks the switch.
pub fn set(on: bool) {
    if !on {
        let _ = std::fs::remove_file(entry());
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    // The installer puts it there.
    let icon = exe.with_file_name("logo.svg");
    // Quoting as desktop entries want it.
    let exe = exe.to_string_lossy().replace('\\', "\\\\\\\\").replace('"', "\\\\\"").replace('$', "\\\\$").replace('`', "\\\\`");
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=Skylight\nExec=\"{exe}\"\nIcon={}\nX-GNOME-Autostart-enabled=true\n",
        icon.display()
    );
    let file = entry();
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let _ = std::fs::write(file, text);
}
