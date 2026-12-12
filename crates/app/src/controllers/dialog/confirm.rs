//! Konfirmasi di dalam jendela utama. Dialog pesan Windows untuk draft terbukti modal
//! tetapi tidak tampil (jendela terkunci tanpa sebab yang terlihat), jadi dialog yang
//! bisa muncul saat start dipakai lewat sini. Hanya dari thread UI.

use std::cell::RefCell;
use std::collections::VecDeque;

use slint::ComponentHandle;

use crate::app::{ConfirmState, MainWindow};

struct Item {
    title: String,
    text: String,
    yes: &'static str,
    no: &'static str,
    then: Box<dyn FnOnce(bool)>,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Item>> = const { RefCell::new(VecDeque::new()) };
}

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.global::<ConfirmState>().on_answer(move |yes| {
        if let Some(window) = weak.upgrade() {
            answered(&window, yes);
        }
    });
}

/// Ya/Tidak. `then` jalan setelah dijawab (Esc sama dengan Tidak).
pub fn ask(window: &MainWindow, title: &str, text: &str, then: impl FnOnce(bool) + 'static) {
    push(
        window,
        Item {
            title: title.into(),
            text: text.into(),
            yes: "Ya",
            no: "Tidak",
            then: Box::new(then),
        },
    );
}

/// Pemberitahuan yang cukup dibaca: satu tombol OK.
pub fn tell(window: &MainWindow, title: &str, text: &str) {
    push(
        window,
        Item {
            title: title.into(),
            text: text.into(),
            yes: "OK",
            no: "",
            then: Box::new(|_| {}),
        },
    );
}

fn push(window: &MainWindow, item: Item) {
    let first = QUEUE.with(|q| {
        let mut q = q.borrow_mut();
        q.push_back(item);
        q.len() == 1
    });
    if first {
        present(window);
    }
}

fn answered(window: &MainWindow, yes: bool) {
    let done = QUEUE.with(|q| q.borrow_mut().pop_front());
    window.global::<ConfirmState>().set_shown(false);
    if let Some(item) = done {
        (item.then)(yes);
    }
    present(window);
}

fn present(window: &MainWindow) {
    let next = QUEUE.with(|q| {
        q.borrow()
            .front()
            .map(|i| (i.title.clone(), i.text.clone(), i.yes, i.no))
    });
    if let Some((title, text, yes, no)) = next {
        let state = window.global::<ConfirmState>();
        state.set_title(title.into());
        state.set_text(text.into());
        state.set_yes(yes.into());
        state.set_no(no.into());
        state.set_shown(true);
    }
}
