use std::path::PathBuf;
use std::sync::Arc;

use lopdf::{dictionary, Document, Object, Stream};

use crate::image::{from_matrix, to_matrix};
use crate::*;

fn out_path(name: &str) -> PathBuf {
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    target.join(format!("pdfedit-{}-{name}.pdf", std::process::id()))
}

fn with_image(matrix: &str) -> PdfFile {
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let pixels = vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0];
    let image = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => 2, "Height" => 2,
            "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
        },
        pixels,
    ));
    let body = format!("q {matrix} cm /Im1 Do Q");
    let content = doc.add_object(Stream::new(dictionary! {}, body.into_bytes()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => image } },
        "Contents" => content,
    });
    let tree = dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 };
    doc.objects.insert(pages, Object::Dictionary(tree));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    PdfFile::new(doc, InstalledFonts::default())
}

fn images(page: &PdfPageModel) -> Vec<&PageObject> {
    page.objects
        .iter()
        .filter(|o| matches!(o.kind, ObjectKind::Image(_)))
        .collect()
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
fn matrix_survives_both_ways() {
    let rect = RectPt {
        x: 40.0,
        y: 100.0,
        w: 120.0,
        h: 60.0,
    };
    let cases = [
        (0.0, false, false),
        (30.0, false, false),
        (-75.0, true, false),
        (120.0, false, true),
        (10.0, true, true),
    ];
    for (deg, h, v) in cases {
        let m = to_matrix(rect, None, deg, h, v);
        let (back, turned, mirrored) = from_matrix(m).expect("matriks sah");
        let again = to_matrix(back, None, turned, mirrored, false);
        for (a, b) in m.iter().zip(again) {
            assert!((a - b).abs() < 0.01, "{deg} {h} {v}: {m:?} lawan {again:?}");
        }
    }
}

#[test]
fn moved_image_is_saved() -> Result<(), Error> {
    let source = with_image("100 0 0 50 40 700");
    let page = source.page(0)?;
    let found = images(&page);
    assert_eq!(found.len(), 1);
    let (id, bounds) = (found[0].id, found[0].bounds);
    assert!(near(bounds.x, 40.0) && near(bounds.y, 700.0));
    assert!(near(bounds.w, 100.0) && near(bounds.h, 50.0));
    let mut pages = Pages::from([(0, page)]);
    let step = Box::new(Set::bounds(id, bounds.moved(30.0, -20.0)));
    HistoryManager::default().apply(&mut pages, 0, step)?;
    let back = saved(source, &pages, "image-moved")?.page(0)?;
    let found = images(&back);
    assert_eq!(found.len(), 1);
    assert!(near(found[0].bounds.x, 70.0) && near(found[0].bounds.y, 680.0));
    Ok(())
}

#[test]
fn resized_and_turned_image_is_saved() -> Result<(), Error> {
    let source = with_image("100 0 0 50 40 700");
    let page = source.page(0)?;
    let (id, bounds) = (images(&page)[0].id, images(&page)[0].bounds);
    let wider = RectPt { w: 160.0, ..bounds };
    let mut pages = Pages::from([(0, page)]);
    let mut history = HistoryManager::default();
    history.apply(&mut pages, 0, Box::new(Set::bounds(id, wider)))?;
    history.apply(&mut pages, 0, Box::new(Set::rotation(id, 30.0)))?;
    let back = saved(source, &pages, "image-turned")?.page(0)?;
    let found = images(&back);
    assert!(near(found[0].bounds.w, 160.0) && near(found[0].bounds.h, 50.0));
    assert!((found[0].rotation_deg - 30.0).abs() < 0.05);
    Ok(())
}

#[test]
fn flipped_image_is_saved() -> Result<(), Error> {
    let source = with_image("100 0 0 50 40 700");
    let page = source.page(0)?;
    let (id, bounds) = (images(&page)[0].id, images(&page)[0].bounds);
    let mut pages = Pages::from([(0, page)]);
    let step = Box::new(Set::flip(id, true, false));
    HistoryManager::default().apply(&mut pages, 0, step)?;
    let back = saved(source, &pages, "image-flipped")?.page(0)?;
    let found = images(&back);
    let ObjectKind::Image(image) = &found[0].kind else {
        return Err(Error::Missing);
    };
    assert!(image.flip_h);
    assert!(near(found[0].bounds.x, bounds.x) && near(found[0].bounds.w, bounds.w));
    Ok(())
}

#[test]
fn removed_image_is_gone() -> Result<(), Error> {
    let source = with_image("100 0 0 50 40 700");
    let page = source.page(0)?;
    let id = images(&page)[0].id;
    let mut pages = Pages::from([(0, page)]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Delete::new(id)))?;
    let back = saved(source, &pages, "image-removed")?.page(0)?;
    assert!(images(&back).is_empty());
    Ok(())
}

#[test]
fn added_image_is_saved() -> Result<(), Error> {
    let source = with_image("100 0 0 50 40 700");
    let page = source.page(0)?;
    let data = RawImage {
        width: 1,
        height: 1,
        rgb: vec![10, 20, 30],
        alpha: None,
    };
    let object = PageObject {
        id: Id(9),
        bounds: RectPt {
            x: 10.0,
            y: 20.0,
            w: 50.0,
            h: 40.0,
        },
        rotation_deg: 0.0,
        matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        source: Vec::new(),
        kind: ObjectKind::Image(ImageObject {
            key: 0,
            flip_h: false,
            flip_v: false,
            crop: None,
            opacity: 1.0,
            fresh: Some(Arc::new(data)),
        }),
    };
    let mut pages = Pages::from([(0, page)]);
    let end = pages.get(&0).map_or(0, |p| p.objects.len());
    HistoryManager::default().apply(&mut pages, 0, Box::new(Insert::new(end, object)))?;
    let back = saved(source, &pages, "image-added")?.page(0)?;
    let found = images(&back);
    assert_eq!(found.len(), 2);
    assert!(found
        .iter()
        .any(|o| near(o.bounds.x, 10.0) && near(o.bounds.y, 20.0) && near(o.bounds.w, 50.0)));
    Ok(())
}
