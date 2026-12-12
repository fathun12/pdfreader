//! Dialog file Windows macet ("Sedang dikerjakan...") bila dibuka di thread UI.
//! Semua dialog file harus lewat modul ini.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use raw_window_handle::HasWindowHandle;
use slint::{ComponentHandle, SharedString, Timer, TimerMode};

use super::merge::alert;
use crate::app::MainWindow;
use crate::state;

pub mod mini_toast;
pub mod toast;

// Satu dialog saja pada satu waktu: jendela utama tetap bisa diklik.
static OPEN: AtomicBool = AtomicBool::new(false);

const READY_EVERY: Duration = Duration::from_millis(50);
const READY_TRIES: u32 = 100;

thread_local! {
    static PARENT: RefCell<Option<slint::Weak<MainWindow>>> = const { RefCell::new(None) };
    static READY: Timer = Timer::default();
}

/// Dipanggil sekali di thread UI, sebelum dialog pesan mana pun.
pub fn bind(window: &MainWindow) {
    PARENT.with(|p| *p.borrow_mut() = Some(window.as_weak()));
}

/// Semua dialog pesan lewat sini, hanya dari thread UI. Tanpa jendela induk, dialog
/// bisa muncul di belakang jendela utama dan mengunci jendela tanpa terlihat.
pub fn show(dialog: rfd::MessageDialog) -> rfd::MessageDialogResult {
    show_owned(dialog).unwrap_or_else(|dialog| (*dialog).show())
}

/// Err bila jendela atau HWND-nya belum ada: rfd diam-diam membuang induk yang gagal
/// dibaca, dan dialog tanpa induk nyasar ke belakang jendela.
fn show_owned(
    dialog: rfd::MessageDialog,
) -> Result<rfd::MessageDialogResult, Box<rfd::MessageDialog>> {
    let window = PARENT.with(|p| p.borrow().as_ref().and_then(slint::Weak::upgrade));
    let Some(window) = window else {
        return Err(Box::new(dialog));
    };
    let handle = window.window().window_handle();
    if handle.window_handle().is_err() {
        return Err(Box::new(dialog));
    }
    Ok(dialog.set_parent(&handle).show())
}

/// Untuk dialog yang bisa muncul saat start: menunggu HWND ada (maks 5 detik), lalu tampil
/// sebagai anak jendela. `then` jalan di thread UI setelah dialog dijawab.
pub fn show_when_ready(
    dialog: rfd::MessageDialog,
    then: impl FnOnce(rfd::MessageDialogResult) + 'static,
) {
    let dialog = match show_owned(dialog) {
        Ok(answer) => return then(answer),
        Err(dialog) => dialog,
    };
    let mut waiting = Some((dialog, then));
    let mut tries = 0;
    READY.with(|timer| {
        timer.start(TimerMode::Repeated, READY_EVERY, move || {
            tries += 1;
            let Some((dialog, then)) = waiting.take() else {
                return;
            };
            match show_owned(*dialog) {
                Ok(answer) => {
                    READY.with(Timer::stop);
                    then(answer);
                }
                Err(dialog) if tries < READY_TRIES => waiting = Some((dialog, then)),
                Err(dialog) => {
                    READY.with(Timer::stop);
                    then((*dialog).show());
                }
            }
        });
    });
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
