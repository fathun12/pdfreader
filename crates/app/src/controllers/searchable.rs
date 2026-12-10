use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
use slint::ComponentHandle;

use super::dialog;
use super::dialog::toast::{self, Kind};
use super::merge::alert;
use crate::app::{apply, MainWindow};
use crate::state::{self, TextJob};

const TITLE: &str = "PDF dapat dicari";

/// Menulis salinan dokumen dengan lapisan teks tak terlihat dari hasil OCR.
pub fn start(window: &MainWindow) {
    if state::with(|s| s.locked()) {
        return;
    }
    let Some(missing) = state::with(|s| s.searchable_check()) else {
        alert(
            TITLE,
            "Belum ada hasil OCR. Jalankan OCR dulu lewat banner di atas halaman.".into(),
        );
        return;
    };
    if missing > 0 {
        let text =
            format!("{missing} halaman scan belum di-OCR dan tidak akan punya teks. Lanjutkan?");
        if !confirm(&text) {
            return;
        }
    }
    let name = state::with(|s| s.suggested_name());
    let weak = window.as_weak();
    dialog::pick_for_document(
        move || pick(name),
        move |dest| {
            if let Some(window) = weak.upgrade() {
                export(&window, dest);
            }
        },
    );
}

fn export(window: &MainWindow, dest: PathBuf) {
    if state::with(|s| s.is_current(&dest)) {
        alert(TITLE, "File itu sedang terbuka. Pilih nama lain.".into());
        return;
    }
    let (update, job) = state::with(|s| s.searchable_begin(dest));
    apply(window, &update);
    let Some(job) = job else { return };
    let weak = window.as_weak();
    thread::spawn(move || {
        let result = work(&job);
        let _ = weak.upgrade_in_event_loop(move |window| finish(&window, &job, result));
    });
}

// Anotasi yang belum tersimpan ditulis dulu, supaya ikut masuk ke hasil.
fn work(job: &TextJob) -> Result<(), String> {
    let Some(plan) = &job.stage else {
        return pdfops::add_text(&job.src, &job.dest, &job.pages).map_err(|e| e.to_string());
    };
    let staged = job.dest.with_extension("ann.tmp");
    annot::save(&job.src, &staged, plan).map_err(|e| e.to_string())?;
    let done = pdfops::add_text(&staged, &job.dest, &job.pages);
    let _ = fs::remove_file(&staged);
    done.map_err(|e| e.to_string())
}

fn finish(window: &MainWindow, job: &TextJob, result: Result<(), String>) {
    let update = match result {
        Ok(()) => {
            toast::show(window, Kind::Ok, "PDF dapat dicari tersimpan");
            state::with(|s| s.searchable_done(&job.dest))
        }
        Err(message) => {
            toast::show(window, Kind::Error, message);
            state::with(|s| s.searchable_failed())
        }
    };
    apply(window, &update);
}

fn pick(name: String) -> Option<PathBuf> {
    let stem = Path::new(&name).file_stem().map_or_else(
        || "dokumen".to_string(),
        |s| s.to_string_lossy().into_owned(),
    );
    let mut path = rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .set_file_name(format!("{stem}-ocr.pdf"))
        .save_file()?;
    if path.extension().is_none() {
        path.set_extension("pdf");
    }
    Some(path)
}

fn confirm(text: &str) -> bool {
    let answer = dialog::show(
        MessageDialog::new()
            .set_title(TITLE)
            .set_description(text)
            .set_buttons(MessageButtons::YesNo),
    );
    answer == MessageDialogResult::Yes
}
