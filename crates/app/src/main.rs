#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bridge;
mod layout;
mod state;
mod thumbs;

fn main() -> Result<(), slint::PlatformError> {
    app::run()
}
