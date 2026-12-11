use std::thread;

use slint::ComponentHandle;

use super::dialog::toast::{self, Kind};
use crate::app::{file_name, MainWindow};
use crate::state::{self, documents, stat, Item, Section};

pub fn wire(window: &MainWindow) {
    window.set_home_rows(state::with(|s| s.home_model()));

    let weak = window.as_weak();
    window.on_home_refresh(move |clear| {
        if let Some(window) = weak.upgrade() {
            reload(&window, clear);
        }
    });
    let weak = window.as_weak();
    window.on_home_open_row(move |index| {
        if let Some(window) = weak.upgrade() {
            open(&window, index);
        }
    });
    let weak = window.as_weak();
    window.on_home_star(move |index| {
        if let Some(window) = weak.upgrade() {
            star(&window, index);
        }
    });
    reload(window, true);
}

// Ukuran file dan isi folder dibaca di thread sendiri: disk lambat tidak boleh memblok UI.
fn reload(window: &MainWindow, clear: bool) {
    let id = window.get_home_section().to_string();
    let Some(section) = Section::from_id(&id) else {
        return;
    };
    if clear {
        state::with(|s| s.home_clear());
    }
    let sources = state::with(|s| s.home_sources(section));
    window.set_home_loading(true);
    let weak = window.as_weak();
    thread::spawn(move || {
        let loaded = if section == Section::Documents {
            documents()
        } else {
            Ok(stat(sources))
        };
        let _ = weak.upgrade_in_event_loop(move |window| show(&window, &id, loaded));
    });
}

// Hasil untuk bagian yang sudah ditinggalkan diabaikan.
fn show(window: &MainWindow, id: &str, loaded: Result<Vec<Item>, String>) {
    if window.get_home_section().as_str() != id {
        return;
    }
    window.set_home_loading(false);
    match loaded {
        Ok(items) => state::with(|s| s.home_show(items)),
        Err(message) => {
            state::with(|s| s.home_clear());
            toast::show(window, Kind::Error, message);
        }
    }
}

fn open(window: &MainWindow, index: i32) {
    let Some(path) = usize::try_from(index)
        .ok()
        .and_then(|i| state::with(|s| s.home_path(i)))
    else {
        return;
    };
    if state::with(|s| s.locked()) {
        toast::show(
            window,
            Kind::Info,
            "Selesaikan atau batalkan dulu pekerjaan yang sedang berjalan",
        );
        return;
    }
    if !path.is_file() {
        let text = format!("File tidak ditemukan: {}", file_name(&path));
        toast::show(window, Kind::Error, text);
        reload(window, false);
        return;
    }
    state::with(|s| s.open_file(path));
    window.set_home_open(false);
}

fn star(window: &MainWindow, index: i32) {
    let Some((on, name)) = usize::try_from(index)
        .ok()
        .and_then(|i| state::with(|s| s.home_star(i)))
    else {
        return;
    };
    let text = if on {
        format!("{name} diberi bintang")
    } else {
        format!("Bintang dilepas dari {name}")
    };
    toast::show(window, Kind::Info, text);
    if window.get_home_section().as_str() == "starred" {
        reload(window, false);
    }
}
