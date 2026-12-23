#![windows_subsystem = "windows"]

// Stands in for the parts of Windows that the shared code draws with.
#[cfg(not(windows))]
extern crate skylight_compose as windows;

mod app;
#[cfg_attr(windows, path = "windows/autostart.rs")]
#[cfg_attr(not(windows), path = "linux/autostart.rs")]
mod autostart;
#[cfg_attr(windows, path = "windows/boot.rs")]
#[cfg_attr(not(windows), path = "linux/boot.rs")]
mod boot;
mod config;
mod connect;
mod island;
#[cfg_attr(windows, path = "windows/keys.rs")]
#[cfg_attr(not(windows), path = "linux/keys.rs")]
mod keys;
#[cfg_attr(windows, path = "windows/launch.rs")]
#[cfg_attr(not(windows), path = "linux/launch.rs")]
mod launch;
mod render;
mod settings;
mod shape;
mod sources;
mod theme;
#[cfg_attr(windows, path = "windows/thrift.rs")]
#[cfg_attr(not(windows), path = "linux/thrift.rs")]
mod thrift;
#[cfg(not(windows))]
#[path = "linux/typing.rs"]
mod typing;
mod ui;
mod views;
#[cfg_attr(windows, path = "windows/window.rs")]
#[cfg_attr(not(windows), path = "linux/window.rs")]
mod window;

fn main() -> windows::core::Result<()> {
    boot::main()
}
