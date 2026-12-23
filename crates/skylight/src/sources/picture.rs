//! The user's own picture for the background.

use super::{post, Event};
use crate::config::Config;
use std::path::{Path, PathBuf};

#[cfg_attr(windows, path = "../windows/sources/picture.rs")]
#[cfg_attr(target_os = "macos", path = "../mac/sources/picture.rs")]
#[cfg_attr(target_os = "linux", path = "../linux/sources/picture.rs")]
mod os;
use os::{ask, load};

/// Longest side in pixels. The island is never larger on a normal display.
const SIDE: u32 = 1100;
/// Larger files are not copied.
const HEAVY: u64 = 40 * 1024 * 1024;

/// Premultiplied BGRA.
pub struct Picture {
    pub path: String,
    pub pixels: Vec<u8>,
    pub size: (u32, u32),
}

/// Reads a picture in the background and posts it.
pub fn open(path: String) {
    std::thread::spawn(move || {
        os::ready(false);
        post(Event::Picture(load(&path).map(Box::new).map_err(|_| "This picture could not be opened".into())));
    });
}

/// Lets the user choose a file, keeps a copy and posts it. Not choosing
/// anything posts nothing.
pub fn choose() {
    std::thread::spawn(|| {
        os::ready(true);
        let Ok(file) = ask() else { return };
        // Reads it first, so a broken file never replaces a good one.
        let done = load(&file.to_string_lossy()).map_err(|_| "This picture could not be opened".to_string());
        post(Event::Picture(done.and_then(|p| keep(&file).map(|path| Box::new(Picture { path, ..p })))));
    });
}

/// Copies the file beside the settings, so moving the original changes nothing.
fn keep(file: &Path) -> std::result::Result<String, String> {
    let folder = Config::path().with_file_name("backgrounds");
    let copy = || -> std::io::Result<PathBuf> {
        if std::fs::metadata(file)?.len() > HEAVY {
            return Err(std::io::Error::other("it is larger than 40 MB"));
        }
        std::fs::create_dir_all(&folder)?;
        let to = folder.join(file.file_name().unwrap_or_default());
        if to != file {
            std::fs::copy(file, &to)?;
        }
        Ok(to)
    };
    copy().map(|p| p.to_string_lossy().into_owned()).map_err(|e| format!("The picture was not saved: {e}"))
}

/// Deletes the copy of a picture that is not used any more.
pub fn forget(path: &str) {
    if Path::new(path).parent() == Some(&Config::path().with_file_name("backgrounds")) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_app_icon_and_refuses_text() {
        os::ready(false);
        let here = env!("CARGO_MANIFEST_DIR");
        let p = load(&format!("{here}/assets/app.ico")).unwrap();
        assert!(p.size.0 > 0 && p.pixels.len() == (p.size.0 * p.size.1 * 4) as usize);
        assert!(load(&format!("{here}/Cargo.toml")).is_err());
        assert!(load("nowhere.png").is_err());
    }
}
