use std::cell::Cell;
use std::path::PathBuf;

use crate::app::MainWindow;

thread_local! {
    static EDIT: Cell<bool> = const { Cell::new(false) };
}

pub fn parse() -> Option<PathBuf> {
    let mut edit = false;
    let mut path = None;
    for arg in std::env::args_os().skip(1) {
        if arg == "--edit" {
            edit = true;
        } else if path.is_none() {
            path = Some(PathBuf::from(arg));
        }
    }
    EDIT.with(|cell| cell.set(edit && path.is_some()));
    path
}

pub fn resume(window: &MainWindow) {
    if EDIT.with(Cell::take) {
        crate::edit::open(window);
    }
}

pub fn forget() {
    EDIT.with(|cell| cell.set(false));
}
