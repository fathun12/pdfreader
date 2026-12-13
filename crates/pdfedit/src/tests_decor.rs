use std::path::PathBuf;

use crate::tests_read::{build, contents};
use crate::*;

fn target(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(name)
}

const INK: ColorRgba = ColorRgba {
    r: 10,
    g: 20,
    b: 30,
    a: 255,
};

#[test]
fn decor_survives_save_and_can_be_removed() -> Result<(), Error> {
    let body = "BT /F1 12 Tf 50 700 Td (Isi asli) Tj ET";
    let mut file = build(body.into(), false, "Helvetica", InstalledFonts::system());
    let band = Band {
        left: String::new(),
        center: "Hal {n} dari {N}".into(),
        right: String::new(),
        font: "Arial".into(),
        size: 10.0,
        color: INK,
        margin: 36.0,
        start: 1,
    };
    let mark = Watermark {
        text: "DRAF".into(),
        font: "Arial".into(),
        size: 60.0,
        color: INK,
        opacity: 0.5,
        angle: 45.0,
    };
    let layers = [
        Layer::Bands(None, Some(band)),
        Layer::Watermark(Some(mark)),
        Layer::Background(Some(INK)),
    ];
    let mut map = DecorMap::new();
    for layer in &layers {
        file.check_layer(layer)?;
        map = assign(&map, layer, &[0]);
    }
    let path = target("decor-pasang.pdf");
    file.write_decorated(&Pages::new(), &map, &path)?;
    file.reload(&path)?;
    assert_eq!(file.decor(), &map);
    assert_eq!(contents(&file.page(0)?), ["Isi asli"]);

    let mut bare = map;
    bare = assign(&bare, &Layer::Bands(None, None), &[]);
    bare = assign(&bare, &Layer::Watermark(None), &[]);
    bare = assign(&bare, &Layer::Background(None), &[]);
    assert!(bare.is_empty());
    let path = target("decor-hapus.pdf");
    file.write_decorated(&Pages::new(), &bare, &path)?;
    file.reload(&path)?;
    assert!(file.decor().is_empty());
    assert_eq!(contents(&file.page(0)?), ["Isi asli"]);
    Ok(())
}

#[test]
fn decor_can_be_undone() -> Result<(), Error> {
    let mut history = HistoryManager::default();
    let mut pages = Pages::new();
    let layer = Layer::Background(Some(INK));
    history.set_decor(0, assign(&DecorMap::new(), &layer, &[0, 1]));
    assert_eq!(history.decor().len(), 2);
    history.undo(&mut pages)?;
    assert!(history.decor().is_empty());
    history.redo(&mut pages)?;
    assert_eq!(history.decor().len(), 2);
    Ok(())
}
