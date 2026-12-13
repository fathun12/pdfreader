use std::path::Path;

use lopdf::Document;
use pdfium_render::prelude::*;

use crate::paths::inherited;
use crate::samples::Case;
use crate::R;

const WIDTH: i32 = 1200;
const MARGIN: f32 = 6.0;

pub fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

pub fn shot(pdfium: &Pdfium, path: &Path, page: i32) -> R<(Vec<u8>, usize)> {
    let document = pdfium.load_pdf_from_file(path, None)?;
    let page = document.pages().get(page)?;
    let bitmap = page.render_with_config(&PdfRenderConfig::new().set_target_width(WIDTH))?;
    let width = bitmap.width() as usize;
    Ok((bitmap.as_rgba_bytes(), width))
}

fn page_text(pdfium: &Pdfium, path: &Path, page: i32) -> R<String> {
    let document = pdfium.load_pdf_from_file(path, None)?;
    let page = document.pages().get(page)?;
    let text = page.text()?;
    let all: String = text
        .chars()
        .iter()
        .filter_map(|c| c.unicode_char())
        .collect();
    Ok(squeeze(&all))
}

/// Kotak teks sasaran dalam koordinat PDF: kiri, bawah, kanan, atas.
fn bounds(pdfium: &Pdfium, path: &Path, page: i32, needle: &str) -> R<[f32; 4]> {
    let document = pdfium.load_pdf_from_file(path, None)?;
    let page = document.pages().get(page)?;
    let text = page.text()?;
    let search = text.search(needle, &PdfSearchOptions::new())?;
    let found = search.find_next().ok_or("pencarian tidak menemukan teks")?;
    let r = found.first()?.bounds();
    Ok([
        r.left().value,
        r.bottom().value,
        r.right().value,
        r.top().value,
    ])
}

/// Kotak yang sama dalam piksel hasil render, memperhitungkan CropBox dan /Rotate.
fn pixel_box(case: &Case, rect: [f32; 4]) -> R<[f32; 4]> {
    let doc = Document::load(&case.path)?;
    let number = u32::try_from(case.page + 1)?;
    let page = *doc.get_pages().get(&number).ok_or("halaman tidak ada")?;
    let values = inherited(&doc, page, b"CropBox")
        .or_else(|| inherited(&doc, page, b"MediaBox"))
        .ok_or("tanpa MediaBox")?;
    let crop: Vec<f32> = values
        .as_array()?
        .iter()
        .filter_map(|o| o.as_float().ok())
        .collect();
    let [x0, y0, x1, y1] = crop[..] else {
        return Err("kotak halaman aneh".into());
    };
    let turn = inherited(&doc, page, b"Rotate")
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0)
        .rem_euclid(360);
    let (w, h) = (x1 - x0, y1 - y0);
    let scale = WIDTH as f32 / if turn % 180 == 0 { w } else { h };
    let at = |x: f32, y: f32| {
        let (u, v) = (x - x0, y - y0);
        let (px, py) = match turn {
            90 => (v, u),
            180 => (w - u, v),
            270 => (h - v, w - u),
            _ => (u, h - v),
        };
        (px * scale, py * scale)
    };
    let (ax, ay) = at(rect[0], rect[1]);
    let (bx, by) = at(rect[2], rect[3]);
    Ok([
        ax.min(bx) - MARGIN,
        ay.min(by) - MARGIN,
        ax.max(bx) + MARGIN,
        ay.max(by) + MARGIN,
    ])
}

fn in_streams(path: &Path, needle: &str) -> R<bool> {
    let doc = Document::load(path)?;
    let needle = needle.as_bytes();
    Ok(doc
        .objects
        .values()
        .filter_map(|o| o.as_stream().ok())
        .any(|s| {
            let data = s
                .decompressed_content()
                .unwrap_or_else(|_| s.content.clone());
            data.windows(needle.len()).any(|w| w == needle)
        }))
}

fn annots(path: &Path, page: i32) -> R<usize> {
    let doc = Document::load(path)?;
    let number = u32::try_from(page + 1)?;
    let id = *doc.get_pages().get(&number).ok_or("halaman tidak ada")?;
    let list = inherited(&doc, id, b"Annots");
    Ok(list
        .as_ref()
        .and_then(|o| o.as_array().ok())
        .map_or(0, Vec::len))
}

fn mark(ok: bool) -> &'static str {
    if ok {
        "OK"
    } else {
        "GAGAL"
    }
}

pub fn report(pdfium: &Pdfium, case: &Case, new: &str, out: &Path) -> R<String> {
    let (old, new) = (squeeze(&case.original), squeeze(new));
    let before = page_text(pdfium, &case.path, case.page)?;
    let after = page_text(pdfium, out, case.page)?;
    let text = after.contains(&new) && after.matches(&old).count() < before.matches(&old).count();

    let gone = if in_streams(&case.path, &case.original)? {
        mark(!in_streams(out, &case.original)?)
    } else {
        "-"
    };

    let allowed = pixel_box(case, bounds(pdfium, &case.path, case.page, &case.original)?)?;
    let (a, width) = shot(pdfium, &case.path, case.page)?;
    let (b, _) = shot(pdfium, out, case.page)?;
    if a.len() != b.len() {
        return Err("ukuran halaman berubah".into());
    }
    let outside = a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .enumerate()
        .filter(|(i, (p, q))| {
            let (x, y) = ((i % width) as f32, (i / width) as f32);
            p != q && (x < allowed[0] || y < allowed[1] || x > allowed[2] || y > allowed[3])
        })
        .count();

    let kept = annots(&case.path, case.page)? == annots(out, case.page)?;
    let saves = std::fs::read(out)?
        .windows(5)
        .filter(|w| w == b"%%EOF")
        .count();
    Ok(format!(
        "teks={} lama={gone} luar={outside} anot={} eof={saves}",
        mark(text),
        mark(kept)
    ))
}
