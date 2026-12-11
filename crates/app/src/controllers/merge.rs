use std::fs;
use std::path::PathBuf;
use std::thread;

use slint::{ComponentHandle, Weak};

use super::dialog;
use super::dialog::toast::{self, Kind};
use super::selection::run;
use crate::app::{apply as refresh, file_name, MainWindow};
use crate::state::{self, MergeJob, State, Update};

pub fn wire(window: &MainWindow) {
    window.set_merge_rows(state::with(|s| s.merge_rows_model()));

    let weak = window.as_weak();
    window.on_merge(move || toggle(&weak));
    let weak = window.as_weak();
    window.on_merge_add(move || add(&weak));
    let weak = window.as_weak();
    window.on_merge_remove(move |index| at(&weak, index, |s, i| s.merge_remove(i)));
    let weak = window.as_weak();
    window.on_merge_shift(move |index, delta| {
        at(&weak, index, |s, i| s.merge_shift(i, delta));
    });
    let weak = window.as_weak();
    window.on_merge_range(move |index, text| {
        at(&weak, index, |s, i| s.merge_range(i, text.as_str()));
    });
    let weak = window.as_weak();
    window.on_merge_apply(move || apply(&weak));
    let weak = window.as_weak();
    window.on_merge_cancel(move || run(&weak, State::merge_close));
}

pub fn sync(window: &MainWindow) {
    let info = state::with(|s| s.merge_info());
    window.set_merging(info.is_some());
    window.set_merge_info(info.unwrap_or_default());
}

fn toggle(weak: &Weak<MainWindow>) {
    if state::with(|s| s.merging()) {
        run(weak, State::merge_close);
    } else {
        run(weak, |s| s.merge_open(true));
    }
}

fn at(weak: &Weak<MainWindow>, index: i32, f: impl FnOnce(&mut State, usize) -> Update) {
    if let Ok(index) = usize::try_from(index) {
        run(weak, |s| f(s, index));
    }
}

// Jumlah halaman dihitung di thread sendiri: file besar tidak boleh memblok UI.
fn add(weak: &Weak<MainWindow>) {
    let weak = weak.clone();
    dialog::pick(
        || {
            rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .pick_files()
        },
        move |paths| {
            if state::with(|s| s.merging()) {
                count(weak, paths);
            }
        },
    );
}

pub fn count(weak: Weak<MainWindow>, paths: Vec<PathBuf>) {
    thread::spawn(move || {
        let counted: Vec<(PathBuf, Result<usize, String>)> = paths
            .into_iter()
            .map(|path| {
                let count = pdfops::page_count(&path).map_err(|e| e.to_string());
                (path, count)
            })
            .collect();
        let _ = weak.upgrade_in_event_loop(move |window| added(&window, counted));
    });
}

fn added(window: &MainWindow, counted: Vec<(PathBuf, Result<usize, String>)>) {
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for (path, count) in counted {
        match count {
            Ok(pages) => good.push((path, pages)),
            Err(message) => bad.push(format!("{}: {message}", file_name(&path))),
        }
    }
    let update = state::with(|s| s.merge_added(good));
    refresh(window, &update);
    if !bad.is_empty() {
        alert("Gagal menambah file", bad.join("; "));
    }
}

fn apply(weak: &Weak<MainWindow>) {
    let Some(folder) = state::with(|s| s.merge_ready()) else {
        return;
    };
    let weak = weak.clone();
    dialog::pick_for_document(move || pick(folder), move |dest| merge_to(&weak, dest));
}

fn merge_to(weak: &Weak<MainWindow>, dest: PathBuf) {
    // Mode gabung bisa sudah ditutup selagi dialog terbuka.
    if state::with(|s| s.merge_ready()).is_none() {
        return;
    }
    if state::with(|s| s.is_current(&dest)) {
        alert(
            "Gabung PDF",
            "File itu sedang terbuka. Pilih nama lain.".into(),
        );
        return;
    }
    let (update, job) = state::with(|s| s.merge_begin(dest));
    if let Some(window) = weak.upgrade() {
        refresh(&window, &update);
    }
    let Some(job) = job else { return };
    let weak = weak.clone();
    thread::spawn(move || {
        let result = work(&job);
        let _ = weak.upgrade_in_event_loop(move |window| finish(&window, &job, result));
    });
}

// Anotasi dokumen aktif yang belum tersimpan ditulis dulu, supaya ikut masuk ke hasil.
fn work(job: &MergeJob) -> Result<(), String> {
    let mut parts = job.parts.clone();
    let staged = job.dest.with_extension("ann.tmp");
    if let Some((src, plan)) = &job.stage {
        annot::save(src, &staged, plan).map_err(|e| e.to_string())?;
        for part in parts.iter_mut().filter(|p| p.path == *src) {
            part.path.clone_from(&staged);
        }
    }
    let done = pdfops::merge(&parts, &job.dest).map_err(|e| e.to_string());
    let _ = fs::remove_file(&staged);
    done
}

fn finish(window: &MainWindow, job: &MergeJob, result: Result<(), String>) {
    match result {
        Ok(()) => {
            let update = state::with(|s| s.merge_done(&job.dest));
            refresh(window, &update);
            toast::show(
                window,
                Kind::Ok,
                format!("Digabung menjadi {}", file_name(&job.dest)),
            );
        }
        Err(message) => {
            let update = state::with(State::merge_failed);
            refresh(window, &update);
            alert("Gagal menggabung", message);
        }
    }
}

fn pick(folder: PathBuf) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .set_file_name("gabungan.pdf");
    if folder.is_dir() {
        dialog = dialog.set_directory(folder);
    }
    let mut path = dialog.save_file()?;
    if path.extension().is_none() {
        path.set_extension("pdf");
    }
    Some(path)
}

/// Galat singkat sebagai toast; dipakai banyak controller.
pub fn alert(title: &str, text: String) {
    dialog::notify(Kind::Error, format!("{title}: {text}"));
}
