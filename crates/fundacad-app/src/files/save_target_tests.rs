//! Where a save goes, with the save dialog scripted.

use std::path::PathBuf;

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::{dialog, new_document, save, Files};
use crate::overlay::{asking, press, toasts};
use crate::shell::test_app::open;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-target-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn widen(files: &Entity<Files>, cx: &mut VisualTestContext) {
    let v = cx.update(|_, cx| files.read(cx).viewport().clone());
    let edit = |d: &mut fundacad_client::Doc| {
        d.insert("parameters".into(), json!({"width": 40.0}));
        Ok(())
    };
    cx.update(|_, cx| v.update(cx, |v, cx| v.edit(edit, cx))).unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn a_name_typed_without_its_extension_asks_before_it_replaces_a_file(app: &mut TestAppContext) {
    let dir = scratch("typed");
    let theirs = dir.join("lid.funda");
    std::fs::write(&theirs, "theirs").unwrap();
    let Some((files, _, cx)) = open(app, None) else { return };
    let picks = dialog::script_saves();
    for name in ["lid", "cup"] {
        picks.try_send(dir.join(name)).unwrap();
    }
    cx.update(|window, cx| save(files.clone(), false, window, cx));
    cx.run_until_parked();
    let asked = cx.update(|_, cx| asking(cx)).map(|(q, _)| q.to_string());
    assert!(asked.is_some_and(|q| q.contains("lid.funda")), "the dialog only knew the name without its extension");
    cx.update(|window, cx| press(window, cx, "escape"));
    cx.run_until_parked();
    assert_eq!(std::fs::read(&theirs).unwrap(), b"theirs");
    assert!(dir.join("cup.funda").is_file(), "the dialog came back for another name");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[gpui::test]
fn a_save_that_still_asks_for_its_place_does_not_write_the_document_opened_since(app: &mut TestAppContext) {
    let dir = scratch("opened");
    let Some((files, viewport, cx)) = open(app, None) else { return };
    let picks = dialog::script_saves();
    widen(&files, cx);
    cx.update(|window, cx| save(files.clone(), false, window, cx));
    cx.run_until_parked();
    cx.update(|_, cx| viewport.update(cx, |v, cx| v.open_doc(new_document(), cx))).unwrap();
    cx.run_until_parked();
    picks.try_send(dir.join("lid.funda")).unwrap();
    cx.run_until_parked();
    assert!(!dir.join("lid.funda").exists(), "it would hold the other document under the first one's name");
    assert!(!cx.update(|_, cx| toasts(cx)).is_empty(), "the first one was not saved, so it says so");
    std::fs::remove_dir_all(&dir).unwrap();
}
