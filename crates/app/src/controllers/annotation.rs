use std::rc::Rc;

use slint::{Color, ComponentHandle, ModelRc, VecModel};

use super::selection::run;
use crate::app::{MainWindow, SwatchItem};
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
}
