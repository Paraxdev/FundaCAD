//! Where a save goes and what it writes, with the save dialog scripted.

use std::path::{Path, PathBuf};

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{dialog, new_document, save, Files};
use crate::overlay::{asking, press, toasts};
use crate::shell::test_app::{open, wait};

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-target-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn widen(files: &Entity<Files>, cx: &mut VisualTestContext) {
    let v = cx.update(|_, cx| files.read(cx).viewport().clone());
    let edit = |d: &mut fundacad_client::Doc| {
        d.insert("parameters".into(), json!({"width": 40.0}));
        Ok(())
    };
    cx.update(|_, cx| v.update(cx, |v, cx| v.edit(edit, cx))).unwrap();
    cx.run_until_parked();
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[gpui::test]
fn a_name_typed_without_its_extension_asks_before_it_replaces_a_file(app: &mut TestAppContext) {
    let dir = scratch("typed");
    let theirs = dir.join("lid.funda");
    std::fs::write(&theirs, "theirs").unwrap();
    let Some((files, _, cx)) = open(app, None) else { return };
    let picks = dialog::script_picks();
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
    assert!(fundacad_format::fnda::looks_like_fnda(&dir.join("cup.funda")), "the dialog came back for another name");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[gpui::test]
fn a_save_that_still_asks_for_its_place_does_not_write_the_document_opened_since(app: &mut TestAppContext) {
    let dir = scratch("opened");
    let Some((files, viewport, cx)) = open(app, None) else { return };
    let picks = dialog::script_picks();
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

/// Settings that empty the temp folder on a schedule take the open document's geometry with it.
#[gpui::test]
fn a_save_brings_geometry_the_session_lost_back_from_the_file(app: &mut TestAppContext) {
    let dir = scratch("lost");
    let blobs = dir.join("blobs");
    std::fs::create_dir_all(&blobs).unwrap();
    let hash = fundacad_format::container::hash_bytes(b"a photo");
    std::fs::write(crate::refimage::blob_path(&blobs, &hash), b"a photo").unwrap();
    let mut doc = new_document();
    let image = json!({
        "id": "r1", "name": "front.png", "image": hash, "mime": "image/png", "px": [4, 4],
        "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "xDir": [1, 0, 0]},
        "at": [0, 0], "width": 10, "rotation": 0, "opacity": 0.5,
    });
    doc.insert(crate::refimage::KEY.into(), json!([image]));
    let path = dir.join("part.funda");
    super::write_as(&path, false, &doc, Some(&blobs), &[]).unwrap();
    let geometry = |doc: &Value| doc[fundacad_format::json_doc::EMBEDDED_GEOMETRY_KEY].clone();
    let kept = geometry(&read(&path));
    assert!(kept.is_object());

    let Some((files, viewport, cx)) = open(app, Some(path.clone())) else { return };
    wait("the document", cx, |cx| viewport.read(cx).doc().is_some());
    let session = cx.update(|_, cx| viewport.read(cx).blob_dir().unwrap().to_path_buf());
    let theirs = crate::refimage::blob_path(&session, &hash);
    assert!(theirs.is_file(), "opening unpacks it");
    std::fs::remove_file(&theirs).unwrap();
    widen(&files, cx);
    cx.update(|window, cx| save(files.clone(), false, window, cx));
    cx.run_until_parked();
    let saved = read(&path);
    assert_eq!(saved["parameters"], json!({"width": 40.0}));
    assert_eq!(geometry(&saved), kept, "the picture was only in the file by then");

    std::fs::remove_file(&theirs).unwrap();
    std::fs::remove_file(&path).unwrap();
    cx.update(|window, cx| save(files.clone(), false, window, cx));
    cx.run_until_parked();
    let told = cx.update(|_, cx| toasts(cx));
    assert!(told.iter().any(|t| t.contains("front.png")), "it is nowhere any more, so the person is told: {told:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[gpui::test]
fn a_save_during_a_save_as_goes_to_the_new_file(app: &mut TestAppContext) {
    let dir = scratch("during");
    let (old, new) = (dir.join("old.funda"), dir.join("new.funda"));
    super::write(&old, &new_document(), None).unwrap();
    let before = std::fs::read(&old).unwrap();
    let Some((files, _, cx)) = open(app, Some(old.clone())) else { return };
    let picks = dialog::script_picks();
    widen(&files, cx);
    picks.try_send(new.clone()).unwrap();
    cx.update(|window, cx| save(files.clone(), true, window, cx));
    while !cx.update(|_, cx| files.read(cx).writing()) {
        assert!(cx.executor().tick());
    }
    cx.update(|window, cx| save(files.clone(), false, window, cx));
    cx.run_until_parked();
    assert_eq!(std::fs::read(&old).unwrap(), before, "Save As was there to keep it");
    assert!(cx.update(|_, cx| files.read(cx).is_at(&new)));
    let saved = fundacad_format::read_document(&new, &dir.join("blobs")).unwrap();
    let saved: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved["parameters"], json!({"width": 40.0}));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[gpui::test]
fn live_replacement_cancels_a_save_dialog_already_open(app: &mut TestAppContext) {
    let dir = scratch("live-dialog");
    let Some((files, viewport, cx)) = open(app, None) else { return };
    let picks = dialog::script_picks();
    cx.update(|window, cx| save(files.clone(), false, window, cx));
    cx.run_until_parked();
    cx.update(|_, cx| {
        viewport.update(cx, |v, cx| {
            v.replace_doc(
                "cap",
                "Open".into(),
                |doc| {
                    doc.insert("parameters".into(), json!({"width": 23.5}));
                    Ok(())
                },
                cx,
            )
            .unwrap()
            .unwrap();
        });
    });
    let target = dir.join("plate.funda");
    picks.try_send(target.clone()).unwrap();
    cx.run_until_parked();
    assert!(!target.exists(), "the dialog belonged to the plate");
    std::fs::remove_dir_all(dir).unwrap();
}

#[gpui::test]
fn live_replacement_cannot_overwrite_a_different_history_in_save_as(app: &mut TestAppContext) {
    let dir = scratch("other-versions");
    let Some((files, viewport, cx)) = open(app, None) else { return };
    let make = |name| {
        let mut doc = new_document();
        crate::home::versions::commit(&mut doc, name, 12).unwrap();
        doc
    };
    cx.update(|_, cx| viewport.update(cx, |v, cx| v.open_doc(make("plate"), cx))).unwrap();
    let picks = dialog::script_picks();
    for ext in ["funda", "fundab"] {
        let target = dir.join(format!("cap.{ext}"));
        super::write(&target, &make("cap"), None).unwrap();
        let original = std::fs::read(&target).unwrap();
        picks.try_send(target.clone()).unwrap();
        cx.update(|window, cx| save(files.clone(), true, window, cx));
        cx.run_until_parked();
        assert!(std::fs::read(&target).unwrap() == original, "Save As replaced the cap's history in {ext}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
