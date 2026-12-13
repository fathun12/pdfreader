use std::sync::Arc;

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};

use crate::diff::{fresh_state, Edit};
use crate::error::{pdf, Error};
use crate::matrix::{mul, Matrix, IDENTITY};
use crate::model::{Id, ImageObject, ObjectKind, PageObject, RawImage, RectPt, SourceOp};
use crate::obj::{dict_at, inherited, key, number};
use crate::patch::Target;

const MAX_DEPTH: u8 = 8;

pub(crate) enum ImageOp {
    Remove,
    Place(Matrix),
    Add(Matrix, Arc<RawImage>),
}

struct Found {
    xobject: ObjectId,
    form: Option<ObjectId>,
    index: usize,
    matrix: Matrix,
}

fn unsupported(message: &str) -> Error {
    Error::Unsupported(message.into())
}

fn turn([px, py]: [f32; 2], deg: f32, [x, y]: [f32; 2]) -> [f32; 2] {
    let (sin, cos) = deg.to_radians().sin_cos();
    let (dx, dy) = (x - px, y - py);
    [px + dx * cos - dy * sin, py + dx * sin + dy * cos]
}

/// Kotak tak terputar, sudut (berlawanan jarum jam, sekitar kiri-atas), dan cermin horizontal.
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

pub(crate) fn to_matrix(r: RectPt, deg: f32, flip_h: bool, flip_v: bool) -> Matrix {
    let (sin, cos) = deg.to_radians().sin_cos();
    let sx = if flip_h { -1.0 } else { 1.0 };
    let sy = if flip_v { -1.0 } else { 1.0 };
    let origin = [
        r.x + if flip_h { r.w } else { 0.0 },
        r.y + if flip_v { r.h } else { 0.0 },
    ];
    let [e, f] = turn([r.x, r.y + r.h], deg, origin);
    [
        sx * r.w * cos,
        sx * r.w * sin,
        -sy * r.h * sin,
        sy * r.h * cos,
        e,
        f,
    ]
}

fn invert([a, b, c, d, e, f]: Matrix) -> Option<Matrix> {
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
    let (mut ctm, mut saved) = (start, Vec::new());
    for (index, op) in content.operations.iter().enumerate() {
        match op.operator.as_str() {
            "q" => saved.push(ctm),
            "Q" => ctm = saved.pop().unwrap_or(ctm),
            "cm" => {
                let n: Vec<f32> = op.operands.iter().filter_map(number).collect();
                if let Ok(m) = Matrix::try_from(n.as_slice()) {
                    ctm = mul(m, ctm);
                }
            }
            "Do" => xobject(doc, op, resources, ctm, (form, index, depth), out)?,
            _ => {}
        }
    }
    Ok(())
}

fn xobject(
    doc: &Document,
    op: &Operation,
    resources: Option<&Dictionary>,
    ctm: Matrix,
    at: (Option<ObjectId>, usize, u8),
    out: &mut Vec<Found>,
) -> Result<(), Error> {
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

/// Gambar halaman menjadi objek, sesudah kotak teks.
pub(crate) fn append(
    doc: &Document,
    page: ObjectId,
    objects: &mut Vec<PageObject>,
) -> Result<(), Error> {
    let mut next = objects.iter().map(|o| o.id.0).max().unwrap_or(0);
    for found in find(doc, page)? {
        let Some((bounds, rotation_deg, flip_h)) = from_matrix(found.matrix) else {
            continue;
        };
        next += 1;
        objects.push(PageObject {
            id: Id(next),
            bounds,
            rotation_deg,
            matrix: found.matrix,
            source: vec![SourceOp {
                form: found.form,
                index: found.index,
                state: fresh_state(),
                key: None,
            }],
            kind: ObjectKind::Image(ImageObject {
                key: found.xobject.0,
                flip_h,
                flip_v: false,
                crop: None,
                opacity: 1.0,
                fresh: None,
            }),
        });
    }
    Ok(())
}

pub(crate) fn edit(
    page: ObjectId,
    old: &PageObject,
    image: &ImageObject,
    new: Option<&PageObject>,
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
            let same = (now.key, now.crop, now.opacity) == (image.key, image.crop, image.opacity);
            if !same || now.fresh != image.fresh {
                return Err(unsupported("crop dan opasitas gambar: bagian 48b"));
            }
            let m = to_matrix(new.bounds, new.rotation_deg, now.flip_h, now.flip_v);
            let back = invert(old.matrix)
                .ok_or_else(|| unsupported("matriks gambar tidak bisa dibalik"))?;
            ImageOp::Place(mul(m, back))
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

pub(crate) fn added(page: ObjectId, new: &PageObject, image: &ImageObject) -> Result<Edit, Error> {
    let data = image
        .fresh
        .clone()
        .ok_or_else(|| unsupported("gambar baru tanpa data"))?;
    let m = to_matrix(new.bounds, new.rotation_deg, image.flip_h, image.flip_v);
    Ok(Edit {
        id: new.id,
        target: Target::Page(page),
        sources: Vec::new(),
        new: None,
        tweak: None,
        image: Some(ImageOp::Add(m, data)),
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
