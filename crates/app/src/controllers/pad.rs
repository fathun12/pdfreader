use std::cell::RefCell;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, Timer, TimerMode, Weak};

use super::dialog::toast::{self, Kind};
use crate::app::{MainWindow, PlaceState};
use crate::state;
use crate::tools::signature::{self, pen::Pad};

const TICK: Duration = Duration::from_millis(8);

thread_local! {
    static PAD: RefCell<Pad> = RefCell::new(Pad::default());
    static CLOCK: Timer = Timer::default();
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

fn done(weak: &Weak<MainWindow>) {
    let Some(window) = weak.upgrade() else { return };
    let Some(sign) = with_pad(|pad| pad.finish()) else {
        toast::show(&window, Kind::Info, "Gambar tanda tangan dulu");
        return;
    };
    close(weak);
    match signature::save(&sign) {
        Ok(()) => toast::show(&window, Kind::Ok, "Tanda tangan tersimpan"),
        Err(e) => toast::show(
            &window,
            Kind::Info,
            format!("Tanda tangan dipakai tetapi tidak tersimpan: {e}"),
        ),
    }
    state::with(|s| s.place_signature(sign));
}
