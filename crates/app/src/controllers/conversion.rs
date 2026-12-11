//! Konversi PDF ke Word, PowerPoint, Excel, JPEG, dan RTF. Kerja berat di thread sendiri;
//! mulai, kemajuan, hasil, dan galat selalu lewat toast.

mod lines;
mod make;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use convert::Format;
use slint::ComponentHandle;

use super::dialog;
use super::dialog::toast::{self, Kind};
use crate::app::MainWindow;
use crate::state;

// Satu konversi pada satu waktu: kerjanya memakai worker pdfium yang sama dengan tampilan.
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn start(window: &MainWindow, format: Format) {
    if state::with(|s| s.locked()) {
        return;
    }
    if BUSY.load(Ordering::SeqCst) {
        toast::show(window, Kind::Info, "Konversi sebelumnya masih berjalan");
        return;
    }
    let Some(stem) = state::with(|s| s.convert_name()) else {
        toast::show(window, Kind::Error, "Buka PDF dulu untuk dikonversi");
        return;
    };
    let weak = window.as_weak();
    dialog::pick_for_document(
        move || pick(format, &stem),
        move |dest| {
            if let Some(window) = weak.upgrade() {
                begin(&window, format, dest);
            }
        },
    );
}

fn pick(format: Format, stem: &str) -> Option<PathBuf> {
    if format == Format::Jpeg {
        return rfd::FileDialog::new()
            .set_title("Folder untuk gambar JPEG")
            .pick_folder();
    }
    let ext = format.ext();
    let mut path = rfd::FileDialog::new()
        .add_filter(format.label(), &[ext])
        .set_file_name(format!("{stem}.{ext}"))
        .save_file()?;
    if path.extension().is_none() {
        path.set_extension(ext);
    }
    Some(path)
}

fn begin(window: &MainWindow, format: Format, dest: PathBuf) {
    let Some(job) = state::with(|s| s.convert_job()) else {
        toast::show(window, Kind::Error, "Dokumen sudah ditutup");
        return;
    };
    if BUSY.swap(true, Ordering::SeqCst) {
        toast::show(window, Kind::Info, "Konversi sebelumnya masih berjalan");
        return;
    }
    let note = if job.dirty {
        " (anotasi yang belum disimpan tidak ikut)"
    } else {
        ""
    };
    toast::show(
        window,
        Kind::Info,
        format!("Mengonversi ke {}{note}", format.label()),
    );
    let weak = window.as_weak();
    thread::spawn(move || {
        let progress_weak = weak.clone();
        let progress = move |done: usize, total: usize| {
            let _ = progress_weak.upgrade_in_event_loop(move |window| {
                toast::show(
                    &window,
                    Kind::Info,
                    format!("Mengonversi: halaman {done} dari {total}"),
                );
            });
        };
        let result = make::run(&job, format, &dest, &progress);
        let _ = weak.upgrade_in_event_loop(move |window| finish(&window, result));
    });
}

fn finish(window: &MainWindow, result: Result<make::Outcome, String>) {
    BUSY.store(false, Ordering::SeqCst);
    match result {
        Ok(done) => {
            let kind = if done.warn { Kind::Info } else { Kind::Ok };
            toast::show(window, kind, done.text);
        }
        Err(message) => toast::show(window, Kind::Error, message),
    }
}
