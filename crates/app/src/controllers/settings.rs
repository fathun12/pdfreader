use std::path::PathBuf;

use slint::ComponentHandle;

use super::backdrop;
use crate::app::MainWindow;
use crate::session::Session;
use crate::settings::Settings;
use crate::state;

/// Memuat pengaturan dan sesi, memasangnya ke jendela, lalu membuka tab sesi terakhir.
pub fn start(window: &MainWindow, open: Option<PathBuf>) {
    state::with(|s| s.load_prefs(Settings::load(), Session::load()));
    let settings = state::with(|s| s.settings());
    window.invoke_apply_theme(settings.theme.into());
    window.set_author(settings.author.into());
    window.set_default_ocr(settings.ocr.into());
    window.set_glass_pref(settings.glass);
    window.set_color_index(index(settings.highlight));
    window.set_ink_index(index(settings.ink));
    window.set_width_index(index(settings.width));
    state::with(|s| s.start(open));
}

pub fn wire(window: &MainWindow) {
    window.on_theme_changed(|mode| state::with(|s| s.set_theme(mode.as_str())));
    window.on_author_changed(|text| state::with(|s| s.set_author(text.as_str())));
    window.on_ocr_default_changed(|id| state::with(|s| s.set_ocr_default(id.as_str())));
    let weak = window.as_weak();
    window.on_glass_changed(move |on| {
        state::with(|s| s.set_glass(on));
        if let Some(window) = weak.upgrade() {
            backdrop::set(&window, on);
        }
    });
}

/// Menulis pengaturan dan sesi yang berubah. `force` dipakai saat keluar.
pub fn flush(force: bool) {
    if let Some(settings) = state::with(|s| s.take_settings(force)) {
        settings.save();
    }
    if let Some(session) = state::with(|s| s.take_session(force)) {
        session.save();
    }
}

fn index(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(0)
}
