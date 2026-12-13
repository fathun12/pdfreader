use std::path::PathBuf;

use lopdf::content::Content;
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

fn reopened(
    source: &mut PdfFile,
    pages: &Pages,
    name: &str,
    known: InstalledFonts,
) -> Result<PdfFile, Error> {
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let path = target.join(format!("pdfedit-{}-{name}.pdf", std::process::id()));
    source.write(pages, &path)?;
    let back = PdfFile::open(&path, known);
    let _ = std::fs::remove_file(&path);
    back
}

fn saved(
    source: &mut PdfFile,
    pages: &Pages,
    name: &str,
    known: InstalledFonts,
) -> Result<PdfPageModel, Error> {
    reopened(source, pages, name, known)?.page(0)
}

#[test]
fn list_scale_and_script_survive_two_saves() -> Result<(), Error> {
    let fonts = arial();
    let mut source = build(SIMPLE.into(), false, "Arial", fonts.clone());
    let page = source.page(0)?;
    let mut wide = page.objects[0].bounds;
    wide.w = 200.0;
    let (id, text) = first_text(&page)?;
    let mut style = text.style.clone();
    style.list = ListKind::Number;
    style.paragraph_spacing = 6.0;
    style.horizontal_scale = 80.0;
    style.script = Script::Super;
    let mut pages = Pages::from([(0, page)]);
    let mut history = HistoryManager::default();
    history.apply(&mut pages, 0, Box::new(Set::bounds(id, wide)))?;
    history.apply(&mut pages, 0, Box::new(Set::style(id, style)))?;
    let typed = "satu\ndua\n\ntiga";
    history.apply(&mut pages, 0, Box::new(Set::text(id, typed.into())))?;
    let mut back = reopened(&mut source, &pages, "list", fonts.clone())?;
    let page = back.page(0)?;
    assert_eq!(contents(&page), [typed]);
    let (id, text) = first_text(&page)?;
    assert_eq!(text.style.list, ListKind::Number);
    assert_eq!(text.style.script, Script::Super);
    assert_eq!(text.style.horizontal_scale, 80.0);
    assert_eq!(text.style.paragraph_spacing, 6.0);
    assert_eq!(text.style.font_size, 12.0);
    let mut pages = Pages::from([(0, page)]);
    let step = Box::new(Set::text(id, "lima\nenam".into()));
    HistoryManager::default().apply(&mut pages, 0, step)?;
    let page = saved(&mut back, &pages, "list-again", fonts)?;
    assert_eq!(contents(&page), ["lima\nenam"]);
    Ok(())
}

fn embedded_only(none: &InstalledFonts) -> PdfFile {
    let mut source = build(SIMPLE.into(), false, "Helvetica", none.clone());
    for object in source.doc.objects.values_mut() {
        if let Object::Dictionary(d) = object {
            if d.get(b"BaseFont").is_ok() {
                d.set("FontDescriptor", dictionary! { "FontFile2" => 0 });
            }
        }
    }
    source
}

#[test]
fn embedded_size_change_scales_the_box() -> Result<(), Error> {
    let source = embedded_only(&InstalledFonts::default());
    let original = source.page(0)?;
    let (id, text) = first_text(&original)?;
    let mut style = text.style.clone();
    style.font_size *= 2.0;
    let mut pages = Pages::from([(0, original.clone())]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Set::style(id, style)))?;
    let edited = pages.get(&0).ok_or(Error::Missing)?;
    let shown = Previewer::default().render(&source, &original, edited, None)?;
    let (_, rect) = shown.boxes.first().ok_or(Error::Missing)?;
    let before = original.objects.first().ok_or(Error::Missing)?.bounds;
    assert_eq!(rect.h, before.h * 2.0);
    assert_eq!(rect.w, before.w * 2.0);
    Ok(())
}

#[test]
fn gray_color_is_restored_as_gray() -> Result<(), Error> {
    let fonts = arial();
    let body = "BT /F1 12 Tf 0.5 g 50 700 Td (Halo) Tj ET";
    let mut source = build(body.into(), false, "Arial", fonts.clone());
    let page = source.page(0)?;
    let (id, text) = first_text(&page)?;
    let mut style = text.style.clone();
    style.color.r = 255;
    let mut pages = Pages::from([(0, page)]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Set::style(id, style)))?;
    let back = reopened(&mut source, &pages, "gray", fonts)?;
    let bytes = back.doc.get_page_content(back.page_id(0)?);
    let content = Content::decode(&bytes).map_err(|e| Error::Pdf(e.to_string()))?;
    let gray = content
        .operations
        .iter()
        .filter(|o| o.operator == "g")
        .count();
    assert_eq!(gray, 2);
    Ok(())
}

#[test]
fn left_edge_drag_is_saved() -> Result<(), Error> {
    let fonts = arial();
    let body = "BT /F1 12 Tf 50 700 Td (Halo dunia) Tj ET";
    let mut source = build(body.into(), false, "Arial", fonts.clone());
    let page = source.page(0)?;
    let (id, old) = (page.objects[0].id, page.objects[0].bounds);
    let cut = RectPt {
        x: old.x + 20.0,
        w: old.w - 20.0,
        ..old
    };
    let mut pages = Pages::from([(0, page)]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Set::bounds(id, cut)))?;
    let back = saved(&mut source, &pages, "left", fonts)?;
    assert_eq!(contents(&back), ["Halo dunia"]);
    assert!((back.objects[0].bounds.x - old.x - 20.0).abs() < 0.5);
    Ok(())
}

#[test]
fn rotated_box_survives_edit_and_turns_back() -> Result<(), Error> {
    let fonts = arial();
    let body = "BT /F1 12 Tf 50 700 Td (Halo dunia) Tj ET";
    let mut source = build(body.into(), false, "Arial", fonts.clone());
    let page = source.page(0)?;
    let (id, text) = first_text(&page)?;
    let mut style = text.style.clone();
    style.underline = true;
    let old = page.objects[0].bounds;
    let mut pages = Pages::from([(0, page)]);
    let mut history = HistoryManager::default();
    history.apply(&mut pages, 0, Box::new(Set::style(id, style)))?;
    history.apply(&mut pages, 0, Box::new(Set::rotation(id, 90.0)))?;
    let mut back = reopened(&mut source, &pages, "turn", fonts.clone())?;
    let page = back.page(0)?;
    assert_eq!(contents(&page), ["Halo dunia"]);
    assert_eq!(page.objects[0].rotation_deg, 90.0);
    assert!((page.objects[0].bounds.x - old.x).abs() < 0.5);
    assert_eq!(rule_groups(&back)?, 1);
    let (id, text) = first_text(&page)?;
    assert!(text.style.underline);
    let mut pages = Pages::from([(0, page.clone())]);
    let step = Box::new(Set::text(id, "lagi".into()));
    HistoryManager::default().apply(&mut pages, 0, step)?;
    let mut again = reopened(&mut back, &pages, "turn-again", fonts.clone())?;
    let page = again.page(0)?;
    assert_eq!(contents(&page), ["lagi"]);
    assert_eq!(page.objects[0].rotation_deg, 90.0);
    assert_eq!(rule_groups(&again)?, 1);
    let (id, _) = first_text(&page)?;
    let mut pages = Pages::from([(0, page.clone())]);
    let step = Box::new(Set::rotation(id, 0.0));
    HistoryManager::default().apply(&mut pages, 0, step)?;
    let upright = saved(&mut again, &pages, "turn-back", fonts)?;
    assert_eq!(contents(&upright), ["lagi"]);
    assert_eq!(upright.objects[0].rotation_deg, 0.0);
    Ok(())
}

#[test]
fn native_rotated_text_stays_locked() -> Result<(), Error> {
    let fonts = arial();
    let body = "BT /F1 12 Tf 0 1 -1 0 100 100 Tm (Halo) Tj ET";
    let mut source = build(body.into(), false, "Arial", fonts);
    let page = source.page(0)?;
    let (id, _) = first_text(&page)?;
    let mut pages = Pages::from([(0, page)]);
    let step = Box::new(Set::text(id, "baru".into()));
    HistoryManager::default().apply(&mut pages, 0, step)?;
    let result = source.write(&pages, &PathBuf::from("unused.pdf"));
    assert!(matches!(result, Err(Error::Unsupported(_))));
    Ok(())
}

fn rule_groups(file: &PdfFile) -> Result<usize, Error> {
    let id = file.page_id(0)?;
    let bytes = file.doc.get_page_content(id);
    Ok(bytes
        .windows(6)
        .filter(|w| w.starts_with(b"PRLine"))
        .count())
}

#[test]
fn underline_and_strike_survive_two_saves() -> Result<(), Error> {
    let fonts = arial();
    let mut source = build(SIMPLE.into(), false, "Arial", fonts.clone());
    let page = source.page(0)?;
    let (id, text) = first_text(&page)?;
    let mut style = text.style.clone();
    style.underline = true;
    style.strikethrough = true;
    let mut pages = Pages::from([(0, page)]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Set::style(id, style)))?;
    let mut back = reopened(&mut source, &pages, "lines", fonts.clone())?;
    let page = back.page(0)?;
    let (id, text) = first_text(&page)?;
    assert!(text.style.underline && text.style.strikethrough);
    assert_eq!(rule_groups(&back)?, 1);
    let mut pages = Pages::from([(0, page.clone())]);
    let step = Box::new(Set::text(id, "lain".into()));
    HistoryManager::default().apply(&mut pages, 0, step)?;
    let again = reopened(&mut back, &pages, "lines-again", fonts)?;
    assert_eq!(rule_groups(&again)?, 1);
    assert_eq!(contents(&again.page(0)?), ["lain"]);
    Ok(())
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
    let mut source = embedded_only(&none);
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
