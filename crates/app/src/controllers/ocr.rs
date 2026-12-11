use std::path::PathBuf;
use std::sync::Mutex;
use std::thread;

use ::ocr::{Error, Event, Lang, Pack, Scan, Worker, RENDER_WIDTH};
use slint::{ComponentHandle, Weak};

use super::dialog::toast::{self, Kind};
use super::search;
use crate::app::{apply, MainWindow};
use crate::state;

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.on_ocr_start(move |lang| {
        let (Some(window), Some(lang)) = (weak.upgrade(), Lang::from_id(lang.as_str())) else {
            return;
        };
        start(&window, lang);
    });

    let weak = window.as_weak();
    window.on_ocr_redo(move |lang| {
        let (Some(window), Some(lang)) = (weak.upgrade(), Lang::from_id(lang.as_str())) else {
            return;
        };
        let update = state::with(|s| s.scan_redo(lang));
        apply(&window, &update);
    });

    let weak = window.as_weak();
    window.on_ocr_cancel(move || {
        let Some(window) = weak.upgrade() else { return };
        let update = state::with(|s| s.scan_cancel());
        apply(&window, &update);
    });

    let weak = window.as_weak();
    window.on_ocr_dismiss(move || {
        let Some(window) = weak.upgrade() else { return };
        let update = state::with(|s| s.scan_dismiss());
        apply(&window, &update);
    });

    let weak = window.as_weak();
    window.on_ocr_fetch(move || {
        let Some(window) = weak.upgrade() else { return };
        fetch(&window);
    });
}

pub fn sync(window: &MainWindow) {
    let banner = state::with(|s| s.scan_banner());
    window.set_ocr_mode(banner.mode.into());
    window.set_ocr_text(banner.text.into());
    window.set_ocr_progress(banner.progress);
    window.set_ocr_lang(banner.lang.into());
}

fn start(window: &MainWindow, lang: Lang) {
    if !state::with(|s| s.scan_ready()) && matches!(Pack::find(), Err(Error::Missing(_))) {
        let update = state::with(|s| s.scan_pack_missing(lang));
        apply(window, &update);
        return;
    }
    if let Err(message) = ensure_worker(window) {
        toast::show(window, Kind::Error, message.clone());
        let update = state::with(|s| s.scan_notice(message));
        apply(window, &update);
        return;
    }
    let Some(path) = state::with(|s| s.scan_begin(lang)) else {
        return;
    };
    sync(window);
    // Hash file besar tidak boleh memblok UI.
    let weak = window.as_weak();
    thread::spawn(move || {
        let key = ::ocr::file_key(&path).map_err(|e| e.to_string());
        let _ = weak.upgrade_in_event_loop(move |window| {
            let update = match key {
                Ok(key) => state::with(|s| s.scan_launch(&path, key)),
                Err(message) => {
                    toast::show(&window, Kind::Error, message.clone());
                    state::with(|s| s.scan_notice(message))
                }
            };
            apply(&window, &update);
        });
    });
}

/// Mengunduh OCR pack di thread sendiri; bila berhasil, OCR yang tertunda dimulai.
fn fetch(window: &MainWindow) {
    if state::with(|s| s.scan_fetching()) {
        return;
    }
    let update = state::with(|s| s.scan_fetch_begin());
    apply(window, &update);
    let weak = window.as_weak();
    thread::spawn(move || {
        let reporter = weak.clone();
        let result = ::ocr::install_pack(move |done, total| {
            let _ = reporter.upgrade_in_event_loop(move |window| {
                let update = state::with(|s| s.scan_fetch_progress(done, total));
                apply(&window, &update);
            });
        });
        let failure = result.err().map(|e| e.to_string());
        let _ = weak.upgrade_in_event_loop(move |window| {
            match &failure {
                Some(message) => {
                    let text = format!("Unduh OCR pack gagal: {message}");
                    toast::show(&window, Kind::Error, text);
                }
                None => toast::show(&window, Kind::Ok, "OCR pack terpasang"),
            }
            let (update, lang) = state::with(|s| s.scan_fetch_end(failure));
            apply(&window, &update);
            if let Some(lang) = lang {
                start(&window, lang);
            }
        });
    });
}

fn ensure_worker(window: &MainWindow) -> Result<(), String> {
    if state::with(|s| s.scan_ready()) {
        return Ok(());
    }
    let pack = Pack::find().map_err(|e| e.to_string())?;
    let engine = state::with(|s| s.engine()).ok_or("Tidak ada dokumen terbuka")?;
    let path = state::with(|s| s.scan_path());
    let weak = window.as_weak();
    let worker = Worker::spawn(
        pack,
        move |page| capture(&engine, &path, page),
        move |event| deliver(&weak, event),
    );
    state::with(|s| s.scan_attach(worker));
    Ok(())
}

// Dijalankan di thread OCR: meminta engine merender halaman dan menunggu.
fn capture(engine: &engine::Worker, path: &Mutex<Option<PathBuf>>, page: usize) -> Option<Scan> {
    let path = path.lock().ok()?.clone()?;
    let (bitmap, points) = engine.capture(&path, i32::try_from(page).ok()?, RENDER_WIDTH)?;
    Some(Scan {
        scale: bitmap.width as f32 / points.max(1.0),
        width: bitmap.width,
        height: bitmap.height,
        rgba: bitmap.rgba,
    })
}

// Toast dari perubahan mode banner: running ke done = selesai, masuk notice = gagal.
fn deliver(weak: &Weak<MainWindow>, event: Event) {
    let _ = weak.upgrade_in_event_loop(move |window| {
        let before = state::with(|s| s.scan_banner().mode.to_string());
        let update = state::with(|s| s.scan_event(event));
        apply(&window, &update);
        search::sync(&window);
        let after = state::with(|s| s.scan_banner());
        if before == "running" && after.mode == "done" {
            toast::show(&window, Kind::Ok, "OCR selesai");
        } else if before != "notice" && after.mode == "notice" {
            toast::show(&window, Kind::Error, after.text);
        }
    });
}
