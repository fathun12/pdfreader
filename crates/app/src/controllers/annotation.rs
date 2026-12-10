use std::rc::Rc;

use slint::{Color, ComponentHandle, ModelRc, VecModel};

use super::selection::run;
use crate::app::{self, MainWindow, SwatchItem};
use crate::state::{self, State};
use crate::tools::highlight::PALETTE;

pub fn wire(window: &MainWindow) {
    let swatches: Vec<SwatchItem> = PALETTE
        .iter()
        .map(|&(name, [r, g, b])| SwatchItem {
            color: Color::from_rgb_u8(r, g, b),
            name: name.into(),
        })
        .collect();
    window.set_swatches(ModelRc::from(Rc::new(VecModel::from(swatches))));

    window.on_tool_changed(|tool| state::with(|s| s.set_tool(tool.as_str())));

    window.on_color_picked(|index| {
        if let Ok(index) = usize::try_from(index) {
            state::with(|s| s.set_color(index));
        }
    });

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
}
