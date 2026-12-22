//! Keyboard shortcuts that work in every app.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Reads "Ctrl+Alt+I". Needs at least one of Ctrl, Alt or Win.
fn parse(text: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let (mut mods, mut key) = (HOT_KEY_MODIFIERS(0), None);
    for part in text.split('+').map(|p| p.trim().to_uppercase()) {
        match part.as_str() {
            "CTRL" => mods |= MOD_CONTROL,
            "ALT" => mods |= MOD_ALT,
            "WIN" => mods |= MOD_WIN,
            "SHIFT" => mods |= MOD_SHIFT,
            "SPACE" => key = Some(VK_SPACE.0 as u32),
            p if p.len() == 1 && p.as_bytes()[0].is_ascii_alphanumeric() => key = Some(p.as_bytes()[0] as u32),
            p => {
                let n: u32 = p.strip_prefix('F')?.parse().ok().filter(|n| (1..=24).contains(n))?;
                key = Some(VK_F1.0 as u32 + n - 1);
            }
        }
    }
    let strong = mods.0 & (MOD_CONTROL | MOD_ALT | MOD_WIN).0 != 0;
    key.filter(|_| strong).map(|k| (mods | MOD_NOREPEAT, k))
}

/// Registers `keys` as hotkeys 1, 2, 3… and returns those that failed, which
/// usually means another app has them.
pub fn set(window: HWND, keys: &[String]) -> Vec<String> {
    let mut taken = vec![];
    for (i, text) in keys.iter().enumerate().filter(|(_, t)| !t.is_empty()) {
        let done = parse(text).is_some_and(|(m, k)| unsafe { RegisterHotKey(Some(window), i as i32 + 1, m, k) }.is_ok());
        if !done {
            taken.push(text.clone());
        }
    }
    taken
}

pub fn clear(window: HWND, count: usize) {
    for i in 1..=count {
        let _ = unsafe { UnregisterHotKey(Some(window), i as i32) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_parse() {
        assert_eq!(parse("Ctrl+Alt+I"), Some((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'I' as u32)));
        assert_eq!(parse("win + shift + f5"), Some((MOD_WIN | MOD_SHIFT | MOD_NOREPEAT, VK_F5.0 as u32)));
        for bad in ["I", "Shift+I", "Ctrl+", "Ctrl+Alt+Nope", ""] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
