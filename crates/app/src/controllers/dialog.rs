//! Dialog file Windows macet ("Sedang dikerjakan...") bila dibuka di thread UI.
//! Semua dialog file harus lewat modul ini.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use slint::{ComponentHandle, SharedString};

use super::merge::alert;
use crate::app::MainWindow;
use crate::state;

pub mod confirm;
pub mod mini_toast;
pub mod toast;

// Satu dialog saja pada satu waktu: jendela utama tetap bisa diklik.
static OPEN: AtomicBool = AtomicBool::new(false);

thread_local! {
    static PARENT: RefCell<Option<slint::Weak<MainWindow>>> = const { RefCell::new(None) };
}

/// Dipanggil sekali di thread UI, sebelum dialog pesan mana pun.
pub fn bind(window: &MainWindow) {
    PARENT.with(|p| *p.borrow_mut() = Some(window.as_weak()));
    confirm::wire(window);
}

/// Dialog pesan Windows, hanya dari thread UI. Dialog yang bisa muncul saat start
/// (draft, gagal membuka) memakai `confirm`: dialog Windows-nya terbukti tak tampil.
pub fn show(dialog: rfd::MessageDialog) -> rfd::MessageDialogResult {
    let handle = PARENT.with(|p| {
        let window = p.borrow().as_ref()?.upgrade()?;
        Some(window.window().window_handle())
    });
    match handle {
        Some(handle) => dialog.set_parent(&handle).show(),
        None => dialog.show(),
    }
}

/// Toast tanpa jendela di tangan, lewat jendela induk dari `bind`. Hanya dari thread UI.
pub fn notify(kind: toast::Kind, text: impl Into<SharedString>) {
    let window = PARENT.with(|p| p.borrow().as_ref().and_then(slint::Weak::upgrade));
    if let Some(window) = window {
        toast::show(&window, kind, text);
    }
}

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
