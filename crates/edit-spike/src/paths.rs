use std::path::Path;

use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat};
use pdfium_render::prelude::*;

use crate::check::squeeze;
use crate::samples::Case;
use crate::R;

/// Objek teks pertama yang cukup panjang: isinya dan urutannya di antara objek teks.
pub fn pick(pdfium: &Pdfium, path: &Path, page: i32) -> R<(String, usize)> {
    let document = pdfium.load_pdf_from_file(path, None)?;
    let page = document.pages().get(page)?;
    let mut ordinal = 0;
    for object in page.objects().iter() {
        if let Some(text) = object.as_text_object() {
            let s = text.text();
            if s.chars().count() >= 4 && !s.contains('f') && s.chars().rev().ne(s.chars()) {
                return Ok((s, ordinal));
            }
            ordinal += 1;
        }
    }
    Err("tidak ada teks yang cocok di halaman".into())
}

pub fn pdfium_way(pdfium: &Pdfium, case: &Case, new: &str, out: &Path) -> R<()> {
    let document = pdfium.load_pdf_from_file(&case.path, None)?;
    {
        let mut page = document.pages().get(case.page)?;
        page.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
        let mut found = false;
        for mut object in page.objects().iter() {
            if let Some(text) = object.as_text_object_mut() {
                if squeeze(&text.text()) == squeeze(&case.original) {
                    text.set_text(new)?;
                    found = true;
                    break;
                }
            }
        }
        if !found {
            return Err("teks bukan objek teratas".into());
        }
        page.regenerate_content()?;
    }
    document.save_to_file(out)?;
    Ok(())
}

enum Found {
    No,
    Here(Vec<u8>),
    Inside,
}

pub fn lopdf_way(case: &Case, out: &Path) -> R<()> {
    let mut doc = Document::load(&case.path)?;
    let number = u32::try_from(case.page + 1)?;
    let page = *doc.get_pages().get(&number).ok_or("halaman tidak ada")?;
    let bytes = doc.get_page_content(page);
    let resources = inherited(&doc, page, b"Resources")
        .and_then(|o| o.as_dict().ok().cloned())
        .unwrap_or_default();
    let mut left = case.ordinal;
    match walk(&mut doc, &bytes, &resources, &mut left)? {
        Found::Here(new) => doc.change_page_content(page, new)?,
        Found::Inside => {}
        Found::No => return Err("operator teks tidak ditemukan".into()),
    }
    doc.prune_objects();
    doc.compress();
    doc.save(out)?;
    Ok(())
}

pub fn entry(doc: &Document, dict: &Dictionary, key: &[u8]) -> Option<Object> {
    let value = dict.get(key).ok()?;
    doc.dereference(value).ok().map(|(_, o)| o.clone())
}

pub fn inherited(doc: &Document, mut id: ObjectId, key: &[u8]) -> Option<Object> {
    loop {
        let dict = doc.get_dictionary(id).ok()?;
        if let Some(value) = entry(doc, dict, key) {
            return Some(value);
        }
        id = dict.get(b"Parent").ok()?.as_reference().ok()?;
    }
}

fn is_wide(doc: &Document, resources: &Dictionary, name: &[u8]) -> bool {
    entry(doc, resources, b"Font")
        .and_then(|fonts| fonts.as_dict().ok().and_then(|f| entry(doc, f, name)))
        .is_some_and(|font| {
            font.as_dict()
                .and_then(|d| d.get(b"Subtype"))
                .and_then(Object::as_name)
                .is_ok_and(|n| n == b"Type0")
        })
}

fn walk(doc: &mut Document, bytes: &[u8], res: &Dictionary, left: &mut usize) -> R<Found> {
    let mut content = Content::decode(bytes)?;
    let mut wide = false;
    let mut saved = Vec::new();
    for i in 0..content.operations.len() {
        let operator = content.operations[i].operator.clone();
        let operands = &content.operations[i].operands;
        let name = operands.first().and_then(|o| o.as_name().ok());
        match operator.as_str() {
            "q" => saved.push(wide),
            "Q" => wide = saved.pop().unwrap_or(wide),
            "Tf" => wide = name.is_some_and(|n| is_wide(doc, res, n)),
            "Do" => {
                if let Some(name) = name.map(<[u8]>::to_vec) {
                    if form(doc, res, &name, left)? {
                        return Ok(Found::Inside);
                    }
                }
            }
            "Tj" | "TJ" | "'" | "\"" => {
                let codes: Vec<u8> = match operands.last() {
                    Some(Object::String(s, _)) => s.clone(),
                    Some(Object::Array(a)) => a
                        .iter()
                        .filter_map(|o| o.as_str().ok())
                        .flatten()
                        .copied()
                        .collect(),
                    _ => Vec::new(),
                };
                if codes.is_empty() {
                    continue;
                }
                if *left > 0 {
                    *left -= 1;
                    continue;
                }
                let size = if wide { 2 } else { 1 };
                let turned: Vec<u8> = codes.chunks(size).rev().flatten().copied().collect();
                let string = Object::String(turned, StringFormat::Hexadecimal);
                let value = if operator == "TJ" {
                    Object::Array(vec![string])
                } else {
                    string
                };
                if let Some(last) = content.operations[i].operands.last_mut() {
                    *last = value;
                }
                return Ok(Found::Here(content.encode()?));
            }
            _ => {}
        }
    }
    Ok(Found::No)
}

/// Masuk ke Form XObject. True bila teks sasaran ada di dalamnya dan sudah diganti.
fn form(doc: &mut Document, res: &Dictionary, name: &[u8], left: &mut usize) -> R<bool> {
    let Some(id) = entry(doc, res, b"XObject")
        .and_then(|x| x.as_dict().ok()?.get(name).ok()?.as_reference().ok())
    else {
        return Ok(false);
    };
    let (own, bytes) = {
        let stream = doc.get_object(id)?.as_stream()?;
        let kind = stream.dict.get(b"Subtype").and_then(Object::as_name);
        if !kind.is_ok_and(|k| k == b"Form") {
            return Ok(false);
        }
        let own = entry(doc, &stream.dict, b"Resources").and_then(|o| o.as_dict().ok().cloned());
        let bytes = stream
            .decompressed_content()
            .unwrap_or_else(|_| stream.content.clone());
        (own, bytes)
    };
    match walk(doc, &bytes, own.as_ref().unwrap_or(res), left)? {
        Found::Here(new) => {
            doc.get_object_mut(id)?
                .as_stream_mut()?
                .set_plain_content(new);
            Ok(true)
        }
        Found::Inside => Ok(true),
        Found::No => Ok(false),
    }
}
