use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel, Weak};

use super::dialog::toast::{self, Kind};
use super::selection::run;
use crate::app::{self, MainWindow, PlaceState, SlotItem};
use crate::overlay::art;
use crate::state::{self, Click};
use crate::tools::signature::{self, library};

const SLOT_BOX: [f32; 2] = [240.0, 80.0];
const GHOST_BOX: [f32; 2] = [720.0, 300.0];
const NUDGE: f32 = 1.0;
const NUDGE_FAR: f32 = 10.0;
const SCALE_STEP: f32 = 1.2;
const TURN_STEP: f32 = 15.0;

pub fn wire(window: &MainWindow) {
    let place = window.global::<PlaceState>();
    place.on_fill_shape_picked(|id| state::with(|s| s.place_shape(id.as_str())));
    place.on_fill_size_picked(|index| {
        if let Ok(index) = usize::try_from(index) {
            state::with(|s| s.place_size(index));
        }
    });

    state::with(|s| s.sign_load(library::load()));
    refresh_slots(window);

    let weak = window.as_weak();
    place.on_sign_use(move |index| {
        if let (Some(window), Ok(index)) = (weak.upgrade(), usize::try_from(index)) {
            arm(&window, index);
        }
    });
    let weak = window.as_weak();
    place.on_sign_remove(move |index| {
        let (Some(window), Ok(index)) = (weak.upgrade(), usize::try_from(index)) else {
            return;
        };
        if state::with(|s| s.sign_remove(index)) {
            library::save(&state::with(|s| s.sign_slots()));
            refresh_slots(&window);
            window.global::<PlaceState>().set_ghost_on(false);
            toast::show(&window, Kind::Ok, "Tanda tangan dihapus");
        }
    });

    let weak = window.as_weak();
    window.on_place_click(move |x, y| click(&weak, x, y));

    let weak = window.as_weak();
    window.on_art_down(move |x, y| {
        run(&weak, |s| s.art_down(x, y));
        state::with(|s| s.art_dragging())
    });
    let weak = window.as_weak();
    window.on_art_move(move |x, y| run(&weak, |s| s.art_move(x, y)));
    let weak = window.as_weak();
    window.on_art_up(move || run(&weak, |s| s.art_up()));
    let weak = window.as_weak();
    window.on_art_grip(move |x, y| run(&weak, |s| s.art_grip(x, y)));
    window.on_art_hit(|x, y| state::with(|s| s.art_hit(x, y)));
    let weak = window.as_weak();
    window.on_art_scale(move |up| {
        let factor = if up { SCALE_STEP } else { 1.0 / SCALE_STEP };
        run(&weak, |s| s.art_scale(factor));
    });
    let weak = window.as_weak();
    window.on_art_turn(move || run(&weak, |s| s.art_turn(TURN_STEP)));
    let weak = window.as_weak();
    window.on_art_flip(move || run(&weak, |s| s.art_flip()));
    let weak = window.as_weak();
    window.on_art_nudge(move |dx, dy| {
        let unit = if dx.abs().max(dy.abs()) > 1 {
            NUDGE_FAR / 10.0
        } else {
            NUDGE
        };
        run(&weak, |s| s.art_nudge(dx as f32 * unit, dy as f32 * unit));
    });

    super::pad::wire(window);
}

/// Mengisi daftar slot di flyout dari tanda tangan tersimpan.
pub fn refresh_slots(window: &MainWindow) {
    let items: Vec<SlotItem> = state::with(|s| s.sign_slots())
        .iter()
        .map(|saved| SlotItem {
            preview: art::preview(
                &saved.art,
                saved.size,
                signature::color_of(&saved.art),
                SLOT_BOX,
            )
            .unwrap_or_default(),
        })
        .collect();
    window
        .global::<PlaceState>()
        .set_slots(ModelRc::from(Rc::new(VecModel::from(items))));
}

/// Tanda tangan slot `index` mengikuti kursor sampai ditempel.
pub fn arm(window: &MainWindow, index: usize) {
    let Some(saved) = state::with(|s| s.place_arm(index)) else {
        return;
    };
    let place = window.global::<PlaceState>();
    let width = signature::default_width(saved.size);
    place.set_ghost_w(width);
    place.set_ghost_h(width * saved.size[1] / saved.size[0].max(1.0));
    let color = signature::color_of(&saved.art);
    if let Some(image) = art::preview(&saved.art, saved.size, color, GHOST_BOX) {
        place.set_ghost_image(image);
    }
    place.set_ghost_on(true);
}

fn click(weak: &Weak<MainWindow>, x: f32, y: f32) {
    let Some(window) = weak.upgrade() else { return };
    let (update, result) = state::with(|s| s.place_click(x, y));
    app::apply(&window, &update);
    if let Click::Edit(text) = result {
        let place = window.global::<PlaceState>();
        place.set_retype_text(text.into());
        place.set_retype_open(true);
    }
}
