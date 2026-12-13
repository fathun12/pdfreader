use std::collections::BTreeSet;
use std::path::PathBuf;

use ttf_parser::Face;

use crate::subset::subset;
use crate::tests_read::{build, contents};
use crate::*;

const SIMPLE: &str = "BT /F1 12 Tf 50 700 Td (Halo dunia) Tj ET";

fn arial_path() -> PathBuf {
    let windows =
        std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    windows.join("Fonts").join("arial.ttf")
}

pub(crate) fn arial() -> InstalledFonts {
    let mut fonts = InstalledFonts::default();
    fonts.add_path(&arial_path()).expect("arial.ttf terpasang");
    fonts
}

fn out_path(name: &str) -> PathBuf {
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    target.join(format!("pdfedit-{}-{name}.pdf", std::process::id()))
}

fn text_id(page: &PdfPageModel, content: &str) -> Result<Id, Error> {
    page.objects
        .iter()
        .find(|o| matches!(&o.kind, ObjectKind::Text(t) if t.content == content))
        .map(|o| o.id)
        .ok_or(Error::Missing)
}

/// Mengganti teks kotak, menyimpan, lalu membuka ulang hasilnya.
pub(crate) fn rewritten(
    body: &str,
    in_form: bool,
    edits: &[(&str, &str)],
    name: &str,
) -> Result<PdfFile, Error> {
    let fonts = arial();
    let mut source = build(body.into(), in_form, "Arial", fonts.clone());
    let page = source.page(0)?;
    let mut ids = Vec::new();
    for (old, _) in edits {
        ids.push(text_id(&page, old)?);
    }
    let mut pages = Pages::from([(0, page)]);
    let mut history = HistoryManager::default();
    for (id, (_, new)) in ids.into_iter().zip(edits) {
        history.apply(&mut pages, 0, Box::new(Set::text(id, (*new).into())))?;
    }
    let path = out_path(name);
    source.write(&pages, &path)?;
    let back = PdfFile::open(&path, fonts);
    let _ = std::fs::remove_file(&path);
    back
}

#[test]
fn replaced_text_is_read_back_and_old_text_is_gone() -> Result<(), Error> {
    let back = rewritten(
        SIMPLE,
        false,
        &[("Halo dunia", "Selamat pagi dunia")],
        "simple",
    )?;
    assert_eq!(contents(&back.page(0)?), ["Selamat pagi dunia"]);
    let id = *back.doc.get_pages().get(&1).ok_or(Error::Missing)?;
    let bytes = back.doc.get_page_content(id);
    assert!(!bytes.windows(4).any(|w| w == b"Halo"));
    Ok(())
}

#[test]
fn other_columns_stay_untouched() -> Result<(), Error> {
    let body = "BT /F1 10 Tf 50 700 Td (kiri satu) Tj 0 -12 Td (kiri dua) Tj ET \
                BT /F1 10 Tf 320 700 Td (kanan satu) Tj 0 -12 Td (kanan dua) Tj ET";
    let back = rewritten(
        body,
        false,
        &[("kiri satu kiri dua", "kiri baru")],
        "columns",
    )?;
    let page = back.page(0)?;
    let mut found = contents(&page);
    found.sort_unstable();
    assert_eq!(found, ["kanan satu kanan dua", "kiri baru"]);
    Ok(())
}

#[test]
fn text_inside_a_form_is_replaced() -> Result<(), Error> {
    let back = rewritten(
        SIMPLE,
        true,
        &[("Halo dunia", "Selamat pagi dunia")],
        "form",
    )?;
    assert_eq!(contents(&back.page(0)?), ["Selamat pagi dunia"]);
    Ok(())
}

#[test]
fn font_that_is_not_installed_cannot_be_edited() -> Result<(), Error> {
    let mut source = build(SIMPLE.into(), false, "Helvetica", InstalledFonts::default());
    let page = source.page(0)?;
    let id = text_id(&page, "Halo dunia")?;
    let mut pages = Pages::from([(0, page)]);
    let step = Box::new(Set::text(id, "baru".into()));
    HistoryManager::default().apply(&mut pages, 0, step)?;
    let result = source.write(&pages, &out_path("locked"));
    assert!(matches!(result, Err(Error::Locked(_))));
    Ok(())
}

#[test]
fn moved_and_restyled_block_is_saved() -> Result<(), Error> {
    let fonts = arial();
    let mut source = build(SIMPLE.into(), false, "Arial", fonts.clone());
    let page = source.page(0)?;
    let object = &page.objects[0];
    let (id, bounds) = (object.id, object.bounds);
    let ObjectKind::Text(text) = &object.kind else {
        return Err(Error::NotText);
    };
    let mut style = text.style.clone();
    style.font_size = 18.0;
    style.color = ColorRgba {
        r: 255,
        g: 0,
        b: 0,
        a: 255,
    };
    let mut pages = Pages::from([(0, page)]);
    let mut history = HistoryManager::default();
    history.apply(&mut pages, 0, Box::new(Set::style(id, style.clone())))?;
    let moved = Box::new(Set::bounds(id, bounds.moved(20.0, -30.0)));
    history.apply(&mut pages, 0, moved)?;
    let path = out_path("moved");
    source.write(&pages, &path)?;
    let back = PdfFile::open(&path, fonts);
    let _ = std::fs::remove_file(&path);
    let page = back?.page(0)?;
    let object = &page.objects[0];
    let ObjectKind::Text(text) = &object.kind else {
        return Err(Error::NotText);
    };
    assert!((object.bounds.x - bounds.x - 20.0).abs() < 0.1);
    assert!((object.matrix[5] - 670.0).abs() < 0.1);
    assert_eq!(text.style.font_size, 18.0);
    assert_eq!(text.style.color, style.color);
    Ok(())
}

#[test]
fn narrower_block_reflows() -> Result<(), Error> {
    let fonts = arial();
    let mut source = build(SIMPLE.into(), false, "Arial", fonts.clone());
    let page = source.page(0)?;
    let id = page.objects[0].id;
    let old = page.objects[0].bounds;
    let mut narrow = old;
    narrow.w = 40.0;
    let mut pages = Pages::from([(0, page)]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Set::bounds(id, narrow)))?;
    let path = out_path("narrow");
    source.write(&pages, &path)?;
    let back = PdfFile::open(&path, fonts);
    let _ = std::fs::remove_file(&path);
    let page = back?.page(0)?;
    assert_eq!(contents(&page), ["Halo dunia"]);
    assert!(page.objects[0].bounds.h > old.h + 10.0);
    Ok(())
}

#[test]
fn subset_keeps_only_used_glyphs() {
    let data = std::fs::read(arial_path()).expect("arial.ttf");
    let face = Face::parse(&data, 0).expect("face");
    let a = face.glyph_index('A').expect("A");
    let b = face.glyph_index('B').expect("B");
    let bytes = subset(&face, &BTreeSet::from([a.0])).expect("subset");
    let small = Face::parse(&bytes, 0).expect("subset face");
    assert!(small.glyph_bounding_box(a).is_some());
    assert!(small.glyph_bounding_box(b).is_none());
    assert_eq!(small.number_of_glyphs(), face.number_of_glyphs());
    assert_eq!(small.glyph_hor_advance(b), face.glyph_hor_advance(b));
    assert!(bytes.len() < data.len() / 4);
}

#[test]
fn preview_has_one_caret_per_position() -> Result<(), Error> {
    let source = build(SIMPLE.into(), false, "Arial", arial());
    let page = source.page(0)?;
    let id = text_id(&page, "Halo dunia")?;
    let out = Previewer::default().render(&source, &page, &page, Some(id))?;
    assert_eq!(out.carets.len(), 11);
    assert!(out.carets[0].x < out.carets[1].x);
    assert!(out.pdf.starts_with(b"%PDF"));
    Ok(())
}
