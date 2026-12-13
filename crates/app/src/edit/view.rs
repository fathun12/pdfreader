use std::collections::BTreeMap;

use pdfedit::{FontStatus, RectPt, TextBlock};
use slint::{Color, ModelRc, VecModel};

use super::boxes::Side;
use super::draft::{ALIGNS, LISTS, SCRIPTS};
use super::keys::Typing;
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
    }
}

/// Satu kotak seleksi per baris.
fn marks(typing: &Typing) -> Vec<RectPt> {
    let (lo, hi) = typing.range();
    let mut lines: BTreeMap<usize, (f32, f32, f32, f32)> = BTreeMap::new();
    for pair in typing.carets.get(lo..=hi).unwrap_or(&[]).windows(2) {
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
        for ((object, text), index) in boxes::texts(model).zip(0..) {
            let rect = boxes::rect_of(object, &s.moved);
            let mut shown = boxes::fraction_turned(model, rect, object.rotation_deg);
            if let Some(g) = s.grab.as_ref().filter(|g| g.id == object.id) {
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
                        let live = boxes::turned(model, &s.moved, object.id, to, false);
                        if let Some((deg, mx, my)) = live {
                            shown = boxes::fraction_turned(model, rect.moved(mx, my), deg);
                        }
                    }
                    None => {
                        shown.x += dx;
                        shown.y += dy;
                    }
                }
            }
            shown.turn = s.selected == Some(object.id)
                && text.font == FontStatus::Installed
                && model.frame.rotate() == 0;
            screen.boxes.push(shown);
            if s.selected == Some(object.id) {
                screen.selected = index;
                screen.info = info(text);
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
            screen.marks = marks(t)
                .into_iter()
                .map(|r| boxes::fraction_about(model, r, base, deg))
                .collect();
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
