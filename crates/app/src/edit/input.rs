use pdfedit::{ColorRgba, FontStatus, Id, ObjectKind, RectPt};

use super::boxes::Side;
use super::draft::{ALIGNS, LISTS, SCRIPTS};
use super::keys::{Action, Typing};
use super::reader::{Bulk, Change, Request};
use slint::ComponentHandle;

use super::{boxes, pixel_width, send, view, with};
use crate::app::MainWindow;
use crate::controllers::dialog::toast::{self, Kind};
use crate::state;

/// Seretan kotak; titik sebagai pecahan ukuran halaman.
pub(super) struct Grab {
    pub id: Id,
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub edge: Option<Side>,
}

enum Effect {
    Paint,
    Enter(Id, String, [f32; 2]),
    Outside,
    Take(Id, Option<Side>, FontStatus),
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
pub(super) fn leave(window: &MainWindow) -> bool {
    let was = with(|s| {
        s.typing
            .take()
            .map(|t| (s.page, t.id, t.content.is_empty()))
    })
    .flatten();
    match was {
        Some((page, id, true)) => send(Request::Discard {
            page,
            id,
            width: pixel_width(window),
        }),
        Some(_) => draw(window, None),
        None => return false,
    }
    true
}

fn insert(window: &MainWindow, from: [f32; 2], to: [f32; 2]) {
    let made = with(|s| {
        let model = s.model.as_ref()?;
        let a = boxes::point(model, from[0], from[1]);
        let b = boxes::point(model, to[0], to[1]);
        let id = Id(model.objects.iter().map(|o| o.id.0).max().unwrap_or(0) + 1);
        let room = (model.frame.crop()[2] - a[0]).max(40.0);
        let drag = b[0] - a[0];
        let span = if drag > 20.0 { drag } else { room.min(200.0) };
        s.adding = false;
        s.selected = Some(id);
        s.typing = Some(Typing::new(id, "", a));
        Some((s.page, id, a, span))
    })
    .flatten();
    if let Some((page, id, at, span)) = made {
        send(Request::Insert {
            page,
            id,
            at,
            span,
            width: pixel_width(window),
        });
    }
    view::paint(window);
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

fn change(window: &MainWindow, id: Id, change: Change) {
    if let Some((page, active)) = with(|s| (s.page, s.typing.as_ref().map(|t| t.id))) {
        send(Request::Format {
            page,
            id,
            change,
            active,
            width: pixel_width(window),
        });
    }
}

pub(super) fn press(window: &MainWindow, x: f32, y: f32, shift: bool) {
    if state::with(|s| s.locked()) {
        return;
    }
    let panel = window.global::<crate::app::DecorState>();
    if panel.get_kind() == 4 {
        if x >= 0.0 {
            with(|s| s.start = Some(([x, y], [x, y])));
        }
        return;
    }
    panel.set_kind(0);
    if with(|s| s.linking) == Some(true) {
        link_press(window, x, y);
        return;
    }
    if with(|s| s.adding) == Some(true) {
        if x >= 0.0 {
            with(|s| s.start = Some(([x, y], [x, y])));
        }
        return;
    }
    let pre = with(|s| {
        let model = s.model.as_ref()?;
        let hit = boxes::shape_at(model, &s.moved, boxes::point(model, x, y));
        if shift {
            return hit.map(|id| (id, true));
        }
        if let Some(id) = hit.filter(|id| s.picks.len() > 1 && s.picks.contains(id)) {
            return Some((id, false));
        }
        s.picks.clear();
        None
    })
    .flatten();
    if let Some((id, toggled)) = pre {
        leave(window);
        with(|s| {
            if toggled {
                s.cropping = false;
                toggle(s, id);
            } else {
                s.grab = Some(Grab {
                    id,
                    from: [x, y],
                    to: [x, y],
                    edge: None,
                });
            }
        });
        view::paint(window);
        return;
    }
    let effect = with(|s| {
        let model = s.model.as_ref()?;
        let point = boxes::point(model, x, y);
        if let Some(id) = s.selected.filter(|_| s.picks.len() < 2) {
            if let Some(side) = boxes::on_handle(model, &s.moved, id, point) {
                let font = boxes::find(model, id).map_or(FontStatus::Installed, |t| t.font);
                return Some(Effect::Take(id, Some(side), font));
            }
        }
        let Some((id, inside)) = boxes::at(model, &s.moved, point) else {
            return Some(match boxes::shape_at(model, &s.moved, point) {
                Some(id) => Effect::Take(id, None, FontStatus::Installed),
                None => Effect::Outside,
            });
        };
        let text = boxes::find(model, id)?;
        if !inside {
            return Some(Effect::Take(id, None, text.font));
        }
        let point = boxes::within(model, &s.moved, id, point);
        if let Some(t) = s.typing.as_mut().filter(|t| t.id == id) {
            t.move_to(point, shift);
            return Some(Effect::Paint);
        }
        Some(if text.font == FontStatus::Installed {
            Effect::Enter(id, text_of(s.typing.as_ref(), id, &text.content), point)
        } else {
            Effect::Locked(id, text.font)
        })
    })
    .flatten();
    match effect {
        Some(Effect::Enter(id, content, point)) => {
            leave(window);
            with(|s| {
                s.cropping = false;
                s.selected = Some(id);
                s.typing = Some(Typing::new(id, &content, point));
            });
            draw(window, Some(id));
        }
        Some(Effect::Outside) => {
            leave(window);
            with(|s| {
                s.cropping = false;
                s.selected = None;
            });
        }
        Some(Effect::Take(id, edge, font)) => {
            leave(window);
            with(|s| {
                s.cropping = s.cropping && matches!(edge, Some(Side::Handle(_)));
                s.selected = Some(id);
                s.grab = (font == FontStatus::Installed).then_some(Grab {
                    id,
                    from: [x, y],
                    to: [x, y],
                    edge,
                });
            });
            if font != FontStatus::Installed {
                toast::show(window, Kind::Info, view::status(font));
            }
        }
        Some(Effect::Locked(id, font)) => {
            leave(window);
            with(|s| {
                s.cropping = false;
                s.selected = Some(id);
            });
            toast::show(window, Kind::Info, view::status(font));
        }
        Some(Effect::Paint) | None => {}
    }
    view::paint(window);
}

fn link_press(window: &MainWindow, x: f32, y: f32) {
    if x < 0.0 {
        with(|s| s.selected = None);
        view::paint(window);
        return;
    }
    let hit = with(|s| {
        let model = s.model.as_ref()?;
        let point = boxes::point(model, x, y);
        if let Some(id) = s.selected {
            if let Some(side) = boxes::on_handle(model, &s.moved, id, point) {
                return Some((id, Some(side)));
            }
        }
        boxes::link_at(model, &s.moved, point).map(|id| (id, None))
    })
    .flatten();
    with(|s| match hit {
        Some((id, edge)) => {
            s.selected = Some(id);
            s.grab = Some(Grab {
                id,
                from: [x, y],
                to: [x, y],
                edge,
            });
        }
        None => {
            s.selected = None;
            s.start = Some(([x, y], [x, y]));
        }
    });
    view::paint(window);
}

fn add_link(window: &MainWindow, from: [f32; 2], to: [f32; 2]) {
    let made = with(|s| {
        let model = s.model.as_ref()?;
        let a = boxes::point(model, from[0], from[1]);
        let b = boxes::point(model, to[0], to[1]);
        let (w, h) = ((b[0] - a[0]).abs(), (b[1] - a[1]).abs());
        if w < 6.0 || h < 6.0 {
            return None;
        }
        let id = Id(model.objects.iter().map(|o| o.id.0).max().unwrap_or(0) + 1);
        let rect = RectPt {
            x: a[0].min(b[0]),
            y: a[1].min(b[1]),
            w,
            h,
        };
        s.selected = Some(id);
        Some((s.page, id, rect))
    })
    .flatten();
    if let Some((page, id, rect)) = made {
        send(Request::Link {
            page,
            id,
            rect,
            width: pixel_width(window),
        });
    }
    view::paint(window);
}

fn link_mode(window: &MainWindow) {
    leave(window);
    with(|s| {
        s.linking = !s.linking;
        s.adding = false;
        s.selected = None;
        s.picks.clear();
        s.cropping = false;
        s.grab = None;
        s.start = None;
    });
    view::paint(window);
}

fn link_change(window: &MainWindow, edit: Change) {
    if let Some(id) = with(|s| s.selected).flatten() {
        change(window, id, edit);
    }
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
        if let Some(start) = s.start.as_mut() {
            start.1 = [x, y];
            return;
        }
        if let Some(grab) = s.grab.as_mut() {
            grab.to = [x, y];
            return;
        }
        let point = s
            .model
            .as_ref()
            .zip(s.typing.as_ref())
            .map(|(m, t)| boxes::within(m, &s.moved, t.id, boxes::point(m, x, y)));
        if let (Some(point), Some(t)) = (point, s.typing.as_mut()) {
            t.move_to(point, true);
        }
    });
    view::paint(window);
}

fn release(window: &MainWindow, straight: bool) {
    if let Some((from, to)) = with(|s| s.start.take()).flatten() {
        if window.global::<crate::app::DecorState>().get_kind() == 4 {
            super::panel::dragged(window, from, to);
        } else if with(|s| s.linking) == Some(true) {
            add_link(window, from, to);
        } else {
            insert(window, from, to);
        }
        return;
    }
    let turned = with(|s| {
        if s.grab.as_ref().is_none_or(|g| g.edge != Some(Side::Turn)) {
            return None;
        }
        let grab = s.grab.take()?;
        let model = s.model.as_ref()?;
        let to = boxes::point(model, grab.to[0], grab.to[1]);
        let (deg, dx, dy) = boxes::turned(model, &s.moved, grab.id, to, straight)?;
        Some((grab.id, Change::Turn(deg, dx, dy)))
    })
    .flatten();
    if let Some((id, edit)) = turned {
        change(window, id, edit);
        return;
    }
    let moved = with(|s| {
        let grab = s.grab.take()?;
        let model = s.model.as_ref()?;
        let a = boxes::point(model, grab.from[0], grab.from[1]);
        let b = boxes::point(model, grab.to[0], grab.to[1]);
        Some((grab.id, grab.edge, b[0] - a[0], b[1] - a[1]))
    })
    .flatten();
    let Some((id, edge, mut dx, mut dy)) = moved else {
        return;
    };
    if let Some(Side::Handle(n)) = edge {
        if dx.abs() >= 1.0 || dy.abs() >= 1.0 {
            let crop = with(|s| s.cropping).unwrap_or(false);
            let free = straight || with(|s| s.linking) == Some(true);
            let edit = if crop {
                Change::Crop(n, dx, dy)
            } else {
                Change::Resize(n, dx, dy, free)
            };
            change(window, id, edit);
        } else {
            view::paint(window);
        }
        return;
    }
    if straight && dx.abs() > dy.abs() {
        dy = 0.0;
    } else if straight {
        dx = 0.0;
    }
    let edit = match edge {
        Some(Side::Right) => (dx.abs() >= 1.0).then_some(Change::Width(dx)),
        Some(Side::Left) => (dx.abs() >= 1.0).then_some(Change::Left(dx)),
        Some(Side::Turn | Side::Handle(_)) => None,
        None => (dx.abs() >= 1.0 || dy.abs() >= 1.0).then_some(Change::Move(dx, dy)),
    };
    let many = with(|s| s.picks.len() > 1 && s.picks.contains(&id)).unwrap_or(false);
    match edit {
        Some(Change::Move(dx, dy)) if many => {
            let ids = with(|s| s.picks.clone()).unwrap_or_default();
            bulk(window, ids, Bulk::Move(dx, dy));
        }
        Some(edit) => change(window, id, edit),
        None => view::paint(window),
    }
}

fn toggle(s: &mut super::Session, id: Id) {
    let mut list = std::mem::take(&mut s.picks);
    if list.is_empty() {
        let current = s.selected.zip(s.model.as_ref());
        let found = current.and_then(|(cur, m)| m.objects.iter().find(|o| o.id == cur));
        if let Some(o) = found.filter(|o| !matches!(o.kind, ObjectKind::Text(_))) {
            list.push(o.id);
        }
    }
    match list.iter().position(|v| *v == id) {
        Some(at) => {
            list.remove(at);
        }
        None => list.push(id),
    }
    s.selected = list.last().copied();
    if list.len() < 2 {
        list.clear();
    }
    s.picks = list;
}

fn bulk(window: &MainWindow, ids: Vec<Id>, kind: Bulk) {
    if let Some((page, active)) = with(|s| (s.page, s.typing.as_ref().map(|t| t.id))) {
        send(Request::Bulk {
            page,
            ids,
            kind,
            active,
            width: pixel_width(window),
        });
    }
}

fn pick(window: &MainWindow, then: fn(&MainWindow, std::path::PathBuf)) {
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let found = rfd::FileDialog::new()
            .add_filter("Gambar", &["png", "jpg", "jpeg", "gif", "bmp"])
            .pick_file();
        if let Some(path) = found {
            let _ = weak.upgrade_in_event_loop(move |window| then(&window, path));
        }
    });
}

fn swap(window: &MainWindow, path: std::path::PathBuf) {
    if let Some(id) = with(|s| s.selected).flatten() {
        change(window, id, Change::Replace(path));
    }
}

fn place(window: &MainWindow, path: std::path::PathBuf) {
    leave(window);
    let made = with(|s| {
        let model = s.model.as_ref()?;
        let id = Id(model.objects.iter().map(|o| o.id.0).max().unwrap_or(0) + 1);
        s.adding = false;
        s.selected = Some(id);
        Some((s.page, id))
    })
    .flatten();
    if let Some((page, id)) = made {
        send(Request::Picture {
            page,
            id,
            path,
            width: pixel_width(window),
        });
    }
    view::paint(window);
}

fn remove(window: &MainWindow) -> bool {
    let many = with(|s| {
        if s.typing.is_some() || s.picks.len() < 2 {
            return None;
        }
        s.selected = None;
        Some(std::mem::take(&mut s.picks))
    })
    .flatten();
    if let Some(ids) = many {
        bulk(window, ids, Bulk::Remove);
        return true;
    }
    let target = with(|s| {
        if s.typing.is_none() {
            s.selected.take()
        } else {
            None
        }
    })
    .flatten();
    match target {
        Some(id) => {
            change(window, id, Change::Remove);
            true
        }
        None => false,
    }
}

fn quarter(window: &MainWindow, by: f32) {
    let spun = with(|s| {
        let id = s.selected?;
        let model = s.model.as_ref()?;
        boxes::quarter(model, &s.moved, id, by).map(|t| (id, t))
    })
    .flatten();
    if let Some((id, (deg, dx, dy))) = spun {
        change(window, id, Change::Turn(deg, dx, dy));
    }
}

fn suggest(window: &MainWindow, index: usize) {
    let done = with(|s| {
        let page = s.page;
        let t = s.typing.as_mut()?;
        let found = s
            .spelling
            .iter()
            .find(|f| f.start <= t.caret && t.caret <= f.start + f.len)?;
        let word = found.words.get(index)?.clone();
        t.swap(found.start, found.len, &word);
        Some((page, t.id, t.content.iter().collect::<String>()))
    })
    .flatten();
    if let Some((page, id, content)) = done {
        super::replies::remember(id, &content);
        send(Request::Type {
            page,
            id,
            content,
            width: pixel_width(window),
        });
        view::paint(window);
    }
}

pub(super) fn format(window: &MainWindow, name: &str, value: f32, color: slint::Color) {
    if state::with(|s| s.locked()) {
        return;
    }
    if name == "release" {
        release(window, value > 0.0);
        return;
    }
    if name == "suggest" {
        suggest(window, value as usize);
        return;
    }
    if let Some(text) = name.strip_prefix("uri:") {
        link_change(window, Change::Url(text.to_string()));
        return;
    }
    match name {
        "picture" => return pick(window, place),
        "replace" => return pick(window, swap),
        "crop" => {
            with(|s| s.cropping = !s.cropping);
            view::paint(window);
            return;
        }
        "order" => {
            if let Some(id) = with(|s| s.selected).flatten() {
                change(window, id, Change::Order(value as u8));
            }
            return;
        }
        "arrange" => {
            let ids = with(|s| s.picks.clone()).unwrap_or_default();
            if ids.len() > 1 {
                bulk(window, ids, Bulk::Align(value as usize));
            }
            return;
        }
        "delete" => {
            remove(window);
            return;
        }
        "turn" => return quarter(window, value),
        "linkmode" => return link_mode(window),
        "kind" => return link_change(window, Change::Kind(value > 0.5)),
        "dest" => return link_change(window, Change::Dest(value as i32)),
        "frame" => return link_change(window, Change::Frame),
        _ => {}
    }
    if name == "add" {
        leave(window);
        with(|s| {
            s.adding = !s.adding;
            s.linking = false;
            s.selected = None;
        });
        view::paint(window);
        return;
    }
    let edit = match name {
        "bold" => Change::Bold,
        "italic" => Change::Italic,
        "underline" => Change::Underline,
        "strike" => Change::Strike,
        "flip" => {
            if value > 0.5 {
                Change::FlipV
            } else {
                Change::FlipH
            }
        }
        "font" => match with(|s| s.fonts.get(value as usize).cloned()).flatten() {
            Some(family) => Change::Family(family),
            None => return,
        },
        "size" => Change::Size(value),
        "leading" => Change::Leading(value),
        "tracking" => Change::Tracking(value),
        "scale" => Change::Scale(value),
        "paragraph" => Change::Spacing(value),
        "script" => match SCRIPTS.get(value as usize) {
            Some(script) => Change::Script(*script),
            None => return,
        },
        "list" => match LISTS.get(value as usize) {
            Some(list) => Change::List(*list),
            None => return,
        },
        "align" => match ALIGNS.get(value as usize) {
            Some(align) => Change::Align(*align),
            None => return,
        },
        "color" => {
            let c = color.to_argb_u8();
            Change::Color(ColorRgba {
                r: c.red,
                g: c.green,
                b: c.blue,
                a: 255,
            })
        }
        _ => return,
    };
    if let Some(id) = with(|s| s.selected).flatten() {
        change(window, id, edit);
    }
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
        if with(|s| std::mem::take(&mut s.adding)) == Some(true) {
            view::paint(window);
            return true;
        }
        let left = leave(window);
        with(|s| {
            s.picks.clear();
            s.cropping = false;
        });
        if !left && with(|s| s.selected.take().is_some()) != Some(true) {
            return false;
        }
        view::paint(window);
        return true;
    }
    if name == "<del>" && remove(window) {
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
