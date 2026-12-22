//! Who an app is: its program file, readable name and icon.

use super::media::{accent, Art};
use std::collections::HashMap;
use std::sync::Arc;
use windows::core::{Interface, Result, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_FileDescription;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;

/// Program file of a running process.
pub fn exe(pid: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        read.ok()?;
    }
    Some(String::from_utf16_lossy(&path[..len as usize]))
}

/// Lower-case program name without folder or ending.
pub fn stem(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).into()
}

/// True when the app id `id` names the program `stem`. Ids look like
/// `Player.exe`, `Browser.UserData.Profile1` or `Maker.App_1ab2!Player`.
pub fn belongs(id: &str, stem: &str) -> bool {
    !stem.is_empty() && id.to_lowercase().split(['.', '!', '_', '\\', '/']).any(|part| part == stem)
}

/// Installed web browsers: registered name and program name, lower case.
pub struct Browsers(Vec<(String, String)>);

impl Browsers {
    pub fn load() -> Self {
        let mut all = vec![];
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            for name in children(root, "SOFTWARE\\Clients\\StartMenuInternet") {
                let key = format!("SOFTWARE\\Clients\\StartMenuInternet\\{name}\\shell\\open\\command");
                let command = text(root, &key).unwrap_or_default();
                let path = command.trim_start_matches('"').split('"').next().unwrap_or("");
                all.push((name.to_lowercase(), stem(path)));
            }
        }
        Self(all)
    }

    pub fn has(&self, id: &str) -> bool {
        let lower = id.to_lowercase();
        // Some browsers use an opaque id that is part of their registered name.
        self.0.iter().any(|(name, stem)| belongs(id, stem) || (lower.len() > 7 && name.contains(&lower)))
    }
}

fn children(root: HKEY, path: &str) -> Vec<String> {
    let mut found = vec![];
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key).is_err() {
            return found;
        }
        let mut name = [0u16; 256];
        for i in 0.. {
            let mut len = name.len() as u32;
            if RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                break;
            }
            found.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        let _ = RegCloseKey(key);
    }
    found
}

fn text(root: HKEY, path: &str) -> Option<String> {
    let mut value = [0u16; 1024];
    let mut size = size_of_val(&value) as u32;
    unsafe {
        RegGetValueW(
            root, &HSTRING::from(path), PCWSTR::null(), RRF_RT_REG_SZ, None,
            Some(value.as_mut_ptr() as _), Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    Some(String::from_utf16_lossy(&value).trim_end_matches('\0').into())
}

#[derive(Clone)]
pub struct Face {
    pub name: String,
    pub icon: Option<Arc<Art>>,
}

/// Names and icons, looked up once per app.
pub struct Faces {
    side: u32,
    known: HashMap<String, Face>,
}

impl Faces {
    /// `side` is the icon size in pixels.
    pub fn new(side: u32) -> Self {
        Self { side, known: HashMap::new() }
    }

    /// `path` is the program file, when it is known.
    pub fn get(&mut self, id: &str, path: Option<&str>) -> Face {
        if let Some(face) = self.known.get(id) {
            return face.clone();
        }
        let store = format!("shell:AppsFolder\\{id}");
        let packaged = id.contains('!');
        let order = if packaged { [Some(store.as_str()), path] } else { [path, Some(store.as_str())] };
        let found = order.into_iter().flatten().find_map(|p| look(p, self.side).ok());
        let certain = found.is_some();
        let face = found.unwrap_or_else(|| Face { name: plain(id), icon: None });
        // Try again later if the program was not running yet.
        if certain {
            self.known.insert(id.into(), face.clone());
        }
        face
    }
}

/// Best guess from the id alone.
fn plain(id: &str) -> String {
    let name = stem(id.rsplit('!').next().unwrap_or(id));
    let name = name.split('.').next().unwrap_or("");
    name.chars().take(1).flat_map(char::to_uppercase).chain(name.chars().skip(1)).collect()
}

fn look(path: &str, side: u32) -> Result<Face> {
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let take = |raw: PWSTR| {
            let s = raw.to_string().unwrap_or_default();
            CoTaskMemFree(Some(raw.0 as _));
            s
        };
        let described = item.GetString(&PKEY_FileDescription).map(take).unwrap_or_default();
        let name = if described.trim().is_empty() {
            take(item.GetDisplayName(SIGDN_NORMALDISPLAY)?)
        } else {
            described
        };
        let bitmap = item
            .cast::<IShellItemImageFactory>()?
            // Twice the size, so drawing it smooths the edges.
            .GetImage(SIZE { cx: side as i32 * 2, cy: side as i32 * 2 }, SIIGBF_ICONONLY)?;
        let icon = pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        Ok(Face { name: name.trim_end_matches(".exe").into(), icon: icon.map(Arc::new) })
    }
}

unsafe fn pixels(bitmap: HBITMAP) -> Option<Art> {
    unsafe {
        let mut info = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as _));
        let (w, h) = (info.bmWidth, info.bmHeight);
        if w <= 0 || w != h {
            return None;
        }
        let mut head = BITMAPINFO::default();
        head.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32,
            ..Default::default()
        };
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let rows = GetDIBits(dc, bitmap, 0, h as u32, Some(pixels.as_mut_ptr() as _), &mut head, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        // Some icons come with plain instead of premultiplied alpha.
        if pixels.as_chunks::<4>().0.iter().any(|p| p[..3].iter().any(|v| *v > p[3])) {
            for p in pixels.as_chunks_mut::<4>().0 {
                let alpha = p[3] as u16;
                p[..3].iter_mut().for_each(|v| *v = (*v as u16 * alpha / 255) as u8);
            }
        }
        let accent = accent(&pixels);
        (rows == h).then_some(Art { pixels, side: w as u32, accent })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_match_their_program() {
        for (id, stem) in [
            ("Player.exe", "player"),
            ("Browser.UserData.Profile1", "browser"),
            ("Maker.PlayerApp_1ab2!Player", "player"),
            ("C:\\Apps\\Player.exe", "player"),
        ] {
            assert!(belongs(id, stem), "{id}");
        }
        assert!(!belongs("Player.exe", "play"));
        assert!(!belongs("Player.exe", ""));
    }

    #[test]
    fn names_fall_back_to_the_id() {
        assert_eq!(plain("player.exe"), "Player");
        assert_eq!(plain("Maker.App_1ab2!Radio"), "Radio");
        assert_eq!(stem("C:\\Apps\\My Player.EXE"), "my player");
    }

    #[test]
    fn browsers_match_by_program_or_registered_id() {
        let b = Browsers(vec![("web-308046b0af4a39cb".into(), "web".into())]);
        assert!(b.has("Web.UserData.Default") && b.has("308046B0AF4A39CB"));
        assert!(!b.has("Player.exe") && !b.has("web2.exe"));
    }
}
