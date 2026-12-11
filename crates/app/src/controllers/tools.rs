//! Alat dari Beranda dan bilah atas: halaman awal memilih file, lalu alatnya dijalankan.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use slint::{ComponentHandle, Weak};

use super::dialog;
use super::dialog::toast::{self, Kind};
use super::merge;
use super::selection::run;
use crate::app::MainWindow;
use crate::commands;
use crate::split::Mode;
use crate::state;

const BUSY: &str = "Selesaikan atau batalkan dulu pekerjaan yang sedang berjalan";
const SCAN_HINT: &str = "File dibuka. Jalankan OCR lewat banner di atas halaman, lalu pilih Simpan sebagai PDF dapat dicari (Ctrl+K)";

thread_local! {
    // Alat yang menunggu file pilihan selesai dibuka.
    static WAITING: RefCell<Option<(PathBuf, String)>> = const { RefCell::new(None) };
}

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.on_tool_go(move |id, current| {
        if let Some(window) = weak.upgrade() {
            go(&window, id.as_str(), current);
        }
    });
}

fn go(window: &MainWindow, id: &str, current: bool) {
    if id == "merge" {
        merge_start(window, current);
        return;
    }
    if state::with(|s| s.locked()) {
        toast::show(window, Kind::Info, BUSY);
        return;
    }
    if current {
        launch(window, id);
        return;
    }
    let weak = window.as_weak();
    let id = id.to_string();
    dialog::pick(
        || {
            rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .pick_file()
        },
        move |path| {
            if let Some(window) = weak.upgrade() {
                open_for(&window, &id, path);
            }
        },
    );
}

/// Menjalankan alat pada dokumen yang sedang terbuka.
pub fn launch(window: &MainWindow, id: &str) {
    window.set_home_open(false);
    match id {
        "organize" => {
            if !state::with(|s| s.organizing()) {
                window.invoke_organize();
            }
            started(window, state::with(|s| s.organizing()));
        }
        "split" | "extract" => {
            if !state::with(|s| s.splitting()) {
                window.invoke_split();
            }
            if id == "extract" {
                run(&window.as_weak(), |s| s.split_mode(Mode::Extract));
            }
            started(window, state::with(|s| s.splitting()));
        }
        other => {
            if let Some(command) = commands::find(other) {
                commands::run(window, command);
            }
        }
    }
}

fn started(window: &MainWindow, ok: bool) {
    if !ok {
        toast::show(window, Kind::Info, "Dokumen belum siap, coba lagi sebentar");
    }
}

fn open_for(window: &MainWindow, id: &str, path: PathBuf) {
    let path = std::path::absolute(&path).unwrap_or(path);
    window.set_home_open(false);
    if id == "searchable" {
        state::with(|s| s.open_file(path));
        toast::show(window, Kind::Info, SCAN_HINT);
        return;
    }
    if state::with(|s| s.is_current(&path)) {
        launch(window, id);
        return;
    }
    WAITING.with(|w| *w.borrow_mut() = Some((path.clone(), id.to_string())));
    state::with(|s| s.open_file(path));
}

/// Dipanggil saat dokumen selesai dibuka: menjalankan alat yang menunggunya.
pub fn resume(window: &MainWindow, opened: &Path) {
    let Some((path, id)) = WAITING.with(|w| w.borrow_mut().take()) else {
        return;
    };
    if same(&path, opened) {
        launch(window, &id);
    } else {
        WAITING.with(|w| *w.borrow_mut() = Some((path, id)));
    }
}

/// Dipanggil bila file yang ditunggu gagal dibuka.
pub fn forget() {
    WAITING.with(|w| *w.borrow_mut() = None);
}

fn same(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    norm(a) == norm(b)
}

fn merge_start(window: &MainWindow, current: bool) {
    let weak = window.as_weak();
    if current {
        open_merge(&weak, true);
        return;
    }
    dialog::pick(
        || {
            rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .pick_files()
        },
        move |paths| add_files(&weak, paths),
    );
}

/// File pilihan atau jatuhan masuk ke mode gabung; mode dibuka dulu bila belum.
pub fn add_files(weak: &Weak<MainWindow>, paths: Vec<PathBuf>) {
    if !open_merge(weak, false) {
        return;
    }
    merge::count(weak.clone(), paths);
}

fn open_merge(weak: &Weak<MainWindow>, with_current: bool) -> bool {
    let Some(window) = weak.upgrade() else {
        return false;
    };
    window.set_home_open(false);
    if state::with(|s| s.merging()) {
        return true;
    }
    if state::with(|s| s.locked()) {
        toast::show(&window, Kind::Info, BUSY);
        return false;
    }
    run(weak, |s| s.merge_open(with_current));
    state::with(|s| s.merging())
}

/// File dijatuhkan dari Explorer: masuk ke alat yang halaman awalnya terbuka.
pub fn dropped(window: &MainWindow, path: PathBuf) {
    let page = window.get_tool_page().to_string();
    if page == "merge" || window.get_merging() {
        window.set_tool_page("".into());
        add_files(&window.as_weak(), vec![path]);
    } else if page.is_empty() {
        state::with(|s| s.open_file(path));
    } else {
        window.set_tool_page("".into());
        if state::with(|s| s.locked()) {
            toast::show(window, Kind::Info, BUSY);
            return;
        }
        let id = if page == "convert" {
            format!("convert-{}", window.get_convert_format())
        } else {
            page
        };
        open_for(window, &id, path);
    }
}
