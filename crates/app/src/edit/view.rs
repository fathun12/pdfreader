use std::collections::BTreeMap;

use pdfedit::{
    cropped, Caret, FontStatus, Id, Link, LinkTarget, ObjectKind, PageObject, PdfPageModel, RectPt,
    TextBlock, PX_PER_PT,
};
use slint::{Color, ComponentHandle, ModelRc, SharedString, VecModel};

use super::boxes::Side;
use super::draft::{ALIGNS, LISTS, SCRIPTS};
use super::input::Grab;
use super::{boxes, with};
use crate::app::{DecorState, EditBox, EditInfo, MainWindow};

struct Screen {
    boxes: Vec<EditBox>,
    selected: i32,
    info: EditInfo,
    caret: Option<EditBox>,
    marks: Vec<EditBox>,
}

pub(super) fn status(font: FontStatus) -> &'static str {
    match font {
        FontStatus::Installed => "Font terpasang: bisa diedit penuh",
        FontStatus::EmbeddedOnly => "Font hanya tertanam: warna dan ukuran saja",
        FontStatus::Missing => "Font tidak tersedia: tidak bisa diedit",
    }
}

fn info(text: &TextBlock) -> EditInfo {
    let color = text.style.color;
    let align = ALIGNS.iter().position(|a| *a == text.style.align);
    EditInfo {
        selected: true,
        editable: text.font == FontStatus::Installed,
        tweakable: text.font != FontStatus::Missing,
        picture: false,
        vector: false,
        cropping: false,
        multi: 0,
        link: false,
        linking: false,
        to_page: false,
        framed: false,
        uri: SharedString::default(),
        dest: SharedString::default(),
        bold: text.style.bold,
        italic: text.style.italic,
        underline: text.style.underline,
        strike: text.style.strikethrough,
        adding: false,
        font: text.style.font_family.as_str().into(),
        size: format!("{:.1}", text.style.font_size).into(),
        align: align.and_then(|a| i32::try_from(a).ok()).unwrap_or(0),
        leading: format!("{:.1}", text.style.line_spacing).into(),
        tracking: format!("{:.2}", text.style.char_spacing).into(),
        scale: format!("{:.0}%", text.style.horizontal_scale).into(),
        paragraph: format!("{:.0}", text.style.paragraph_spacing).into(),
        script: SCRIPTS
            .iter()
            .position(|v| *v == text.style.script)
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(0),
        list: LISTS
            .iter()
            .position(|v| *v == text.style.list)
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(0),
        status: status(text.font).into(),
        color: Color::from_rgb_u8(color.r, color.g, color.b),
        word: SharedString::default(),
        spell: ModelRc::default(),
    }
}

fn picture_info(cropping: bool) -> EditInfo {
    let status = if cropping {
        "Seret pegangan untuk crop"
    } else {
        "Tarik pegangan untuk ubah ukuran"
    };
    EditInfo {
        selected: true,
        picture: true,
        cropping,
        font: "Gambar".into(),
        status: status.into(),
        ..Default::default()
    }
}

fn vector_info() -> EditInfo {
    EditInfo {
        selected: true,
        vector: true,
        font: "Objek vektor".into(),
        status: "Pindah, ubah ukuran, atau hapus".into(),
        ..Default::default()
    }
}

fn link_info(link: &Link) -> EditInfo {
    let (to_page, uri, dest) = match &link.target {
        LinkTarget::Uri(text) => (
            false,
            SharedString::from(text.as_str()),
            SharedString::default(),
        ),
        LinkTarget::Page(p) => (
            true,
            SharedString::default(),
            SharedString::from((p + 1).to_string()),
        ),
    };
    EditInfo {
        selected: true,
        link: true,
        to_page,
        framed: link.visible_border,
        uri,
        dest,
        font: "Link".into(),
        status: "Ketik alamat lalu tekan Enter; tarik pegangan untuk ubah ukuran".into(),
        ..Default::default()
    }
}

fn multi_info(count: usize) -> EditInfo {
    EditInfo {
        selected: true,
        multi: i32::try_from(count).unwrap_or(0),
        font: format!("{count} objek").into(),
        status: "Seret untuk memindah semuanya".into(),
        ..Default::default()
    }
}

/// Satu kotak per baris untuk huruf lo sampai hi.
fn bands(carets: &[Caret], lo: usize, hi: usize) -> Vec<RectPt> {
    let mut lines: BTreeMap<usize, (f32, f32, f32, f32)> = BTreeMap::new();
    for pair in carets.get(lo..=hi).unwrap_or(&[]).windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a.line != b.line {
            continue;
        }
        let (low, high) = (a.x.min(b.x), a.x.max(b.x));
        let entry = lines.entry(a.line).or_insert((low, high, a.y, a.h));
        entry.0 = entry.0.min(low);
        entry.1 = entry.1.max(high);
    }
    lines
        .into_values()
        .map(|(left, right, y, h)| RectPt {
            x: left,
            y,
            w: right - left,
            h,
        })
        .collect()
}

/// Kotak objek, ikut seretan yang sedang berjalan.
fn shape(
    model: &PdfPageModel,
    moved: &[(Id, RectPt)],
    object: &PageObject,
    grab: Option<&Grab>,
    (cropping, group): (bool, &[Id]),
) -> EditBox {
    let rect = boxes::rect_of(object, moved);
    let mut shown = boxes::fraction_turned(model, rect, object.rotation_deg);
    let together =
        |g: &Grab| g.edge.is_none() && group.contains(&g.id) && group.contains(&object.id);
    let Some(g) = grab.filter(|g| g.id == object.id || together(g)) else {
        return shown;
    };
    let (dx, dy) = (g.to[0] - g.from[0], g.to[1] - g.from[1]);
    match g.edge {
        Some(Side::Right) => shown.w = (shown.w + dx).max(0.01),
        Some(Side::Left) => {
            let d = dx.min(shown.w - 0.01);
            shown.x += d;
            shown.w -= d;
        }
        Some(Side::Turn) => {
            let to = boxes::point(model, g.to[0], g.to[1]);
            let live = boxes::turned(model, moved, object.id, to, false);
            if let Some((deg, mx, my)) = live {
                shown = boxes::fraction_turned(model, rect.moved(mx, my), deg);
            }
        }
        Some(Side::Handle(n)) => {
            let a = boxes::point(model, g.from[0], g.from[1]);
            let b = boxes::point(model, g.to[0], g.to[1]);
            let delta = [b[0] - a[0], b[1] - a[1]];
            let next = match &object.kind {
                ObjectKind::Image(i) if cropping => boxes::grip(n)
                    .and_then(|g| {
                        let flips = (i.flip_h, i.flip_v);
                        cropped(rect, i.crop, object.rotation_deg, flips, g, delta)
                    })
                    .map_or(rect, |(win, _)| win),
                ObjectKind::Link(_) => boxes::resized(rect, object.rotation_deg, n, delta, false),
                _ => boxes::resized(rect, object.rotation_deg, n, delta, true),
            };
            shown = boxes::fraction_turned(model, next, object.rotation_deg);
        }
        None => {
            shown.x += dx;
            shown.y += dy;
        }
    }
    shown
}

pub(super) fn paint(window: &MainWindow) {
    let panel = window.global::<DecorState>();
    let cut = (panel.get_kind() == 4).then(|| super::panel::cut(&panel));
    let screen = with(|s| {
        let model = s.model.as_ref()?;
        let mut screen = Screen {
            boxes: Vec::new(),
            selected: -1,
            info: EditInfo::default(),
            caret: None,
            marks: Vec::new(),
        };
        let many = s.picks.len() > 1;
        for object in &model.objects {
            let (text, picture, vector) = match &object.kind {
                ObjectKind::Text(text) => (Some(text), false, false),
                ObjectKind::Image(_) => (None, true, false),
                ObjectKind::Path => (None, true, true),
                ObjectKind::Link(_) => (None, true, false),
                _ => continue,
            };
            let link = match &object.kind {
                ObjectKind::Link(link) => Some(link),
                _ => None,
            };
            if link.is_some() != s.linking {
                continue;
            }
            let chosen = s.selected == Some(object.id);
            let grouped = s.picks.contains(&object.id);
            if vector && !chosen && !grouped {
                continue;
            }
            let mode = (s.cropping, s.picks.as_slice());
            let mut shown = shape(model, &s.moved, object, s.grab.as_ref(), mode);
            let outside = shown.x > 1.0
                || shown.y > 1.0
                || shown.x + shown.w < 0.0
                || shown.y + shown.h < 0.0;
            if outside && s.grab.is_none() {
                continue;
            }
            shown.img = picture;
            shown.on = grouped;
            shown.k = if link.is_some() { 2 } else { 0 };
            let installed = text.is_none_or(|t| t.font == FontStatus::Installed);
            shown.turn = chosen
                && installed
                && !vector
                && link.is_none()
                && !many
                && model.frame.rotate() == 0;
            let index = i32::try_from(screen.boxes.len()).unwrap_or(-1);
            screen.boxes.push(shown);
            if chosen && !many {
                screen.selected = index;
                screen.info = match (text, link) {
                    (Some(t), _) => info(t),
                    (None, Some(l)) => link_info(l),
                    (None, None) if vector => vector_info(),
                    (None, None) => picture_info(s.cropping),
                };
            }
        }
        if let Some(cut) = cut.filter(|_| s.start.is_none()) {
            let (w, h) = model.frame.view_size();
            let [t, r, b, l] = [0, 1, 2, 3].map(|i| (cut[i] - s.base[i]).max(0.0));
            let area = [l, t, (w - l - r).max(0.0), (h - t - b).max(0.0)].map(|v| v * PX_PER_PT);
            let mut shown = boxes::fraction(model, model.frame.rect_from_px(area, 1.0));
            shown.k = 2;
            shown.on = true;
            screen.boxes.push(shown);
        }
        if let Some((from, to)) = s.start.filter(|_| s.linking || cut.is_some()) {
            let a = boxes::point(model, from[0], from[1]);
            let b = boxes::point(model, to[0], to[1]);
            let rect = RectPt {
                x: a[0].min(b[0]),
                y: a[1].min(b[1]),
                w: (b[0] - a[0]).abs(),
                h: (b[1] - a[1]).abs(),
            };
            let mut shown = boxes::fraction(model, rect);
            shown.k = 2;
            shown.on = true;
            screen.boxes.push(shown);
        }
        if many {
            screen.info = multi_info(s.picks.len());
        }
        screen.info.adding = s.adding;
        screen.info.linking = s.linking;
        if let Some(t) = &s.typing {
            let (base, deg) = boxes::texts(model)
                .find(|(o, _)| o.id == t.id)
                .map(|(o, _)| (boxes::rect_of(o, &s.moved), o.rotation_deg))
                .unwrap_or_default();
            screen.info.status = format!("Mengetik, pratinjau {} ms", s.ms).into();
            screen.caret = t.carets.get(t.caret).map(|c| {
                let line = RectPt {
                    x: c.x,
                    y: c.y,
                    w: 0.0,
                    h: c.h,
                };
                boxes::fraction_about(model, line, base, deg)
            });
            let (lo, hi) = t.range();
            screen.marks = bands(&t.carets, lo, hi)
                .into_iter()
                .map(|r| boxes::fraction_about(model, r, base, deg))
                .collect();
            for flag in &s.spelling {
                for r in bands(&t.carets, flag.start, flag.start + flag.len) {
                    let line = RectPt { h: 1.0, ..r };
                    let mut shown = boxes::fraction_about(model, line, base, deg);
                    shown.k = 1;
                    screen.marks.push(shown);
                }
            }
            let under = s
                .spelling
                .iter()
                .find(|f| f.start <= t.caret && t.caret <= f.start + f.len);
            if let Some(flag) = under {
                let words: Vec<SharedString> = flag.words.iter().map(SharedString::from).collect();
                screen.info.word = flag.word.as_str().into();
                screen.info.spell = ModelRc::new(VecModel::from(words));
            }
        }
        Some(screen)
    })
    .flatten();
    let Some(screen) = screen else { return };
    window.set_edit_boxes(ModelRc::new(VecModel::from(screen.boxes)));
    window.set_edit_selected(screen.selected);
    window.set_edit_info(screen.info);
    window.set_edit_marks(ModelRc::new(VecModel::from(screen.marks)));
    window.set_edit_has_caret(screen.caret.is_some());
    window.set_edit_caret(screen.caret.unwrap_or_default());
}
