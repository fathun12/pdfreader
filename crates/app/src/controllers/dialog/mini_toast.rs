use std::time::Duration;

use slint::{ComponentHandle, SharedString, Timer, TimerMode};

use crate::app::{MainWindow, MiniToastState};

const WAIT: Duration = Duration::from_millis(1500);

thread_local! {
    static HIDE: Timer = Timer::default();
}

/// Tanda kecil di pojok untuk aksi kecil. Hanya dari thread UI.
pub fn show(window: &MainWindow, text: impl Into<SharedString>) {
    let state = window.global::<MiniToastState>();
    state.set_text(text.into());
    state.set_shown(true);
    let weak = window.as_weak();
    HIDE.with(|timer| {
        timer.start(TimerMode::SingleShot, WAIT, move || {
            if let Some(window) = weak.upgrade() {
                window.global::<MiniToastState>().set_shown(false);
            }
        });
    });
}
