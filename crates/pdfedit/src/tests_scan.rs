use std::path::PathBuf;

use lopdf::{dictionary, Object, Stream};

use crate::error::pdf;
use crate::tests_read::{build, contents};
use crate::*;

#[test]
fn scan_line_is_erased_and_rewritten() -> Result<(), Error> {
    let (w, h) = (595usize, 842usize);
    let mut gray = vec![255u8; w * h];
    for y in 100..108 {
        gray[y * w + 100..y * w + 250].fill(0);
    }
    let body = "q 595 0 0 842 0 0 cm /Im1 Do Q";
    let mut file = build(body.into(), false, "Helvetica", InstalledFonts::system());
    let dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Image",
        "Width" => 595, "Height" => 842,
        "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
    };
    let image = file.doc.add_object(Stream::new(dict, gray.clone()));
    let page = file.page_id(0)?;
    let resources = dictionary! { "XObject" => dictionary! { "Im1" => image } };
    file.doc
        .get_object_mut(page)
        .and_then(Object::as_dict_mut)
        .map_err(pdf)?
        .set("Resources", resources);
    assert!(file.scan_candidate(&file.page(0)?));

    let probe = file.scan_probe(0)?;
    let shot = ScanShot {
        width: 595,
        height: 842,
        rgba: gray.iter().flat_map(|&v| [v, v, v, 255]).collect(),
    };
    let lines = [ScanLine {
        text: "Teks lama".into(),
        rect: [98.0, 95.0, 160.0, 20.0],
    }];
    let found = file.set_scan(0, probe, shot, &lines, "Arial")?;
    assert_eq!(found.len(), 1);

    let mut pages = Pages::new();
    pages.insert(0, file.page(0)?);
    let mut history = HistoryManager::default();
    let step = Box::new(Set::text(found[0].id, "Baru".into()));
    history.apply(&mut pages, 0, step)?;
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/scan.pdf");
    file.write_decorated(&pages, &DecorMap::new(), &path)?;
    file.reload(&path)?;
    file.clear_scans();
    assert_eq!(contents(&file.page(0)?), ["Baru"]);

    let mut stream = file
        .doc
        .get_object(image)
        .and_then(Object::as_stream)
        .map_err(pdf)?
        .clone();
    stream.dict.remove(b"Subtype");
    let data = stream.get_plain_content().map_err(pdf)?;
    let row = w.div_ceil(8);
    assert_ne!(data[104 * row + 150 / 8] & (0x80 >> (150 % 8)), 0);
    Ok(())
}
