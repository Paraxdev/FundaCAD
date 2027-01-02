use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gpui::TestAppContext;

use super::capture::*;
use crate::shell::regions::tests::with_bodies;

#[test]
fn the_save_dialog_offers_the_documents_name() {
    assert_eq!(screenshot_name(Some(Path::new("D:/parts/wall-bracket.funda"))), "wall-bracket.png");
    assert_eq!(screenshot_name(None), "screenshot.png");
}

#[gpui::test]
fn a_picture_asked_for_early_is_taken_once_when_the_view_is_ready(app: &mut TestAppContext) {
    let cx = app.add_empty_window();
    let (ready, taken) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(0)));
    let ask = |cx: &mut gpui::VisualTestContext| {
        let (r, n) = (ready.clone(), taken.clone());
        cx.update(|window, cx| wait_for(move |_| r.get(), window, cx, move |_, _| n.set(n.get() + 1)))
    };
    assert!(ask(cx));
    cx.executor().advance_clock(Duration::from_secs(5));
    assert_eq!(taken.get(), 0);
    ready.set(true);
    for _ in 0..3 {
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
    }
    assert_eq!(taken.get(), 1);
    assert!(!ask(cx), "a ready view is left to the caller");
    assert_eq!(taken.get(), 1);
}

#[test]
fn a_wait_for_a_picture_ends_with_its_document() {
    for closed in [false, true] {
        let mut app = TestAppContext::single();
        let Some((v, _, cx)) = with_bodies(&mut app, crate::files::new_document(), vec![]) else { return };
        let (ready, heard) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(None)));
        let (r, h) = (ready.clone(), heard.clone());
        assert!(cx.update(|window, cx| {
            wait_for_view(&v, move |_| r.get(), window, cx, move |still_open, _, _| h.set(Some(still_open)))
        }));
        match closed {
            true => cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap()),
            false => ready.set(true),
        }
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        assert_eq!(heard.get(), Some(!closed));
    }
}

#[test]
fn a_picture_encodes_as_png() {
    let png = encode_png(&[255, 0, 0, 255, 0, 255, 0, 255], 2, 1).unwrap();
    assert_eq!(&png[1..4], b"PNG");
    assert!(encode_png(&[0; 4], 2, 1).is_err());
}
