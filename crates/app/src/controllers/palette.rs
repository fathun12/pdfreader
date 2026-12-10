use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::app::{MainWindow, PaletteRow};
use crate::commands;

pub fn wire(window: &MainWindow) {
    let rows = Rc::new(VecModel::<PaletteRow>::default());
    window.set_palette_rows(ModelRc::from(Rc::clone(&rows)));
    window.on_palette_typed(move |query| rows.set_vec(commands::rows(query.as_str())));

    let weak = window.as_weak();
    window.on_palette_chosen(move |id| {
        let Some(window) = weak.upgrade() else { return };
        if let Some(command) = commands::find(id.as_str()) {
            commands::run(&window, command);
        }
    });
}
