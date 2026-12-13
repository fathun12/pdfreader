use pdfedit::{Band, ColorRgba, Layer, Watermark};
use slint::{Color, ComponentHandle};

use super::reader::{Form, Request};
use super::{input, pixel_width, send, view, with};
use crate::app::{DecorState, MainWindow};
use crate::controllers::dialog::toast::{self, Kind};
use crate::state;

pub(super) fn wire(window: &MainWindow) {
    let panel = window.global::<DecorState>();
    let weak = window.as_weak();
    panel.on_open(move |kind| {
        if let Some(window) = weak.upgrade() {
            open(&window, kind);
        }
    });
    let weak = window.as_weak();
    panel.on_apply(move || {
        if let Some(window) = weak.upgrade() {
            commit(&window, false);
        }
    });
    let weak = window.as_weak();
    panel.on_remove(move || {
        if let Some(window) = weak.upgrade() {
            commit(&window, true);
        }
    });
}

fn open(window: &MainWindow, kind: i32) {
    let panel = window.global::<DecorState>();
    if panel.get_kind() == kind || with(|_| ()).is_none() {
        panel.set_kind(0);
        return;
    }
    input::leave(window);
    with(|s| {
        s.adding = false;
        s.linking = false;
        s.cropping = false;
        s.selected = None;
        s.picks.clear();
    });
    view::paint(window);
    panel.set_kind(kind);
    if let Ok(kind) = u8::try_from(kind) {
        send(Request::DecorRead { kind });
    }
}

fn tint(c: ColorRgba) -> Color {
    Color::from_rgb_u8(c.r, c.g, c.b)
}

fn gray(v: u8) -> ColorRgba {
    ColorRgba {
        r: v,
        g: v,
        b: v,
        a: 255,
    }
}

pub(super) fn fill(window: &MainWindow, form: Form) {
    let panel = window.global::<DecorState>();
    panel.set_range(form.range.into());
    match form.layer {
        Layer::Bands(head, foot) => {
            let texts = |b: Option<&Band>| {
                b.map(|b| [b.left.clone(), b.center.clone(), b.right.clone()])
                    .unwrap_or_default()
            };
            let [a, b, c] = texts(head.as_ref());
            panel.set_head_left(a.into());
            panel.set_head_center(b.into());
            panel.set_head_right(c.into());
            let [a, b, c] = texts(foot.as_ref());
            panel.set_foot_left(a.into());
            panel.set_foot_center(b.into());
            panel.set_foot_right(c.into());
            let base = head.as_ref().or(foot.as_ref());
            panel.set_font(base.map_or("Arial", |b| b.font.as_str()).into());
            panel.set_size(base.map_or(10, |b| b.size.round() as i32));
            panel.set_margin(base.map_or(36, |b| b.margin.round() as i32));
            panel.set_start(base.map_or(1, |b| i32::try_from(b.start).unwrap_or(1)));
            panel.set_tint(tint(base.map_or(gray(0), |b| b.color)));
        }
        Layer::Watermark(mark) => {
            let m = mark.as_ref();
            panel.set_text(m.map_or("", |m| m.text.as_str()).into());
            panel.set_font(m.map_or("Arial", |m| m.font.as_str()).into());
            panel.set_size(m.map_or(60, |m| m.size.round() as i32));
            panel.set_opacity_percent(m.map_or(30, |m| (m.opacity * 100.0).round() as i32));
            panel.set_angle(m.map_or(45, |m| m.angle.round() as i32));
            panel.set_tint(tint(m.map_or(gray(128), |m| m.color)));
        }
        Layer::Background(color) => {
            let cream = ColorRgba {
                r: 255,
                g: 243,
                b: 196,
                a: 255,
            };
            panel.set_tint(tint(color.unwrap_or(cream)));
        }
    }
}

fn read(panel: &DecorState) -> Layer {
    let c = panel.get_tint().to_argb_u8();
    let color = ColorRgba {
        r: c.red,
        g: c.green,
        b: c.blue,
        a: 255,
    };
    let font = panel.get_font().to_string();
    let size = panel.get_size() as f32;
    match panel.get_kind() {
        1 => {
            let band = |texts: [String; 3]| {
                if texts.iter().all(String::is_empty) {
                    return None;
                }
                let [left, center, right] = texts;
                Some(Band {
                    left,
                    center,
                    right,
                    font: font.clone(),
                    size,
                    color,
                    margin: panel.get_margin() as f32,
                    start: u32::try_from(panel.get_start()).unwrap_or(1),
                })
            };
            let head = [
                panel.get_head_left().to_string(),
                panel.get_head_center().to_string(),
                panel.get_head_right().to_string(),
            ];
            let foot = [
                panel.get_foot_left().to_string(),
                panel.get_foot_center().to_string(),
                panel.get_foot_right().to_string(),
            ];
            Layer::Bands(band(head), band(foot))
        }
        2 => {
            let text = panel.get_text().to_string();
            Layer::Watermark((!text.is_empty()).then(|| Watermark {
                text,
                font,
                size,
                color,
                opacity: panel.get_opacity_percent() as f32 / 100.0,
                angle: panel.get_angle() as f32,
            }))
        }
        _ => Layer::Background(Some(color)),
    }
}

fn commit(window: &MainWindow, remove: bool) {
    if state::with(|s| s.locked()) {
        return;
    }
    input::leave(window);
    let panel = window.global::<DecorState>();
    let layer = if remove {
        match panel.get_kind() {
            1 => Layer::Bands(None, None),
            2 => Layer::Watermark(None),
            _ => Layer::Background(None),
        }
    } else {
        read(&panel)
    };
    if !remove && layer.is_none() {
        toast::show(window, Kind::Info, "Isi teksnya dulu");
        return;
    }
    let Some(page) = with(|s| s.page) else {
        return;
    };
    send(Request::Decorate {
        page,
        layer: Box::new(layer),
        range: panel.get_range().to_string(),
        active: None,
        width: pixel_width(window),
    });
}
