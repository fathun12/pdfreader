use std::path::PathBuf;

use lopdf::{dictionary, Object};

use crate::tests_read::{build, contents};
use crate::*;

const SIMPLE: &str = "BT /F1 12 Tf 50 700 Td (Halo) Tj ET";

fn arial() -> InstalledFonts {
    let windows =
        std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut fonts = InstalledFonts::default();
    for file in ["arial.ttf", "arialbd.ttf"] {
        let path = windows.join("Fonts").join(file);
        fonts.add_path(&path).expect("Arial terpasang");
    }
    fonts
}

fn saved(
    source: &mut PdfFile,
    pages: &Pages,
    name: &str,
    known: InstalledFonts,
) -> Result<PdfPageModel, Error> {
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let path = target.join(format!("pdfedit-{}-{name}.pdf", std::process::id()));
    source.write(pages, &path)?;
    let back = PdfFile::open(&path, known);
    let _ = std::fs::remove_file(&path);
    back?.page(0)
}

fn first_text(page: &PdfPageModel) -> Result<(Id, &TextBlock), Error> {
    match page.objects.first().map(|o| (o.id, &o.kind)) {
        Some((id, ObjectKind::Text(text))) => Ok((id, text)),
        _ => Err(Error::Missing),
    }
}

#[test]
fn new_box_is_saved() -> Result<(), Error> {
    let fonts = arial();
    let mut source = build(SIMPLE.into(), false, "Arial", fonts.clone());
    let mut pages = Pages::from([(0, source.page(0)?)]);
    let style = TextStyle::new("Arial", 12.0);
    let object = PageObject {
        id: Id(99),
        bounds: RectPt {
            x: 50.0,
            y: 500.0,
            w: 200.0,
            h: 14.4,
        },
        rotation_deg: 0.0,
        matrix: [1.0, 0.0, 0.0, 1.0, 50.0, 503.6],
        source: Vec::new(),
        kind: ObjectKind::Text(TextBlock {
            content: "kotak baru".into(),
            style: style.clone(),
            font: FontStatus::Installed,
            spans: vec![Span {
                len: 10,
                style,
                font: FontStatus::Installed,
            }],
        }),
    };
    HistoryManager::default().apply(&mut pages, 0, Box::new(Insert::new(1, object)))?;
    let page = saved(&mut source, &pages, "added", fonts)?;
    let mut found = contents(&page);
    found.sort_unstable();
    assert_eq!(found, ["Halo", "kotak baru"]);
    Ok(())
}

#[test]
fn embedded_font_takes_color_and_size() -> Result<(), Error> {
    let none = InstalledFonts::default();
    let mut source = build(SIMPLE.into(), false, "Helvetica", none.clone());
    for object in source.doc.objects.values_mut() {
        if let Object::Dictionary(d) = object {
            if d.get(b"BaseFont").is_ok() {
                d.set("FontDescriptor", dictionary! { "FontFile2" => 0 });
            }
        }
    }
    let page = source.page(0)?;
    let (id, text) = first_text(&page)?;
    assert_eq!(text.font, FontStatus::EmbeddedOnly);
    let mut style = text.style.clone();
    style.font_size = 18.0;
    style.color.r = 255;
    let mut pages = Pages::from([(0, page)]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Set::style(id, style)))?;
    let page = saved(&mut source, &pages, "tweak", none)?;
    let (_, text) = first_text(&page)?;
    assert_eq!(text.style.font_size, 18.0);
    assert_eq!(text.style.color.r, 255);
    assert_eq!(text.content, "Halo");
    Ok(())
}

#[test]
fn bold_uses_the_bold_file() -> Result<(), Error> {
    let fonts = arial();
    let mut source = build(SIMPLE.into(), false, "Arial", fonts.clone());
    let page = source.page(0)?;
    let (id, text) = first_text(&page)?;
    let mut style = text.style.clone();
    style.font_family = fonts
        .variant("Arial", true, false)
        .ok_or(Error::Missing)?
        .into();
    style.bold = true;
    let mut pages = Pages::from([(0, page)]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Set::style(id, style)))?;
    let page = saved(&mut source, &pages, "bold", fonts)?;
    let (_, text) = first_text(&page)?;
    assert!(text.style.bold);
    assert_eq!(text.font, FontStatus::Installed);
    Ok(())
}
