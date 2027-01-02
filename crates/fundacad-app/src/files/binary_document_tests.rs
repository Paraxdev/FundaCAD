//! The compact binary document beside the readable one: round trips, the sections this build cannot read, and what a
//! save into a .funda.json asks first.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fundacad_format::container::open_document_full;
use fundacad_format::fnda;
use gpui::{TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{save, write_as, Files};
use crate::overlay;
use crate::shell::test_app::{open, wait};

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-binary-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn documents_in(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().filter_map(Result::ok) {
        let path = entry.path();
        match path.extension().and_then(|e| e.to_str()) {
            _ if path.is_dir() => documents_in(&path, out),
            Some("funda" | "fundab") => out.push(path),
            _ => {}
        }
    }
}

/// The document, its geometry by file name and its foreign sections as a reader of `path` gets them.
type Whole = (Value, BTreeMap<String, Vec<u8>>, Vec<(fnda::Carried, PathBuf)>);

fn whole(path: &Path, dir: &Path) -> Whole {
    let sections = dir.join("sections");
    let file = open_document_full(path, dir, Some(&sections)).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let blobs = std::fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok).filter(|e| e.path().is_file());
    let blobs = blobs.map(|e| (e.file_name().into_string().unwrap(), std::fs::read(e.path()).unwrap())).collect();
    let carried = file.carried.into_iter().map(|c| (c.clone(), sections.join(format!("{}.bin", c.hash)))).collect();
    (serde_json::from_str(&file.document).unwrap(), blobs, carried)
}

#[test]
fn every_fixture_comes_back_whole_from_both_formats() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    documents_in(&root.join("tests/fixtures"), &mut files);
    documents_in(&root.join("examples"), &mut files);
    assert!(files.len() > 15, "{files:?}");
    let dir = scratch("fixtures");
    for (i, file) in files.iter().enumerate() {
        let read = dir.join(format!("{i}"));
        let (mut doc, blobs, carried) = whole(file, &read);
        let version = u64::from(fundacad_core::schema::DOCUMENT_VERSION);
        if doc["version"].as_u64().is_some_and(|v| v > version) {
            doc["version"] = json!(version);
        }
        let text = doc.to_string();
        let mut used = blobs;
        used.retain(|name, _| text.contains(name.trim_end_matches(".bbrep")));
        for (ext, binary) in [("fundab", true), ("funda", true), ("funda.json", false)] {
            let copy = dir.join(format!("{i}.{ext}"));
            write_as(&copy, binary, doc.as_object().unwrap(), Some(&read), &carried).unwrap();
            assert_eq!(fnda::looks_like_fnda(&copy), binary, "{}", file.display());
            let again = whole(&copy, &dir.join(format!("{i}-{ext}")));
            assert_eq!((&again.0, &again.1), (&doc, &used), "{} as .{ext}", file.display());
            assert_eq!(again.2.len(), if binary { carried.len() } else { 0 }, "{}", file.display());
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A binary document with a section of a kind this build does not read.
fn from_the_future(dir: &Path, name: &str) -> PathBuf {
    let section = dir.join("index.bin");
    std::fs::write(&section, b"an index of tomorrow").unwrap();
    let carried = fnda::Carried { kind: 9, name: "futureIndex".into(), hash: String::new() };
    let path = dir.join(name);
    let mut doc = super::new_document();
    doc.insert("parameters".into(), json!({"width": 12.5}));
    write_as(&path, true, &doc, None, &[(carried, section)]).unwrap();
    path
}

fn sections(path: &Path, dir: &Path) -> Vec<(String, Vec<u8>)> {
    let read = whole(path, &dir.join(format!("read-{}", path.extension().unwrap().to_string_lossy())));
    read.2.into_iter().map(|(c, p)| (c.name, std::fs::read(p).unwrap())).collect()
}

fn widen(files: &gpui::Entity<Files>, cx: &mut VisualTestContext) {
    let v = cx.update(|_, cx| files.read(cx).viewport().clone());
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.edit(
                |d| {
                    d.insert("parameters".into(), json!({"width": 40.0}));
                    Ok(())
                },
                cx,
            )
        })
        .unwrap();
    });
    cx.run_until_parked();
    assert!(cx.update(|_, cx| files.read(cx).dirty()));
}

fn save_now(files: &gpui::Entity<Files>, cx: &mut VisualTestContext) {
    let files = files.clone();
    cx.update(|window, cx| save(files, false, window, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn a_binary_document_saves_in_place_and_keeps_what_it_cannot_read(app: &mut TestAppContext) {
    let dir = scratch("in-place");
    let path = from_the_future(&dir, "part.fundab");
    let Some((files, _, cx)) = open(app, Some(path.clone())) else { return };
    widen(&files, cx);
    save_now(&files, cx);
    wait("the save", cx, |cx| !files.read(cx).dirty());
    assert!(fnda::looks_like_fnda(&path));
    assert_eq!(whole(&path, &dir.join("again")).0["parameters"], json!({"width": 40.0}));
    assert_eq!(sections(&path, &dir), [("futureIndex".to_string(), b"an index of tomorrow".to_vec())]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[gpui::test]
fn a_save_as_readable_says_what_it_leaves_out_before_it_writes(app: &mut TestAppContext) {
    let dir = scratch("leaves-out");
    let original = from_the_future(&dir, "part.funda");
    let path = dir.join("part.funda.json");
    let before = std::fs::read(&original).unwrap();
    let Some((files, _, cx)) = open(app, Some(original.clone())) else { return };
    widen(&files, cx);
    let picks = super::dialog::script_picks();
    let save_as = |cx: &mut VisualTestContext| {
        picks.try_send(path.clone()).unwrap();
        cx.update(|window, cx| save(files.clone(), true, window, cx));
        cx.run_until_parked();
    };
    save_as(cx);
    let (question, choices) = cx.update(|_, cx| overlay::asking(cx)).unwrap();
    assert_eq!(
        question,
        "A .funda.json file cannot hold a section (futureIndex) that this version of FundaCAD does not read. A .funda \
         file keeps it."
    );
    assert_eq!(choices, ["Save as .funda", "Save without it", "Cancel"]);
    cx.update(|window, cx| overlay::press(window, cx, "escape"));
    cx.run_until_parked();
    assert_eq!(std::fs::read(&original).unwrap(), before);
    assert!(!path.exists());
    assert!(cx.update(|_, cx| files.read(cx).dirty()));

    save_as(cx);
    cx.update(|window, cx| {
        overlay::press(window, cx, "tab");
        overlay::press(window, cx, "enter");
    });
    wait("the save", cx, |cx| !files.read(cx).dirty());
    assert!(std::fs::read_to_string(&path).unwrap().starts_with('{'));

    widen_again(&files, cx);
    save_now(&files, cx);
    assert!(cx.update(|_, cx| overlay::asking(cx)).is_none(), "told once for a file");
    assert!(!cx.update(|_, cx| files.read(cx).dirty()));
    let _ = std::fs::remove_dir_all(&dir);
}

fn widen_again(files: &gpui::Entity<Files>, cx: &mut VisualTestContext) {
    let v = cx.update(|_, cx| files.read(cx).viewport().clone());
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    cx.run_until_parked();
    assert!(cx.update(|_, cx| files.read(cx).dirty()));
}

#[gpui::test]
fn an_edit_made_while_a_save_writes_stays_unsaved_and_another_file_waits(app: &mut TestAppContext) {
    let dir = scratch("meanwhile");
    let path = from_the_future(&dir, "part.fundab");
    let other = dir.join("other.funda");
    super::write(&other, &super::new_document(), None).unwrap();
    let Some((files, _, cx)) = open(app, Some(path.clone())) else { return };
    widen(&files, cx);
    let started = cx.update(|_, cx| files.update(cx, |f, cx| f.start_write(path.clone(), None, cx)));
    let (mut write, ends) = started.unwrap();
    widen_again(&files, cx);
    cx.update(|window, cx| super::open_recent_path(other, window, cx));
    cx.run_until_parked();
    assert!(cx.update(|_, cx| overlay::asking(cx).is_none() && files.read(cx).is_at(&path)), "it waits for the save");

    let wrote = write.run();
    assert!(cx.update(|window, cx| files.update(cx, |f, cx| f.end_write(write, wrote, window, cx))).unwrap());
    assert!(cx.update(|_, cx| files.read(cx).dirty()));
    assert_eq!(whole(&path, &dir.join("again")).0["parameters"], json!({"width": 40.0}));
    drop(ends);
    cx.run_until_parked();
    assert!(cx.update(|_, cx| overlay::asking(cx)).is_some(), "the edit after the save is asked about");
    let _ = std::fs::remove_dir_all(&dir);
}
