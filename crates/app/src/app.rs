use std::path::{Path, PathBuf};

use engine::{Event, Worker};
use slint::ComponentHandle;

use crate::bridge;

slint::include_modules!();

const RENDER_WIDTH: u32 = 1600;

pub fn run() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let events = window.as_weak();
    let worker = Worker::spawn(move |event| handle(&events, event));

    if let Some(path) = std::env::args_os().nth(1) {
        start(&worker, PathBuf::from(path));
    }

    window.on_open_file(move || {
        let picked = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .pick_file();
        if let Some(path) = picked {
            start(&worker, path);
        }
    });

    window.run()
}

fn start(worker: &Worker, path: PathBuf) {
    worker.open(path);
    worker.render(vec![(0, RENDER_WIDTH)]);
}

fn handle(window: &slint::Weak<MainWindow>, event: Event) {
    let _ = window.upgrade_in_event_loop(move |window| match event {
        Event::Opened { path, sizes } => {
            let title = format!("{} ({} halaman)", file_name(&path), sizes.len());
            window.set_doc_title(title.into());
            window.set_error("".into());
            window.set_has_doc(true);
        }
        Event::Rendered {
            page: 0, bitmap, ..
        } => window.set_page_image(bridge::to_image(&bitmap)),
        Event::Rendered { .. } | Event::PageFailed { .. } => {}
        Event::OpenFailed(message) => {
            window.set_error(message.into());
            window.set_doc_title("".into());
            window.set_has_doc(false);
        }
    });
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}
