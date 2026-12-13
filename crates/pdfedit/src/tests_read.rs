use lopdf::{dictionary, Document, Object, Stream};

use crate::*;

/// Dokumen satu halaman dengan font F1 bernama `base`; teks di halaman atau di dalam form.
pub(crate) fn build(mut body: String, in_form: bool, base: &str, known: InstalledFonts) -> PdfFile {
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1",
        "BaseFont" => base, "Encoding" => "WinAnsiEncoding",
    });
    let fonts = dictionary! { "F1" => font };
    let mut resources = dictionary! { "Font" => fonts.clone() };
    if in_form {
        let dict = dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => dictionary! { "Font" => fonts },
        };
        let form = doc.add_object(Stream::new(dict, body.into_bytes()));
        resources.set("XObject", dictionary! { "X1" => form });
        body = "/X1 Do".into();
    }
    let content = doc.add_object(Stream::new(dictionary! {}, body.into_bytes()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => resources, "Contents" => content,
    });
    let tree = dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 };
    doc.objects.insert(pages, Object::Dictionary(tree));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    PdfFile::new(doc, known)
}

fn file(body: String, in_form: bool, installed: &[&str]) -> PdfFile {
    let mut known = InstalledFonts::default();
    for name in installed {
        known.add(name);
    }
    build(body, in_form, "Helvetica", known)
}

pub(crate) fn blocks(page: &PdfPageModel) -> Vec<&TextBlock> {
    page.objects
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}

pub(crate) fn contents(page: &PdfPageModel) -> Vec<&str> {
    blocks(page).iter().map(|t| t.content.as_str()).collect()
}

#[test]
fn two_columns_stay_apart() -> Result<(), Error> {
    let body = "BT /F1 10 Tf 50 700 Td (kiri satu) Tj 0 -12 Td (kiri dua) Tj ET \
                BT /F1 10 Tf 320 700 Td (kanan satu) Tj 0 -12 Td (kanan dua) Tj ET";
    let page = file(body.into(), false, &[]).page(0)?;
    assert_eq!(
        contents(&page),
        ["kiri satu kiri dua", "kanan satu kanan dua"]
    );
    Ok(())
}

#[test]
fn paragraphs_and_tj_spacing() -> Result<(), Error> {
    let body = "BT /F1 10 Tf 50 700 Td [(Halo) -300 (dunia)] TJ 0 -40 Td (alinea baru) Tj ET";
    let page = file(body.into(), false, &[]).page(0)?;
    assert_eq!(contents(&page), ["Halo dunia", "alinea baru"]);
    Ok(())
}

#[test]
fn text_inside_form_is_read() -> Result<(), Error> {
    let body = "BT /F1 10 Tf 50 700 Td (dalam form) Tj ET";
    let page = file(body.into(), true, &[]).page(0)?;
    assert_eq!(contents(&page), ["dalam form"]);
    assert!(page.objects[0].source[0].form.is_some());
    Ok(())
}

#[test]
fn font_status_follows_installed_fonts() -> Result<(), Error> {
    let body = "BT /F1 10 Tf 50 700 Td (abc) Tj ET";
    let missing = file(body.into(), false, &[]).page(0)?;
    assert_eq!(blocks(&missing)[0].font, FontStatus::Missing);
    let found = file(body.into(), false, &["Helvetica"]).page(0)?;
    assert_eq!(blocks(&found)[0].font, FontStatus::Installed);
    Ok(())
}
