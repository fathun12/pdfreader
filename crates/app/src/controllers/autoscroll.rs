use std::cell::RefCell;
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode, Weak};

use crate::app::{apply, MainWindow};
use crate::state;

const TICK: Duration = Duration::from_millis(16);
// Zona mati di sekitar penanda (px) dan laju per tick untuk tiap px jarak di luarnya.
const DEAD: f32 = 12.0;
const SPEED: f32 = 0.08;
// Diseret lebih jauh dari ini sebelum klik tengah dilepas = autoscroll hanya selama ditahan.
const HOLD: f32 = 6.0;

struct Pan {
    origin: (f32, f32),
    mouse: (f32, f32),
    dragged: bool,
}

thread_local! {
    static PAN: RefCell<Option<Pan>> = const { RefCell::new(None) };
    static TIMER: Timer = Timer::default();
}

/// Autoscroll klik tengah seperti Edge: halaman bergulir ke arah mouse.
pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.on_pan_down(move |x, y| start(&weak, x, y));
    window.on_pan_move(|x, y| {
        PAN.with_borrow_mut(|pan| {
            if let Some(pan) = pan {
                pan.mouse = (x, y);
                if (x - pan.origin.0).hypot(y - pan.origin.1) > HOLD {
                    pan.dragged = true;
                }
            }
        });
    });
    let weak = window.as_weak();
    window.on_pan_up(move || {
        if PAN.with_borrow(|pan| pan.as_ref().is_some_and(|p| p.dragged)) {
            stop(&weak);
        }
    });
    let weak = window.as_weak();
    window.on_pan_stop(move || stop(&weak));
}

fn start(weak: &Weak<MainWindow>, x: f32, y: f32) {
    let Some(window) = weak.upgrade() else { return };
    PAN.set(Some(Pan {
        origin: (x, y),
        mouse: (x, y),
        dragged: false,
    }));
    window.set_panning(true);
    let weak = weak.clone();
    TIMER.with(|timer| timer.start(TimerMode::Repeated, TICK, move || tick(&weak)));
}

fn stop(weak: &Weak<MainWindow>) {
    PAN.set(None);
    TIMER.with(Timer::stop);
    if let Some(window) = weak.upgrade() {
        window.set_panning(false);
    }
}

fn tick(weak: &Weak<MainWindow>) {
    let step = PAN.with_borrow(|pan| {
        pan.as_ref()
            .map(|p| (speed(p.mouse.0 - p.origin.0), speed(p.mouse.1 - p.origin.1)))
    });
    let Some((dx, dy)) = step else { return };
    if dx.abs() + dy.abs() < 0.01 {
        return;
    }
    let Some(window) = weak.upgrade() else { return };
    let update = state::with(|s| s.scroll_by(dx, dy));
    apply(&window, &update);
}

fn speed(distance: f32) -> f32 {
    (distance.abs() - DEAD).max(0.0) * SPEED * distance.signum()
}
