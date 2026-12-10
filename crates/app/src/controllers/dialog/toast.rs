use std::time::Duration;

use slint::{ComponentHandle, SharedString, Timer, TimerMode};

use crate::app::{MainWindow, ToastState};

const SHORT: Duration = Duration::from_millis(3000);
const LONG: Duration = Duration::from_millis(6000);

#[derive(Clone, Copy)]
pub enum Kind {
    Ok,
    Error,
    Info,
}

thread_local! {
    static HIDE: Timer = Timer::default();
}

/// Pemberitahuan singkat yang hilang sendiri. Hanya dari thread UI.
pub fn show(window: &MainWindow, kind: Kind, text: impl Into<SharedString>) {
    let (id, wait) = match kind {
        Kind::Ok => ("ok", SHORT),
        Kind::Error => ("error", LONG),
        Kind::Info => ("info", SHORT),
    };
    let toast = window.global::<ToastState>();
    toast.set_kind(id.into());
    toast.set_text(text.into());
    toast.set_shown(true);
    let weak = window.as_weak();
    HIDE.with(|timer| {
        timer.start(TimerMode::SingleShot, wait, move || {
            if let Some(window) = weak.upgrade() {
                window.global::<ToastState>().set_shown(false);
            }
        });
    });
}
