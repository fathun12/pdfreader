use std::path::{Path, PathBuf};

use engine::{Event, Worker};
use slint::ComponentHandle;

use crate::state::{self, Update, View};

slint::include_modules!();

pub fn run() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    window.set_pages(state::with(|s| s.model()));

    let events = window.as_weak();
    let worker = Worker::spawn(move |event| handle(&events, event));
    state::with(|s| s.attach(worker));

    if let Some(path) = std::env::args_os().nth(1) {
        state::with(|s| s.open_file(PathBuf::from(path)));
    }

    window.on_open_file(|| {
        let picked = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .pick_file();
        if let Some(path) = picked {
            state::with(|s| s.open_file(path));
        }
    });

    let weak = window.as_weak();
    window.on_view_changed(move |top, left, width, height| {
        let Some(window) = weak.upgrade() else { return };
        let dpr = window.window().scale_factor();
        let view = View {
            top,
            left,
            width,
            height,
            dpr,
        };
        let update = state::with(|s| s.view_changed(view));
        apply(&window, &update);
    });

    let weak = window.as_weak();
    window.on_zoom_wheel(move |delta, x, y| {
        let Some(window) = weak.upgrade() else { return };
        let update = state::with(|s| s.zoom_by((delta / 1000.0).exp(), (x, y)));
        apply(&window, &update);
    });

    let weak = window.as_weak();
    window.on_zoom_key(move |key| {
        let Some(window) = weak.upgrade() else { return };
        let update = state::with(|s| s.zoom_key(key.as_str()));
        apply(&window, &update);
    });

    let weak = window.as_weak();
    window.on_zoom_click(move |x, y, out| {
        let Some(window) = weak.upgrade() else { return };
        let update = state::with(|s| s.zoom_click((x, y), out));
        apply(&window, &update);
    });

    let weak = window.as_weak();
    window.on_goto_page(move |text| {
        let Some(window) = weak.upgrade() else { return };
        let Ok(number) = text.trim().parse::<usize>() else {
            return;
        };
        let update = state::with(|s| s.goto_page(number.saturating_sub(1)));
        apply(&window, &update);
    });

    window.set_thumbs(state::with(|s| s.thumbs_model()));

    let weak = window.as_weak();
    window.on_thumbs_view(move |top, height| {
        let Some(window) = weak.upgrade() else { return };
        let update = state::with(|s| s.thumbs_view(top, height));
        apply(&window, &update);
    });

    window.on_panel_changed(|panel| {
        if panel.as_str() != "thumbs" {
            state::with(|s| s.thumbs_close());
        }
    });

    window.run()
}

fn handle(window: &slint::Weak<MainWindow>, event: Event) {
    let _ = window.upgrade_in_event_loop(move |window| match event {
        Event::Opened { path, sizes } => {
            let title = format!("{} ({} halaman)", file_name(&path), sizes.len());
            let update = state::with(|s| s.open(sizes));
            window.set_doc_title(title.into());
            window.set_error("".into());
            window.set_has_doc(true);
            apply(&window, &update);
        }
        Event::Rendered {
            page,
            width,
            bitmap,
        } => state::with(|s| s.page_rendered(page, width, &bitmap)),
        Event::PageFailed { .. } => {}
        Event::OpenFailed(message) => {
            window.set_error(message.into());
            window.set_doc_title("".into());
            window.set_has_doc(false);
        }
    });
}

fn apply(window: &MainWindow, update: &Update) {
    window.set_total_height(update.total);
    window.set_content_width(update.width);
    window.set_current_page(update.page);
    window.set_page_count(update.page_count);
    window.set_zoom_percent(update.zoom_percent);
    window.set_thumbs_total(update.thumbs_total);
    if let Some((left, top)) = update.scroll_to {
        window.set_scroll_x(-left);
        window.set_scroll_y(-top);
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}
