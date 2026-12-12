use std::path::Path;

use lopdf::{Dictionary, Document, LoadOptions, Object};

use crate::error::Error;
use crate::model::{Art, Kind, ObjRef, Placement, Quad, Rgb, Style};
use crate::page::{self, Frame};

const DEFAULT_COLOR: Rgb = [255, 229, 138];
// Bit F: Hidden (2) dan NoView (32).
const INVISIBLE: i64 = 0b10_0010;

/// Anotasi yang dibaca dari file, di ruang tampil.
pub struct Found {
    pub style: Style,
    pub page: usize,
    pub kind: Kind,
    pub color: Rgb,
    pub author: String,
    pub note: Option<String>,
    pub origin: Option<ObjRef>,
}

/// Membaca Highlight, Underline, Text (bukan balasan) dan Ink.
/// Isi stream dibuang saat memuat supaya RAM tidak penuh oleh gambar.
pub fn load(path: &Path) -> Result<Vec<Found>, Error> {
    let mut doc = Document::load_with_options(path, LoadOptions::with_filter(strip))?;
    if doc.get_pages().is_empty() {
        doc = Document::load(path)?;
    }
    if doc.is_encrypted() {
        return Err(Error::Encrypted);
    }
    let mut found = Vec::new();
    for (number, page_id) in doc.get_pages() {
        let frame = Frame::of(&doc, page_id);
        let page = (number as usize).saturating_sub(1);
        for entry in page::entries(&doc, page_id) {
            let Object::Reference(origin) = entry else {
                continue;
            };
            let Ok(dict) = doc.get_dictionary(origin) else {
                continue;
            };
            if let Some(item) = read(&doc, &frame, page, origin, dict) {
                found.push(item);
            }
        }
    }
    Ok(found)
}

fn strip(id: ObjRef, object: &mut Object) -> Option<(ObjRef, Object)> {
    if let Object::Stream(stream) = object {
        let kind = stream
            .dict
            .get(b"Type")
            .and_then(Object::as_name)
            .unwrap_or_default();
        if kind != b"ObjStm" && kind != b"XRef" {
            stream.content = Vec::new();
        }
    }
    Some((id, object.clone()))
}

fn read(
    doc: &Document,
    frame: &Frame,
    page: usize,
    origin: ObjRef,
    d: &Dictionary,
) -> Option<Found> {
    let subtype = d.get(b"Subtype").and_then(Object::as_name).ok()?;
    let hidden = d
        .get(b"F")
        .and_then(Object::as_i64)
        .is_ok_and(|f| f & INVISIBLE != 0);
    if d.has(b"IRT") || hidden {
        return None;
    }
    let kind = match subtype {
        b"Highlight" => Kind::Highlight {
            quads: quads(doc, frame, d)?,
        },
        b"Underline" => Kind::Underline {
            quads: quads(doc, frame, d)?,
        },
        b"Text" => Kind::Note {
            point: note_point(doc, frame, d)?,
        },
        b"Ink" => ink(doc, frame, d)?,
        _ => return None,
    };
    let opacity = d
        .get(b"CA")
        .ok()
        .and_then(|o| page::number(doc, o))
        .map_or(100, |v| (v.clamp(0.0, 1.0) * 100.0).round() as u8);
    let marker = d
        .get(b"IT")
        .and_then(Object::as_name)
        .is_ok_and(|n| n == b"InkHighlight");
    Some(Found {
        style: Style { opacity, marker },
        page,
        kind,
        color: color(doc, d),
        author: text(doc, d, b"T").unwrap_or_default(),
        note: text(doc, d, b"Contents").filter(|s| !s.is_empty()),
        origin: Some(origin),
    })
}

fn quads(doc: &Document, frame: &Frame, d: &Dictionary) -> Option<Vec<Quad>> {
    let points = page::numbers(doc, d.get(b"QuadPoints").ok()?)?;
    let quads: Vec<Quad> = points
        .as_chunks::<8>()
        .0
        .iter()
        .map(|c| {
            let (l, r) = span([c[0], c[2], c[4], c[6]]);
            let (b, t) = span([c[1], c[3], c[5], c[7]]);
            frame.quad_to_view([l, b, r, t])
        })
        .collect();
    (!quads.is_empty()).then_some(quads)
}

fn span(v: [f32; 4]) -> (f32, f32) {
    v.iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)))
}

fn note_point(doc: &Document, frame: &Frame, d: &Dictionary) -> Option<[f32; 2]> {
    let rect = page::numbers(doc, d.get(b"Rect").ok()?)?;
    let [l, b, r, t] = <[f32; 4]>::try_from(rect).ok()?;
    let quad = frame.quad_to_view([l, b, r, t]);
    Some([quad.left, quad.top])
}

fn ink(doc: &Document, frame: &Frame, d: &Dictionary) -> Option<Kind> {
    if let Some(kind) = art(doc, d) {
        return Some(kind);
    }
    let list = doc
        .dereference(d.get(b"InkList").ok()?)
        .ok()?
        .1
        .as_array()
        .ok()?;
    let raw: Vec<Vec<[f32; 2]>> = list
        .iter()
        .filter_map(|s| page::numbers(doc, s))
        .map(|v| {
            v.as_chunks::<2>()
                .0
                .iter()
                .map(|c| frame.to_view([c[0], c[1]]))
                .collect::<Vec<_>>()
        })
        .collect();
    if let Some(strokes) = signed(doc, d, &raw) {
        return Some(Kind::Sign { strokes });
    }
    let strokes: Vec<Vec<[f32; 2]>> = raw.into_iter().filter(|s| !s.is_empty()).collect();
    (!strokes.is_empty()).then(|| Kind::Ink {
        strokes,
        width: ink_width(doc, d),
    })
}

// Tanda tangan gambar, ketikan, atau berkas membawa isi dan letaknya di /PRA.
fn art(doc: &Document, d: &Dictionary) -> Option<Kind> {
    let (_, payload) = doc.dereference(d.get(b"PRA").ok()?).ok()?;
    let Object::String(bytes, _) = payload else {
        return None;
    };
    let (art, size, at): (Art, [f32; 2], Placement) = serde_json::from_slice(bytes).ok()?;
    Some(Kind::Art { art, size, at })
}

// Tanda tangan buatan pdfreader membawa tebal per titik di /PRW.
fn signed(doc: &Document, d: &Dictionary, raw: &[Vec<[f32; 2]>]) -> Option<Vec<Vec<[f32; 3]>>> {
    let list = doc
        .dereference(d.get(b"PRW").ok()?)
        .ok()?
        .1
        .as_array()
        .ok()?;
    let widths: Vec<Vec<f32>> = list.iter().filter_map(|s| page::numbers(doc, s)).collect();
    let same = widths.len() == raw.len() && widths.iter().zip(raw).all(|(w, s)| w.len() == s.len());
    if raw.is_empty() || !same {
        return None;
    }
    Some(
        raw.iter()
            .zip(widths)
            .map(|(s, w)| s.iter().zip(w).map(|(p, w)| [p[0], p[1], w]).collect())
            .collect(),
    )
}

fn ink_width(doc: &Document, d: &Dictionary) -> f32 {
    let from_style = d
        .get(b"BS")
        .ok()
        .and_then(|o| doc.dereference(o).ok())
        .and_then(|(_, o)| o.as_dict().ok())
        .and_then(|bs| bs.get(b"W").ok())
        .and_then(|o| page::number(doc, o));
    let from_border = || {
        d.get(b"Border")
            .ok()
            .and_then(|o| page::numbers(doc, o))
            .and_then(|b| b.get(2).copied())
    };
    from_style.or_else(from_border).unwrap_or(1.0).max(0.1)
}

fn color(doc: &Document, d: &Dictionary) -> Rgb {
    let c = d
        .get(b"C")
        .ok()
        .and_then(|o| page::numbers(doc, o))
        .unwrap_or_default();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    match *c.as_slice() {
        [g] => [byte(g); 3],
        [r, g, b] => [byte(r), byte(g), byte(b)],
        [c, m, y, k] => [
            byte((1.0 - c) * (1.0 - k)),
            byte((1.0 - m) * (1.0 - k)),
            byte((1.0 - y) * (1.0 - k)),
        ],
        _ => DEFAULT_COLOR,
    }
}

fn text(doc: &Document, d: &Dictionary, key: &[u8]) -> Option<String> {
    let (_, object) = doc.dereference(d.get(key).ok()?).ok()?;
    lopdf::decode_text_string(object).ok()
}
