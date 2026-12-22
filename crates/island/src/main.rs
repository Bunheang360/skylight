#![windows_subsystem = "windows"]

mod app;
mod autostart;
mod config;
mod connect;
mod island;
mod launch;
mod render;
mod shape;
mod sources;
mod ui;
mod views;
mod window;

use windows::core::{w, Result};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::*;

fn main() -> Result<()> {
    unsafe {
        let _single = CreateMutexW(None, false, w!("DynamicIsletSingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
    }
    app::run()
}
