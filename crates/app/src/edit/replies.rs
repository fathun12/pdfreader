use engine::PageBitmap;
use pdfedit::Id;
use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};

use super::reader::{Drawn, Reply, Request};
use super::{boxes, close, panel, pixel_width, poll, search, send, show, track, view, with};
use crate::app::MainWindow;
use crate::controllers::dialog::toast::{self, Kind};

fn image(bitmap: &PageBitmap) -> Image {
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        &bitmap.rgba,
        bitmap.width,
        bitmap.height,
    );
    Image::from_rgba8(buffer)
}

pub(super) fn received(window: &MainWindow, reply: Reply) {
    if let Reply::Opened {
        dropped: Some(path),
        ..
    } = &reply
    {
        track(path, false);
    }
    if with(|_| ()).is_none() {
        return;
    }
    match reply {
        Reply::Broken(message) => {
            close(window);
            toast::show(window, Kind::Error, format!("Tidak bisa diedit: {message}"));
        }
        Reply::Opened {
            model, fonts, scan, ..
        } => {
            let page = model.page_index;
            let empty = boxes::texts(&model).next().is_none();
            if with(|s| s.page) != Some(page) {
                return;
            }
            let names: Vec<SharedString> = fonts.iter().map(SharedString::from).collect();
            window.set_edit_fonts(ModelRc::new(VecModel::from(names)));
            with(|s| {
                s.model = Some(model);
                s.fonts = fonts;
            });
            with(|s| s.scanning = scan);
            window.set_edit_busy(scan);
            if scan {
                toast::show(window, Kind::Info, "Halaman scan: menjalankan OCR…");
            }
            if empty && !scan {
                toast::show(
                    window,
                    Kind::Info,
                    "Tidak ada teks yang terbaca di halaman ini",
                );
            }
            send(Request::Draw {
                page,
                active: None,
                width: pixel_width(window),
            });
            search::select(window);
        }
        Reply::Drawn(drawn) => drawn_page(window, drawn),
        Reply::Found(hit) => search::found(window, hit),
        Reply::Decor(form) => panel::fill(window, *form),
        Reply::Elsewhere(page) => show(window, page, false),
        Reply::Rejected {
            page,
            id,
            content,
            message,
        } => {
            with(|s| {
                let typing = s.typing.as_mut().filter(|t| s.page == page && t.id == id);
                if let Some(t) = typing {
                    t.reset(&content);
                }
                s.typed.insert((page, id.0), content.clone());
            });
            toast::show(window, Kind::Error, message);
            view::paint(window);
        }
        Reply::Unwritable { page, message } => {
            if with(|s| s.page) != Some(page) {
                return;
            }
            // Hanya kegagalan saat masuk ke kotak yang minta gambar ulang, supaya tidak berputar.
            if with(|s| s.typing.take().is_some()) == Some(true) {
                send(Request::Draw {
                    page,
                    active: None,
                    width: pixel_width(window),
                });
            }
            toast::show(window, Kind::Error, format!("Tidak bisa diedit: {message}"));
            view::paint(window);
        }
    }
}

fn drawn_page(window: &MainWindow, drawn: Drawn) {
    if let Some(path) = with(|s| s.path.clone()) {
        track(&path, drawn.changed);
    }
    let fresh = with(|s| {
        s.changed = drawn.changed;
        let active = s.typing.as_ref().map(|t| t.id);
        if s.page != drawn.page || active != drawn.active {
            return false;
        }
        s.ms = drawn.ms;
        let gone = s
            .typing
            .as_ref()
            .is_some_and(|t| drawn.model.position(t.id).is_none());
        if gone {
            s.typing = None;
        }
        s.model = Some(drawn.model);
        if let Some(m) = s.model.as_ref() {
            s.picks.retain(|id| m.position(*id).is_some());
        }
        s.shot = drawn.shot.as_ref().map(image);
        s.moved = drawn.boxes;
        s.spelling = drawn.spelling;
        s.grow = drawn.grow;
        s.base = drawn.margins;
        let page = s.page;
        s.typed.retain(|(p, _), _| *p != page);
        for (id, content) in &drawn.texts {
            if active != Some(*id) {
                s.typed.insert((page, id.0), content.clone());
            }
        }
        let stepped = s.typing.as_mut().filter(|_| drawn.stepped);
        if let Some(t) = stepped {
            if let Some((_, content)) = drawn.texts.iter().find(|(id, _)| *id == t.id) {
                t.reset(content);
                s.typed.insert((page, t.id.0), content.clone());
            }
        }
        if let Some(t) = s.typing.as_mut() {
            t.laid(drawn.carets);
        }
        true
    });
    if let Some(text) = drawn.notice {
        toast::show(window, Kind::Info, text);
    }
    if fresh == Some(true) {
        view::paint(window);
        poll(window);
    }
}

/// Isi terbaru tiap kotak yang sudah diketik, per halaman.
pub(super) fn remember(id: Id, content: &str) {
    with(|s| {
        let key = (s.page, id.0);
        s.typed.insert(key, content.to_string());
    });
}

pub(super) fn latest(id: Id) -> Option<String> {
    with(|s| s.typed.get(&(s.page, id.0)).cloned()).flatten()
}
