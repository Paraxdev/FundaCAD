//! Where a save goes and what it writes, with the save dialog scripted.

use std::path::{Path, PathBuf};

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{dialog, new_document, save, write, Files};
use crate::overlay::{asking, press, toasts};
use crate::shell::test_app::{open, wait};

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

fn read(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[gpui::test]
fn a_picker_moves_a_finished_document_and_cancel_keeps_the_edits(app: &mut TestAppContext) {
    let Some((files, _, cx)) = open(app, None) else { return };
    let dir = scratch("move");
    let chosen = dir.join("lid.funda");
    std::fs::write(&chosen, "theirs").unwrap();
    widen(&files, cx);
    for cancel in [true, false] {
        let current = files.clone();
        let staged = dir.join("ready.funda");
        let to = chosen.clone();
        cx.update(|window, cx| {
            window
                .spawn(cx, async move |cx| {
                    let saved = super::write_now(&current, staged, cx, async |path| {
                        assert_eq!(read(path)["parameters"], json!({"width": 40.0}));
                        if cancel {
                            return None;
                        }
                        std::fs::rename(path, &to).unwrap();
                        Some(to.clone())
                    })
                    .await;
                    assert_ne!(saved, cancel);
                })
                .detach();
        });
        cx.run_until_parked();
        if cancel {
            assert_eq!(std::fs::read(&chosen).unwrap(), b"theirs");
            cx.update(|_, cx| {
                assert!(files.read(cx).dirty());
                assert!(!files.read(cx).writing());
                assert!(files.read(cx).path().is_none());
            });
        }
    }
    assert_eq!(read(&chosen)["parameters"], json!({"width": 40.0}));
    cx.update(|_, cx| {
        assert_eq!(files.read(cx).path(), Some(chosen.as_path()));
        assert!(!files.read(cx).dirty());
    });
    std::fs::remove_dir_all(&dir).unwrap();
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
    assert!(dir.join("cup.funda").is_file(), "the dialog came back for another name");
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
    write(&path, &doc, Some(&blobs)).unwrap();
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
