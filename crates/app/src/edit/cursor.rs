use pdfedit::FontStatus;
use slint::ComponentHandle;

use super::boxes::{self, Side};
use super::{with, Session};
use crate::app::{EditHover, MainWindow};

const TEXT: i32 = 1;
const HAND: i32 = 2;
const HORIZONTAL: i32 = 3;
const VERTICAL: i32 = 4;
const NWSE: i32 = 5;
const NESW: i32 = 6;

fn grip(handle: u8) -> i32 {
    match handle {
        0 | 7 => NWSE,
        2 | 5 => NESW,
        1 | 6 => VERTICAL,
        _ => HORIZONTAL,
    }
}

fn edge(side: Side) -> i32 {
    match side {
        Side::Turn => HAND,
        Side::Left | Side::Right => HORIZONTAL,
        Side::Handle(n) => grip(n),
    }
}

fn kind(s: &Session, x: f32, y: f32) -> i32 {
    let Some(model) = s.model.as_ref() else {
        return 0;
    };
    let point = boxes::point(model, x, y);
    if let Some(id) = s.selected.filter(|_| s.picks.len() < 2) {
        if let Some(side) = boxes::on_handle(model, &s.moved, id, point) {
            return edge(side);
        }
    }
    if s.linking {
        let over = boxes::link_at(model, &s.moved, point).is_some();
        return if over { HAND } else { 0 };
    }
    if let Some((id, inside)) = boxes::at(model, &s.moved, point) {
        let open = boxes::find(model, id).is_some_and(|t| t.font == FontStatus::Installed);
        return if inside && open { TEXT } else { HAND };
    }
    if boxes::shape_at(model, &s.moved, point).is_some() {
        HAND
    } else {
        0
    }
}

pub(super) fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.global::<EditHover>().on_moved(move |x, y| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let next = with(|s| kind(s, x, y)).unwrap_or(0);
        let hover = window.global::<EditHover>();
        if hover.get_cursor() != next {
            hover.set_cursor(next);
        }
    });
}
