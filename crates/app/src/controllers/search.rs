use slint::ComponentHandle;

use crate::app::{apply, MainWindow};
use crate::state;

pub fn wire(window: &MainWindow) {
    window.set_hits(state::with(|s| s.find.model()));
    window.set_outline(state::with(|s| s.outline.model()));

    let weak = window.as_weak();
    window.on_find_submit(move |text| {
        let Some(window) = weak.upgrade() else { return };
        let update = state::with(|s| s.find_text(text.as_str()));
        apply(&window, &update);
        sync(&window);
    });

    let weak = window.as_weak();
    window.on_find_step(move |forward| {
        let Some(window) = weak.upgrade() else { return };
        let update = state::with(|s| s.find_step(forward));
        apply(&window, &update);
        sync(&window);
    });

    let weak = window.as_weak();
    window.on_find_pick(move |row| {
        let Some(window) = weak.upgrade() else { return };
        let Ok(row) = usize::try_from(row) else {
            return;
        };
        let update = state::with(|s| s.find_pick(row));
        apply(&window, &update);
        sync(&window);
    });
}

pub fn sync(window: &MainWindow) {
    let (status, current) = state::with(|s| (s.find.status(), s.find.index()));
    window.set_find_status(status.into());
    window.set_find_current(current);
}
