mod boxes;
mod reader;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use pdfedit::PdfPageModel;
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::app::{apply, EditBox, EditInfo, MainWindow};
use crate::controllers::dialog::toast::{self, Kind};
use crate::state;

struct Session {
    path: PathBuf,
    page: usize,
    ticket: u64,
    model: Option<PdfPageModel>,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static READER: RefCell<Option<Sender<reader::Request>>> = const { RefCell::new(None) };
    static TICKET: Cell<u64> = const { Cell::new(0) };
}

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    let sender = reader::spawn(move |ticket, result| {
        let _ = weak.upgrade_in_event_loop(move |window| boxes::loaded(&window, ticket, result));
    });
    READER.with(|r| *r.borrow_mut() = Some(sender));

    let weak = window.as_weak();
    window.on_edit(move || {
        if let Some(window) = weak.upgrade() {
            open(&window);
        }
    });
    let weak = window.as_weak();
    window.on_edit_done(move || {
        if let Some(window) = weak.upgrade() {
            close(&window);
        }
    });
    let weak = window.as_weak();
    window.on_edit_go(move |number| {
        let page = usize::try_from(number - 1);
        if let (Some(window), Ok(page)) = (weak.upgrade(), page) {
            show(&window, page, false);
        }
    });
    let weak = window.as_weak();
    window.on_edit_zoom(move |key| {
        if let Some(window) = weak.upgrade() {
            zoom(&window, key.as_str() == "out");
        }
    });
    let weak = window.as_weak();
    window.on_edit_poll(move || {
        if let Some(window) = weak.upgrade() {
            poll(&window);
        }
    });
    let weak = window.as_weak();
    window.on_edit_pick(move |index| {
        if let Some(window) = weak.upgrade() {
            boxes::pick(&window, index);
        }
    });
}

/// Tombol pita atas, kartu Alat, dan Ctrl+K. Bila sudah aktif, menutup.
pub fn open(window: &MainWindow) {
    if window.get_editing() {
        close(window);
        return;
    }
    if state::with(|s| s.locked()) {
        let text = "Selesaikan atau batalkan dulu pekerjaan yang sedang berjalan";
        toast::show(window, Kind::Info, text);
        return;
    }
    let Some((path, page)) = state::with(|s| s.edit_target()) else {
        toast::show(window, Kind::Info, "Buka dokumen dulu");
        return;
    };
    SESSION.with(|s| {
        *s.borrow_mut() = Some(Session {
            path,
            page,
            ticket: 0,
            model: None,
        });
    });
    window.set_home_open(false);
    window.set_editing(true);
    show(window, page, true);
}

fn close(window: &MainWindow) {
    SESSION.with(|s| *s.borrow_mut() = None);
    window.set_editing(false);
    window.set_edit_boxes(ModelRc::new(VecModel::<EditBox>::default()));
    window.invoke_focus_pages();
}

fn show(window: &MainWindow, page: usize, reload: bool) {
    let ticket = TICKET.with(|t| {
        t.set(t.get() + 1);
        t.get()
    });
    let path = SESSION.with(|s| {
        let mut session = s.borrow_mut();
        let session = session.as_mut()?;
        session.page = page;
        session.ticket = ticket;
        session.model = None;
        Some(session.path.clone())
    });
    let Some(path) = path else { return };
    let update = state::with(|s| s.edit_show(page));
    apply(window, &update);
    window.set_edit_page(i32::try_from(page + 1).unwrap_or(1));
    window.set_edit_selected(-1);
    window.set_edit_info(EditInfo::default());
    window.set_edit_boxes(ModelRc::new(VecModel::<EditBox>::default()));
    window.set_edit_busy(true);
    READER.with(|r| {
        if let Some(sender) = r.borrow().as_ref() {
            let _ = sender.send(reader::Request {
                path,
                page,
                reload,
                ticket,
            });
        }
    });
    poll(window);
}

fn zoom(window: &MainWindow, out: bool) {
    let update = state::with(|s| s.edit_zoom(out));
    apply(window, &update);
    let page = SESSION.with(|s| s.borrow().as_ref().map(|x| x.page));
    if let Some(page) = page {
        let update = state::with(|s| s.edit_show(page));
        apply(window, &update);
        poll(window);
    }
}

/// Mengambil gambar halaman terbaru; mode ditutup bila dokumennya berganti.
fn poll(window: &MainWindow) {
    let Some((path, page)) = SESSION.with(|s| {
        let session = s.borrow();
        session.as_ref().map(|x| (x.path.clone(), x.page))
    }) else {
        return;
    };
    if state::with(|s| s.edit_target()).is_none_or(|(now, _)| now != path) {
        close(window);
        return;
    }
    let Some(sheet) = state::with(|s| s.edit_sheet(page)) else {
        return;
    };
    window.set_edit_image(sheet.image);
    window.set_edit_page_w(sheet.width);
    window.set_edit_page_h(sheet.height);
    window.set_edit_percent(sheet.percent);
}
