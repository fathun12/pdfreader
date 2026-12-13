use pdfedit::{Band, ColorRgba, Layer, Watermark};
use slint::{Color, ComponentHandle, Weak};

use super::reader::{Form, Request};
use super::{input, pixel_width, search, send, view, with};
use crate::app::{DecorState, MainWindow};
use crate::controllers::dialog::toast::{self, Kind};
use crate::state;

fn run(weak: &Weak<MainWindow>, action: impl FnOnce(&MainWindow)) {
    if let Some(window) = weak.upgrade() {
        action(&window);
    }
}

pub(super) fn wire(window: &MainWindow) {
    let panel = window.global::<DecorState>();
    let weak = window.as_weak();
    panel.on_open(move |kind| run(&weak, |w| open(w, kind)));
    let weak = window.as_weak();
    panel.on_apply(move || run(&weak, |w| commit(w, false)));
    let weak = window.as_weak();
    panel.on_remove(move || run(&weak, |w| commit(w, true)));
    let weak = window.as_weak();
    panel.on_moved(move || run(&weak, view::paint));
    let weak = window.as_weak();
    panel.on_find_next(move || run(&weak, search::next));
    let weak = window.as_weak();
    panel.on_replace_one(move || run(&weak, |w| search::replace(w, false)));
    let weak = window.as_weak();
    panel.on_replace_all(move || run(&weak, |w| search::replace(w, true)));
    let weak = window.as_weak();
    panel.on_organize(move || run(&weak, organize));
}

fn organize(window: &MainWindow) {
    let Some(path) = with(|s| s.path.clone()) else {
        return;
    };
    input::leave(window);
    if super::pending(&path) {
        let text = "Simpan dulu perubahan (Ctrl+S), lalu buka Atur halaman";
        toast::show(window, Kind::Info, text);
        return;
    }
    super::close(window);
    window.invoke_organize();
}

fn open(window: &MainWindow, kind: i32) {
    let panel = window.global::<DecorState>();
    if panel.get_kind() == kind || with(|_| ()).is_none() {
        panel.set_kind(0);
        view::paint(window);
        return;
    }
    input::leave(window);
    with(|s| {
        s.adding = false;
        s.linking = false;
        s.cropping = false;
        s.selected = None;
        s.picks.clear();
        s.found = None;
        s.start = None;
    });
    panel.set_kind(kind);
    view::paint(window);
    if let (Ok(kind @ 1..=4), Some(page)) = (u8::try_from(kind), with(|s| s.page)) {
        send(Request::DecorRead { kind, page });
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

fn set_cut(panel: &DecorState, margins: [f32; 4]) {
    let [top, right, bottom, left] = margins.map(|v| v.round() as i32);
    panel.set_cut_top(top);
    panel.set_cut_right(right);
    panel.set_cut_bottom(bottom);
    panel.set_cut_left(left);
}

pub(super) fn cut(panel: &DecorState) -> [f32; 4] {
    [
        panel.get_cut_top(),
        panel.get_cut_right(),
        panel.get_cut_bottom(),
        panel.get_cut_left(),
    ]
    .map(|v| v as f32)
}

pub(super) fn dragged(window: &MainWindow, from: [f32; 2], to: [f32; 2]) {
    let made = with(|s| {
        let (w, h) = s.model.as_ref()?.frame.view_size();
        let clamp = |v: f32| v.clamp(0.0, 1.0);
        let left = clamp(from[0].min(to[0])) * w;
        let right = (1.0 - clamp(from[0].max(to[0]))) * w;
        let top = clamp(from[1].min(to[1])) * h;
        let bottom = (1.0 - clamp(from[1].max(to[1]))) * h;
        if w - left - right < 36.0 || h - top - bottom < 36.0 {
            return None;
        }
        let [t, r, b, l] = s.base;
        Some([t + top, r + right, b + bottom, l + left])
    })
    .flatten();
    if let Some(margins) = made {
        set_cut(&window.global::<DecorState>(), margins);
    }
    view::paint(window);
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
        Layer::Crop(margins) => set_cut(&panel, margins.unwrap_or_default()),
    }
    view::paint(window);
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
        4 => Layer::Crop(Some(cut(panel))),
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
            4 => Layer::Crop(Some([0.0; 4])),
            _ => Layer::Background(None),
        }
    } else {
        read(&panel)
    };
    if !remove && layer.is_none() {
        toast::show(window, Kind::Info, "Isi teksnya dulu");
        return;
    }
    if remove && panel.get_kind() == 4 {
        set_cut(&panel, [0.0; 4]);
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
