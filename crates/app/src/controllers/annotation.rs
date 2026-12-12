use std::rc::Rc;

use slint::{Color, ComponentHandle, ModelRc, VecModel, Weak};

use super::selection::run;
use crate::app::{self, MainWindow, SwatchItem};
use crate::state::{self, State, Update};
use crate::tools::draw::INKS;
use crate::tools::highlight::PALETTE;

pub fn wire(window: &MainWindow) {
    window.set_swatches(swatches(&PALETTE));
    window.set_ink_swatches(swatches(&INKS));
    window.set_comments(state::with(|s| s.comments_model()));

    window.on_tool_changed(|tool| state::with(|s| s.set_tool(tool.as_str())));

    window.on_color_picked(|index| {
        if let Ok(index) = usize::try_from(index) {
            state::with(|s| s.set_color(index));
        }
    });

    window.on_ink_color_picked(|index| {
        if let Ok(index) = usize::try_from(index) {
            state::with(|s| s.set_ink_color(index));
        }
    });

    window.on_width_picked(|index| {
        if let Ok(index) = usize::try_from(index) {
            state::with(|s| s.set_width(index));
        }
    });

    window.on_opacity_picked(|value| state::with(|s| s.set_opacity(value)));

    let weak = window.as_weak();
    window.on_ink_down(move |x, y| run(&weak, |s| s.ink_down(x, y)));
    let weak = window.as_weak();
    window.on_ink_move(move |x, y| run(&weak, |s| s.ink_move(x, y)));
    let weak = window.as_weak();
    window.on_ink_up(move || run(&weak, State::ink_up));

    let weak = window.as_weak();
    window.on_highlight_selection(move || run(&weak, State::highlight_selection));
    let weak = window.as_weak();
    window.on_underline_selection(move || run(&weak, State::underline_selection));
    let weak = window.as_weak();
    window.on_delete_annotation(move || run(&weak, State::delete_picked));

    let weak = window.as_weak();
    window.on_recolor_annotation(move |index| {
        let (Some(window), Ok(index)) = (weak.upgrade(), usize::try_from(index)) else {
            return;
        };
        let update = state::with(|s| s.recolor_picked(index));
        app::apply(&window, &update);
    });

    let weak = window.as_weak();
    window.on_comment_selection(move || open(&weak, State::comment_selection));
    let weak = window.as_weak();
    window.on_comment_picked(move || open(&weak, State::comment_picked));
    let weak = window.as_weak();
    window.on_note_click(move |x, y| open(&weak, |s| s.note_click(x, y)));
    let weak = window.as_weak();
    window.on_comment_pick(move |id| open(&weak, |s| s.comment_focus(id)));

    window.on_note_changed(|text| state::with(|s| s.note_changed(text.as_str())));
    let weak = window.as_weak();
        window.on_note_save(move || {
        use crate::controllers::dialog::toast::{self, Kind};
        let has_text = state::with(|s| s.note_has_text());
        run(&weak, State::note_save);
        if let Some(window) = weak.upgrade() {
            let (kind, text) = if has_text {
                (Kind::Ok, "Catatan disimpan. Simpan PDF untuk menulis ke file")
            } else {
                (Kind::Error, "Catatan kosong, tidak disimpan")
            };
            toast::show(&window, kind, text.to_string());
        }
    });
    let weak = window.as_weak();
    window.on_note_remove(move || run(&weak, State::note_remove));
}

fn swatches(palette: &[(&str, [u8; 3])]) -> ModelRc<SwatchItem> {
    let items: Vec<SwatchItem> = palette
        .iter()
        .map(|&(name, [r, g, b])| SwatchItem {
            color: Color::from_rgb_u8(r, g, b),
            name: name.into(),
        })
        .collect();
    ModelRc::from(Rc::new(VecModel::from(items)))
}

/// Membuka editor: teks diisi sekali saat dibuka, sesudah itu milik TextEdit.
fn open(weak: &Weak<MainWindow>, f: impl FnOnce(&mut State) -> (Update, String)) {
    let Some(window) = weak.upgrade() else { return };
    let (update, text) = state::with(f);
    window.set_note_text(text.into());
    app::apply(&window, &update);
}
