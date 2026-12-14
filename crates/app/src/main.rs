#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autosave;
mod bridge;
mod commands;
mod config;
mod controllers;
mod edit;
mod find;
mod launch;
mod layout;
mod merge;
mod organize;
mod outline;
mod overlay;
mod ranges;
mod scale;
mod scan_text;
mod scans;
mod session;
mod settings;
mod shortcuts;
mod split;
mod state;
mod thumbs;
mod tools;

fn main() -> Result<(), slint::PlatformError> {
    scale::apply();
    app::run()
}
