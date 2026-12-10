use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use slint::{ComponentHandle, Weak};

use super::dialog;
use super::merge::alert;
use super::selection::run;
use crate::app::{apply as refresh, MainWindow};
use crate::split::Mode;
use crate::state::{self, SplitJob, SplitTarget, State};

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.on_split(move || toggle(&weak));
    let weak = window.as_weak();
    window.on_split_mode(move |id| {
        if let Some(mode) = Mode::from_id(id.as_str()) {
            run(&weak, |s| s.split_mode(mode));
        }
    });
    let weak = window.as_weak();
    window.on_split_edited(move |text| run(&weak, |s| s.split_text(text.as_str())));
    let weak = window.as_weak();
    window.on_split_apply(move || apply(&weak));
    let weak = window.as_weak();
    window.on_split_cancel(move || run(&weak, State::split_close));
}

pub fn sync(window: &MainWindow) {
    let info = state::with(|s| s.split_info());
    window.set_splitting(info.is_some());
    window.set_split_info(info.unwrap_or_default());
}

fn toggle(weak: &Weak<MainWindow>) {
    if state::with(|s| s.splitting()) {
        run(weak, State::split_close);
    } else {
        run(weak, State::split_open);
    }
}

fn apply(weak: &Weak<MainWindow>) {
    let Some((mode, src)) = state::with(|s| s.split_ready()) else {
        return;
    };
    let weak = weak.clone();
    dialog::pick_for_document(
        move || pick(mode, &src),
        move |target| split_to(&weak, mode, target),
    );
}

fn split_to(weak: &Weak<MainWindow>, mode: Mode, target: SplitTarget) {
    // Mode pecah bisa sudah ditutup atau diganti selagi dialog terbuka.
    if state::with(|s| s.split_ready()).is_none_or(|(now, _)| now != mode) {
        return;
    }
    if let SplitTarget::File(dest) = &target {
        if state::with(|s| s.is_current(dest)) {
            alert(
                "Ekstrak halaman",
                "File itu sedang terbuka. Pilih nama lain.".into(),
            );
            return;
        }
    }
    let (update, job) = state::with(|s| s.split_begin(target));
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

fn pick(mode: Mode, src: &Path) -> Option<SplitTarget> {
    let folder = src.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut dialog = rfd::FileDialog::new();
    if folder.is_dir() {
        dialog = dialog.set_directory(&folder);
    }
    if mode != Mode::Extract {
        return dialog.pick_folder().map(SplitTarget::Folder);
    }
    let mut path = dialog
        .add_filter("PDF", &["pdf"])
        .set_file_name(format!("{}-ekstrak.pdf", stem(src)))
        .save_file()?;
    if path.extension().is_none() {
        path.set_extension("pdf");
    }
    Some(SplitTarget::File(path))
}

// Anotasi yang belum tersimpan ditulis dulu, supaya ikut masuk ke hasil.
fn work(job: &SplitJob) -> Result<Vec<PathBuf>, String> {
    let name = stem(&job.src);
    let staged = match &job.target {
        SplitTarget::Folder(dir) => dir.join(format!("{name}.ann.tmp")),
        SplitTarget::File(dest) => dest.with_extension("ann.tmp"),
    };
    let source = match &job.stage {
        Some(plan) => {
            annot::save(&job.src, &staged, plan).map_err(|e| e.to_string())?;
            staged.clone()
        }
        None => job.src.clone(),
    };
    let done = write(job, &source, &name);
    if job.stage.is_some() {
        let _ = fs::remove_file(&staged);
    }
    done
}

fn write(job: &SplitJob, source: &Path, name: &str) -> Result<Vec<PathBuf>, String> {
    let written = match &job.target {
        SplitTarget::Folder(dir) => pdfops::split(source, dir, name, &job.groups),
        SplitTarget::File(dest) => {
            let pages = job.groups.concat();
            pdfops::extract(source, dest, &pages).map(|()| vec![dest.clone()])
        }
    };
    written.map_err(|e| e.to_string())
}

fn finish(window: &MainWindow, job: &SplitJob, result: Result<Vec<PathBuf>, String>) {
    match result {
        Ok(files) => {
            let update = state::with(|s| s.split_done(&job.target));
            refresh(window, &update);
            if let SplitTarget::Folder(dir) = &job.target {
                let _ = dialog::show(
                    rfd::MessageDialog::new()
                        .set_title("Pecah PDF")
                        .set_description(format!(
                            "{} file ditulis ke {}",
                            files.len(),
                            dir.display()
                        )),
                );
            }
        }
        Err(message) => {
            let update = state::with(State::split_failed);
            refresh(window, &update);
            alert("Gagal memecah", message);
        }
    }
}

fn stem(path: &Path) -> String {
    path.file_stem().map_or_else(
        || "dokumen".to_string(),
        |s| s.to_string_lossy().into_owned(),
    )
}
