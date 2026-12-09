#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

fn main() -> Result<(), slint::PlatformError> {
    app::run()
}
