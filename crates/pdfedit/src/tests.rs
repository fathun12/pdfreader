use crate::*;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.001
}

#[test]
fn coordinates_round_trip() {
    let corners = [
        (0, [10.0, 220.0]),
        (90, [10.0, 20.0]),
        (180, [110.0, 20.0]),
        (270, [110.0, 220.0]),
    ];
    for (turn, origin) in corners {
        let frame = Frame::new([10.0, 20.0, 110.0, 220.0], turn);
        let at = frame.px_to_pt([0.0, 0.0], 1.0);
        assert!(close(at[0], origin[0]) && close(at[1], origin[1]), "{turn}");
        let back = frame.px_to_pt(frame.pt_to_px([33.0, 77.0], 1.5), 1.5);
        assert!(close(back[0], 33.0) && close(back[1], 77.0), "{turn}");
        let rect = RectPt {
            x: 30.0,
            y: 40.0,
            w: 50.0,
            h: 12.0,
        };
        let again = frame.rect_from_px(frame.rect_to_px(rect, 2.0), 2.0);
        assert!(close(again.x, rect.x) && close(again.y, rect.y), "{turn}");
        assert!(close(again.w, rect.w) && close(again.h, rect.h), "{turn}");
    }
    let turned = Frame::new([0.0, 0.0, 100.0, 200.0], -270);
    assert_eq!(turned.view_size(), (200.0, 100.0));
    assert_eq!(
        turned.pt_to_px([5.0, 5.0], 10.0),
        turned.pt_to_px([5.0, 5.0], MAX_ZOOM)
    );
}

fn object(id: u32, kind: ObjectKind) -> PageObject {
    PageObject {
        id: Id(id),
        bounds: RectPt::default(),
        rotation_deg: 0.0,
        matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        source: Vec::new(),
        kind,
    }
}

fn text(id: u32) -> PageObject {
    object(
        id,
        ObjectKind::Text(TextBlock {
            content: "lama".into(),
            style: TextStyle::new("Arial", 12.0),
            font: FontStatus::Installed,
            spans: Vec::new(),
        }),
    )
}

fn pages() -> Pages {
    let page = PdfPageModel {
        page_index: 0,
        frame: Frame::new([0.0, 0.0, 100.0, 100.0], 0),
        objects: vec![text(1), object(2, ObjectKind::Path)],
    };
    Pages::from([(0, page)])
}

#[test]
fn undo_and_redo_restore_every_state() -> Result<(), Error> {
    let mut pages = pages();
    let original = pages.clone();
    let mut history = HistoryManager::default();
    let steps: Vec<Box<dyn EditCommand>> = vec![
        Box::new(Set::bounds(Id(1), RectPt::default().moved(3.0, 4.0))),
        Box::new(Set::rotation(Id(1), 90.0)),
        Box::new(Set::text(Id(1), "baru".into())),
        Box::new(Set::style(Id(1), TextStyle::new("Arial", 20.0))),
        Box::new(Insert::new(1, text(3))),
        Box::new(Reorder::new(Id(1), 2)),
        Box::new(Delete::new(Id(2))),
        Box::new(CropPage::new([90.0, 90.0, 10.0, 10.0])),
    ];
    let count = steps.len();
    for step in steps {
        history.apply(&mut pages, 0, step)?;
    }
    let edited = pages.clone();
    for _ in 0..count {
        assert_eq!(history.undo(&mut pages)?, Some(0));
    }
    assert_eq!(pages, original);
    assert_eq!(history.undo(&mut pages)?, None);
    for _ in 0..count {
        assert_eq!(history.redo(&mut pages)?, Some(0));
    }
    assert_eq!(pages, edited);
    Ok(())
}

#[test]
fn failed_command_is_not_recorded() -> Result<(), Error> {
    let mut pages = pages();
    let mut history = HistoryManager::default();
    let wrong = Box::new(Set::text(Id(2), "x".into()));
    assert_eq!(history.apply(&mut pages, 0, wrong), Err(Error::NotText));
    assert_eq!(history.undo(&mut pages)?, None);
    Ok(())
}

#[test]
fn grouped_steps_move_together() -> Result<(), Error> {
    let mut pages = pages();
    let original = pages.clone();
    let mut history = HistoryManager::default();
    for typed in ["a", "ab", "abc"] {
        let step = Box::new(Set::text(Id(1), typed.into()));
        history.apply_grouped(&mut pages, 0, step, 7)?;
    }
    history.apply(&mut pages, 0, Box::new(Set::rotation(Id(1), 90.0)))?;
    let edited = pages.clone();
    assert_eq!(history.undo(&mut pages)?, Some(0));
    assert_ne!(pages, original);
    assert_eq!(history.undo(&mut pages)?, Some(0));
    assert_eq!(pages, original);
    assert_eq!(history.redo(&mut pages)?, Some(0));
    assert_ne!(pages, edited);
    assert_eq!(history.redo(&mut pages)?, Some(0));
    assert_eq!(pages, edited);
    Ok(())
}
