#![windows_subsystem = "windows"]

mod app;
mod autostart;
mod config;
mod connect;
mod island;
mod keys;
mod launch;
mod render;
mod shape;
mod sources;
mod ui;
mod views;
mod window;

use windows::core::{w, Result};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::UI::HiDpi::*;

fn main() -> Result<()> {
    if std::env::args().any(|a| a == "--disconnect") {
        if connect::connected() {
            let _ = connect::set(false);
        }
        sources::voice::forget();
        return Ok(());
    }
    unsafe {
        let _single = CreateMutexW(None, true, w!("DynamicIsletSingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // After a restart the old process may still be on its way out.
            let again = std::env::args().any(|a| a == app::AGAIN);
            if !again || WaitForSingleObject(_single, 5000) == WAIT_TIMEOUT {
                return Ok(());
            }
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
    }
    app::run()
}
