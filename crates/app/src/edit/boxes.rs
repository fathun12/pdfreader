use pdfedit::{Id, ObjectKind, PageObject, PdfPageModel, RectPt, TextBlock, TextStyle, PX_PER_PT};

use crate::app::EditBox;

pub(super) fn texts(model: &PdfPageModel) -> impl Iterator<Item = (&PageObject, &TextBlock)> {
    model.objects.iter().filter_map(|o| match &o.kind {
        ObjectKind::Text(text) => Some((o, text)),
        _ => None,
    })
}

pub(super) fn find(model: &PdfPageModel, id: Id) -> Option<&TextBlock> {
    texts(model).find(|(o, _)| o.id == id).map(|(_, t)| t)
}

/// Kotak hasil tata letak bila teksnya sudah ditulis ulang.
pub(super) fn rect_of(object: &PageObject, moved: &[(Id, RectPt)]) -> RectPt {
    let new = moved.iter().find(|(id, _)| *id == object.id);
    new.map_or(object.bounds, |(_, r)| *r)
}

fn page_px(model: &PdfPageModel) -> (f32, f32) {
    let (w, h) = model.frame.view_size();
    (w * PX_PER_PT, h * PX_PER_PT)
}

/// Kotak PDF sebagai pecahan ukuran halaman, jadi pas pada zoom berapa pun.
pub(super) fn fraction(model: &PdfPageModel, rect: RectPt) -> EditBox {
    let (width, height) = page_px(model);
    let [x, y, w, h] = model.frame.rect_to_px(rect, 1.0);
    EditBox {
        x: x / width,
        y: y / height,
        w: w / width,
        h: h / height,
    }
}

pub(super) fn point(model: &PdfPageModel, x: f32, y: f32) -> [f32; 2] {
    let (width, height) = page_px(model);
    model.frame.px_to_pt([x * width, y * height], 1.0)
}

pub(super) fn restyle(model: &mut PdfPageModel, id: Id, style: &TextStyle) {
    let Some(at) = model.position(id) else { return };
    if let Some(ObjectKind::Text(text)) = model.objects.get_mut(at).map(|o| &mut o.kind) {
        text.style = style.clone();
    }
}

/// Pegangan lebar di tengah sisi kanan.
pub(super) fn on_handle(
    model: &PdfPageModel,
    moved: &[(Id, RectPt)],
    id: Id,
    [x, y]: [f32; 2],
) -> bool {
    texts(model)
        .find(|(o, _)| o.id == id)
        .map(|(o, _)| rect_of(o, moved))
        .is_some_and(|r| (x - r.x - r.w).abs() <= 4.0 && (y - r.y - r.h / 2.0).abs() <= 4.0)
}

fn contains(r: RectPt, [x, y]: [f32; 2], grow: f32) -> bool {
    x >= r.x - grow && x <= r.x + r.w + grow && y >= r.y - grow && y <= r.y + r.h + grow
}

/// Kotak terkecil di titik itu; `true` bila di dalam huruf, `false` bila di garisnya.
pub(super) fn at(
    model: &PdfPageModel,
    moved: &[(Id, RectPt)],
    point: [f32; 2],
) -> Option<(Id, bool)> {
    texts(model)
        .map(|(o, _)| (o.id, rect_of(o, moved)))
        .filter(|(_, r)| contains(*r, point, 3.0))
        .min_by(|a, b| (a.1.w * a.1.h).total_cmp(&(b.1.w * b.1.h)))
        .map(|(id, r)| (id, contains(r, point, -0.5)))
}
