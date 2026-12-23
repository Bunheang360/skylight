//! The user's own picture for the background.

use super::{post, Event};
use crate::config::Config;
use std::path::{Path, PathBuf};
use windows::core::{w, Interface, Result, HSTRING};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;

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
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        post(Event::Picture(load(&path).map(Box::new).map_err(|_| "This picture could not be opened".into())));
    });
}

/// Lets the user choose a file, keeps a copy and posts it. Not choosing
/// anything posts nothing.
pub fn choose() {
    std::thread::spawn(|| {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        let Ok(file) = ask() else { return };
        // Reads it first, so a broken file never replaces a good one.
        let done = load(&file.to_string_lossy()).map_err(|_| "This picture could not be opened".to_string());
        post(Event::Picture(done.and_then(|p| keep(&file).map(|path| Box::new(Picture { path, ..p })))));
    });
}

fn ask() -> Result<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
            pszName: w!("Pictures"),
            pszSpec: w!("*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif;*.tif;*.tiff;*.heic;*.avif"),
        }])?;
        dialog.SetTitle(w!("Choose a background"))?;
        dialog.Show(None)?;
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(name.to_string()?);
        CoTaskMemFree(Some(name.0.cast()));
        Ok(path)
    }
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

fn load(path: &str) -> Result<Picture> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let file = HSTRING::from(path);
        let frame = wic.CreateDecoderFromFilename(&file, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let zoom = (SIDE as f32 / w.max(h).max(1) as f32).min(1.0);
        let fit = |v: u32| ((v as f32 * zoom).round() as u32).max(1);
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, fit(w), fit(h), WICBitmapInterpolationModeFant)?;
        let bgra = wic.CreateFormatConverter()?;
        bgra.Initialize(
            &scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom,
        )?;
        // Phones save photos lying on their side, with a note to turn them.
        let turned = wic.CreateBitmapFlipRotator()?;
        turned.Initialize(&bgra, turn(&frame))?;
        let all: IWICBitmapSource = turned.cast()?;
        let (mut w, mut h) = (0, 0);
        all.GetSize(&mut w, &mut h)?;
        let mut pixels = vec![0; (w * h * 4) as usize];
        all.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        Ok(Picture { path: path.into(), pixels, size: (w, h) })
    }
}

fn turn(frame: &IWICBitmapFrameDecode) -> WICBitmapTransformOptions {
    let note = || -> Result<u16> {
        unsafe {
            let mut value = Default::default();
            frame.GetMetadataQueryReader()?.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut value)?;
            u16::try_from(&value)
        }
    };
    match note() {
        Ok(3) => WICBitmapTransformRotate180,
        Ok(6) => WICBitmapTransformRotate90,
        Ok(8) => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_app_icon_and_refuses_text() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let here = env!("CARGO_MANIFEST_DIR");
        let p = load(&format!("{here}/assets/app.ico")).unwrap();
        assert!(p.size.0 > 0 && p.pixels.len() == (p.size.0 * p.size.1 * 4) as usize);
        assert!(load(&format!("{here}/Cargo.toml")).is_err());
        assert!(load("nowhere.png").is_err());
    }
}
