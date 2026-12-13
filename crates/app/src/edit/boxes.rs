use pdfedit::{FontStatus, ObjectKind, PageObject, PdfPageModel, TextAlign, TextBlock, PX_PER_PT};
use slint::{Color, ModelRc, VecModel};

use super::{close, SESSION};
use crate::app::{EditBox, EditInfo, MainWindow};
use crate::controllers::dialog::toast::{self, Kind};

fn texts(model: &PdfPageModel) -> impl Iterator<Item = (&PageObject, &TextBlock)> {
    model.objects.iter().filter_map(|o| match &o.kind {
        ObjectKind::Text(text) => Some((o, text)),
        _ => None,
    })
}

/// Kotak dalam pecahan ukuran halaman, jadi pas pada zoom berapa pun.
fn fractions(model: &PdfPageModel) -> Vec<EditBox> {
    let (width, height) = model.frame.view_size();
    let (width, height) = (width * PX_PER_PT, height * PX_PER_PT);
    texts(model)
        .map(|(object, _)| {
            let [x, y, w, h] = model.frame.rect_to_px(object.bounds, 1.0);
            EditBox {
                x: x / width,
                y: y / height,
                w: w / width,
                h: h / height,
            }
        })
        .collect()
}

pub(super) fn loaded(window: &MainWindow, ticket: u64, result: Result<PdfPageModel, String>) {
    let current = SESSION.with(|s| s.borrow().as_ref().is_some_and(|x| x.ticket == ticket));
    if !current {
        return;
    }
    window.set_edit_busy(false);
    let model = match result {
        Ok(model) => model,
        Err(message) => {
            close(window);
            toast::show(window, Kind::Error, format!("Tidak bisa diedit: {message}"));
            return;
        }
    };
    let boxes = fractions(&model);
    if boxes.is_empty() {
        toast::show(
            window,
            Kind::Info,
            "Tidak ada teks yang terbaca di halaman ini",
        );
    }
    window.set_edit_boxes(ModelRc::new(VecModel::from(boxes)));
    SESSION.with(|s| {
        if let Some(session) = s.borrow_mut().as_mut() {
            session.model = Some(model);
        }
    });
}

fn status(font: FontStatus) -> &'static str {
    match font {
        FontStatus::Installed => "Font terpasang: bisa diedit penuh",
        FontStatus::EmbeddedOnly => "Font hanya tertanam: warna dan ukuran saja",
        FontStatus::Missing => "Font tidak tersedia: tidak bisa diedit",
    }
}

fn info(text: &TextBlock) -> EditInfo {
    let color = text.style.color;
    let align = match text.style.align {
        TextAlign::Left => "Rata kiri",
        TextAlign::Center => "Rata tengah",
        TextAlign::Right => "Rata kanan",
        TextAlign::Justify => "Rata kiri-kanan",
    };
    EditInfo {
        selected: true,
        font: text.style.font_family.as_str().into(),
        size: format!("{:.1} pt", text.style.font_size).into(),
        align: align.into(),
        status: status(text.font).into(),
        color: Color::from_rgb_u8(color.r, color.g, color.b),
    }
}

pub(super) fn pick(window: &MainWindow, index: i32) {
    let found = usize::try_from(index).ok().and_then(|i| {
        SESSION.with(|s| {
            let session = s.borrow();
            let model = session.as_ref()?.model.as_ref()?;
            let (_, text) = texts(model).nth(i)?;
            Some((info(text), text.font))
        })
    });
    match found {
        Some((details, font)) => {
            window.set_edit_selected(index);
            window.set_edit_info(details);
            if font != FontStatus::Installed {
                toast::show(window, Kind::Info, status(font));
            }
        }
        None => {
            window.set_edit_selected(-1);
            window.set_edit_info(EditInfo::default());
        }
    }
}
