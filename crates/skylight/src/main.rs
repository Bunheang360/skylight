#![windows_subsystem = "windows"]

mod app;
mod autostart;
mod config;
mod connect;
mod island;
mod keys;
mod launch;
mod render;
mod settings;
mod shape;
mod sources;
mod theme;
mod ui;
mod views;
mod window;

use windows::core::{w, Result};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION};

fn main() -> Result<()> {
    if std::env::args().any(|a| a == "--disconnect") {
        if connect::present() {
            let _ = connect::set(false);
        }
        sources::voice::forget();
        return Ok(());
    }
    if !connect::complete() {
        // Opened inside the zip, which unpacks this one file only.
        let text = w!("Please unpack the whole zip first, then open Install in the unpacked folder.");
        unsafe { MessageBoxW(None, text, w!("Skylight"), MB_ICONINFORMATION) };
        return Ok(());
    }
    unsafe {
        let _single = CreateMutexW(None, true, w!("SkylightSingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // After a restart the old process may still be on its way out.
            let again = std::env::args().any(|a| a == app::AGAIN);
            if !again {
                window::call_running();
                return Ok(());
            }
            if WaitForSingleObject(_single, 5000) == WAIT_TIMEOUT {
                return Ok(());
            }
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
    }
    config::adopt();
    app::run()
}
