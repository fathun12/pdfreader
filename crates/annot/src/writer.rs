use std::fs;
use std::io::Write;
use std::path::Path;

use flate2::write::ZlibEncoder;
use flate2::Compression;
use lopdf::{Dictionary, Document, IncrementalDocument, Object, ObjectId, Stream};

use crate::appearance::{self, Appearance};
use crate::error::Error;
use crate::model::{Annotation, Art, Kind};
use crate::page::{self, Frame};
use crate::plan::{Plan, Saved};

const POPUP_WIDTH: f32 = 200.0;
const POPUP_HEIGHT: f32 = 100.0;

/// Menulis `plan` sebagai incremental update: isi `src` dibiarkan, objek baru ditambahkan.
/// Hasil ditulis ke `dest` lewat berkas sementara lalu di-rename.
pub fn save(src: &Path, dest: &Path, plan: &Plan) -> Result<Vec<Saved>, Error> {
    if plan.is_empty() {
        if src != dest {
            fs::copy(src, dest)?;
        }
        return Ok(Vec::new());
    }
    let mut inc = IncrementalDocument::load(src)?;
    if inc.get_prev_documents().is_encrypted() {
        return Err(Error::Encrypted);
    }
    let pages = inc.get_prev_documents().get_pages();
    let mut saved = Vec::new();
    for page in plan.pages() {
        let Some(&page_id) = u32::try_from(page + 1).ok().and_then(|n| pages.get(&n)) else {
            continue;
        };
        let (frame, mut entries) = {
            let prev = inc.get_prev_documents();
            let mut entries = page::entries(prev, page_id);
            entries.retain(|e| !dropped(prev, plan, e));
            (Frame::of(prev, page_id), entries)
        };
        for a in plan.writes.iter().filter(|a| a.page == page) {
            let Some(ap) = appearance::build(a, &frame) else {
                continue;
            };
            let (origin, popup) = add_annotation(&mut inc.new_document, page_id, a, &frame, ap)?;
            entries.push(Object::Reference(origin));
            if let Some(popup) = popup {
                entries.push(Object::Reference(popup));
            }
            saved.push(Saved {
                id: a.id,
                page,
                origin,
            });
        }
        inc.opt_clone_object_to_new_document(page_id)?;
        inc.new_document
            .get_object_mut(page_id)?
            .as_dict_mut()?
            .set("Annots", entries);
    }
    write_atomic(&mut inc, dest)?;
    Ok(saved)
}

fn write_atomic(inc: &mut IncrementalDocument, dest: &Path) -> Result<(), Error> {
    let tmp = dest.with_extension("pdf.tmp");
    if let Err(e) = inc.save(&tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    fs::rename(&tmp, dest).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    Ok(())
}

fn add_annotation(
    doc: &mut Document,
    page: ObjectId,
    a: &Annotation,
    frame: &Frame,
    ap: Appearance,
) -> Result<(ObjectId, Option<ObjectId>), Error> {
    let corner = (ap.rect[2], ap.rect[3]);
    let mut form = Dictionary::new();
    form.set("Type", "XObject");
    form.set("Subtype", "Form");
    form.set("BBox", numbers(&ap.rect));
    let alpha = f32::from(a.style.opacity) / 100.0;
    let mut res = resources(ap.multiply || a.style.marker, alpha);
    mask_image(doc, a, &mut res)?;
    form.set("Resources", res);
    let content = format!("/GS gs\n{}", ap.content);
    let stream = doc.try_add_object(Stream::new(form, content.into_bytes()))?;
    let mut appearance = Dictionary::new();
    appearance.set("N", stream);

    let flags = if matches!(a.kind, Kind::Note { .. }) {
        28
    } else {
        4
    };
    let mut d = Dictionary::new();
    d.set("Type", "Annot");
    d.set("Subtype", subtype(&a.kind));
    d.set("Rect", numbers(&ap.rect));
    d.set("F", flags);
    d.set("C", numbers(&a.color.map(|c| f32::from(c) / 255.0)));
    d.set("P", page);
    d.set("AP", appearance);
    d.set("M", Object::string_literal(pdf_date(a.modified)));
    d.set("CreationDate", Object::string_literal(pdf_date(a.created)));
    if !a.author.is_empty() {
        d.set("T", lopdf::text_string(&a.author));
    }
    if let Some(note) = &a.note {
        d.set("Contents", lopdf::text_string(note));
    }
    d.set("CA", alpha);
    if a.style.marker {
        d.set("IT", "InkHighlight");
    }
    kind_entries(&mut d, a, frame);
    let id = doc.try_add_object(d)?;
    if a.note.is_none() {
        return Ok((id, None));
    }
    let popup = add_popup(doc, id, corner)?;
    doc.get_object_mut(id)?.as_dict_mut()?.set("Popup", popup);
    Ok((id, Some(popup)))
}

/// Acrobat dan sejenisnya membuka komentar lewat anotasi Popup yang menunjuk induknya.
fn add_popup(doc: &mut Document, parent: ObjectId, (x, y): (f32, f32)) -> Result<ObjectId, Error> {
    let mut d = Dictionary::new();
    d.set("Type", "Annot");
    d.set("Subtype", "Popup");
    d.set("Rect", numbers(&[x, y - POPUP_HEIGHT, x + POPUP_WIDTH, y]));
    d.set("Parent", parent);
    d.set("Open", false);
    d.set("F", 28);
    Ok(doc.try_add_object(d)?)
}

/// Anotasi lama yang dilepas, termasuk Popup miliknya.
fn dropped(doc: &Document, plan: &Plan, entry: &Object) -> bool {
    let Object::Reference(id) = entry else {
        return false;
    };
    if plan.drops_origin(*id) {
        return true;
    }
    let Ok(d) = doc.get_dictionary(*id) else {
        return false;
    };
    let popup = d
        .get(b"Subtype")
        .and_then(Object::as_name)
        .is_ok_and(|n| n == b"Popup");
    popup
        && d.get(b"Parent")
            .and_then(Object::as_reference)
            .is_ok_and(|parent| plan.drops_origin(parent))
}

fn kind_entries(d: &mut Dictionary, a: &Annotation, frame: &Frame) {
    match &a.kind {
        Kind::Highlight { quads } | Kind::Underline { quads } => {
            let points: Vec<f32> = quads
                .iter()
                .flat_map(|q| {
                    let [l, b, r, t] = frame.rect_to_user(q);
                    [l, t, r, t, l, b, r, b]
                })
                .collect();
            d.set("QuadPoints", numbers(&points));
        }
        Kind::Note { .. } => {
            d.set("Name", "Comment");
            d.set("Open", false);
        }
        Kind::Sign { strokes } => {
            let list: Vec<Object> = strokes
                .iter()
                .map(|s| {
                    let flat: Vec<f32> = s
                        .iter()
                        .flat_map(|&[x, y, _]| frame.to_user([x, y]))
                        .collect();
                    Object::Array(numbers(&flat))
                })
                .collect();
            d.set("InkList", list);
            // Kunci pribadi: tebal tiap titik, supaya tanda tangan bisa dibaca ulang utuh.
            let widths: Vec<Object> = strokes
                .iter()
                .map(|s| {
                    let w: Vec<f32> = s.iter().map(|p| p[2]).collect();
                    Object::Array(numbers(&w))
                })
                .collect();
            d.set("PRW", widths);
            let peak = strokes.iter().flatten().map(|p| p[2]).fold(0.0, f32::max);
            let mut border = Dictionary::new();
            border.set("W", peak);
            d.set("BS", border);
        }
        Kind::Art { art, size, at } => {
            let corners: Vec<f32> = a.kind.bounds().first().map_or_else(Vec::new, |q| {
                let [l, b, r, t] = frame.rect_to_user(q);
                vec![l, b, r, b, r, t, l, t, l, b]
            });
            d.set("InkList", vec![Object::Array(numbers(&corners))]);
            // Kunci pribadi: isi dan letak asli, supaya bisa dibaca ulang utuh.
            if let Ok(json) = serde_json::to_vec(&(art, size, at)) {
                d.set(
                    "PRA",
                    Object::String(json, lopdf::StringFormat::Hexadecimal),
                );
            }
            let mut border = Dictionary::new();
            border.set("W", 1);
            d.set("BS", border);
        }
        Kind::Ink { strokes, width } => {
            let list: Vec<Object> = strokes
                .iter()
                .map(|s| {
                    let flat: Vec<f32> = s.iter().flat_map(|&p| frame.to_user(p)).collect();
                    Object::Array(numbers(&flat))
                })
                .collect();
            d.set("InkList", list);
            let mut border = Dictionary::new();
            border.set("W", *width);
            d.set("BS", border);
        }
    }
}

/// Tanda tangan dari file gambar: satu warna dengan SMask abu-abu sebagai bentuknya.
fn mask_image(doc: &mut Document, a: &Annotation, res: &mut Dictionary) -> Result<(), Error> {
    let Kind::Art {
        art: Art::Mask { w, h, z },
        ..
    } = &a.kind
    else {
        return Ok(());
    };
    let mut soft = Dictionary::new();
    soft.set("Type", "XObject");
    soft.set("Subtype", "Image");
    soft.set("Width", i64::from(*w));
    soft.set("Height", i64::from(*h));
    soft.set("ColorSpace", "DeviceGray");
    soft.set("BitsPerComponent", 8);
    soft.set("Filter", "FlateDecode");
    let soft_id = doc.try_add_object(Stream::new(soft, z.clone()))?;

    let pixels = (*w as usize) * (*h as usize);
    let raw: Vec<u8> = a.color.iter().copied().cycle().take(pixels * 3).collect();
    let mut packer = ZlibEncoder::new(Vec::new(), Compression::fast());
    packer.write_all(&raw)?;
    let mut image = Dictionary::new();
    image.set("Type", "XObject");
    image.set("Subtype", "Image");
    image.set("Width", i64::from(*w));
    image.set("Height", i64::from(*h));
    image.set("ColorSpace", "DeviceRGB");
    image.set("BitsPerComponent", 8);
    image.set("Filter", "FlateDecode");
    image.set("SMask", soft_id);
    let image_id = doc.try_add_object(Stream::new(image, packer.finish()?))?;
    let mut xobjects = Dictionary::new();
    xobjects.set("Im0", image_id);
    res.set("XObject", xobjects);
    Ok(())
}

fn subtype(kind: &Kind) -> &'static str {
    match kind {
        Kind::Highlight { .. } => "Highlight",
        Kind::Underline { .. } => "Underline",
        Kind::Note { .. } => "Text",
        Kind::Ink { .. } | Kind::Sign { .. } | Kind::Art { .. } => "Ink",
    }
}

fn resources(multiply: bool, alpha: f32) -> Dictionary {
    let mut state = Dictionary::new();
    state.set("Type", "ExtGState");
    state.set("BM", if multiply { "Multiply" } else { "Normal" });
    state.set("ca", alpha);
    state.set("CA", alpha);
    let mut states = Dictionary::new();
    states.set("GS", state);
    let mut resources = Dictionary::new();
    resources.set("ExtGState", states);
    resources
}

fn numbers(values: &[f32]) -> Vec<Object> {
    values.iter().map(|&v| Object::from(v)).collect()
}

fn pdf_date(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "D:{year:04}{month:02}{day:02}{:02}{:02}{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}
