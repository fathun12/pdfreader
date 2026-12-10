#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bridge;
mod controllers;
mod find;
mod layout;
mod outline;
mod overlay;
mod state;
mod thumbs;
mod tools;

fn main() -> Result<(), slint::PlatformError> {
    app::run()
}
