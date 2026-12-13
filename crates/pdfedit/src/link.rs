use std::collections::BTreeMap;

use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, StringFormat};

use crate::error::{pdf, Error};
use crate::matrix::IDENTITY;
use crate::model::{Id, Link, LinkTarget, ObjectKind, PageObject, PdfPageModel, RectPt};
use crate::obj::{dict_at, key, number, resolve};

const MAX_LINKS: usize = 2000;

type Pages = BTreeMap<u32, ObjectId>;

fn real(value: f32) -> Object {
    Object::Real(f64::from(value))
}

fn annots(doc: &Document, page: ObjectId) -> Vec<Object> {
    let Ok(dict) = doc.get_dictionary(page) else {
        return Vec::new();
    };
    key(doc, dict, b"Annots")
        .and_then(|o| o.as_array().ok())
        .cloned()
        .unwrap_or_default()
}

fn rect_of(doc: &Document, dict: &Dictionary) -> Option<RectPt> {
    let array = key(doc, dict, b"Rect")?.as_array().ok()?;
    let values: Vec<f32> = array
        .iter()
        .filter_map(|o| resolve(doc, o).and_then(number))
        .collect();
    let [a, b, c, d] = <[f32; 4]>::try_from(values).ok()?;
    let (w, h) = ((c - a).abs(), (d - b).abs());
    (w >= 0.5 && h >= 0.5).then_some(RectPt {
        x: a.min(c),
        y: b.min(d),
        w,
        h,
    })
}

fn framed(doc: &Document, dict: &Dictionary) -> bool {
    if let Some(style) = dict_at(doc, dict, b"BS") {
        return key(doc, style, b"W").and_then(number).unwrap_or(1.0) > 0.0;
    }
    match key(doc, dict, b"Border").and_then(|o| o.as_array().ok()) {
        Some(array) => {
            let width = array.get(2).and_then(|o| resolve(doc, o));
            width.and_then(number).unwrap_or(1.0) > 0.0
        }
        None => true,
    }
}

fn destination(doc: &Document, pages: &Pages, dest: &Object) -> Option<LinkTarget> {
    let array = resolve(doc, dest)?.as_array().ok()?;
    let id = array.first()?.as_reference().ok()?;
    let (n, _) = pages.iter().find(|(_, p)| **p == id)?;
    let index = (*n as usize).checked_sub(1)?;
    Some(LinkTarget::Page(index))
}

fn read_target(doc: &Document, pages: &Pages, dict: &Dictionary) -> Option<LinkTarget> {
    let Some(action) = dict_at(doc, dict, b"A") else {
        return destination(doc, pages, dict.get(b"Dest").ok()?);
    };
    let kind = key(doc, action, b"S").and_then(|o| o.as_name().ok());
    if kind == Some(b"URI".as_slice()) {
        let bytes = key(doc, action, b"URI")?.as_str().ok()?;
        return Some(LinkTarget::Uri(String::from_utf8_lossy(bytes).into_owned()));
    }
    if kind == Some(b"GoTo".as_slice()) {
        return destination(doc, pages, action.get(b"D").ok()?);
    }
    None
}

pub(crate) fn append(doc: &Document, page: ObjectId, objects: &mut Vec<PageObject>) {
    let pages = doc.get_pages();
    let mut next = objects.iter().map(|o| o.id.0).max().unwrap_or(0);
    let mut found = 0;
    for item in annots(doc, page) {
        if found >= MAX_LINKS {
            break;
        }
        let Ok(origin) = item.as_reference() else {
            continue;
        };
        let Some(dict) = resolve(doc, &item).and_then(|o| o.as_dict().ok()) else {
            continue;
        };
        let kind = key(doc, dict, b"Subtype").and_then(|o| o.as_name().ok());
        if kind != Some(b"Link".as_slice()) {
            continue;
        }
        let (Some(bounds), Some(target)) = (rect_of(doc, dict), read_target(doc, &pages, dict))
        else {
            continue;
        };
        found += 1;
        next += 1;
        objects.push(PageObject {
            id: Id(next),
            bounds,
            rotation_deg: 0.0,
            matrix: IDENTITY,
            source: Vec::new(),
            kind: ObjectKind::Link(Link {
                target,
                visible_border: framed(doc, dict),
                origin: Some(origin),
            }),
        });
    }
}

fn fill(doc: &Document, dict: &mut Dictionary, rect: RectPt, link: &Link) -> Result<(), Error> {
    let corners = [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h];
    dict.set(
        "Rect",
        Object::Array(corners.iter().map(|v| real(*v)).collect()),
    );
    let width = i64::from(link.visible_border);
    let border = vec![
        Object::Integer(0),
        Object::Integer(0),
        Object::Integer(width),
    ];
    dict.set("Border", Object::Array(border));
    dict.remove(b"BS");
    if link.visible_border && dict.get(b"C").is_err() {
        let blue = vec![real(0.0), real(0.4), real(0.9)];
        dict.set("C", Object::Array(blue));
    }
    match &link.target {
        LinkTarget::Uri(text) => {
            let text = text.trim();
            if text.is_empty() {
                return Err(Error::Locked(
                    "link belum punya tujuan: isi alamat web atau pilih halaman".into(),
                ));
            }
            if !text.is_ascii() {
                return Err(Error::Locked(
                    "alamat web hanya boleh berisi karakter ASCII; tulis karakter lain sebagai %XX"
                        .into(),
                ));
            }
            let uri = Object::String(text.as_bytes().to_vec(), StringFormat::Literal);
            let action = dictionary! { "Type" => "Action", "S" => "URI", "URI" => uri };
            dict.set("A", action);
            dict.remove(b"Dest");
        }
        LinkTarget::Page(index) => {
            let number = u32::try_from(*index + 1).map_err(|_| Error::NoPage(*index))?;
            let id = *doc.get_pages().get(&number).ok_or(Error::NoPage(*index))?;
            let fit = Object::Name(b"Fit".to_vec());
            dict.set("Dest", Object::Array(vec![Object::Reference(id), fit]));
            dict.remove(b"A");
        }
    }
    Ok(())
}

fn update(doc: &mut Document, id: ObjectId, rect: RectPt, link: &Link) -> Result<(), Error> {
    let mut dict = doc.get_dictionary(id).map_err(pdf)?.clone();
    fill(doc, &mut dict, rect, link)?;
    doc.objects.insert(id, Object::Dictionary(dict));
    Ok(())
}

fn create(doc: &mut Document, rect: RectPt, link: &Link) -> Result<ObjectId, Error> {
    let mut dict = dictionary! { "Type" => "Annot", "Subtype" => "Link", "F" => 4 };
    fill(doc, &mut dict, rect, link)?;
    Ok(doc.add_object(dict))
}

fn set_annots(
    doc: &mut Document,
    page: ObjectId,
    removed: &[ObjectId],
    added: Vec<ObjectId>,
) -> Result<(), Error> {
    if removed.is_empty() && added.is_empty() {
        return Ok(());
    }
    let mut list: Vec<Object> = annots(doc, page)
        .into_iter()
        .filter(|o| !o.as_reference().is_ok_and(|r| removed.contains(&r)))
        .collect();
    list.extend(added.into_iter().map(Object::Reference));
    match doc.get_object_mut(page).map_err(pdf)? {
        Object::Dictionary(d) => {
            d.set("Annots", Object::Array(list));
        }
        _ => return Err(Error::Unsupported("objek bukan halaman".into())),
    }
    Ok(())
}

pub(crate) fn write(
    doc: &mut Document,
    page: ObjectId,
    original: &PdfPageModel,
    edited: &PdfPageModel,
) -> Result<(), Error> {
    let mut removed = Vec::new();
    for old in &original.objects {
        let ObjectKind::Link(was) = &old.kind else {
            continue;
        };
        let Some(id) = was.origin else {
            continue;
        };
        match edited.objects.iter().find(|o| o.id == old.id) {
            None => removed.push(id),
            Some(new) if new != old => {
                if let ObjectKind::Link(now) = &new.kind {
                    update(doc, id, new.bounds, now)?;
                }
            }
            Some(_) => {}
        }
    }
    let mut added = Vec::new();
    for new in &edited.objects {
        let ObjectKind::Link(now) = &new.kind else {
            continue;
        };
        if original.position(new.id).is_none() {
            added.push(create(doc, new.bounds, now)?);
        }
    }
    set_annots(doc, page, &removed, added)
}
