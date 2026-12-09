#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bridge;

fn main() -> Result<(), slint::PlatformError> {
    app::run()
}
