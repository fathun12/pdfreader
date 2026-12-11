//! Pengaturan tampilan di halaman Pengaturan. Satu fungsi per pengaturan, dipanggil dari satu daftar.

use slint::ComponentHandle;

use super::backdrop;
use crate::app::{MainWindow, SettingsState};
use crate::state;

pub fn wire(window: &MainWindow) {
    theme(window);
    background(window);
}

/// Nilai awal dari pengaturan tersimpan. Tema masuk lewat apply-theme di settings::start.
pub fn show(window: &MainWindow, glass: bool) {
    window.global::<SettingsState>().set_glass(glass);
}

fn theme(window: &MainWindow) {
    let weak = window.as_weak();
    window
        .global::<SettingsState>()
        .on_theme_picked(move |mode| {
            let Some(window) = weak.upgrade() else { return };
            window.invoke_apply_theme(mode.clone());
            state::with(|s| s.set_theme(mode.as_str()));
        });
}

fn background(window: &MainWindow) {
    let weak = window.as_weak();
    window.global::<SettingsState>().on_glass_picked(move |on| {
        let Some(window) = weak.upgrade() else { return };
        window.global::<SettingsState>().set_glass(on);
        state::with(|s| s.set_glass(on));
        backdrop::set(&window, on);
    });
}
