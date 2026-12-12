use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel, Weak};

use super::dialog;
use super::dialog::toast::{self, Kind};
use super::place::{arm, refresh_slots};
use crate::app::{MainWindow, PlaceState};
use crate::overlay::art;
use crate::state;
use crate::tools::signature::library::{self, Saved};
use crate::tools::signature::{self, pen::Pad, picture, typed};

const TICK: Duration = Duration::from_millis(8);
const TYPE_BOX: [f32; 2] = [752.0, 144.0];
const IMAGE_BOX: [f32; 2] = [752.0, 240.0];

thread_local! {
    static PAD: RefCell<Pad> = RefCell::new(Pad::default());
    static CLOCK: Timer = Timer::default();
    static TYPED: RefCell<Option<Saved>> = const { RefCell::new(None) };
    static PICKED: RefCell<Option<Saved>> = const { RefCell::new(None) };
    // Indeks `typed::FONTS` yang terpasang, urut seperti pilihan di dialog.
    static FONTS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

fn with_pad<R>(f: impl FnOnce(&mut Pad) -> R) -> R {
    PAD.with(|pad| f(&mut pad.borrow_mut()))
}

pub fn wire(window: &MainWindow) {
    let place = window.global::<PlaceState>();
    let weak = window.as_weak();
    place.on_pad_opened(move || {
        let Some(window) = weak.upgrade() else { return };
        let dpr = window.window().scale_factor();
        with_pad(|pad| pad.reset(dpr));
        reset_dialog(&window);
        show(&window);
    });
    let weak = window.as_weak();
    place.on_pad_down(move |x, y| {
        with_pad(|pad| pad.down(x, y));
        run(&weak);
    });
    place.on_pad_move(|x, y| with_pad(|pad| pad.retarget(x, y)));
    place.on_pad_up(|| with_pad(Pad::up));
    let weak = window.as_weak();
    place.on_pad_undo(move || edit(&weak, Pad::undo));
    let weak = window.as_weak();
    place.on_pad_clear(move || edit(&weak, Pad::clear));
    let weak = window.as_weak();
    place.on_pad_done(move || done(&weak));
    let weak = window.as_weak();
    place.on_pad_cancel(move || close(&weak));
    let weak = window.as_weak();
    place.on_type_edited(move |_| {
        if let Some(window) = weak.upgrade() {
            retype(&window);
        }
    });
    let weak = window.as_weak();
    place.on_font_picked(move |_| {
        if let Some(window) = weak.upgrade() {
            retype(&window);
        }
    });
    let weak = window.as_weak();
    place.on_image_pick(move || pick_image(&weak));
}

fn reset_dialog(window: &MainWindow) {
    let place = window.global::<PlaceState>();
    let fonts = typed::available();
    let names: Vec<SharedString> = fonts
        .iter()
        .map(|&i| SharedString::from(typed::FONTS[i].0))
        .collect();
    FONTS.with(|f| *f.borrow_mut() = fonts);
    TYPED.with(|t| *t.borrow_mut() = None);
    PICKED.with(|p| *p.borrow_mut() = None);
    place.set_pad_mode("draw".into());
    place.set_type_fonts(ModelRc::from(Rc::new(VecModel::from(names))));
    place.set_type_text("".into());
    place.set_type_font(0);
    place.set_type_preview(Default::default());
    place.set_type_ready(false);
    place.set_image_preview(Default::default());
    place.set_image_ready(false);
}

fn show(window: &MainWindow) {
    let place = window.global::<PlaceState>();
    with_pad(|pad| {
        if let Some(image) = pad.image() {
            place.set_pad_image(image);
        }
        place.set_pad_strokes(i32::try_from(pad.count()).unwrap_or(0));
    });
}

fn run(weak: &Weak<MainWindow>) {
    let weak = weak.clone();
    CLOCK.with(|clock| {
        clock.start(TimerMode::Repeated, TICK, move || {
            let Some(window) = weak.upgrade() else { return };
            let active = with_pad(|pad| pad.tick(Instant::now()));
            show(&window);
            if !active {
                CLOCK.with(|clock| clock.stop());
            }
        });
    });
}

fn edit(weak: &Weak<MainWindow>, f: fn(&mut Pad)) {
    let Some(window) = weak.upgrade() else { return };
    with_pad(f);
    show(&window);
}

fn close(weak: &Weak<MainWindow>) {
    CLOCK.with(|clock| clock.stop());
    if let Some(window) = weak.upgrade() {
        window.global::<PlaceState>().set_pad_open(false);
    }
}

fn retype(window: &MainWindow) {
    let place = window.global::<PlaceState>();
    let text = place.get_type_text();
    let font = usize::try_from(place.get_type_font())
        .ok()
        .and_then(|i| FONTS.with(|f| f.borrow().get(i).copied()));
    let saved = font
        .and_then(|f| typed::render(text.trim(), f))
        .map(|(art, size)| Saved { art, size });
    let preview = saved
        .as_ref()
        .and_then(|s| art::preview(&s.art, s.size, signature::BLACK, TYPE_BOX));
    place.set_type_preview(preview.unwrap_or_default());
    place.set_type_ready(saved.is_some());
    TYPED.with(|t| *t.borrow_mut() = saved);
}

fn pick_image(weak: &Weak<MainWindow>) {
    let weak = weak.clone();
    dialog::pick(
        || {
            let path = rfd::FileDialog::new()
                .add_filter("Gambar", &["png", "jpg", "jpeg", "gif", "bmp"])
                .pick_file()?;
            Some(picture::load(&path))
        },
        move |result| {
            let Some(window) = weak.upgrade() else { return };
            match result {
                Ok((art_data, size)) => {
                    let place = window.global::<PlaceState>();
                    let preview = art::preview(&art_data, size, signature::BLACK, IMAGE_BOX);
                    place.set_image_preview(preview.unwrap_or_default());
                    place.set_image_ready(true);
                    PICKED.with(|p| {
                        *p.borrow_mut() = Some(Saved {
                            art: art_data,
                            size,
                        })
                    });
                }
                Err(e) => toast::show(
                    &window,
                    Kind::Error,
                    format!("Gambar tidak bisa dipakai: {e}"),
                ),
            }
        },
    );
}

fn done(weak: &Weak<MainWindow>) {
    let Some(window) = weak.upgrade() else { return };
    let place = window.global::<PlaceState>();
    let (saved, hint) = match place.get_pad_mode().as_str() {
        "type" => (
            TYPED.with(|t| t.borrow().clone()),
            "Ketik nama atau inisial dulu",
        ),
        "image" => (
            PICKED.with(|p| p.borrow().clone()),
            "Pilih gambar tanda tangan dulu",
        ),
        _ => (
            with_pad(|pad| pad.finish()).map(|sign| {
                let (art, size) = sign.into_art();
                Saved { art, size }
            }),
            "Gambar tanda tangan dulu",
        ),
    };
    let Some(saved) = saved else {
        toast::show(&window, Kind::Info, hint);
        return;
    };
    let Some(index) = state::with(|s| s.sign_add(saved)) else {
        toast::show(&window, Kind::Info, "Hapus salah satu tanda tangan dulu");
        return;
    };
    close(weak);
    library::save(&state::with(|s| s.sign_slots()));
    refresh_slots(&window);
    arm(&window, index);
    toast::show(
        &window,
        Kind::Ok,
        "Tersimpan. Klik di halaman untuk menempel",
    );
}
