use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use fundacad_client::Doc;
use fundacad_format::container::hash_bytes;
use serde_json::json;

use super::{bring_back, hand_out, take_in};
use crate::refimage::blob_path;

fn folders(tag: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-kept-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("session")).unwrap();
    (dir.join("session"), dir.join("store"))
}

/// A bracket, and a material whose look is a picture.
fn doc(part: &str, picture: &str) -> Doc {
    let graph = json!({"nodes": [{"id": "n1", "type": "picture", "params": {"image": picture}}]});
    let doc = json!({
        "features": [{"id": "f1", "type": "import", "name": "bracket", "geom": part}],
        "materials": [{"id": "m1", "name": "Oak", "surfaceGraph": graph}],
    });
    doc.as_object().unwrap().clone()
}

#[test]
fn a_document_hands_its_parts_and_pictures_to_the_shared_store_once() {
    let (session, store) = folders("out");
    let (part, picture) = (hash_bytes(b"a bracket"), hash_bytes(b"some oak"));
    std::fs::write(blob_path(&session, &part), b"a bracket").unwrap();
    std::fs::write(blob_path(&session, &picture), b"some oak").unwrap();
    let go = AtomicBool::new(false);
    hand_out(&doc(&part, &picture), &session, &store, &go);
    assert_eq!(std::fs::read(blob_path(&store, &part)).unwrap(), b"a bracket");
    assert_eq!(std::fs::read(blob_path(&store, &picture)).unwrap(), b"some oak");

    let there = blob_path(&store, &part);
    std::fs::remove_file(&there).unwrap();
    std::fs::write(&there, b"the other").unwrap();
    hand_out(&doc(&part, &picture), &session, &store, &go);
    assert_eq!(std::fs::read(&there).unwrap(), b"the other", "it was copied again");
    std::fs::write(&there, b"half").unwrap();
    hand_out(&doc(&part, &picture), &session, &store, &go);
    assert_eq!(std::fs::read(&there).unwrap(), b"a bracket", "a file that was cut off stays useless");
    std::fs::remove_dir_all(session.parent().unwrap()).unwrap();
}

#[test]
fn a_material_picture_that_is_gone_is_named_by_the_save() {
    let (session, _) = folders("material");
    let (part, picture) = (hash_bytes(b"a bracket"), hash_bytes(b"some oak"));
    std::fs::write(blob_path(&session, &part), b"a bracket").unwrap();
    let names = bring_back(&doc(&part, &picture), Some(&session), &[], &[]).unwrap();
    assert_eq!(names, [crate::i18n::t("shader.node.picture")]);
    std::fs::remove_dir_all(session.parent().unwrap()).unwrap();
}

#[test]
fn parts_of_one_name_are_named_once_by_the_save() {
    let (session, _) = folders("names");
    let part = |i: usize, name: &str| json!({"id": format!("f{i}"), "type": "import", "name": name, "geom": hash_bytes(&[i as u8])});
    let parts: Vec<_> = (0..12).map(|i| part(i, ["lid", "bolt"][i % 2])).collect();
    let doc = json!({"features": parts}).as_object().unwrap().clone();
    assert_eq!(bring_back(&doc, Some(&session), &[], &[]).unwrap(), ["bolt", "lid"]);
    std::fs::remove_dir_all(session.parent().unwrap()).unwrap();
}

#[test]
fn a_picture_only_an_earlier_version_shows_comes_back_from_the_file() {
    let (session, _) = folders("earlier");
    let [part, oak, photo] = [&b"a bracket"[..], b"some oak", b"a photo"].map(hash_bytes);
    for (hash, data) in [(&part, &b"a bracket"[..]), (&oak, b"some oak"), (&photo, b"a photo")] {
        std::fs::write(blob_path(&session, hash), data).unwrap();
    }
    let mut d = doc(&part, &oak);
    let image = json!({"id": "r1", "name": "front.png", "image": photo, "px": [4, 4], "width": 10, "plane": "XY"});
    let rest = json!({"referenceImages": [image], "materials": d.remove("materials")});
    d.insert("versions".into(), json!({"versions": [], "objects": {"rest": rest.to_string()}}));
    let file = session.with_file_name("part.funda");
    crate::files::write(&file, &d, Some(&session)).unwrap();
    for hash in [&oak, &photo] {
        std::fs::remove_file(blob_path(&session, hash)).unwrap();
    }
    assert_eq!(take_in(&d, None, &session, None), ["front.png"], "a material draws without its picture");
    assert!(bring_back(&d, Some(&session), &[], &[&file]).unwrap().is_empty());
    assert!(blob_path(&session, &oak).is_file() && blob_path(&session, &photo).is_file());
    std::fs::remove_dir_all(session.parent().unwrap()).unwrap();
}
