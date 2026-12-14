use std::process::Command;

use slint::ComponentHandle;

use super::dialog;
use crate::app::{MainWindow, SettingsState};

const PAGE: &str = "ms-settings:defaultapps?registeredAppUser=PdfReader";

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window
        .global::<SettingsState>()
        .on_default_app_open(move || {
            let Some(window) = weak.upgrade() else { return };
            if Command::new("rundll32")
                .args(["url.dll,FileProtocolHandler", PAGE])
                .spawn()
                .is_err()
            {
                dialog::confirm::tell(
                    &window,
                    "Pengaturan Windows",
                    "Halaman aplikasi bawaan tidak bisa dibuka",
                );
            }
        });
}
