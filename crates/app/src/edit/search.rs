use slint::ComponentHandle;

use super::reader::{Hit, Query, Request};
use super::{input, pixel_width, send, show, view, with};
use crate::app::{DecorState, MainWindow};
use crate::controllers::dialog::toast::{self, Kind};
use crate::state;

fn query(window: &MainWindow) -> Option<Query> {
    let panel = window.global::<DecorState>();
    let text = panel.get_query().to_string();
    if text.is_empty() {
        toast::show(window, Kind::Info, "Isi teks yang dicari");
        return None;
    }
    Some(Query {
        text,
        with: panel.get_substitute().to_string(),
        case: panel.get_match_case(),
    })
}

pub(super) fn next(window: &MainWindow) {
    let Some(query) = query(window) else {
        return;
    };
    input::leave(window);
    if let Some((page, after)) = with(|s| (s.page, s.found)) {
        send(Request::Find { page, after, query });
    }
}

pub(super) fn replace(window: &MainWindow, all: bool) {
    if state::with(|s| s.locked()) {
        return;
    }
    let Some(query) = query(window) else {
        return;
    };
    input::leave(window);
    let Some((page, current)) = with(|s| {
        let current = s.found.filter(|h| h.0 == s.page && s.selected == Some(h.1));
        (s.page, current)
    }) else {
        return;
    };
    if !all && current.is_none() {
        next(window);
        return;
    }
    with(|s| s.found = None);
    if all {
        toast::show(window, Kind::Info, "Mengganti semua…");
    }
    send(Request::Substitute {
        page,
        only: current.filter(|_| !all),
        query,
        width: pixel_width(window),
    });
}

pub(super) fn found(window: &MainWindow, hit: Option<Hit>) {
    let Some(hit) = hit else {
        toast::show(window, Kind::Info, "Tidak ditemukan");
        return;
    };
    let same = with(|s| {
        s.found = Some(hit);
        s.page == hit.0
    });
    if same == Some(true) {
        select(window);
    } else {
        show(window, hit.0, false);
    }
}

pub(super) fn select(window: &MainWindow) {
    if window.global::<DecorState>().get_kind() == 5 {
        with(|s| {
            if let Some((_, id, _)) = s.found.filter(|h| h.0 == s.page) {
                s.selected = Some(id);
                s.picks.clear();
            }
        });
    }
    view::paint(window);
}
