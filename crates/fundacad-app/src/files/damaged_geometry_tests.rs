//! A save while the imported geometry of the document is damaged or cannot be brought back.

use std::path::{Path, PathBuf};

use fundacad_client::Doc;
use fundacad_format::container::{hash_bytes, open_document_checked};
use gpui::TestAppContext;
use serde_json::json;

use super::{dialog, new_document, save, write, Files};
use crate::overlay::notice;
use crate::recovery::store::{write_slot, Envelope};
use crate::refimage::blob_path;
use crate::shell::test_app::{open, wait};

const PHOTO: &[u8] = b"a photo";

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-damaged-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("blobs")).unwrap();
    dir
}

/// A document with a picture, saved at `path`.
fn pictured(dir: &Path, path: &Path) -> (Doc, String) {
    let hash = hash_bytes(PHOTO);
    std::fs::write(blob_path(&dir.join("blobs"), &hash), PHOTO).unwrap();
    let mut doc = new_document();
    let image = json!({
        "id": "r1", "name": "front.png", "image": hash, "mime": "image/png", "px": [4, 4],
        "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "xDir": [1, 0, 0]},
        "at": [0, 0], "width": 10, "rotation": 0, "opacity": 0.5,
    });
    doc.insert(crate::refimage::KEY.into(), json!([image]));
    write(path, &doc, Some(&dir.join("blobs"))).unwrap();
    (doc, hash)
}

/// What a fresh start of the app finds of the picture in the file at `path`.
fn photo_in(path: &Path, hash: &str) -> Option<Vec<u8>> {
    let fresh = path.with_extension("fresh");
    open_document_checked(path, &fresh).unwrap();
    let found = std::fs::read(blob_path(&fresh, hash)).ok();
    let _ = std::fs::remove_dir_all(&fresh);
    found
}

fn save_now(files: &gpui::Entity<Files>, as_new: bool, cx: &mut gpui::VisualTestContext) {
    cx.update(|window, cx| save(files.clone(), as_new, window, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn a_save_never_replaces_geometry_it_cannot_bring_back(app: &mut TestAppContext) {
    let dir = scratch("full");
    let path = dir.join("part.funda");
    let (_, hash) = pictured(&dir, &path);
    let before = std::fs::read(&path).unwrap();
    let Some((files, viewport, cx)) = open(app, Some(path.clone())) else { return };
    wait("the document", cx, |cx| viewport.read(cx).doc().is_some());
    let session = cx.update(|_, cx| viewport.read(cx).blob_dir().unwrap().to_path_buf());
    std::fs::remove_dir_all(&session).unwrap();
    std::fs::write(&session, "no folder can be made here").unwrap();
    super::save_target_tests::widen(&files, cx);

    save_now(&files, false, cx);
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(cx.update(|_, cx| files.read(cx).dirty()));
    let told = cx.update(|_, cx| notice(cx));
    assert!(told.as_ref().is_some_and(|t| t.0.contains("front.png")), "{told:?}");

    let other = dir.join("other.funda");
    dialog::script_picks().try_send(other.clone()).unwrap();
    save_now(&files, true, cx);
    assert!(other.is_file(), "the work itself can still go elsewhere");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    std::fs::remove_file(&session).unwrap();
    assert_eq!(photo_in(&path, &hash).as_deref(), Some(PHOTO));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[gpui::test]
fn a_save_replaces_a_damaged_blob_of_the_session_with_the_one_in_the_file(app: &mut TestAppContext) {
    for name in ["part.funda", "part.fundab"] {
        let dir = scratch("blob");
        let path = dir.join(name);
        let (_, hash) = pictured(&dir, &path);
        let Some((files, viewport, cx)) = open(app, Some(path.clone())) else { return };
        wait("the document", cx, |cx| viewport.read(cx).doc().is_some());
        let session = cx.update(|_, cx| viewport.read(cx).blob_dir().unwrap().to_path_buf());
        std::fs::write(blob_path(&session, &hash), b"a phot0").unwrap();
        super::save_target_tests::widen(&files, cx);
        save_now(&files, false, cx);
        assert!(!cx.update(|_, cx| files.read(cx).dirty()));
        assert_eq!(photo_in(&path, &hash).as_deref(), Some(PHOTO), "{name}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn an_autosave_keeps_the_geometry_of_the_snapshot_before_it() {
    let dir = scratch("slot");
    let (mut doc, hash) = pictured(&dir, &dir.join("part.funda"));
    let blobs = dir.join("blobs");
    let snapshot = dir.join("1-1.funda");
    let autosave = |doc: &Doc| {
        let envelope = Envelope { source: None, saved_at: 1 };
        write_slot(&dir, "1-1", doc, Some(&blobs), &[], &envelope, &Default::default())
    };
    autosave(&doc).unwrap();
    std::fs::remove_file(blob_path(&blobs, &hash)).unwrap();
    doc.insert("parameters".into(), json!({"width": 40.0}));
    autosave(&doc).unwrap();
    assert_eq!(photo_in(&snapshot, &hash).as_deref(), Some(PHOTO));

    let before = std::fs::read(&snapshot).unwrap();
    std::fs::remove_dir_all(&blobs).unwrap();
    std::fs::write(&blobs, "no folder can be made here").unwrap();
    doc.insert("parameters".into(), json!({"width": 50.0}));
    assert!(autosave(&doc).is_err());
    assert_eq!(std::fs::read(&snapshot).unwrap(), before);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_autosave_cannot_turn_a_damaged_new_blob_into_a_missing_one() {
    let dir = scratch("new");
    let (doc, hash) = pictured(&dir, &dir.join("part.funda"));
    let blobs = dir.join("blobs");
    std::fs::write(blob_path(&blobs, &hash), b"damaged").unwrap();
    let envelope = Envelope { source: None, saved_at: 1 };
    assert!(write_slot(&dir, "1-1", &doc, Some(&blobs), &[], &envelope, &Default::default()).is_err());
    assert!(!dir.join("1-1.funda").exists());
    assert_eq!(std::fs::read(blob_path(&blobs, &hash)).unwrap(), b"damaged");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The snapshot before is only worth keeping while it may hold what is missing.
#[test]
fn an_autosave_goes_on_when_neither_the_file_nor_the_snapshot_can_give_the_geometry() {
    let dir = scratch("gone");
    let (mut doc, hash) = pictured(&dir, &dir.join("part.funda"));
    let blobs = dir.join("blobs");
    std::fs::remove_file(blob_path(&blobs, &hash)).unwrap();
    let source = dir.join("damaged.fundab");
    std::fs::write(&source, fundacad_format::fnda::MAGIC).unwrap();
    assert!(open_document_checked(&source, &blobs).is_err());
    for width in [40.0, 50.0] {
        doc.insert("parameters".into(), json!({"width": width}));
        let envelope = Envelope { source: Some(source.clone()), saved_at: 1 };
        write_slot(&dir, "1-1", &doc, Some(&blobs), &[], &envelope, &Default::default()).unwrap();
    }
    let (text, _) = open_document_checked(&dir.join("1-1.funda"), &dir.join("fresh")).unwrap();
    let newest: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(newest["parameters"]["width"], json!(50.0));
    std::fs::remove_dir_all(&dir).unwrap();
}
