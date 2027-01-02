use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gpui::TestAppContext;

use super::capture::*;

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
fn a_picture_encodes_as_png() {
    let png = encode_png(&[255, 0, 0, 255, 0, 255, 0, 255], 2, 1).unwrap();
    assert_eq!(&png[1..4], b"PNG");
    assert!(encode_png(&[0; 4], 2, 1).is_err());
}

#[gpui::test]
fn a_failed_picture_never_asks_files_to_replace_the_original(app: &mut TestAppContext) {
    use crate::files::dialog::{script_picks, ExportFile};

    let destination = ExportFile::stage("saved.png").unwrap();
    std::fs::write(destination.path(), b"original").unwrap();
    let picks = script_picks();
    picks.try_send(destination.path().to_owned()).unwrap();
    let file = ExportFile::stage("picture.png").unwrap();
    let temp = file.path().to_owned();
    let (tx, rx) = std::sync::mpsc::channel();
    app.update(|cx| {
        write_png(file, || Err("read failed".into()), (3, 5), cx, move |result, _| tx.send(result).unwrap());
    });
    app.run_until_parked();
    assert_eq!(rx.try_recv().unwrap(), Some(Err("read failed".into())));
    assert_eq!(picks.len(), 1);
    assert_eq!(std::fs::read(destination.path()).unwrap(), b"original");
    assert!(!temp.parent().unwrap().exists());
}
