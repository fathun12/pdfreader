mod boxes;
mod cursor;
mod decor_draft;
mod draft;
mod input;
mod keys;
mod panel;
mod picture;
mod reader;
mod replies;
mod scan;
mod search;
mod spell;
mod view;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use pdfedit::{Id, PdfPageModel, RectPt};
use slint::{ComponentHandle, Image, ModelRc, VecModel};

use crate::app::{apply, DecorState, EditBox, EditInfo, MainWindow};
use crate::controllers::dialog;
use crate::controllers::dialog::toast::{self, Kind};
use crate::state::{self, Job};
use keys::Typing;
use reader::Request;

pub enum ScanStep {
    Ready(ocr::Lang, ocr::Page),
    Wait,
    Start,
    Ask,
    NoPack,
    Failed(String),
}

struct Session {
    path: PathBuf,
    page: usize,
    model: Option<PdfPageModel>,
    moved: Vec<(Id, RectPt)>,
    selected: Option<Id>,
    /// Semua objek terpilih bila lebih dari satu (Shift+klik).
    picks: Vec<Id>,
    cropping: bool,
    linking: bool,
    typing: Option<Typing>,
    grab: Option<input::Grab>,
    /// Alat tambah teks, dan seretan untuk menentukan lebarnya.
    adding: bool,
    start: Option<([f32; 2], [f32; 2])>,
    fonts: Vec<String>,
    /// Pratinjau hasil edit; None berarti gambar asli.
    shot: Option<Image>,
    width: u32,
    changed: bool,
    /// Berkas baru saja disimpan dan dibuka ulang; halaman dibaca lagi setelah itu.
    waiting: bool,
    ms: u128,
    typed: HashMap<(usize, u32), String>,
    spelling: Vec<spell::Flag>,
    grow: [f32; 2],
    base: [f32; 4],
    found: Option<reader::Hit>,
    /// Halaman scan yang menunggu teks OCR.
    scanning: bool,
    started: bool,
    asked: bool,
}

impl Session {
    fn new(path: PathBuf, page: usize) -> Self {
        Self {
            path,
            page,
            model: None,
            moved: Vec::new(),
            selected: None,
            picks: Vec::new(),
            cropping: false,
            linking: false,
            typing: None,
            grab: None,
            adding: false,
            start: None,
            fonts: Vec::new(),
            shot: None,
            width: 0,
            changed: false,
            waiting: false,
            ms: 0,
            typed: HashMap::new(),
            spelling: Vec::new(),
            grow: [1.0; 2],
            base: [0.0; 4],
            found: None,
            scanning: false,
            started: false,
            asked: false,
        }
    }
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static SENDER: RefCell<Option<Sender<Request>>> = const { RefCell::new(None) };
    static PENDING: RefCell<HashSet<PathBuf>> = RefCell::new(HashSet::new());
}

fn with<R>(f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSION.with(|s| s.borrow_mut().as_mut().map(f))
}

fn send(request: Request) {
    SENDER.with(|s| {
        if let Some(sender) = s.borrow().as_ref() {
            let _ = sender.send(request);
        }
    });
}

fn pixel_width(window: &MainWindow) -> u32 {
    let width = window.get_edit_page_w() * window.window().scale_factor();
    width.round().clamp(1.0, 2400.0) as u32
}

/// Ada teks yang diubah dan belum disimpan untuk berkas ini.
pub fn pending(path: &Path) -> bool {
    PENDING.with_borrow(|set| set.contains(path))
}

fn track(path: &Path, changed: bool) {
    let flipped = PENDING.with_borrow_mut(|set| {
        if changed {
            set.insert(path.to_path_buf())
        } else {
            set.remove(path)
        }
    });
    if flipped {
        state::with(|s| s.edit_tabs_changed());
    }
}

/// Dipanggil saat simpan selesai. Tidak boleh memanggil `state::with` atau setter window.
pub fn saved(src: &Path, dest: &Path) {
    PENDING.with_borrow_mut(|set| {
        set.remove(src);
        set.remove(dest);
    });
    draft::remove(src);
    draft::remove(dest);
    with(|s| s.waiting = true);
}

/// Tab ditutup dan perubahannya dibuang.
pub fn forget(path: &Path) {
    PENDING.with_borrow_mut(|set| {
        set.remove(path);
    });
    draft::remove(path);
    send(Request::Forget(path.to_path_buf()));
}

/// Penulisan dikerjakan thread edit karena riwayat dan halaman milik thread itu.
pub fn write(job: Job, done: impl FnOnce(Job, Result<Vec<annot::Saved>, String>) + Send + 'static) {
    send(Request::Save {
        job,
        done: Box::new(done),
    });
}

fn save(window: &MainWindow) {
    let Some(path) = with(|s| s.path.clone()) else {
        return;
    };
    if !pending(&path) && !state::with(|s| s.annot_dirty()) {
        toast::show(window, Kind::Info, "Tidak ada perubahan untuk disimpan");
        return;
    }
    window.invoke_save();
}

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    let sender = reader::spawn(move |reply| {
        let _ = weak.upgrade_in_event_loop(move |window| replies::received(&window, reply));
    });
    SENDER.with(|s| *s.borrow_mut() = Some(sender));
    panel::wire(window);
    cursor::wire(window);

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
    window.on_edit_press(move |x, y, shift| {
        if let Some(window) = weak.upgrade() {
            input::press(&window, x, y, shift);
        }
    });
    let weak = window.as_weak();
    window.on_edit_drag(move |x, y| {
        if let Some(window) = weak.upgrade() {
            input::drag(&window, x, y);
        }
    });
    let weak = window.as_weak();
    window.on_edit_format(move |name, value, color| {
        if let Some(window) = weak.upgrade() {
            input::format(&window, name.as_str(), value, color);
        }
    });
    let weak = window.as_weak();
    window.on_edit_key(move |name, ctrl, shift| {
        weak.upgrade()
            .is_some_and(|window| input::key(&window, name.as_str(), ctrl, shift))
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
    let live = pending(&path);
    SESSION.with(|s| *s.borrow_mut() = Some(Session::new(path.clone(), page)));
    window.set_home_open(false);
    window.set_editing(true);
    show(window, page, !live);
    if !live {
        offer(window, &path);
    }
}

/// Menawarkan draft teks dari sesi yang terputus.
fn offer(window: &MainWindow, path: &Path) {
    let Some(found) = draft::read(path) else {
        return;
    };
    if found.stamp != annot::Stamp::of(path) {
        draft::remove(path);
        let text = "Draft teks dibuang: file berubah sejak draft dibuat";
        toast::show(window, Kind::Info, text);
        return;
    }
    let weak = window.as_weak();
    let path = path.to_path_buf();
    dialog::confirm::ask(
        window,
        "Pulihkan teks",
        "Ada perubahan teks yang belum disimpan. Pulihkan?",
        move |yes| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if !yes {
                draft::remove(&path);
                toast::show(&window, Kind::Info, "Draft teks dibuang");
                return;
            }
            let Some((page, now)) = with(|s| (s.page, s.path.clone())) else {
                return;
            };
            if now == path {
                send(Request::Restore {
                    page,
                    texts: found.texts,
                    decor: found.decor,
                    width: pixel_width(&window),
                });
            }
        },
    );
}

fn close(window: &MainWindow) {
    let changed = with(|s| s.changed).unwrap_or(false);
    SESSION.with(|s| *s.borrow_mut() = None);
    window.global::<DecorState>().set_kind(0);
    window.set_editing(false);
    window.set_edit_boxes(ModelRc::new(VecModel::<EditBox>::default()));
    window.set_edit_marks(ModelRc::new(VecModel::<EditBox>::default()));
    window.set_edit_has_caret(false);
    window.invoke_focus_pages();
    if changed {
        let text = "Perubahan teks belum disimpan; draft tersimpan untuk dipulihkan";
        toast::show(window, Kind::Info, text);
    }
}

fn show(window: &MainWindow, page: usize, reload: bool) {
    let panel = window.global::<DecorState>();
    if panel.get_kind() == 4 {
        panel.set_kind(0);
    }
    input::leave(window);
    let path = with(|s| {
        s.page = page;
        s.model = None;
        s.moved.clear();
        s.selected = None;
        s.typing = None;
        s.grab = None;
        s.adding = false;
        s.start = None;
        s.shot = None;
        s.picks.clear();
        s.cropping = false;
        s.grow = [1.0; 2];
        s.base = [0.0; 4];
        s.scanning = false;
        s.started = false;
        s.asked = false;
        s.path.clone()
    });
    let Some(path) = path else { return };
    let update = state::with(|s| s.edit_show(page));
    apply(window, &update);
    window.set_edit_page(i32::try_from(page + 1).unwrap_or(1));
    window.set_edit_selected(-1);
    window.set_edit_info(EditInfo::default());
    window.set_edit_boxes(ModelRc::new(VecModel::<EditBox>::default()));
    window.set_edit_marks(ModelRc::new(VecModel::<EditBox>::default()));
    window.set_edit_has_caret(false);
    window.set_edit_busy(true);
    if let Some(renderer) = state::with(|s| s.edit_worker()) {
        send(Request::Open {
            path,
            page,
            reload,
            renderer,
        });
    }
    poll(window);
}

fn zoom(window: &MainWindow, out: bool) {
    let update = state::with(|s| s.edit_zoom(out));
    apply(window, &update);
    if let Some(page) = with(|s| s.page) {
        let update = state::with(|s| s.edit_show(page));
        apply(window, &update);
        poll(window);
    }
}

/// Memasang gambar halaman; mode ditutup bila dokumennya berganti.
fn poll(window: &MainWindow) {
    let Some((path, page, shot, waiting, grow)) =
        with(|s| (s.path.clone(), s.page, s.shot.clone(), s.waiting, s.grow))
    else {
        return;
    };
    match state::with(|s| s.edit_target()) {
        Some((now, _)) if now == path => {}
        None if waiting => return,
        _ => {
            close(window);
            return;
        }
    }
    if waiting {
        with(|s| s.waiting = false);
        show(window, page, false);
        return;
    }
    let Some(sheet) = state::with(|s| s.edit_sheet(page)) else {
        return;
    };
    window.set_edit_page_w(sheet.width * grow[0]);
    window.set_edit_page_h(sheet.height * grow[1]);
    window.set_edit_percent(sheet.percent);
    let showing = shot.is_some();
    window.set_edit_image(shot.unwrap_or(sheet.image));
    let width = pixel_width(window);
    let redraw = with(|s| {
        let stale = s.width != width && (showing || s.typing.is_some());
        s.width = width;
        stale.then(|| s.typing.as_ref().map(|t| t.id))
    });
    if let Some(Some(active)) = redraw {
        send(Request::Draw {
            page,
            active,
            width,
        });
    }
    if with(|s| s.scanning) == Some(true) {
        scan::step(window, page, width);
    }
}
