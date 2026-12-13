use std::fs;
use std::path::PathBuf;
use std::thread;

use slint::{ComponentHandle, Weak};

use super::dialog;
use super::dialog::confirm;
use super::dialog::toast::{self, Kind};
use super::selection::run;
use crate::app::{apply as refresh, MainWindow};
use crate::autosave;
use crate::state::{self, Apply, State};

pub fn wire(window: &MainWindow) {
    window.set_org_cells(state::with(|s| s.org_cells_model()));

    let weak = window.as_weak();
    window.on_organize(move || toggle(&weak));
    let weak = window.as_weak();
    window.on_org_view(move |top, width, height| {
        run(&weak, |s| s.organize_view(top, width, height));
    });
    let weak = window.as_weak();
    window.on_org_down(move |x, y, ctrl, shift| run(&weak, |s| s.org_down(x, y, ctrl, shift)));
    let weak = window.as_weak();
    window.on_org_move(move |x, y| run(&weak, |s| s.org_move(x, y)));
    let weak = window.as_weak();
    window.on_org_up(move || run(&weak, State::org_up));
    let weak = window.as_weak();
    window.on_org_turn(move |delta| run(&weak, |s| s.org_turn(delta)));
    let weak = window.as_weak();
    window.on_org_remove(move || run(&weak, State::org_remove));
    let weak = window.as_weak();
    window.on_org_blank(move || run(&weak, State::org_blank));
    let weak = window.as_weak();
    window.on_org_undo(move || run(&weak, State::org_undo));
    let weak = window.as_weak();
    window.on_org_select_all(move || run(&weak, State::org_select_all));
    let weak = window.as_weak();
    window.on_org_apply(move |ask| apply(&weak, ask));
    let weak = window.as_weak();
    window.on_org_cancel(move || cancel(&weak));
}

pub fn sync(window: &MainWindow) {
    let info = state::with(|s| s.organize_info());
    window.set_organizing(info.is_some());
    window.set_org_info(info.unwrap_or_default());
}

/// pdfium sudah melepas file: tulis susunan baru di thread sendiri.
pub fn detached(window: &MainWindow) {
    let Some(job) = state::with(|s| s.take_apply()) else {
        return;
    };
    let weak = window.as_weak();
    thread::spawn(move || {
        let result = write(&job);
        let _ = weak.upgrade_in_event_loop(move |window| finish(&window, &job, result));
    });
}

fn toggle(weak: &Weak<MainWindow>) {
    if state::with(|s| s.organizing()) {
        cancel(weak);
    } else {
        run(weak, State::organize_open);
    }
}

fn cancel(weak: &Weak<MainWindow>) {
    if !state::with(|s| s.organize_changed()) {
        run(weak, State::organize_close);
        return;
    }
    let Some(window) = weak.upgrade() else {
        return;
    };
    let weak = weak.clone();
    confirm::ask(
        &window,
        "Atur halaman",
        "Buang perubahan susunan halaman?",
        move |yes| {
            if yes {
                run(&weak, State::organize_close);
            }
        },
    );
}

fn apply(weak: &Weak<MainWindow>, ask: bool) {
    if !state::with(|s| s.organize_changed()) {
        return;
    }
    if ask {
        let name = state::with(|s| s.suggested_name());
        let weak = weak.clone();
        dialog::pick_for_document(
            move || pick(name),
            move |path| run(&weak, |s| s.organize_apply(Some(path))),
        );
    } else {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let weak = weak.clone();
        confirm::ask(
            &window,
            "Atur halaman",
            "File asli akan ditimpa. Lanjutkan?",
            move |yes| {
                if yes {
                    run(&weak, |s| s.organize_apply(None));
                }
            },
        );
    }
}

// Anotasi yang belum tersimpan ikut ditulis dulu, supaya menempel ke halamannya.
fn write(job: &Apply) -> Result<(), String> {
    if job.plan.is_empty() {
        return pdfops::rearrange(&job.src, &job.dest, &job.pages).map_err(|e| e.to_string());
    }
    let staged = job.dest.with_extension("ann.tmp");
    annot::save(&job.src, &staged, &job.plan).map_err(|e| e.to_string())?;
    let done = pdfops::rearrange(&staged, &job.dest, &job.pages);
    let _ = fs::remove_file(&staged);
    done.map_err(|e| e.to_string())
}

fn finish(window: &MainWindow, job: &Apply, result: Result<(), String>) {
    match result {
        Ok(()) => {
            autosave::remove(&job.src);
            autosave::remove(&job.dest);
            let update = state::with(|s| s.organize_done(job));
            refresh(window, &update);
            toast::show(window, Kind::Ok, "Susunan halaman diterapkan");
        }
        Err(message) => {
            let update = state::with(|s| s.abort_save(&job.src));
            refresh(window, &update);
            toast::show(
                window,
                Kind::Error,
                format!("Gagal mengatur halaman: {message}"),
            );
        }
    }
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
