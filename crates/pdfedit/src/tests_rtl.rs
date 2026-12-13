use crate::tests_read::{build, contents};
use crate::tests_write::{arial, rewritten};
use crate::*;

const SIMPLE: &str = "BT /F1 12 Tf 50 700 Td (Halo dunia) Tj ET";

#[test]
fn arabic_text_is_saved_and_read_back_in_logical_order() -> Result<(), Error> {
    let samples = [
        ("lam", "لا شيء"),
        ("long", "مرحبا بالعالم"),
        ("digits", "رقم 123"),
    ];
    for (name, text) in samples {
        let back = rewritten(SIMPLE, false, &[("Halo dunia", text)], name)?;
        let page = back.page(0)?;
        assert_eq!(contents(&page), [text]);
    }
    Ok(())
}

#[test]
fn carets_run_right_to_left_in_arabic() -> Result<(), Error> {
    let source = build(SIMPLE.into(), false, "Arial", arial());
    let page = source.page(0)?;
    let id = page.objects[0].id;
    let mut pages = Pages::from([(0, page.clone())]);
    let step = Box::new(Set::text(id, "بيت".into()));
    HistoryManager::default().apply(&mut pages, 0, step)?;
    let edited = pages.get(&0).ok_or(Error::Missing)?;
    let out = Previewer::default().render(&source, &page, edited, Some(id))?;
    assert_eq!(out.carets.len(), 4);
    assert!(out.carets.windows(2).all(|w| w[0].x > w[1].x));
    Ok(())
}
