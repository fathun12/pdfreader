use std::path::PathBuf;
use std::sync::Arc;

use lopdf::{dictionary, Dictionary, Document, Object, Stream};

use crate::image::{to_matrix, window};
use crate::*;

fn out_path(name: &str) -> PathBuf {
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    target.join(format!("pdfedit-{}-{name}.pdf", std::process::id()))
}

fn build(body: &str, count: u8) -> PdfFile {
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let mut table = Dictionary::new();
    for n in 1..=count {
        let shade = n * 40;
        let image = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1,
                "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
            },
            vec![shade; 3],
        ));
        table.set(format!("Im{n}"), image);
    }
    let content = doc.add_object(Stream::new(dictionary! {}, body.as_bytes().to_vec()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => dictionary! { "XObject" => table },
        "Contents" => content,
    });
    let tree = dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 };
    doc.objects.insert(pages, Object::Dictionary(tree));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    PdfFile::new(doc, InstalledFonts::default())
}

fn images(page: &PdfPageModel) -> Vec<&PageObject> {
    let all = page.objects.iter();
    all.filter(|o| matches!(o.kind, ObjectKind::Image(_)))
        .collect()
}

fn paths(page: &PdfPageModel) -> Vec<&PageObject> {
    let all = page.objects.iter();
    all.filter(|o| matches!(o.kind, ObjectKind::Path)).collect()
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

const ONE: &str = "q 100 0 0 50 40 700 cm /Im1 Do Q";
const THREE: &str = "q 100 0 0 50 10 700 cm /Im1 Do Q q 100 0 0 50 10 600 cm /Im2 Do Q q 100 0 0 50 10 500 cm /Im3 Do Q";

#[test]
fn crop_matrix_round_trip() {
    let rect = RectPt {
        x: 40.0,
        y: 100.0,
        w: 60.0,
        h: 30.0,
    };
    let crop = RectPt {
        x: 0.2,
        y: 0.1,
        w: 0.5,
        h: 0.6,
    };
    let cases = [
        (0.0, false, false),
        (30.0, false, false),
        (-75.0, true, false),
        (120.0, false, true),
    ];
    for (deg, h, v) in cases {
        let m = to_matrix(rect, Some(crop), deg, h, v);
        let back = window(m, crop, deg, h, v);
        assert!(
            near(back.x, rect.x) && near(back.y, rect.y),
            "{deg}: {back:?}"
        );
        assert!(
            near(back.w, rect.w) && near(back.h, rect.h),
            "{deg}: {back:?}"
        );
    }
}

#[test]
fn crop_is_saved() -> Result<(), Error> {
    let source = build(ONE, 1);
    let page = source.page(0)?;
    let (id, bounds) = (images(&page)[0].id, images(&page)[0].bounds);
    let cut = cropped(bounds, None, 0.0, (false, false), (0.0, 0.5), [20.0, 0.0]);
    let (win, crop) = cut.ok_or(Error::Missing)?;
    let mut pages = Pages::from([(0, page)]);
    let mut history = HistoryManager::default();
    history.apply(&mut pages, 0, Box::new(Set::crop(id, Some(crop))))?;
    history.apply(&mut pages, 0, Box::new(Set::bounds(id, win)))?;
    let back = saved(source, &pages, "crop")?.page(0)?;
    let found = images(&back);
    assert_eq!(found.len(), 1);
    assert!(near(found[0].bounds.x, 60.0) && near(found[0].bounds.w, 80.0));
    let ObjectKind::Image(image) = &found[0].kind else {
        return Err(Error::Missing);
    };
    let got = image.crop.ok_or(Error::Missing)?;
    assert!((got.x - 0.2).abs() < 0.01 && (got.w - 0.8).abs() < 0.01);
    Ok(())
}

#[test]
fn replaced_image_is_saved() -> Result<(), Error> {
    let source = build(ONE, 1);
    let page = source.page(0)?;
    let first = images(&page)[0];
    let ObjectKind::Image(old) = &first.kind else {
        return Err(Error::Missing);
    };
    let (id, old_key, bounds) = (first.id, old.key, first.bounds);
    let data = Arc::new(RawImage {
        width: 1,
        height: 1,
        rgb: vec![9, 9, 9],
        alpha: None,
    });
    let mut pages = Pages::from([(0, page)]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Set::replace(id, data)))?;
    let back = saved(source, &pages, "replaced")?.page(0)?;
    let found = images(&back);
    assert_eq!(found.len(), 1);
    let ObjectKind::Image(now) = &found[0].kind else {
        return Err(Error::Missing);
    };
    assert_ne!(now.key, old_key);
    assert!(near(found[0].bounds.x, bounds.x) && near(found[0].bounds.w, bounds.w));
    Ok(())
}

fn order_after(to: usize, name: &str) -> Result<Vec<i32>, Error> {
    let source = build(THREE, 3);
    let page = source.page(0)?;
    let first = images(&page)[0].id;
    let mut pages = Pages::from([(0, page)]);
    let step = Box::new(Reorder::new(first, to));
    HistoryManager::default().apply(&mut pages, 0, step)?;
    let back = saved(source, &pages, name)?.page(0)?;
    Ok(images(&back)
        .iter()
        .map(|o| o.bounds.y.round() as i32)
        .collect())
}

#[test]
fn forward_is_saved() -> Result<(), Error> {
    assert_eq!(order_after(1, "order-forward")?, vec![600, 700, 500]);
    Ok(())
}

#[test]
fn front_is_saved() -> Result<(), Error> {
    assert_eq!(order_after(2, "order-front")?, vec![600, 500, 700]);
    Ok(())
}

#[test]
fn vector_is_moved_resized_and_removed() -> Result<(), Error> {
    let body = "0 0 0 rg 100 100 50 40 re f";
    let page = build(body, 0).page(0)?;
    let found = paths(&page);
    assert_eq!(found.len(), 1);
    let (id, bounds) = (found[0].id, found[0].bounds);
    assert!(near(bounds.x, 100.0) && near(bounds.w, 50.0) && near(bounds.h, 40.0));
    let target = RectPt {
        x: 130.0,
        y: 80.0,
        w: 100.0,
        h: 40.0,
    };
    let mut pages = Pages::from([(0, page.clone())]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Set::bounds(id, target)))?;
    let back = saved(build(body, 0), &pages, "vector-moved")?.page(0)?;
    let got = paths(&back)[0].bounds;
    assert!(near(got.x, 130.0) && near(got.y, 80.0));
    assert!(near(got.w, 100.0) && near(got.h, 40.0));
    let mut pages = Pages::from([(0, page)]);
    HistoryManager::default().apply(&mut pages, 0, Box::new(Delete::new(id)))?;
    let back = saved(build(body, 0), &pages, "vector-removed")?.page(0)?;
    assert!(paths(&back).is_empty());
    Ok(())
}

#[test]
fn align_shifts_to_the_edge() {
    let a = RectPt {
        x: 10.0,
        y: 0.0,
        w: 20.0,
        h: 10.0,
    };
    let b = RectPt {
        x: 50.0,
        y: 20.0,
        w: 10.0,
        h: 10.0,
    };
    assert_eq!(shifts(&[a, b], Edge::Left), vec![[0.0, 0.0], [-40.0, 0.0]]);
    assert_eq!(shifts(&[a, b], Edge::Top), vec![[0.0, 20.0], [0.0, 0.0]]);
}
