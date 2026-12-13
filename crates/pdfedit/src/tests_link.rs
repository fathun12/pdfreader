use std::path::PathBuf;

use lopdf::{dictionary, Document, Object, Stream, StringFormat};

use crate::*;

fn out_path(name: &str) -> PathBuf {
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    target.join(format!("pdfedit-{}-{name}.pdf", std::process::id()))
}

fn build() -> PdfFile {
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let second = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
    });
    let uri = Object::String(b"https://example.com".to_vec(), StringFormat::Literal);
    let web = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Link",
        "Rect" => vec![50.into(), 700.into(), 150.into(), 720.into()],
        "Border" => vec![0.into(), 0.into(), 0.into()],
        "A" => dictionary! { "S" => "URI", "URI" => uri },
    });
    let jump = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Link",
        "Rect" => vec![50.into(), 600.into(), 150.into(), 620.into()],
        "Dest" => vec![second.into(), "Fit".into()],
    });
    let content = doc.add_object(Stream::new(dictionary! {}, b"q Q".to_vec()));
    let first = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Contents" => content,
        "Annots" => vec![web.into(), jump.into()],
    });
    let tree = dictionary! {
        "Type" => "Pages", "Kids" => vec![first.into(), second.into()], "Count" => 2,
    };
    doc.objects.insert(pages, Object::Dictionary(tree));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    PdfFile::new(doc, InstalledFonts::default())
}

fn links(page: &PdfPageModel) -> Vec<(&PageObject, &Link)> {
    page.objects
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::Link(l) => Some((o, l)),
            _ => None,
        })
        .collect()
}

fn fresh(id: u32, bounds: RectPt, target: LinkTarget) -> PageObject {
    PageObject {
        id: Id(id),
        bounds,
        rotation_deg: 0.0,
        matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        source: Vec::new(),
        kind: ObjectKind::Link(Link {
            target,
            visible_border: false,
            origin: None,
        }),
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

fn saved(mut source: PdfFile, pages: &Pages, name: &str) -> Result<PdfFile, Error> {
    let path = out_path(name);
    source.write(pages, &path)?;
    let back = PdfFile::open(&path, InstalledFonts::default());
    let _ = std::fs::remove_file(&path);
    back
}

#[test]
fn links_are_read() -> Result<(), Error> {
    let page = build().page(0)?;
    let found = links(&page);
    assert_eq!(found.len(), 2);
    let (web, web_link) = found[0];
    assert_eq!(
        web_link.target,
        LinkTarget::Uri("https://example.com".into())
    );
    assert!(!web_link.visible_border);
    assert!(near(web.bounds.x, 50.0) && near(web.bounds.y, 700.0));
    assert!(near(web.bounds.w, 100.0) && near(web.bounds.h, 20.0));
    assert_eq!(found[1].1.target, LinkTarget::Page(1));
    assert!(found[1].1.visible_border);
    Ok(())
}

#[test]
fn moved_and_retargeted_link_is_saved() -> Result<(), Error> {
    let source = build();
    let page = source.page(0)?;
    let (id, bounds) = (links(&page)[0].0.id, links(&page)[0].0.bounds);
    let mut pages = Pages::from([(0, page)]);
    let mut history = HistoryManager::default();
    let to = LinkTarget::Uri("https://rust-lang.org".into());
    history.apply(
        &mut pages,
        0,
        Box::new(Set::bounds(id, bounds.moved(30.0, -20.0))),
    )?;
    history.apply(&mut pages, 0, Box::new(Set::target(id, to.clone(), true)))?;
    let back = saved(source, &pages, "link-moved")?.page(0)?;
    let found = links(&back);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].1.target, to);
    assert!(found[0].1.visible_border);
    assert!(near(found[0].0.bounds.x, 80.0) && near(found[0].0.bounds.y, 680.0));
    Ok(())
}

#[test]
fn removed_link_is_gone() -> Result<(), Error> {
    let source = build();
    let page = source.page(0)?;
    let id = links(&page)[0].0.id;
    let mut pages = Pages::from([(0, page)]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Delete::new(id)))?;
    let back = saved(source, &pages, "link-removed")?.page(0)?;
    let found = links(&back);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1.target, LinkTarget::Page(1));
    Ok(())
}

#[test]
fn added_links_are_saved() -> Result<(), Error> {
    let source = build();
    let page = source.page(0)?;
    let end = page.objects.len();
    let rect = RectPt {
        x: 10.0,
        y: 20.0,
        w: 60.0,
        h: 12.0,
    };
    let web = fresh(9, rect, LinkTarget::Uri("https://a.example".into()));
    let jump = fresh(10, rect.moved(0.0, 40.0), LinkTarget::Page(1));
    let mut pages = Pages::from([(0, page)]);
    let mut history = HistoryManager::default();
    history.apply(&mut pages, 0, Box::new(Insert::new(end, web)))?;
    history.apply(&mut pages, 0, Box::new(Insert::new(end + 1, jump)))?;
    let back = saved(source, &pages, "link-added")?.page(0)?;
    let found = links(&back);
    assert_eq!(found.len(), 4);
    let has = |t: LinkTarget, y: f32| {
        found
            .iter()
            .any(|(o, l)| l.target == t && near(o.bounds.y, y) && near(o.bounds.w, 60.0))
    };
    assert!(has(LinkTarget::Uri("https://a.example".into()), 20.0));
    assert!(has(LinkTarget::Page(1), 60.0));
    Ok(())
}

#[test]
fn link_without_address_is_refused() -> Result<(), Error> {
    let mut source = build();
    let page = source.page(0)?;
    let end = page.objects.len();
    let rect = RectPt {
        x: 10.0,
        y: 20.0,
        w: 60.0,
        h: 12.0,
    };
    let empty = fresh(9, rect, LinkTarget::Uri(String::new()));
    let mut pages = Pages::from([(0, page)]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Insert::new(end, empty)))?;
    let result = source.write(&pages, &out_path("link-empty"));
    assert!(matches!(result, Err(Error::Locked(_))));
    Ok(())
}
