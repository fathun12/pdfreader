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
    window.on_view_changed(move |top, width, height| {
        let Some(window) = weak.upgrade() else { return };
        let dpr = window.window().scale_factor();
        let view = View {
            top,
            width,
            height,
            dpr,
        };
        let update = state::with(|s| s.view_changed(view));
        apply(&window, &update);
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
    if let Some(top) = update.scroll_to {
        window.set_scroll_y(-top);
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}