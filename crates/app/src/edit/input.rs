use pdfedit::{FontStatus, Id};

use super::keys::{Action, Typing};
use super::reader::Request;
use super::{boxes, pixel_width, send, view, with};
use crate::app::MainWindow;
use crate::controllers::dialog::toast::{self, Kind};
use crate::state;

enum Effect {
    Paint,
    Enter(Id, String, [f32; 2]),
    Leave(Option<Id>),
    Locked(Id, FontStatus),
}

fn draw(window: &MainWindow, active: Option<Id>) {
    if let Some(page) = with(|s| s.page) {
        send(Request::Draw {
            page,
            active,
            width: pixel_width(window),
        });
    }
}

/// Keluar dari ketik; `true` bila memang sedang mengetik.
fn leave(window: &MainWindow) -> bool {
    let was = with(|s| s.typing.take().is_some()) == Some(true);
    if was {
        draw(window, None);
    }
    was
}

fn step(window: &MainWindow, redo: bool) {
    let Some((page, active)) = with(|s| (s.page, s.typing.as_ref().map(|t| t.id))) else {
        return;
    };
    send(Request::Step {
        page,
        redo,
        active,
        width: pixel_width(window),
    });
}

pub(super) fn press(window: &MainWindow, x: f32, y: f32, shift: bool) {
    if state::with(|s| s.locked()) {
        return;
    }
    let effect = with(|s| {
        let model = s.model.as_ref()?;
        let point = boxes::point(model, x, y);
        let Some((id, inside)) = boxes::at(model, &s.moved, point) else {
            return Some(Effect::Leave(None));
        };
        if !inside {
            return Some(Effect::Leave(Some(id)));
        }
        if let Some(t) = s.typing.as_mut().filter(|t| t.id == id) {
            t.move_to(point, shift);
            return Some(Effect::Paint);
        }
        let text = boxes::find(model, id)?;
        Some(if text.font == FontStatus::Installed {
            Effect::Enter(id, text_of(s.typing.as_ref(), id, &text.content), point)
        } else {
            Effect::Locked(id, text.font)
        })
    })
    .flatten();
    match effect {
        Some(Effect::Enter(id, content, point)) => {
            with(|s| {
                s.selected = Some(id);
                s.typing = Some(Typing::new(id, &content, point));
            });
            draw(window, Some(id));
        }
        Some(Effect::Leave(selected)) => {
            leave(window);
            with(|s| s.selected = selected);
        }
        Some(Effect::Locked(id, font)) => {
            leave(window);
            with(|s| s.selected = Some(id));
            toast::show(window, Kind::Info, view::status(font));
        }
        Some(Effect::Paint) | None => {}
    }
    view::paint(window);
}

/// Isi terbaru kotak: yang tersimpan di sesi menang atas isi saat halaman dibaca.
fn text_of(typing: Option<&Typing>, id: Id, original: &str) -> String {
    match typing.filter(|t| t.id == id) {
        Some(t) => t.content.iter().collect(),
        None => super::replies::latest(id).unwrap_or_else(|| original.to_string()),
    }
}

pub(super) fn drag(window: &MainWindow, x: f32, y: f32) {
    with(|s| {
        let point = s.model.as_ref().map(|m| boxes::point(m, x, y));
        if let (Some(point), Some(t)) = (point, s.typing.as_mut()) {
            t.move_to(point, true);
        }
    });
    view::paint(window);
}

pub(super) fn key(window: &MainWindow, name: &str, ctrl: bool, shift: bool) -> bool {
    if state::with(|s| s.locked()) {
        return true;
    }
    if ctrl {
        match name.to_lowercase().as_str() {
            "s" if shift => {
                let text = "Simpan sebagai belum tersedia di mode Edit";
                toast::show(window, Kind::Info, text);
                return true;
            }
            "s" => {
                super::save(window);
                return true;
            }
            "z" => {
                step(window, shift);
                return true;
            }
            "y" => {
                step(window, true);
                return true;
            }
            _ => {}
        }
    }
    if name == "<esc>" {
        if !leave(window) && with(|s| s.selected.take().is_some()) != Some(true) {
            return false;
        }
        view::paint(window);
        return true;
    }
    let result = with(|s| {
        let page = s.page;
        let t = s.typing.as_mut()?;
        if t.click.is_some() {
            return Some((Action::Done, page, t.id, String::new()));
        }
        let action = t.key(name, ctrl, shift);
        Some((action, page, t.id, t.content.iter().collect::<String>()))
    })
    .flatten();
    match result {
        None | Some((Action::Pass, ..)) => return false,
        Some((Action::Changed, page, id, content)) => {
            super::replies::remember(id, &content);
            send(Request::Type {
                page,
                id,
                content,
                width: pixel_width(window),
            });
        }
        Some((Action::Done, ..)) => {}
    }
    view::paint(window);
    true
}
