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

pub(super) struct Preparing;
impl gpui::Global for Preparing {}

#[gpui::test]
fn a_wait_for_a_picture_ends_with_its_document(app: &mut TestAppContext) {
    let Some((v, _, cx)) = with_bodies(app, crate::files::new_document(), vec![]) else { return };
    let saving = Rc::new(Cell::new(false));
    cx.update(|window, cx| {
        cx.set_global(Preparing);
        screenshot(&v, saving.clone(), None, window, cx);
    });
    cx.run_until_parked();
    assert!(saving.get(), "the picture should wait for Realtime");
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert!(!saving.get(), "the wait should end without retrying in the next document");
    assert!(cx.update(|_, cx| crate::overlay::toasts(cx).is_empty()));
}

#[test]
fn a_picture_encodes_as_png() {
    let png = encode_png(&[255, 0, 0, 255, 0, 255, 0, 255], 2, 1).unwrap();
    assert_eq!(&png[1..4], b"PNG");
    assert!(encode_png(&[0; 4], 2, 1).is_err());
}

#[gpui::test]
fn a_picture_wait_survives_an_edit_but_ends_on_live_replacement(app: &mut TestAppContext) {
    let Some((v, _, cx)) = with_bodies(app, crate::files::new_document(), vec![]) else { return };
    let saving = Rc::new(Cell::new(false));
    cx.update(|window, cx| {
        cx.set_global(Preparing);
        screenshot(&v, saving.clone(), None, window, cx);
    });
    cx.run_until_parked();
    assert!(saving.get());
    cx.update(|_, cx| {
        let edit = |doc: &mut fundacad_client::Doc| {
            doc.insert("parameters".into(), serde_json::json!({"width": 12.5}));
            Ok(())
        };
        v.update(cx, |v, cx| v.edit(edit, cx)).unwrap().unwrap();
    });
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert!(saving.get(), "an edit left the same document open");
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let new = |doc: &mut fundacad_client::Doc| {
                *doc = crate::files::new_document();
                Ok(())
            };
            v.replace_doc("second", "doc_new".into(), new, cx).unwrap();
            assert_eq!(v.replacement(), Some("second"));
        })
    });
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert!(!saving.get(), "the picture should not wait for the replacement's view");
    assert!(cx.update(|_, cx| crate::overlay::toasts(cx).is_empty()));
}
