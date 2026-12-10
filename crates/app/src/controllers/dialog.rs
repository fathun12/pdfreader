//! Dialog file Windows macet ("Sedang dikerjakan...") bila dibuka di thread UI.
//! Semua dialog file harus lewat modul ini.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use super::merge::alert;
use crate::state;

// Satu dialog saja pada satu waktu: jendela utama tetap bisa diklik.
static OPEN: AtomicBool = AtomicBool::new(false);

/// `show` jalan di thread baru, jadi tidak boleh memakai `state` (thread_local).
/// `then` jalan kembali di thread UI.
pub fn pick<T: Send + 'static>(
    show: impl FnOnce() -> Option<T> + Send + 'static,
    then: impl FnOnce(T) + Send + 'static,
) {
    if OPEN.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(move || {
        let picked = show();
        let _ = slint::invoke_from_event_loop(move || {
            OPEN.store(false, Ordering::SeqCst);
            if let Some(value) = picked {
                then(value);
            }
        });
    });
}

/// Seperti `pick`, tetapi batal bila dokumen aktif berganti selagi dialog terbuka.
pub fn pick_for_document<T: Send + 'static>(
    show: impl FnOnce() -> Option<T> + Send + 'static,
    then: impl FnOnce(T) + Send + 'static,
) {
    let before = state::with(|s| s.current_path());
    pick(show, move |value| {
        if state::with(|s| s.current_path()) == before {
            then(value);
        } else {
            alert("Dibatalkan", "Dokumen aktif sudah berganti. Ulangi.".into());
        }
    });
}
