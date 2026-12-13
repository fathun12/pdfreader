//! Cetak. Salinan beranotasi dibuat di folder sementara, dialog cetak Windows dibuka, lalu
//! tiap halaman dirender worker pdfium (maksimal 300 dpi) dan dikirim ke printer. Kerja berat
//! di thread sendiri; mulai, kemajuan, hasil, dan galat selalu lewat toast.

mod win;

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use engine::Worker;
use slint::ComponentHandle;

use super::dialog::toast::{self, Kind};
use crate::app::{apply, file_name, MainWindow};
use crate::state;

const MAX_DPI: f32 = 300.0;

// Satu cetakan pada satu waktu: kerjanya memakai worker pdfium yang sama dengan tampilan.
static BUSY: AtomicBool = AtomicBool::new(false);

// Ok(None) = dibatalkan di dialog cetak.
type Done = Result<Option<String>, String>;

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.on_print(move || {
        if let Some(window) = weak.upgrade() {
            start(&window);
        }
    });
}

pub fn start(window: &MainWindow) {
    if state::with(|s| s.locked()) {
        return;
    }
    if BUSY.load(Ordering::SeqCst) {
        toast::show(window, Kind::Info, "Cetak sebelumnya masih berjalan");
        return;
    }
    let (update, job) = state::with(|s| s.print_job());
    apply(window, &update);
    let Some((src, plan, worker)) = job else {
        toast::show(
            window,
            Kind::Error,
            "Cetak belum bisa: buka PDF dulu, atau tunggu simpan selesai",
        );
        return;
    };
    BUSY.store(true, Ordering::SeqCst);
    toast::show(window, Kind::Info, "Menyiapkan cetak");
    let owner = win::owner();
    let weak = window.as_weak();
    thread::spawn(move || {
        let result = run(&weak, &src, &plan, &worker, owner);
        let _ = weak.upgrade_in_event_loop(move |window| finish(&window, result));
    });
}

fn run(
    weak: &slint::Weak<MainWindow>,
    src: &Path,
    plan: &annot::Plan,
    worker: &Worker,
    owner: usize,
) -> Done {
    let tmp = std::env::temp_dir().join(format!("pdfreader-cetak-{}.pdf", std::process::id()));
    annot::save(src, &tmp, plan).map_err(|e| format!("Gagal menyiapkan cetak: {e}"))?;
    let result = send(weak, &tmp, &file_name(src), worker, owner);
    worker.print_close();
    let _ = fs::remove_file(&tmp);
    result
}

fn send(
    weak: &slint::Weak<MainWindow>,
    tmp: &Path,
    name: &str,
    worker: &Worker,
    owner: usize,
) -> Done {
    let pages = worker
        .print_open(tmp)
        .ok_or("Salinan cetak tidak bisa dibuka")?;
    let Some(win::Choice { printer, from, to }) = win::ask(owner, pages) else {
        return Ok(None);
    };
    let (area_w, area_h, dpi) = printer.area();
    let k = (MAX_DPI / dpi as f32).min(1.0);
    let box_w = ((area_w as f32 * k) as u32).max(1);
    let box_h = ((area_h as f32 * k) as u32).max(1);
    if !printer.begin(name) {
        return Err("Printer menolak pekerjaan cetak".into());
    }
    let total = to - from + 1;
    for (n, page) in (from..=to).enumerate() {
        progress(weak, format!("Mencetak: halaman {} dari {total}", n + 1));
        let Some(bitmap) = worker.print_page(page - 1, box_w, box_h) else {
            printer.abort();
            return Err(format!("Halaman {page} gagal dirender"));
        };
        if !printer.start_page() || !printer.draw(bitmap) || !printer.end_page() {
            printer.abort();
            return Err(format!("Printer menolak halaman {page}"));
        }
    }
    printer.finish();
    Ok(Some(format!("Dikirim ke printer: {total} halaman")))
}

fn progress(weak: &slint::Weak<MainWindow>, text: String) {
    let _ = weak.upgrade_in_event_loop(move |window| toast::show(&window, Kind::Info, text));
}

fn finish(window: &MainWindow, result: Done) {
    BUSY.store(false, Ordering::SeqCst);
    match result {
        Ok(Some(text)) => toast::show(window, Kind::Ok, text),
        Ok(None) => toast::show(window, Kind::Info, "Cetak dibatalkan"),
        Err(message) => toast::show(window, Kind::Error, message),
    }
}
