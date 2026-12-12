use slint::{ComponentHandle, Weak};

use super::dialog::toast::{self, Kind};
use crate::app::{self, MainWindow, PlaceState};
use crate::state::{self, Click};
use crate::tools::signature;

pub fn wire(window: &MainWindow) {
    let place = window.global::<PlaceState>();
    place.on_fill_shape_picked(|id| state::with(|s| s.place_shape(id.as_str())));
    place.on_fill_size_picked(|index| {
        if let Ok(index) = usize::try_from(index) {
            state::with(|s| s.place_size(index));
        }
    });
    place.on_sign_size_picked(|index| {
        if let Ok(index) = usize::try_from(index) {
            state::with(|s| s.place_sign_size(index));
        }
    });
    if let Some(saved) = signature::load() {
        state::with(|s| s.place_signature(saved));
    }
    let weak = window.as_weak();
    window.on_place_click(move |x, y| click(&weak, x, y));
    super::pad::wire(window);
}

fn click(weak: &Weak<MainWindow>, x: f32, y: f32) {
    let Some(window) = weak.upgrade() else { return };
    let (update, result) = state::with(|s| s.place_click(x, y));
    app::apply(&window, &update);
    let place = window.global::<PlaceState>();
    match result {
        Click::Done => {}
        Click::NeedSignature => {
            toast::show(&window, Kind::Info, "Gambar tanda tangan dulu");
            place.set_pad_open(true);
            place.invoke_pad_opened();
        }
        Click::Edit(text) => {
            place.set_retype_text(text.into());
            place.set_retype_open(true);
        }
    }
}
