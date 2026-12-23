//! The picture in a notification. Windows hands other programs only its text,
//! but keeps the whole of it in a list of its own, where the picture is a path.

use crate::sources::media::{decode, Art};
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::{Path, PathBuf};
use windows::core::{Result, HSTRING};
use windows::Storage::StorageFile;
use windows::Storage::Streams::RandomAccessStreamReference;

// The SQLite that comes with Windows.
#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "C" {
    fn sqlite3_open_v2(file: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, time: c_int) -> c_int;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, size: c_int, all: *mut *mut c_void, rest: *mut *const c_char) -> c_int;
    fn sqlite3_bind_int64(ask: *mut c_void, at: c_int, value: i64) -> c_int;
    fn sqlite3_step(ask: *mut c_void) -> c_int;
    fn sqlite3_column_blob(ask: *mut c_void, at: c_int) -> *const u8;
    fn sqlite3_column_bytes(ask: *mut c_void, at: c_int) -> c_int;
    fn sqlite3_finalize(ask: *mut c_void) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
}

const READ_ONLY: c_int = 1;
const ROW: c_int = 100;

/// The photo of who wrote the notification with this number.
pub fn photo(id: u32, side: u32) -> Option<Art> {
    let path = path(&content(id)?)?;
    let read = || -> Result<Art> {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_path()))?.join()?;
        decode(&RandomAccessStreamReference::CreateFromFile(&file)?.into(), side)
    };
    read().ok()
}

/// A notification as its app sent it.
fn content(id: u32) -> Option<String> {
    let file = Path::new(&std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db");
    let file = CString::new(file.to_str()?).ok()?;
    let sql = c"select Payload from Notification where Id = ?1 and Type = 'toast'";
    let (mut db, mut ask) = (std::ptr::null_mut(), std::ptr::null_mut());
    unsafe {
        let mut got = None;
        if sqlite3_open_v2(file.as_ptr(), &mut db, READ_ONLY, std::ptr::null()) == 0 {
            sqlite3_busy_timeout(db, 200);
            if sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut ask, std::ptr::null_mut()) == 0 {
                sqlite3_bind_int64(ask, 1, id.into());
                if sqlite3_step(ask) == ROW {
                    let (start, size) = (sqlite3_column_blob(ask, 0), sqlite3_column_bytes(ask, 0));
                    if !start.is_null() && size > 0 {
                        got = Some(String::from_utf8_lossy(std::slice::from_raw_parts(start, size as usize)).into_owned());
                    }
                }
            }
            sqlite3_finalize(ask);
        }
        // Even one that could not be opened has to be closed.
        sqlite3_close(db);
        got
    }
}

/// Where the round picture is, if it is where a chat app keeps such pictures.
fn path(content: &str) -> Option<PathBuf> {
    let image = content.split("<image").skip(1).filter_map(|p| p.split('>').next()).find(|p| p.contains("appLogoOverride"))?;
    let src = image.split("src=\"").nth(1)?.split('"').next()?;
    let path = src.strip_prefix("file:///")?.replace('/', "\\").replace("&apos;", "'").replace("&amp;", "&");
    let low = path.to_lowercase();
    let (folder, name) = low.rsplit_once('\\')?;
    // On a drive of this PC, not on a server.
    let local = low.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && low[1..].starts_with(":\\");
    let safe = local && !low.contains("..") && folder.ends_with(r"\tdata\temp") && name.ends_with(".png");
    safe.then(|| path.into())
}

#[cfg(test)]
mod tests {
    use super::path;

    #[test]
    fn only_photos_of_the_chat_app_are_opened() {
        let toast = |src: &str| format!(
            r#"<toast><visual><binding><image placement="appLogoOverride" hint-crop="circle" src="{src}"/><text>A src="x"</text></binding></visual></toast>"#
        );
        let good = path(&toast("file:///C:\\Users\\A &amp; B\\Chat/tdata/temp/ab12.png")).unwrap();
        assert_eq!(good.to_str(), Some(r"C:\Users\A & B\Chat\tdata\temp\ab12.png"));
        for bad in [
            r"file:///C:\Users\A\secret.png", r"file:///C:\x\tdata\temp\..\..\a.png", r"file:///C:\x\tdata\temp\a.exe",
            r"file://server\share\tdata\temp\a.png", r"file:///\\server\tdata\temp\a.png", "https://x.example/tdata/temp/a.png", "",
        ] {
            assert_eq!(path(&toast(bad)), None, "{bad}");
        }
        assert_eq!(path("<toast><text>hello</text></toast>"), None);
    }
}
