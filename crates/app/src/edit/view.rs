use std::collections::BTreeMap;

use pdfedit::{Caret, FontStatus, Id, ObjectKind, PageObject, PdfPageModel, RectPt, TextBlock};
use slint::{Color, ModelRc, SharedString, VecModel};

use super::boxes::Side;
use super::draft::{ALIGNS, LISTS, SCRIPTS};
use super::input::Grab;
use super::{boxes, with};
use crate::app::{EditBox, EditInfo, MainWindow};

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

fn picture_info() -> EditInfo {
    EditInfo {
        selected: true,
        picture: true,
        font: "Gambar".into(),
        status: "Tarik pegangan untuk ubah ukuran".into(),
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
        let entry = lines.entry(a.line).or_insert((a.x, b.x, a.y, a.h));
        entry.0 = entry.0.min(a.x);
        entry.1 = entry.1.max(b.x);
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
) -> EditBox {
    let rect = boxes::rect_of(object, moved);
    let mut shown = boxes::fraction_turned(model, rect, object.rotation_deg);
    let Some(g) = grab.filter(|g| g.id == object.id) else {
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
            let next = boxes::resized(rect, object.rotation_deg, n, delta, true);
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
    let screen = with(|s| {
        let model = s.model.as_ref()?;
        let mut screen = Screen {
            boxes: Vec::new(),
            selected: -1,
            info: EditInfo::default(),
            caret: None,
            marks: Vec::new(),
        };
        for object in &model.objects {
            let (text, picture) = match &object.kind {
                ObjectKind::Text(text) => (Some(text), false),
                ObjectKind::Image(_) => (None, true),
                _ => continue,
            };
            let mut shown = shape(model, &s.moved, object, s.grab.as_ref());
            shown.img = picture;
            let installed = text.is_none_or(|t| t.font == FontStatus::Installed);
            let chosen = s.selected == Some(object.id);
            shown.turn = chosen && installed && model.frame.rotate() == 0;
            let index = i32::try_from(screen.boxes.len()).unwrap_or(-1);
            screen.boxes.push(shown);
            if chosen {
                screen.selected = index;
                screen.info = text.map_or_else(picture_info, info);
            }
        }
        screen.info.adding = s.adding;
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
