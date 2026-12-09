use std::path::Path;

use engine::Engine;
use slint::ComponentHandle;

use crate::bridge;

slint::include_modules!();

const RENDER_WIDTH: u32 = 1600;

pub fn run() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let engine = Engine::load();

    if let Some(path) = std::env::args_os().nth(1) {
        open(&window, &engine, Path::new(&path));
    }

    let weak = window.as_weak();
    window.on_open_file(move || {
        let Some(window) = weak.upgrade() else { return };
        let picked = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .pick_file();
        if let Some(path) = picked {
            open(&window, &engine, &path);
        }
    });

    window.run()
}

fn open(window: &MainWindow, engine: &Result<Engine, engine::Error>, path: &Path) {
    match load(engine, path) {
        Ok((image, title)) => {
            window.set_page_image(image);
            window.set_doc_title(title.into());
            window.set_error("".into());
            window.set_has_doc(true);
        }
        Err(message) => {
            window.set_error(message.into());
            window.set_doc_title("".into());
            window.set_has_doc(false);
        }
    }
}

fn load(
    engine: &Result<Engine, engine::Error>,
    path: &Path,
) -> Result<(slint::Image, String), String> {
    let engine = engine.as_ref().map_err(ToString::to_string)?;
    let doc = engine.open(path).map_err(|e| e.to_string())?;
    let page = doc.render(0, RENDER_WIDTH).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    Ok((
        bridge::to_image(&page),
        format!("{name} ({} halaman)", doc.page_count()),
    ))
}
