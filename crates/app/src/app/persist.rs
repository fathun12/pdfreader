use std::path::{Path, PathBuf};
use std::thread;

use slint::ComponentHandle;

use super::{apply, file_name, MainWindow};
use crate::state::{self, Job};

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.on_save(|| start(false));
    window.on_save_as(|| start(true));
}

/// Anotasi yang sudah ada di file dibaca di thread sendiri, lalu masuk ke store.
pub fn load(window: &MainWindow, path: PathBuf) {
    let weak = window.as_weak();
    thread::spawn(move || {
        let Ok(found) = annot::load(&path) else {
            return;
        };
        if found.is_empty() {
            return;
        }
        let _ = weak.upgrade_in_event_loop(move |window| {
            let update = state::with(|s| s.import(&path, found));
            apply(&window, &update);
        });
    });
}

/// pdfium sudah melepas file: tulis di thread sendiri.
pub fn run(window: &MainWindow) {
    let Some(job) = state::with(|s| s.take_job()) else {
        return;
    };
    let weak = window.as_weak();
    thread::spawn(move || {
        let result = annot::save(&job.src, &job.dest, &job.plan).map_err(|e| e.to_string());
        let _ = weak.upgrade_in_event_loop(move |window| finish(&window, &job, result));
    });
}

fn start(ask: bool) {
    let dest = if ask {
        match pick() {
            Some(path) => Some(path),
            None => return,
        }
    } else {
        None
    };
    state::with(|s| s.begin_save(dest));
}

fn pick() -> Option<PathBuf> {
    let name = state::with(|s| s.suggested_name());
    let mut path = rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .set_file_name(name)
        .save_file()?;
    if path.extension().is_none() {
        path.set_extension("pdf");
    }
    Some(path)
}

fn finish(window: &MainWindow, job: &Job, result: Result<Vec<annot::Saved>, String>) {
    match result {
        Ok(saved) => {
            let update = state::with(|s| s.finish_save(job, &saved));
            window.set_doc_title(title(&job.dest, update.page_count).into());
            apply(window, &update);
        }
        Err(message) => {
            let update = state::with(|s| s.abort_save(&job.src));
            apply(window, &update);
            let _ = rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("Gagal menyimpan")
                .set_description(message)
                .show();
        }
    }
}

fn title(path: &Path, pages: i32) -> String {
    format!("{} ({} halaman)", file_name(path), pages)
}