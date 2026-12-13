use std::path::{Path, PathBuf};

use lopdf::{dictionary, Document, Object, Stream};
use pdfium_render::prelude::*;

use crate::R;

pub struct Case {
    pub name: &'static str,
    pub path: PathBuf,
    pub page: i32,
    pub ordinal: usize,
    pub original: String,
}

pub fn all(pdfium: &Pdfium, dir: &Path) -> R<Vec<Case>> {
    let text = |show: &str| format!("BT /F1 24 Tf 72 700 Td {show} ET");
    let list = [
        (
            "sederhana",
            "PERBAIKI",
            text("(PERBAIKI) Tj"),
            false,
            0,
            false,
        ),
        (
            "tj-array",
            "HALAMAN",
            text("[(HAL) -40 (AMAN)] TJ"),
            false,
            0,
            false,
        ),
        ("form", "BINGKAI", text("(BINGKAI) Tj"), true, 0, false),
        ("rotate", "PUTARAN", text("(PUTARAN) Tj"), false, 90, false),
        ("cropbox", "POTONGAN", text("(POTONGAN) Tj"), false, 0, true),
    ];
    let mut cases = Vec::new();
    for (name, original, content, form, rotate, crop) in list {
        let path = dir.join(format!("{name}.pdf"));
        let mut doc = build(content, form, rotate, crop);
        highlight(&mut doc)?;
        doc.save(&path)?;
        cases.push(case(name, path, original));
    }

    let path = dir.join("type0.pdf");
    let bytes = std::fs::read(r"C:\Windows\Fonts\arial.ttf")?;
    {
        let mut document = pdfium.create_new_pdf()?;
        let font = document
            .fonts_mut()
            .load_true_type_from_bytes(&bytes, true)?;
        {
            let mut page = document
                .pages_mut()
                .create_page_at_end(PdfPagePaperSize::a4())?;
            page.objects_mut().create_text_object(
                PdfPoints::new(72.0),
                PdfPoints::new(700.0),
                "DOKUMEN",
                font,
                PdfPoints::new(24.0),
            )?;
        }
        document.save_to_file(&path)?;
    }
    let mut doc = Document::load(&path)?;
    highlight(&mut doc)?;
    doc.save(&path)?;
    cases.push(case("type0", path, "DOKUMEN"));
    Ok(cases)
}

fn case(name: &'static str, path: PathBuf, original: &str) -> Case {
    Case {
        name,
        path,
        page: 0,
        ordinal: 0,
        original: original.into(),
    }
}

fn build(mut body: String, in_form: bool, rotate: i64, crop: bool) -> Document {
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1",
        "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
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
    let mut page = dictionary! {
        "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => resources, "Contents" => content, "Rotate" => rotate,
    };
    if crop {
        page.set(
            "CropBox",
            vec![36.into(), 36.into(), 559.into(), 806.into()],
        );
    }
    let page = doc.add_object(page);
    let tree = dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 };
    doc.objects.insert(pages, Object::Dictionary(tree));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    doc
}

fn highlight(doc: &mut Document) -> R<()> {
    let page = *doc.get_pages().get(&1).ok_or("tanpa halaman")?;
    let quad: Vec<Object> = [300, 320, 380, 320, 300, 300, 380, 300]
        .into_iter()
        .map(Object::from)
        .collect();
    let mark = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Highlight",
        "Rect" => vec![300.into(), 300.into(), 380.into(), 320.into()],
        "QuadPoints" => quad,
    });
    let dict = doc.get_object_mut(page)?.as_dict_mut()?;
    dict.set("Annots", vec![Object::Reference(mark)]);
    Ok(())
}
