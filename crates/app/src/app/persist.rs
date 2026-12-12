use std::path::{Path, PathBuf};
use std::thread;

use slint::ComponentHandle;

use super::{apply, file_name, MainWindow};
use crate::autosave;
use crate::controllers::dialog;
use crate::controllers::dialog::toast::{self, Kind};
use crate::state::{self, Job};

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.on_save(move || {
        if let Some(window) = weak.upgrade() {
            start(&window, false);
        }
    });
    let weak = window.as_weak();
    window.on_save_as(move || {
        if let Some(window) = weak.upgrade() {
            start(&window, true);
        }
    });
}

/// Anotasi file dan draft pemulihan dibaca di thread sendiri.
pub fn load(window: &MainWindow, path: PathBuf) {
    let weak = window.as_weak();
    thread::spawn(move || {
        let found = annot::load(&path).unwrap_or_else(|e| {
            eprintln!("baca anotasi: {e}");
            Default::default()
        });
        let draft = autosave::read(&path);
        let _ = weak.upgrade_in_event_loop(move |window| {
            if let Some(snapshot) = state::with(|s| s.take_parked(&path)) {
                let update = state::with(|s| s.restore(snapshot));
                apply(&window, &update);
                state::with(|s| s.draft_ready(&path));
                return;
            }
            let update = state::with(|s| s.import(&path, found));
            apply(&window, &update);
            match draft {
                Some(draft) => recover(&window, &path, draft),
                None => {
                    state::with(|s| s.draft_ready(&path));
                }
            }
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
        let cached = ocr::cached_key(&job.src);
        let result = annot::save(&job.src, &job.dest, &job.plan).map_err(|e| e.to_string());
        if let (Some(old), Ok(_)) = (&cached, &result) {
            if let Err(e) = ocr::carry(old, &job.dest) {
                eprintln!("cache OCR: {e}");
            }
        }
        let _ = weak.upgrade_in_event_loop(move |window| finish(&window, &job, result));
    });
}

/// Selalu berakhir dengan `draft_ready`, juga bila dialog baru dijawab nanti.
fn recover(window: &MainWindow, path: &Path, draft: annot::Draft) {
    let path = path.to_path_buf();
    if !state::with(|s| s.is_current(&path)) {
        state::with(|s| {
            s.draft_ready(&path);
        });
        return;
    }
    if draft.stamp != annot::Stamp::of(&path) {
        if let Some(kept) = autosave::set_aside(&path) {
            dialog::show_when_ready(
                rfd::MessageDialog::new()
                    .set_title("Draft tidak dipulihkan")
                    .set_description(format!(
                        "File berubah sejak draft dibuat. Draft disimpan di {}",
                        kept.display()
                    )),
                |_| {},
            );
        }
        state::with(|s| {
            s.draft_ready(&path);
        });
        return;
    }
    let weak = window.as_weak();
    dialog::show_when_ready(
        rfd::MessageDialog::new()
            .set_title("Pulihkan draft")
            .set_description("Ada perubahan yang belum disimpan. Pulihkan?")
            .set_buttons(rfd::MessageButtons::YesNo),
        move |answer| {
            if answer != rfd::MessageDialogResult::Yes {
                autosave::remove(&path);
            } else if let Some(window) = weak
                .upgrade()
                .filter(|_| state::with(|s| s.is_current(&path)))
            {
                let update = state::with(|s| s.restore(draft.snapshot));
                apply(&window, &update);
            }
            state::with(|s| {
                s.draft_ready(&path);
            });
        },
    );
}

fn start(window: &MainWindow, ask: bool) {
    if !ask {
        save(window, None);
        return;
    }
    let name = state::with(|s| s.suggested_name());
    let weak = window.as_weak();
    dialog::pick_for_document(
        move || pick(name),
        move |path| {
            if let Some(window) = weak.upgrade() {
                save(&window, Some(path));
            }
        },
    );
}

fn save(window: &MainWindow, dest: Option<PathBuf>) {
    let update = state::with(|s| s.begin_save(dest));
    apply(window, &update);
}

fn pick(name: String) -> Option<PathBuf> {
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
            if job.src != job.dest {
                autosave::remove(&job.src);
            }
            autosave::tick();
            window.set_doc_title(title(&job.dest, update.page_count).into());
            apply(window, &update);
            toast::show(
                window,
                Kind::Ok,
                format!("Tersimpan: {}", file_name(&job.dest)),
            );
        }
        Err(message) => {
            let update = state::with(|s| s.abort_save(&job.src));
            apply(window, &update);
            toast::show(window, Kind::Error, format!("Gagal menyimpan: {message}"));
        }
    }
}

fn title(path: &Path, pages: i32) -> String {
    format!("{} ({} halaman)", file_name(path), pages)
}
