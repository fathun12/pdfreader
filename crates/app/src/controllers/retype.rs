use std::fs;
use std::thread;

use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
use slint::{ComponentHandle, Weak};

use super::dialog;
use super::dialog::toast::{self, Kind};
use crate::app::{self, MainWindow, PlaceState};
use crate::autosave;
use crate::state::{self, RetypeJob};

pub fn wire(window: &MainWindow) {
    let place = window.global::<PlaceState>();
    let weak = window.as_weak();
    place.on_retype_apply(move |text| submit(&weak, text.to_string()));
    let weak = window.as_weak();
    place.on_retype_cancel(move || cancel(&weak));
}

fn cancel(weak: &Weak<MainWindow>) {
    let Some(window) = weak.upgrade() else { return };
    window.global::<PlaceState>().set_retype_open(false);
    state::with(|s| s.retype_cancel());
}

fn submit(weak: &Weak<MainWindow>, text: String) {
    let Some(window) = weak.upgrade() else { return };
    let question =
        "File asli akan diubah dan ditimpa. Perubahan teks ini tidak bisa diurungkan. Lanjutkan?";
    if !confirm(question) {
        return;
    }
    match state::with(|s| s.retype_apply(text)) {
        Ok(update) => {
            window.global::<PlaceState>().set_retype_open(false);
            app::apply(&window, &update);
        }
        Err(message) => toast::show(&window, Kind::Info, message),
    }
}

/// pdfium sudah melepas file: tulis teks baru di thread sendiri.
pub fn detached(window: &MainWindow) {
    let Some(job) = state::with(|s| s.take_retype()) else {
        return;
    };
    let weak = window.as_weak();
    thread::spawn(move || {
        let result = write(&job);
        let _ = weak.upgrade_in_event_loop(move |window| finish(&window, &job, result));
    });
}

// Anotasi yang belum tersimpan ditulis dulu ke berkas sementara, supaya ikut ke hasil.
fn write(job: &RetypeJob) -> Result<(), String> {
    let staged = job.src.with_extension("ann.tmp");
    let source = if job.plan.is_empty() {
        job.src.clone()
    } else {
        annot::save(&job.src, &staged, &job.plan).map_err(|e| e.to_string())?;
        staged.clone()
    };
    let done = pdfops::retype(&source, &job.src, job.page, &job.edit, &job.text);
    let _ = fs::remove_file(&staged);
    done.map_err(|e| e.to_string())
}

fn finish(window: &MainWindow, job: &RetypeJob, result: Result<(), String>) {
    match result {
        Ok(()) => {
            autosave::remove(&job.src);
            state::with(|s| s.retype_done(job));
            let text = if matches!(job.edit, pdfops::Edit::Add { .. }) {
                "Teks ditambahkan"
            } else {
                "Teks diganti"
            };
            toast::show(window, Kind::Ok, text);
        }
        Err(message) => {
            let update = state::with(|s| s.abort_save(&job.src));
            app::apply(window, &update);
            toast::show(
                window,
                Kind::Error,
                format!("Gagal mengedit teks: {message}"),
            );
        }
    }
}

fn confirm(text: &str) -> bool {
    let answer = dialog::show(
        MessageDialog::new()
            .set_title("Edit teks")
            .set_description(text)
            .set_buttons(MessageButtons::YesNo),
    );
    answer == MessageDialogResult::Yes
}
