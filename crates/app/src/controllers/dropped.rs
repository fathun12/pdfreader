use std::path::Path;

use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
use slint::ComponentHandle;

use crate::app::MainWindow;
use crate::state;

/// Membuka PDF yang dijatuhkan dari Explorer ke jendela.
pub fn wire(window: &MainWindow) {
    window.window().on_winit_window_event(|_, event| {
        if let WindowEvent::DroppedFile(path) = event {
            if is_pdf(path) {
                state::with(|s| s.open_file(path.clone()));
            }
        }
        EventResult::Propagate
    });
}

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}
