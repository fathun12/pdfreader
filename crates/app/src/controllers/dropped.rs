use std::path::Path;

use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
use slint::ComponentHandle;

use super::dialog::toast::{self, Kind};
use super::tools;
use crate::app::MainWindow;

/// PDF yang dijatuhkan dari Explorer: masuk ke alat yang sedang terbuka, atau dibuka di tab.
pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.window().on_winit_window_event(move |_, event| {
        let Some(window) = weak.upgrade() else {
            return EventResult::Propagate;
        };
        match event {
            WindowEvent::HoveredFile(_) => window.set_drop_hover(true),
            WindowEvent::HoveredFileCancelled => window.set_drop_hover(false),
            WindowEvent::DroppedFile(path) => {
                window.set_drop_hover(false);
                if is_pdf(path) {
                    tools::dropped(&window, path.clone());
                } else {
                    toast::show(&window, Kind::Info, "Hanya file PDF yang bisa dibuka");
                }
            }
            _ => {}
        }
        EventResult::Propagate
    });
}

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}
