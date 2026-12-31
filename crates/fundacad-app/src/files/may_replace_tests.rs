use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{TestAppContext, VisualTestContext};

use super::{may_replace, write_whole};
use crate::overlay;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("funda-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn ask(picked: &Path, path: &Path, cx: &mut VisualTestContext) -> Rc<Cell<Option<bool>>> {
    let said = Rc::new(Cell::new(None));
    let (out, picked, path) = (said.clone(), picked.to_owned(), path.to_owned());
    cx.update(|window, cx| {
        window.spawn(cx, async move |cx| out.set(Some(may_replace(&picked, &path, cx).await))).detach();
    });
    cx.run_until_parked();
    said
}

#[test]
fn a_file_the_dialog_did_not_ask_about_is_asked_about() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = overlay::test_window(&mut app);
    let dir = folder("replace");
    let (typed, taken) = (dir.join("bracket"), dir.join("bracket.step"));
    assert_eq!(ask(&typed, &taken, cx).get(), Some(true), "nothing is there yet");
    std::fs::write(&taken, "old").unwrap();
    assert_eq!(ask(&taken, &taken, cx).get(), Some(true), "the dialog asked about this one");

    for (key, yes) in [("escape", false), ("enter", true)] {
        let said = ask(&typed, &taken, cx);
        let (question, _) = cx.read(overlay::asking).expect("asks first");
        assert!(question.contains("bracket.step"), "{question}");
        assert_eq!(said.get(), None);
        if yes {
            cx.update(|window, cx| overlay::press(window, cx, "left"));
        }
        cx.update(|window, cx| overlay::press(window, cx, key));
        cx.run_until_parked();
        assert_eq!(said.get(), Some(yes), "{key}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_failed_write_leaves_the_file_whole_and_nothing_beside_it() {
    let dir = folder("whole");
    let path = dir.join("view.png");
    std::fs::write(&path, "old").unwrap();
    std::fs::hard_link(&path, dir.join("before")).unwrap();
    write_whole(&path, b"new").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    assert_eq!(std::fs::read(dir.join("before")).unwrap(), b"old");
    std::fs::create_dir(dir.join("taken")).unwrap();
    assert!(write_whole(&dir.join("taken"), b"new").is_err());
    let left = |e: std::io::Result<std::fs::DirEntry>| e.unwrap().file_name().to_string_lossy().ends_with(".tmp");
    assert!(!std::fs::read_dir(&dir).unwrap().any(left));
    std::fs::remove_dir_all(&dir).unwrap();
}
