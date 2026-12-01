use std::path::Path;

use serde_json::{json, Value};

use super::versions::*;
use fundacad_client::Doc;

fn doc() -> Doc {
    let v = json!({
        "version": 10,
        "parameters": {},
        "features": [{ "id": "now", "type": "box" }],
        "geometry": { "g1": "QUJD" },
        "versions": {
            "objects": {
                "f1": "{\"id\":\"f1\",\"type\":\"box\"}",
                "f2": "{\"id\":\"f2\",\"type\":\"cylinder\"}",
                "r1": "{\"version\":10,\"parameters\":{\"w\":5},\"paramDefs\":{}}"
            },
            "versions": [
                { "id": "v1", "parent": null, "branch": "main", "message": "First", "time": 100, "tree": { "features": ["f1"], "rest": "r1" } },
                { "id": "v2", "parent": "v1", "branch": "main", "message": "", "time": 200, "tree": { "features": ["f1", "f2"], "rest": "r1" } },
                { "id": "v3", "parent": "v1", "branch": "Wide", "message": "Wider", "time": 300, "tree": { "features": ["f2"], "rest": "r1" } },
                { "id": "v4", "parent": "v3", "branch": "alt", "message": "Alt", "time": 400, "tree": { "features": [], "rest": "r1" } }
            ],
            "branches": { "main": "v2", "Wide": "v3", "alt": "v4" },
            "current": "main"
        }
    });
    match v {
        Value::Object(m) => m,
        _ => unreachable!(),
    }
}

fn ids(rows: &[&VersionRow]) -> Vec<String> {
    rows.iter().map(|r| r.id.clone()).collect()
}

fn feature_ids(d: &Doc) -> Vec<&str> {
    d["features"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap()).collect()
}

#[test]
fn a_branch_lists_newest_first_back_through_its_parents() {
    let s = live_summary(&doc());
    assert_eq!(ids(&branch_log(&s, "main")), ["v2", "v1"]);
    assert_eq!(ids(&branch_log(&s, "alt")), ["v4", "v3", "v1"]);
    assert!(branch_log(&s, "nowhere").is_empty());
}

#[test]
fn a_parent_loop_is_listed_once() {
    let mut s = live_summary(&doc());
    s.versions[0].parent = Some("v2".into());
    assert_eq!(ids(&branch_log(&s, "main")), ["v2", "v1"]);
}

#[test]
fn the_current_branch_comes_first_then_the_rest_by_name() {
    let mut s = live_summary(&doc());
    assert_eq!(branch_names(&s), ["main", "alt", "Wide"]);
    s.current = "gone".into();
    assert_eq!(branch_names(&s), ["alt", "main", "Wide"]);
}

#[test]
fn a_document_without_history_lists_nothing() {
    let s = live_summary(&Doc::new());
    assert!(s.versions.is_empty() && branch_names(&s).is_empty());
}

#[test]
fn a_copy_is_named_after_the_file_and_the_version() {
    let p = Path::new("/work/bracket.funda");
    assert_eq!(copy_name(p, "Wider fillet"), "bracket (Wider fillet)");
    assert_eq!(copy_name(p, "  "), "bracket (copy)");
    assert_eq!(copy_name(p, "a/b: c?"), "bracket (ab c)");
    assert_eq!(copy_name(p, &"x".repeat(100)).chars().count(), 60);
}

#[test]
fn a_snapshot_puts_the_features_back_in_order() {
    let d = doc();
    let snap = snapshot_of(&d["versions"], "v2").unwrap();
    assert_eq!(feature_ids(&snap), ["f1", "f2"]);
    assert_eq!(snap["parameters"], json!({ "w": 5 }));
    assert!(!snap.contains_key("versions"));
    assert!(snapshot_of(&d["versions"], "v9").unwrap_err().contains("no version v9"));
}

#[test]
fn a_snapshot_missing_a_feature_is_refused() {
    let mut d = doc();
    d["versions"]["objects"].as_object_mut().unwrap().remove("f2");
    assert!(snapshot_of(&d["versions"], "v3").unwrap_err().contains("missing a feature"));
}

#[test]
fn restore_keeps_the_history_and_the_imported_geometry() {
    let mut d = doc();
    restore(&mut d, "v1").unwrap();
    assert_eq!(feature_ids(&d), ["f1"]);
    assert_eq!(d["parameters"], json!({ "w": 5 }));
    assert_eq!(d["geometry"], json!({ "g1": "QUJD" }));
    assert_eq!(d["versions"]["current"], "main");
    assert_eq!(live_summary(&d).versions.len(), 4);
    assert_eq!(message_of(&d, "v1"), "First");
    assert_eq!(message_of(&d, "v9"), "");
}

#[test]
fn restore_of_an_unknown_version_changes_nothing() {
    let mut d = doc();
    assert!(restore(&mut d, "v9").is_err());
    assert_eq!(d, doc());
    let mut bare = Doc::new();
    assert!(restore(&mut bare, "v1").is_err());
}

#[test]
fn switching_branch_brings_back_its_newest_version() {
    let mut d = doc();
    switch_branch(&mut d, "Wide").unwrap();
    assert_eq!(feature_ids(&d), ["f2"]);
    assert_eq!(current_branch(&d), "Wide");
    assert!(switch_branch(&mut d, "gone").unwrap_err().contains("no branch called gone"));
    assert_eq!(current_branch(&d), "Wide");
}
