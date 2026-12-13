use slint::ComponentHandle;

use crate::app::{apply, MainWindow};
use crate::controllers::{print, tabs};
use crate::state::{self, State};

/// Pintasan Ctrl yang berlaku di seluruh jendela.
pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.on_shortcut(move |key, shift| {
        let Some(window) = weak.upgrade() else {
            return false;
        };
        match (key.to_lowercase().as_str(), shift) {
            ("z", false) => apply(&window, &state::with(State::undo)),
            ("y", false) | ("z", true) => apply(&window, &state::with(State::redo)),
            ("s", false) => window.invoke_save(),
            ("s", true) => window.invoke_save_as(),
            ("o", false) => window.invoke_open_file(),
            ("p", false) => print::start(&window),
            ("f", false) => window.set_panel("search".into()),
            ("k", false) => window.set_palette_open(true),
            ("w", false) => tabs::close(&window, state::with(|s| s.active_tab())),
            ("\t", back) => state::with(|s| s.cycle(!back)),
            _ => return false,
        }
        true
    });
}
