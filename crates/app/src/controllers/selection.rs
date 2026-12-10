use slint::{ComponentHandle, Weak};

use crate::app::{apply, MainWindow};
use crate::state::{self, State, Update};

pub fn wire(window: &MainWindow) {
    window.set_overlays(state::with(|s| s.overlay_model()));

    let weak = window.as_weak();
    window.on_select_down(move |x, y| run(&weak, |s| s.select_down(x, y)));
    let weak = window.as_weak();
    window.on_select_move(move |x, y| run(&weak, |s| s.select_move(x, y)));
    let weak = window.as_weak();
    window.on_select_up(move || run(&weak, State::select_up));
    let weak = window.as_weak();
    window.on_select_clear(move || run(&weak, State::select_clear));

    window.on_copy_selection(|| {
        if let Some(text) = state::with(|s| s.selected_text()) {
            copy(&text);
        }
    });
}

pub fn run(weak: &Weak<MainWindow>, f: impl FnOnce(&mut State) -> Update) {
    let Some(window) = weak.upgrade() else { return };
    let update = state::with(f);
    apply(&window, &update);
}

fn copy(text: &str) {
    if let Ok(mut clipboard) = arboard::Clipboard::new() {
        let _ = clipboard.set_text(text);
    }
}
