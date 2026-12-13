use pdfedit::{Id, ObjectKind, PageObject, PdfPageModel, RectPt, TextBlock, PX_PER_PT};

use crate::app::EditBox;

const HANDLES: [(f32, f32); 8] = [
    (0.0, 0.0),
    (0.5, 0.0),
    (1.0, 0.0),
    (0.0, 0.5),
    (1.0, 0.5),
    (0.0, 1.0),
    (0.5, 1.0),
    (1.0, 1.0),
];

pub(super) fn grip(handle: u8) -> Option<(f32, f32)> {
    HANDLES.get(usize::from(handle)).copied()
}

pub(super) fn texts(model: &PdfPageModel) -> impl Iterator<Item = (&PageObject, &TextBlock)> {
    model.objects.iter().filter_map(|o| match &o.kind {
        ObjectKind::Text(text) => Some((o, text)),
        _ => None,
    })
}

pub(super) fn find(model: &PdfPageModel, id: Id) -> Option<&TextBlock> {
    texts(model).find(|(o, _)| o.id == id).map(|(_, t)| t)
}

fn object(model: &PdfPageModel, id: Id) -> Option<&PageObject> {
    model.objects.iter().find(|o| o.id == id)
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
    Handle(u8),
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
    object(model, id).map_or(point, |o| local(point, rect_of(o, moved), o.rotation_deg))
}

/// Sudut baru dan geseran yang menjaga titik tengah kotak tetap di tempat.
fn spun(o: &PageObject, r: RectPt, deg: f32) -> (f32, f32, f32) {
    let at = pivot(r);
    let middle = [r.x + r.w / 2.0, r.y + r.h / 2.0];
    let center = rotate_about(at, o.rotation_deg, middle);
    let now = rotate_about(at, deg, middle);
    (deg, center[0] - now[0], center[1] - now[1])
}

pub(super) fn turned(
    model: &PdfPageModel,
    moved: &[(Id, RectPt)],
    id: Id,
    to: [f32; 2],
    snap: bool,
) -> Option<(f32, f32, f32)> {
    let o = object(model, id)?;
    let r = rect_of(o, moved);
    let middle = [r.x + r.w / 2.0, r.y + r.h / 2.0];
    let center = rotate_about(pivot(r), o.rotation_deg, middle);
    let mut deg = (to[1] - center[1]).atan2(to[0] - center[0]).to_degrees() - 90.0;
    if snap {
        deg = (deg / 15.0).round() * 15.0;
    }
    deg = (deg + 180.0).rem_euclid(360.0) - 180.0;
    if (deg - o.rotation_deg).abs() < 0.5 {
        return None;
    }
    Some(spun(o, r, deg))
}

/// Putar `by` derajat dari sudut sekarang.
pub(super) fn quarter(
    model: &PdfPageModel,
    moved: &[(Id, RectPt)],
    id: Id,
    by: f32,
) -> Option<(f32, f32, f32)> {
    let o = object(model, id)?;
    let deg = (o.rotation_deg + by + 180.0).rem_euclid(360.0) - 180.0;
    Some(spun(o, rect_of(o, moved), deg))
}

pub(super) fn on_handle(
    model: &PdfPageModel,
    moved: &[(Id, RectPt)],
    id: Id,
    point: [f32; 2],
) -> Option<Side> {
    let o = object(model, id)?;
    let r = rect_of(o, moved);
    let [x, y] = local(point, r, o.rotation_deg);
    let gap = model.height_pt() * TURN_GAP;
    let on_turn = (x - r.x - r.w / 2.0).abs() <= 5.0 && (y - r.y - r.h - gap).abs() <= 5.0;
    let flat = matches!(o.kind, ObjectKind::Path | ObjectKind::Link(_));
    if on_turn && !flat && model.frame.rotate() == 0 {
        return Some(Side::Turn);
    }
    if matches!(
        o.kind,
        ObjectKind::Image(_) | ObjectKind::Path | ObjectKind::Link(_)
    ) {
        let near = |(fx, fy): &(f32, f32)| {
            (x - (r.x + fx * r.w)).abs() <= 5.0 && (y - (r.y + (1.0 - fy) * r.h)).abs() <= 5.0
        };
        let at = HANDLES.iter().position(near)?;
        return u8::try_from(at).ok().map(Side::Handle);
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

fn stretch(r: RectPt, (fx, fy): (f32, f32), [dx, dy]: [f32; 2], keep: bool) -> RectPt {
    const MIN: f32 = 4.0;
    let (mut x, mut y, mut w, mut h) = (r.x, r.y, r.w, r.h);
    if fx == 0.0 {
        let d = dx.min(r.w - MIN);
        x += d;
        w -= d;
    } else if fx == 1.0 {
        w = (r.w + dx).max(MIN);
    }
    if fy == 0.0 {
        h = (r.h + dy).max(MIN);
    } else if fy == 1.0 {
        let d = dy.min(r.h - MIN);
        y += d;
        h -= d;
    }
    if keep {
        let (sw, sh) = (w / r.w, h / r.h);
        let s = if (sw - 1.0).abs() > (sh - 1.0).abs() {
            sw
        } else {
            sh
        };
        let (nw, nh) = (r.w * s, r.h * s);
        x = if fx == 0.0 { r.x + r.w - nw } else { r.x };
        y = if fy == 1.0 { r.y + r.h - nh } else { r.y };
        (w, h) = (nw, nh);
    }
    RectPt { x, y, w, h }
}

fn spot(r: RectPt, (ax, ay): (f32, f32), deg: f32) -> [f32; 2] {
    rotate_about(pivot(r), deg, [r.x + ax * r.w, r.y + (1.0 - ay) * r.h])
}

/// Ubah ukuran lewat pegangan `handle`; sisi seberangnya tetap di tempat walau kotak terputar.
pub(super) fn resized(r: RectPt, deg: f32, handle: u8, delta: [f32; 2], keep: bool) -> RectPt {
    let Some(&(fx, fy)) = HANDLES.get(usize::from(handle)) else {
        return r;
    };
    let local_delta = rotate_about([0.0, 0.0], -deg, delta);
    let corner = fx != 0.5 && fy != 0.5;
    let next = stretch(r, (fx, fy), local_delta, keep && corner);
    let anchor = (1.0 - fx, 1.0 - fy);
    let (before, after) = (spot(r, anchor, deg), spot(next, anchor, deg));
    next.moved(before[0] - after[0], before[1] - after[1])
}

fn contains(r: RectPt, [x, y]: [f32; 2], grow: f32) -> bool {
    x >= r.x - grow && x <= r.x + r.w + grow && y >= r.y - grow && y <= r.y + r.h + grow
}

/// Gambar atau objek vektor terkecil di titik itu.
pub(super) fn shape_at(
    model: &PdfPageModel,
    moved: &[(Id, RectPt)],
    point: [f32; 2],
) -> Option<Id> {
    let hit = |o: &&PageObject| {
        let r = rect_of(o, moved);
        contains(r, local(point, r, o.rotation_deg), 2.0)
    };
    model
        .objects
        .iter()
        .filter(|o| matches!(o.kind, ObjectKind::Image(_) | ObjectKind::Path))
        .filter(hit)
        .min_by(|a, b| (a.bounds.w * a.bounds.h).total_cmp(&(b.bounds.w * b.bounds.h)))
        .map(|o| o.id)
}

pub(super) fn link_at(model: &PdfPageModel, moved: &[(Id, RectPt)], point: [f32; 2]) -> Option<Id> {
    model
        .objects
        .iter()
        .filter(|o| matches!(o.kind, ObjectKind::Link(_)))
        .filter(|o| contains(rect_of(o, moved), point, 1.0))
        .min_by(|a, b| (a.bounds.w * a.bounds.h).total_cmp(&(b.bounds.w * b.bounds.h)))
        .map(|o| o.id)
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
