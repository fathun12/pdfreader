use pdfedit::{Id, ObjectKind, PageObject, PdfPageModel, RectPt, TextBlock, PX_PER_PT};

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
        ..Default::default()
    }
}

pub(super) fn fraction_turned(model: &PdfPageModel, rect: RectPt, deg: f32) -> EditBox {
    EditBox {
        r: -deg,
        ..fraction(model, rect)
    }
}

pub(super) fn fraction_about(
    model: &PdfPageModel,
    rect: RectPt,
    base: RectPt,
    deg: f32,
) -> EditBox {
    let item = fraction(model, rect);
    let at = pivot(base);
    let spot = fraction(
        model,
        RectPt {
            x: at[0],
            y: at[1],
            w: 0.0,
            h: 0.0,
        },
    );
    EditBox {
        r: -deg,
        ox: spot.x - item.x,
        oy: spot.y - item.y,
        ..item
    }
}

pub(super) fn point(model: &PdfPageModel, x: f32, y: f32) -> [f32; 2] {
    let (width, height) = page_px(model);
    model.frame.px_to_pt([x * width, y * height], 1.0)
}

const TURN_GAP: f32 = 0.025;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Side {
    Left,
    Right,
    Turn,
}

fn pivot(r: RectPt) -> [f32; 2] {
    [r.x, r.y + r.h]
}

fn rotate_about([px, py]: [f32; 2], deg: f32, [x, y]: [f32; 2]) -> [f32; 2] {
    let (sin, cos) = deg.to_radians().sin_cos();
    let (dx, dy) = (x - px, y - py);
    [px + dx * cos - dy * sin, py + dx * sin + dy * cos]
}

fn local(point: [f32; 2], r: RectPt, deg: f32) -> [f32; 2] {
    rotate_about(pivot(r), -deg, point)
}

pub(super) fn within(
    model: &PdfPageModel,
    moved: &[(Id, RectPt)],
    id: Id,
    point: [f32; 2],
) -> [f32; 2] {
    texts(model)
        .find(|(o, _)| o.id == id)
        .map_or(point, |(o, _)| {
            local(point, rect_of(o, moved), o.rotation_deg)
        })
}

/// Sudut baru, lalu geseran yang menjaga titik tengah kotak tetap di tempat.
pub(super) fn turned(
    model: &PdfPageModel,
    moved: &[(Id, RectPt)],
    id: Id,
    to: [f32; 2],
    snap: bool,
) -> Option<(f32, f32, f32)> {
    let (o, _) = texts(model).find(|(o, _)| o.id == id)?;
    let r = rect_of(o, moved);
    let at = pivot(r);
    let middle = [r.x + r.w / 2.0, r.y + r.h / 2.0];
    let center = rotate_about(at, o.rotation_deg, middle);
    let mut deg = (to[1] - center[1]).atan2(to[0] - center[0]).to_degrees() - 90.0;
    if snap {
        deg = (deg / 15.0).round() * 15.0;
    }
    deg = (deg + 180.0).rem_euclid(360.0) - 180.0;
    if (deg - o.rotation_deg).abs() < 0.5 {
        return None;
    }
    let now = rotate_about(at, deg, middle);
    Some((deg, center[0] - now[0], center[1] - now[1]))
}

pub(super) fn on_handle(
    model: &PdfPageModel,
    moved: &[(Id, RectPt)],
    id: Id,
    point: [f32; 2],
) -> Option<Side> {
    let (o, _) = texts(model).find(|(o, _)| o.id == id)?;
    let r = rect_of(o, moved);
    let [x, y] = local(point, r, o.rotation_deg);
    let gap = model.height_pt() * TURN_GAP;
    let on_turn = (x - r.x - r.w / 2.0).abs() <= 5.0 && (y - r.y - r.h - gap).abs() <= 5.0;
    if on_turn && model.frame.rotate() == 0 {
        return Some(Side::Turn);
    }
    if o.rotation_deg != 0.0 || (y - r.y - r.h / 2.0).abs() > 4.0 {
        return None;
    }
    if (x - r.x - r.w).abs() <= 4.0 {
        Some(Side::Right)
    } else if (x - r.x).abs() <= 4.0 {
        Some(Side::Left)
    } else {
        None
    }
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
        .map(|(o, _)| {
            let r = rect_of(o, moved);
            (o.id, r, local(point, r, o.rotation_deg))
        })
        .filter(|(_, r, p)| contains(*r, *p, 3.0))
        .min_by(|a, b| (a.1.w * a.1.h).total_cmp(&(b.1.w * b.1.h)))
        .map(|(id, r, p)| (id, contains(r, p, -0.5)))
}
