use std::path::{Path, PathBuf};

use engine::{Event, Worker};
use slint::ComponentHandle;

use crate::controllers::{
    annotation, backdrop, compress, dialog, dropped, home, merge, ocr as scan_ui, organize,
    palette, place, retype, search, selection, settings as prefs_ui, split, tabs, tools,
};
use crate::state::{self, Update, View};
use crate::{autosave, shortcuts};

mod persist;

slint::include_modules!();

const AUTOSAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

pub fn run() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    dialog::bind(&window);
    window.set_pages(state::with(|s| s.model()));
    window.set_badges(state::with(|s| s.badges_model()));

    let events = window.as_weak();
    let worker = Worker::spawn(move |event| handle(&events, event));
    state::with(|s| s.attach(worker));

    prefs_ui::start(&window, std::env::args_os().nth(1).map(PathBuf::from));

    window.on_open_file(|| {
        dialog::pick(
            || {
                rfd::FileDialog::new()
                    .add_filter("PDF", &["pdf"])
                    .pick_file()
            },
            |path| state::with(|s| s.open_file(path)),
        );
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

    let weak = window.as_weak();
    window.on_badge_click(move |id| {
        let Some(window) = weak.upgrade() else { return };
        let Ok(id) = u64::try_from(id) else { return };
        let (update, text) = state::with(|s| s.badge_click(id));
        window.set_note_text(text.into());
        apply(&window, &update);
    });

    search::wire(&window);
    selection::wire(&window);
    annotation::wire(&window);
    scan_ui::wire(&window);
    tabs::wire(&window);
    organize::wire(&window);
    merge::wire(&window);
    split::wire(&window);
    palette::wire(&window);
    crate::controllers::autoscroll::wire(&window);
    dropped::wire(&window);
    tools::wire(&window);
    place::wire(&window);
    retype::wire(&window);
    home::wire(&window);
    prefs_ui::wire(&window);
    persist::wire(&window);
    shortcuts::wire(&window);
    backdrop::wire(&window);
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

    autosave::start();
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, AUTOSAVE_EVERY, || {
        autosave::tick();
        prefs_ui::flush(false);
    });

    window.run()?;
    autosave::stop();
    prefs_ui::flush(true);
    Ok(())
}

fn handle(window: &slint::Weak<MainWindow>, event: Event) {
    let _ = window.upgrade_in_event_loop(move |window| match event {
        Event::Opened { path, sizes } => {
            let title = format!("{} ({} halaman)", file_name(&path), sizes.len());
            autosave::tick();
            state::with(|s| s.set_path(path.clone()));
            let update = state::with(|s| s.open_tab(sizes));
            window.set_doc_title(title.into());
            window.set_error("".into());
            window.set_has_doc(true);
            window.set_home_open(false);
            apply(&window, &update);
            search::sync(&window);
            persist::load(&window, path.clone());
            tools::resume(&window, &path);
        }
        Event::Rendered {
            page,
            width,
            bitmap,
        } => state::with(|s| s.page_rendered(page, width, bitmap)),
        Event::Stripped {
            page,
            width,
            y,
            bitmap,
        } => state::with(|s| s.strip_rendered(page, width, y, bitmap)),
        Event::Outline(entries) => state::with(|s| s.outline.set(entries)),
        Event::SearchHits { query, hits } => {
            let update = state::with(|s| s.find_arrived(&query, hits));
            apply(&window, &update);
            search::sync(&window);
        }
        Event::SearchDone { query } => {
            state::with(|s| s.find.finish(&query));
            search::sync(&window);
        }
        Event::PageText { page, text } => {
            let update = state::with(|s| s.text_arrived(page, text));
            apply(&window, &update);
        }
        Event::Textless(pages) => {
            let update = state::with(|s| s.scan_textless(pages));
            apply(&window, &update);
        }
        Event::Detached => {
            organize::detached(&window);
            compress::detached(&window);
            retype::detached(&window);
            persist::run(&window);
        }
        Event::PageFailed { .. } => {}
        Event::OpenFailed { path, message } => {
            tools::forget();
            let (update, more) = state::with(|s| s.open_failed(&path));
            let message = format!("{}: {message}", file_name(&path));
            if more {
                dialog::show_when_ready(
                    rfd::MessageDialog::new()
                        .set_level(rfd::MessageLevel::Error)
                        .set_title("Gagal membuka")
                        .set_description(message),
                    |_| {},
                );
            } else {
                window.set_error(message.into());
                window.set_doc_title("".into());
                window.set_has_doc(false);
            }
            apply(&window, &update);
        }
    });
}

pub fn apply(window: &MainWindow, update: &Update) {
    window.set_total_height(update.total);
    window.set_content_width(update.width);
    window.set_current_page(update.page);
    window.set_page_count(update.page_count);
    window.set_zoom_percent(update.zoom_percent);
    window.set_thumbs_total(update.thumbs_total);
    let [x, y, w, h] = update.mark.unwrap_or_default();
    window.set_mark_visible(update.mark.is_some());
    window.set_mark_x(x);
    window.set_mark_y(y);
    window.set_mark_w(w);
    window.set_mark_h(h);
    let [bx, by] = update.bar.unwrap_or_default();
    window.set_bar_visible(update.bar.is_some());
    window.set_bar_x(bx);
    window.set_bar_y(by);
    window.set_bar_picked(update.picked.is_some());
    window.set_bar_color(update.picked.unwrap_or(-1));
    window.set_bar_ink(update.ink);
    window.set_doc_dirty(update.dirty);
    let [ax, ay, aw, ah] = update.art.unwrap_or_default();
    window.set_art_visible(update.art.is_some());
    window.set_art_x(ax);
    window.set_art_y(ay);
    window.set_art_w(aw);
    window.set_art_h(ah);
    window.global::<PlaceState>().set_ghost_on(update.armed);
    state::with(|s| s.refresh_badges());
    let [nx, ny] = update.note.unwrap_or_default();
    window.set_note_visible(update.note.is_some());
    window.set_note_x(nx);
    window.set_note_y(ny);
    if let Some((left, top)) = update.scroll_to {
        window.set_scroll_x(-left);
        window.set_scroll_y(-top);
    }
    scan_ui::sync(window);
    organize::sync(window);
    merge::sync(window);
    split::sync(window);
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}
