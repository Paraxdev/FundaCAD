//! A document behind a phone's file picker, whose original may change or refuse a save.

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::originals::tests::Phone;
use super::originals::HERE;
use super::{open_recent, recent, save, Files};
use crate::overlay;
use crate::shell::test_app::{open, wait};

fn with_width(width: f64) -> Vec<u8> {
    let mut doc = super::new_document();
    doc.insert("parameters".into(), json!({ "width": width }));
    serde_json::to_vec(&doc).unwrap()
}

fn width_in(bytes: &[u8]) -> Value {
    serde_json::from_slice::<Value>(bytes).unwrap()["parameters"]["width"].clone()
}

fn width(files: &Entity<Files>, cx: &mut VisualTestContext) -> Value {
    cx.update(|_, cx| files.read(cx).viewport.read(cx).doc().unwrap()["parameters"]["width"].clone())
}

fn widen(files: &Entity<Files>, to: f64, cx: &mut VisualTestContext) {
    let v = cx.update(|_, cx| files.read(cx).viewport().clone());
    let edit = move |d: &mut fundacad_client::Doc| {
        d.insert("parameters".into(), json!({ "width": to }));
        Ok(())
    };
    cx.update(|_, cx| v.update(cx, |v, cx| v.edit(edit, cx))).unwrap();
    cx.run_until_parked();
}

fn save_now(files: &Entity<Files>, cx: &mut VisualTestContext) {
    let files = files.clone();
    cx.update(|window, cx| save(files, false, window, cx));
    cx.run_until_parked();
}

fn on_phone(name: &str) -> Phone {
    let phone = Phone::new(name, &with_width(12.5));
    HERE.set(Some(phone.originals.clone()));
    phone
}

#[gpui::test]
fn a_recent_document_opens_as_its_original_is_now(app: &mut TestAppContext) {
    let phone = on_phone("app-recent");
    let path = phone.pick();
    phone.change(&with_width(77.0));
    let Some((files, _, cx)) = open(app, None) else { return };
    cx.update(|window, cx| open_recent(files.clone(), path.clone(), window, cx));
    wait("the document", cx, |cx| files.read(cx).is_at(&path));
    assert_eq!(width(&files, cx), json!(77.0));
    assert!(!cx.update(|_, cx| files.read(cx).dirty()));
}

#[gpui::test]
fn work_done_while_a_document_is_fetched_is_not_lost(app: &mut TestAppContext) {
    let phone = on_phone("app-meanwhile");
    let path = phone.pick();
    let Some((files, _, cx)) = open(app, None) else { return };
    let before = *phone.cloud.reads.lock().unwrap();
    cx.update(|window, cx| open_recent(files.clone(), path.clone(), window, cx));
    while *phone.cloud.reads.lock().unwrap() == before {
        assert!(cx.executor().tick());
    }
    widen(&files, 40.0, cx);
    assert!(cx.update(|_, cx| overlay::asking(cx)).is_some());
    assert_eq!(width(&files, cx), json!(40.0));
}

#[gpui::test]
fn a_save_the_original_refuses_leaves_the_document_unsaved(app: &mut TestAppContext) {
    let phone = on_phone("app-refused");
    let path = phone.pick();
    let Some((files, _, cx)) = open(app, Some(path.clone())) else { return };
    widen(&files, 40.0, cx);
    phone.refuse(Some("no space left"));
    save_now(&files, cx);
    assert!(cx.update(|_, cx| files.read(cx).dirty()));
    assert_eq!(
        cx.update(|_, cx| overlay::notice(cx)).unwrap().0,
        "part.funda could not be written to its place: no space left. This device has the only copy, save again or \
         use Save As."
    );
    assert_eq!(width_in(&std::fs::read(&path).unwrap()), json!(40.0), "the work itself is kept");
    assert!(cx.update(|_, cx| recent::list(cx)).iter().any(|r| r.path == path));

    phone.refuse(None);
    save_now(&files, cx);
    assert!(!cx.update(|_, cx| files.read(cx).dirty()));
    assert_eq!(width_in(&phone.original()), json!(40.0));
}

#[gpui::test]
fn a_document_whose_last_save_was_refused_opens_as_unsaved(app: &mut TestAppContext) {
    let phone = on_phone("app-unsent");
    let path = phone.pick();
    phone.refuse(Some("offline"));
    let newer = with_width(40.0);
    super::originals::save(&path, || std::fs::write(&path, &newer).map_err(|e| e.to_string())).unwrap_err();
    let Some((files, _, cx)) = open(app, Some(path)) else { return };
    assert_eq!(width(&files, cx), json!(40.0));
    assert!(cx.update(|_, cx| files.read(cx).dirty()));
}

#[gpui::test]
fn a_save_over_a_newer_original_asks_first(app: &mut TestAppContext) {
    let phone = on_phone("app-over");
    let path = phone.pick();
    let Some((files, _, cx)) = open(app, Some(path)) else { return };
    widen(&files, 40.0, cx);
    let theirs = with_width(77.0);
    phone.change(&theirs);
    save_now(&files, cx);
    let (question, choices) = cx.update(|_, cx| overlay::asking(cx)).unwrap();
    assert_eq!(question, "part.funda was changed somewhere else since you opened it.");
    assert_eq!(choices, ["Save as a copy", "Replace those changes", "Cancel"]);
    cx.update(|window, cx| overlay::press(window, cx, "escape"));
    cx.run_until_parked();
    assert_eq!(phone.original(), theirs);
    assert!(cx.update(|_, cx| files.read(cx).dirty()));

    save_now(&files, cx);
    for key in ["right", "enter"] {
        cx.update(|window, cx| overlay::press(window, cx, key));
    }
    cx.run_until_parked();
    assert_eq!(width_in(&phone.original()), json!(40.0));
    assert!(!cx.update(|_, cx| files.read(cx).dirty()));
}

#[gpui::test]
fn a_save_over_a_plain_file_another_program_changed_asks_first(app: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-plain-over", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("part.funda");
    std::fs::write(&path, with_width(12.5)).unwrap();
    let Some((files, _, cx)) = open(app, Some(path.clone())) else { return };
    let asks = |cx: &mut VisualTestContext| cx.update(|_, cx| overlay::asking(cx)).is_some();
    let later = |bytes: &[u8]| {
        std::fs::write(&path, bytes).unwrap();
        let at = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
    };
    widen(&files, 40.0, cx);
    later(&std::fs::read(&path).unwrap());
    save_now(&files, cx);
    assert!(!asks(cx), "only its time changed");
    assert_eq!(width_in(&std::fs::read(&path).unwrap()), json!(40.0));
    widen(&files, 41.0, cx);
    save_now(&files, cx);
    assert!(!asks(cx), "this app wrote it last");

    widen(&files, 42.0, cx);
    let theirs = with_width(77.0);
    let at = std::fs::metadata(&path).unwrap().modified().unwrap();
    let mut same_size = theirs.clone();
    same_size.resize(std::fs::metadata(&path).unwrap().len() as usize, b' ');
    std::fs::write(&path, &same_size).unwrap();
    std::fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
    save_now(&files, cx);
    assert!(asks(cx), "a sync can keep the file time and size");
    let newer = with_width(86.0);
    later(&newer);
    for key in ["right", "enter"] {
        cx.update(|window, cx| overlay::press(window, cx, key));
    }
    cx.run_until_parked();
    assert!(asks(cx), "Replace only agreed to the change the question was about");
    cx.update(|window, cx| overlay::press(window, cx, "escape"));
    cx.run_until_parked();
    assert_eq!(std::fs::read(&path).unwrap(), newer);
    later(&theirs);
    save_now(&files, cx);
    assert!(asks(cx));
    cx.update(|window, cx| overlay::press(window, cx, "escape"));
    cx.run_until_parked();
    assert_eq!(std::fs::read(&path).unwrap(), theirs);
    assert!(cx.update(|_, cx| files.read(cx).dirty()));

    std::fs::remove_file(&path).unwrap();
    save_now(&files, cx);
    assert!(!asks(cx), "there is nothing left to replace");
    assert_eq!(width_in(&std::fs::read(&path).unwrap()), json!(42.0));
    std::fs::remove_dir_all(&dir).unwrap();
}
