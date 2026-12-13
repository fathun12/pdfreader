use slint::ComponentHandle;

use super::dialog;
use crate::app::{apply, MainWindow};
use crate::{autosave, state};

pub fn wire(window: &MainWindow) {
    window.set_tabs(state::with(|s| s.tab_model()));

    window.on_tab_picked(|index| {
        if let Ok(index) = usize::try_from(index) {
            state::with(|s| s.activate(index));
        }
    });

    let weak = window.as_weak();
    window.on_tab_closed(move |index| {
        let (Some(window), Ok(index)) = (weak.upgrade(), usize::try_from(index)) else {
            return;
        };
        close(&window, index);
    });
}

/// Menutup tab; perubahan yang belum disimpan dikonfirmasi dulu dan dibuang bila setuju.
pub fn close(window: &MainWindow, index: usize) {
    if state::with(|s| s.locked()) {
        return;
    }
    let (dirty, name, path) =
        state::with(|s| (s.tab_dirty(index), s.tab_name(index), s.tab_path(index)));
    let Some(path) = path else { return };
    if dirty && !confirm(&name) {
        return;
    }
    let update = state::with(|s| s.close_tab(index));
    if dirty {
        autosave::remove(&path);
        crate::edit::forget(&path);
    }
    if !state::with(|s| s.has_tabs()) {
        window.set_has_doc(false);
        window.set_doc_title("".into());
        window.set_error("".into());
    }
    apply(window, &update);
}

fn confirm(name: &str) -> bool {
    let answer = dialog::show(
        rfd::MessageDialog::new()
            .set_title("Tutup tab")
            .set_description(format!(
                "{name} punya perubahan yang belum disimpan. Tutup dan buang perubahan?"
            ))
            .set_buttons(rfd::MessageButtons::YesNo),
    );
    answer == rfd::MessageDialogResult::Yes
}
