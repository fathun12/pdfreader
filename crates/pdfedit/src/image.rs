use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};

use crate::diff::{fresh_state, Edit};
use crate::error::{pdf, Error};
use crate::matrix::{mul, Matrix, IDENTITY};
use crate::model::{
    Id, ImageObject, ObjectKind, PageObject, PdfPageModel, RawImage, RectPt, SourceOp,
};
use crate::obj::{dict_at, inherited, key, number};
use crate::patch::Target;

const MAX_DEPTH: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Slot {
    Stay,
    End,
    Start,
    After(usize, Matrix),
    Before(usize, Matrix),
}

pub(crate) struct Draw {
    pub rel: Matrix,
    pub clip: Option<RectPt>,
    pub data: Option<Arc<RawImage>>,
    pub slot: Slot,
    pub rank: usize,
    pub name_from: Option<usize>,
}

pub(crate) enum ImageOp {
    Remove,
    Clear,
    Place(Matrix),
    Draw(Draw),
}

#[derive(Clone, Copy)]
struct Clip {
    matrix: Matrix,
    rect: [f32; 4],
    ops: [usize; 3],
}

struct Found {
    xobject: ObjectId,
    form: Option<ObjectId>,
    index: usize,
    matrix: Matrix,
    clip: Option<Clip>,
}

fn unsupported(message: &str) -> Error {
    Error::Unsupported(message.into())
}

fn turn([px, py]: [f32; 2], deg: f32, [x, y]: [f32; 2]) -> [f32; 2] {
    let (sin, cos) = deg.to_radians().sin_cos();
    let (dx, dy) = (x - px, y - py);
    [px + dx * cos - dy * sin, py + dx * sin + dy * cos]
}

pub(crate) fn from_matrix(m: Matrix) -> Option<(RectPt, f32, bool)> {
    let [a, b, c, d, e, f] = m;
    let (w, h) = (a.hypot(b), c.hypot(d));
    if w < 1.0 || h < 1.0 || (a * c + b * d).abs() > 1e-3 * w * h {
        return None;
    }
    let mirrored = a * d - b * c < 0.0;
    let mut deg = (-c).atan2(d).to_degrees();
    if deg.abs() < 1e-3 {
        deg = 0.0;
    }
    let (sin, cos) = deg.to_radians().sin_cos();
    let (x, y) = if mirrored {
        (e - w * cos - h * sin, f - h - w * sin + h * cos)
    } else {
        (e - h * sin, f - h + h * cos)
    };
    Some((RectPt { x, y, w, h }, deg, mirrored))
}

fn frame(r: RectPt, crop: Option<RectPt>, flip_h: bool, flip_v: bool) -> RectPt {
    let Some(c) = crop else {
        return r;
    };
    let (w, h) = (r.w / c.w, r.h / c.h);
    let left = if flip_h { 1.0 - c.x - c.w } else { c.x };
    let low = if flip_v { 1.0 - c.y - c.h } else { c.y };
    RectPt {
        x: r.x - left * w,
        y: r.y - low * h,
        w,
        h,
    }
}

pub(crate) fn to_matrix(
    r: RectPt,
    crop: Option<RectPt>,
    deg: f32,
    flip_h: bool,
    flip_v: bool,
) -> Matrix {
    let fr = frame(r, crop, flip_h, flip_v);
    let (sin, cos) = deg.to_radians().sin_cos();
    let sx = if flip_h { -1.0 } else { 1.0 };
    let sy = if flip_v { -1.0 } else { 1.0 };
    let origin = [
        fr.x + if flip_h { fr.w } else { 0.0 },
        fr.y + if flip_v { fr.h } else { 0.0 },
    ];
    let [e, f] = turn([r.x, r.y + r.h], deg, origin);
    [
        sx * fr.w * cos,
        sx * fr.w * sin,
        -sy * fr.h * sin,
        sy * fr.h * cos,
        e,
        f,
    ]
}

pub(crate) fn window(m: Matrix, crop: RectPt, deg: f32, flip_h: bool, flip_v: bool) -> RectPt {
    let (fw, fh) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
    let (w, h) = (crop.w * fw, crop.h * fh);
    let left = if flip_h {
        1.0 - crop.x - crop.w
    } else {
        crop.x
    };
    let low = if flip_v {
        1.0 - crop.y - crop.h
    } else {
        crop.y
    };
    let ox = (if flip_h { fw } else { 0.0 }) - left * fw;
    let oy = (if flip_v { fh } else { 0.0 }) - low * fh - h;
    let (sin, cos) = deg.to_radians().sin_cos();
    let px = m[4] - (ox * cos - oy * sin);
    let py = m[5] - (ox * sin + oy * cos);
    RectPt {
        x: px,
        y: py - h,
        w,
        h,
    }
}

/// Seret pegangan `grip` (pecahan kotak, y 0 = atas) sejauh `delta` di ruang halaman;
/// hasilnya kotak tampak baru dan jendela crop baru (pecahan ruang gambar).
pub fn cropped(
    bounds: RectPt,
    crop: Option<RectPt>,
    deg: f32,
    flips: (bool, bool),
    grip: (f32, f32),
    delta: [f32; 2],
) -> Option<(RectPt, RectPt)> {
    let (flip_h, flip_v) = flips;
    let m = to_matrix(bounds, crop, deg, flip_h, flip_v);
    let full = frame(bounds, crop, flip_h, flip_v);
    let [dx, dy] = turn([0.0, 0.0], -deg, delta);
    let (mut left, mut low) = (bounds.x, bounds.y);
    let (mut right, mut high) = (bounds.x + bounds.w, bounds.y + bounds.h);
    if grip.0 == 0.0 {
        left += dx;
    } else if grip.0 == 1.0 {
        right += dx;
    }
    if grip.1 == 0.0 {
        high += dy;
    } else if grip.1 == 1.0 {
        low += dy;
    }
    let (left, right) = (left.max(full.x), right.min(full.x + full.w));
    let (low, high) = (low.max(full.y), high.min(full.y + full.h));
    if right - left < 4.0 || high - low < 4.0 {
        return None;
    }
    let (dl, db) = ((left - full.x) / full.w, (low - full.y) / full.h);
    let (dw, dh) = ((right - left) / full.w, (high - low) / full.h);
    let next = RectPt {
        x: if flip_h { 1.0 - dl - dw } else { dl },
        y: if flip_v { 1.0 - db - dh } else { db },
        w: dw,
        h: dh,
    };
    Some((window(m, next, deg, flip_h, flip_v), next))
}

pub(crate) fn invert([a, b, c, d, e, f]: Matrix) -> Option<Matrix> {
    let det = a * d - b * c;
    if det.abs() < 1e-9 {
        return None;
    }
    Some([
        d / det,
        -b / det,
        -c / det,
        a / det,
        (c * f - d * e) / det,
        (b * e - a * f) / det,
    ])
}

pub(crate) fn matrix_op(m: Matrix) -> Operation {
    let operands = m.iter().map(|v| Object::Real(f64::from(*v))).collect();
    Operation::new("cm", operands)
}

fn find(doc: &Document, page: ObjectId) -> Result<Vec<Found>, Error> {
    let resources = inherited(doc, page, b"Resources").and_then(|o| o.as_dict().ok());
    let mut out = Vec::new();
    let bytes = doc.get_page_content(page);
    scan(doc, &bytes, resources, IDENTITY, None, 0, &mut out)?;
    Ok(out)
}

fn scan(
    doc: &Document,
    bytes: &[u8],
    resources: Option<&Dictionary>,
    start: Matrix,
    form: Option<ObjectId>,
    depth: u8,
    out: &mut Vec<Found>,
) -> Result<(), Error> {
    let content = Content::decode(bytes).map_err(pdf)?;
    let (mut ctm, mut clip) = (start, None::<Clip>);
    let mut saved: Vec<(Matrix, Option<Clip>)> = Vec::new();
    let mut rect: Option<(usize, [f32; 4])> = None;
    let mut armed: Option<(usize, usize, [f32; 4])> = None;
    for (index, op) in content.operations.iter().enumerate() {
        let n: Vec<f32> = op.operands.iter().filter_map(number).collect();
        match op.operator.as_str() {
            "q" => saved.push((ctm, clip)),
            "Q" => (ctm, clip) = saved.pop().unwrap_or((ctm, clip)),
            "cm" => {
                if let Ok(m) = Matrix::try_from(n.as_slice()) {
                    ctm = mul(m, ctm);
                }
            }
            "re" => rect = <[f32; 4]>::try_from(n.as_slice()).ok().map(|r| (index, r)),
            "W" | "W*" => {
                armed = rect
                    .filter(|(at, _)| index > 0 && *at == index - 1)
                    .map(|(at, r)| (at, index, r));
            }
            "n" => {
                let ready = armed.filter(|(_, mid, _)| index > 0 && *mid == index - 1);
                if let Some((first, mid, r)) = ready {
                    clip = Some(Clip {
                        matrix: ctm,
                        rect: r,
                        ops: [first, mid, index],
                    });
                }
            }
            "Do" => xobject(doc, op, resources, (ctm, clip), (form, index, depth), out)?,
            _ => {}
        }
    }
    Ok(())
}

fn usable(c: &Clip, ctm: Matrix) -> bool {
    let [x, y, w, h] = c.rect;
    c.matrix == ctm
        && w > 0.0
        && h > 0.0
        && x >= -1e-3
        && y >= -1e-3
        && x + w <= 1.001
        && y + h <= 1.001
}

fn xobject(
    doc: &Document,
    op: &Operation,
    resources: Option<&Dictionary>,
    state: (Matrix, Option<Clip>),
    at: (Option<ObjectId>, usize, u8),
    out: &mut Vec<Found>,
) -> Result<(), Error> {
    let (ctm, clip) = state;
    let (form, index, depth) = at;
    let name = op.operands.first().and_then(|o| o.as_name().ok());
    let table = resources.and_then(|r| dict_at(doc, r, b"XObject"));
    let id = name
        .zip(table)
        .and_then(|(name, x)| x.get(name).and_then(Object::as_reference).ok());
    let Some(id) = id else {
        return Ok(());
    };
    let Ok(stream) = doc.get_object(id).and_then(Object::as_stream) else {
        return Ok(());
    };
    let kind = key(doc, &stream.dict, b"Subtype").and_then(|o| o.as_name().ok());
    if kind == Some(b"Image".as_slice()) {
        out.push(Found {
            xobject: id,
            form,
            index,
            matrix: ctm,
            clip: clip.filter(|c| usable(c, ctm)),
        });
    } else if kind == Some(b"Form".as_slice()) && depth < MAX_DEPTH {
        let local: Option<Vec<f32>> = key(doc, &stream.dict, b"Matrix")
            .and_then(|o| o.as_array().ok())
            .map(|a| a.iter().filter_map(number).collect());
        let inner = local
            .and_then(|m| Matrix::try_from(m.as_slice()).ok())
            .map_or(ctm, |m| mul(m, ctm));
        let own = dict_at(doc, &stream.dict, b"Resources").or(resources);
        let bytes = stream.get_plain_content().map_err(pdf)?;
        scan(doc, &bytes, own, inner, Some(id), depth + 1, out)?;
    }
    Ok(())
}

pub(crate) fn append(
    doc: &Document,
    page: ObjectId,
    objects: &mut Vec<PageObject>,
) -> Result<(), Error> {
    let mut next = objects.iter().map(|o| o.id.0).max().unwrap_or(0);
    for found in find(doc, page)? {
        let Some((frame, rotation_deg, flip_h)) = from_matrix(found.matrix) else {
            continue;
        };
        let crop = found.clip.map(|c| RectPt {
            x: c.rect[0],
            y: c.rect[1],
            w: c.rect[2],
            h: c.rect[3],
        });
        let bounds = crop.map_or(frame, |c| {
            window(found.matrix, c, rotation_deg, flip_h, false)
        });
        let source_at = |index: usize| SourceOp {
            form: found.form,
            index,
            state: fresh_state(),
            key: None,
        };
        let mut source = vec![source_at(found.index)];
        if let Some(c) = found.clip {
            source.extend(c.ops.iter().map(|&i| source_at(i)));
        }
        next += 1;
        objects.push(PageObject {
            id: Id(next),
            bounds,
            rotation_deg,
            matrix: found.matrix,
            source,
            kind: ObjectKind::Image(ImageObject {
                key: found.xobject.0,
                flip_h,
                flip_v: false,
                crop,
                opacity: 1.0,
                fresh: None,
            }),
        });
    }
    Ok(())
}

fn anchor(model: &PdfPageModel, id: Id) -> Result<(usize, usize, Matrix), Error> {
    let o = model
        .objects
        .iter()
        .find(|o| o.id == id)
        .ok_or(Error::Missing)?;
    if o.source.iter().any(|s| s.form.is_some()) {
        return Err(unsupported(
            "urutan gambar di dalam form belum bisa ditulis",
        ));
    }
    let lo = o.source.iter().map(|s| s.index).min();
    let hi = o.source.iter().map(|s| s.index).max();
    lo.zip(hi)
        .map(|(lo, hi)| (lo, hi, o.matrix))
        .ok_or(Error::Missing)
}

/// Tempat tiap gambar yang urutannya berubah, dan urutannya di halaman hasil edit.
pub(crate) fn slots(
    old: &PdfPageModel,
    new: &PdfPageModel,
) -> Result<HashMap<u32, (Slot, usize)>, Error> {
    let pictures = |m: &PdfPageModel| -> Vec<Id> {
        let images = m.objects.iter();
        let images = images.filter(|o| matches!(o.kind, ObjectKind::Image(_)));
        images.map(|o| o.id).collect()
    };
    let (before, after) = (pictures(old), pictures(new));
    let mut top: Option<usize> = None;
    let mut stable: HashSet<u32> = HashSet::new();
    for id in &after {
        if let Some(at) = before.iter().position(|b| b == id) {
            if top.is_none_or(|t| at > t) {
                top = Some(at);
                stable.insert(id.0);
            }
        }
    }
    let mut out = HashMap::new();
    for (rank, id) in after.iter().enumerate() {
        if stable.contains(&id.0) {
            continue;
        }
        let prev = after[..rank].iter().rev().find(|x| stable.contains(&x.0));
        let next = after[rank + 1..].iter().find(|x| stable.contains(&x.0));
        let slot = if rank + 1 == after.len() {
            Slot::End
        } else if rank == 0 {
            Slot::Start
        } else if let Some(p) = prev {
            let (_, hi, m) = anchor(old, *p)?;
            Slot::After(hi, m)
        } else if let Some(n) = next {
            let (lo, _, m) = anchor(old, *n)?;
            Slot::Before(lo, m)
        } else {
            Slot::End
        };
        let own = old.objects.iter().find(|o| o.id == *id);
        if own.is_some_and(|o| o.source.iter().any(|s| s.form.is_some())) {
            return Err(unsupported(
                "urutan gambar di dalam form belum bisa ditulis",
            ));
        }
        out.insert(id.0, (slot, rank));
    }
    Ok(out)
}

fn context(slot: Slot, own: Matrix) -> Matrix {
    match slot {
        Slot::Stay => own,
        Slot::End | Slot::Start => IDENTITY,
        Slot::After(_, m) | Slot::Before(_, m) => m,
    }
}

pub(crate) fn edit(
    page: ObjectId,
    old: &PageObject,
    image: &ImageObject,
    new: Option<&PageObject>,
    plan: (Slot, usize),
) -> Result<Edit, Error> {
    let source = old
        .source
        .first()
        .ok_or_else(|| unsupported("gambar tanpa sumber di file"))?;
    let target = match source.form {
        Some(id) => Target::Form(id),
        None => Target::Page(page),
    };
    let op = match new {
        None => ImageOp::Remove,
        Some(new) => {
            let ObjectKind::Image(now) = &new.kind else {
                return Err(unsupported("jenis objek berubah"));
            };
            if (now.key, now.opacity) != (image.key, image.opacity) {
                return Err(unsupported("opasitas gambar belum bisa diubah"));
            }
            let (slot, rank) = plan;
            let m = to_matrix(
                new.bounds,
                now.crop,
                new.rotation_deg,
                now.flip_h,
                now.flip_v,
            );
            let swap = now.fresh != image.fresh;
            let back = invert(context(slot, old.matrix))
                .ok_or_else(|| unsupported("matriks gambar tidak bisa dibalik"))?;
            if slot == Slot::Stay && !swap && now.crop == image.crop {
                ImageOp::Place(mul(m, back))
            } else {
                ImageOp::Draw(Draw {
                    rel: mul(m, back),
                    clip: now.crop,
                    data: now.fresh.clone().filter(|_| swap),
                    slot,
                    rank,
                    name_from: Some(source.index),
                })
            }
        }
    };
    Ok(Edit {
        id: old.id,
        target,
        sources: old.source.clone(),
        new: None,
        tweak: None,
        image: Some(op),
    })
}

pub(crate) fn added(
    page: ObjectId,
    new: &PageObject,
    image: &ImageObject,
    plan: (Slot, usize),
) -> Result<Edit, Error> {
    let data = image
        .fresh
        .clone()
        .ok_or_else(|| unsupported("gambar baru tanpa data"))?;
    let (slot, rank) = plan;
    let slot = if slot == Slot::Stay { Slot::End } else { slot };
    let m = to_matrix(
        new.bounds,
        image.crop,
        new.rotation_deg,
        image.flip_h,
        image.flip_v,
    );
    let back = invert(context(slot, IDENTITY))
        .ok_or_else(|| unsupported("matriks gambar tidak bisa dibalik"))?;
    Ok(Edit {
        id: new.id,
        target: Target::Page(page),
        sources: Vec::new(),
        new: None,
        tweak: None,
        image: Some(ImageOp::Draw(Draw {
            rel: mul(m, back),
            clip: image.crop,
            data: Some(data),
            slot,
            rank,
            name_from: None,
        })),
    })
}

pub(crate) fn embed(doc: &mut Document, data: &RawImage) -> Result<ObjectId, Error> {
    let pixels = (data.width as usize) * (data.height as usize);
    let bad_mask = data.alpha.as_ref().is_some_and(|a| a.len() != pixels);
    if data.rgb.len() != pixels * 3 || bad_mask {
        return Err(unsupported("data gambar tidak sesuai ukurannya"));
    }
    let image = |space: &str, bytes: &[u8]| -> Result<Stream, Error> {
        let dict = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => i64::from(data.width),
            "Height" => i64::from(data.height),
            "ColorSpace" => space,
            "BitsPerComponent" => 8,
        };
        let mut stream = Stream::new(dict, bytes.to_vec());
        stream.compress().map_err(pdf)?;
        Ok(stream)
    };
    let mask = match &data.alpha {
        Some(alpha) => Some(doc.add_object(image("DeviceGray", alpha)?)),
        None => None,
    };
    let mut stream = image("DeviceRGB", &data.rgb)?;
    if let Some(mask) = mask {
        stream.dict.set("SMask", mask);
    }
    Ok(doc.add_object(stream))
}
