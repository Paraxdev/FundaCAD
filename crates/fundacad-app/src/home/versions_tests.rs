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

fn obj(v: Value) -> Doc {
    v.as_object().unwrap().clone()
}

fn part() -> Doc {
    obj(json!({
        "version": fundacad_core::schema::DOCUMENT_VERSION,
        "parameters": { "w": 5 },
        "paramDefs": { "w": { "expr": "5", "value": 5, "unit": "mm" } },
        "features": [{ "id": "f1", "type": "box", "width": 10.0 }, { "id": "f2", "type": "fillet" }],
        "bodyIds": {}
    }))
}

#[test]
fn the_store_names_its_objects_as_the_first_app_does() {
    // From FundaCAD 1's contentHash and JSON.stringify.
    for (text, hash) in [
        ("", "811c9dc5010001930"),
        (r#"{"id":"f1","type":"box"}"#, "b5f40f1abce1cb5f18"),
        ("Größe 🔩", "18d59cf865e59da38"),
    ] {
        assert_eq!(content_hash(text), hash);
    }
    let numbers = json!([1.0, 0.1, 1e-7, 1.5e21, -0.0, 123456789.25, 1e20, 7, "a\"b"]);
    assert_eq!(js_text(&numbers), r#"[1,0.1,1e-7,1.5e+21,0,123456789.25,100000000000000000000,7,"a\"b"]"#);
}

#[test]
fn a_saved_version_comes_back_whole_and_a_second_save_without_a_change_adds_none() {
    let mut d = part();
    assert_eq!(commit(&mut d, "First", 100), Ok(true));
    assert_eq!(commit(&mut d, "Again", 200), Ok(false));
    d.insert("bodyIds".into(), json!({ "f1": ["body1"] }));
    d.insert("sectionView".into(), json!({ "on": true }));
    assert_eq!(commit(&mut d, "Built", 250), Ok(false), "what a build or the view writes is no change");

    d["features"].as_array_mut().unwrap()[0]["width"] = json!(12);
    d["features"].as_array_mut().unwrap().push(json!({ "id": "f3", "type": "shell" }));
    d["paramDefs"]["w"]["expr"] = json!("6");
    let since = changes_since(&d).unwrap();
    assert_eq!((since.added.as_slice(), since.changed.as_slice()), (&["f3".to_string()][..], &["f1".to_string()][..]));
    assert!(since.settings && !since.order && since.removed.is_empty());
    assert_eq!(commit(&mut d, "", 300), Ok(true));

    let s = live_summary(&d);
    let log = branch_log(&s, "main");
    assert_eq!(log.iter().map(|v| (v.message.as_str(), v.time)).collect::<Vec<_>>(), [("", 300.), ("First", 100.)]);
    let first = log[1].id.clone();
    assert_eq!(changes_in(&d, &log[0].id, Some(&first)).0, since);
    restore(&mut d, &first).unwrap();
    assert_eq!(js_text(&d["features"]), js_text(&part()["features"]));
    assert_eq!(d["features"][0]["width"].as_f64(), Some(10.));
}

#[test]
fn the_list_counts_changes_without_reading_the_steps_both_versions_share() {
    let steps = |ids: &[(&str, i64)]| json!(ids.iter().map(|(id, w)| json!({"id": id, "w": w})).collect::<Vec<_>>());
    let mut d = part();
    let states: [&[(&str, i64)]; 4] = [
        &[("f1", 1), ("f2", 1), ("f3", 1)],
        &[("f1", 1), ("f3", 2), ("f2", 1), ("f4", 1)],
        &[("f4", 1), ("f3", 2)],
        &[("f4", 1), ("f3", 2)],
    ];
    for (n, ids) in states.into_iter().enumerate() {
        d.insert("features".into(), steps(ids));
        d.insert("materials".into(), json!({ "m": n / 3 }));
        assert_eq!(commit(&mut d, "", n as u64), Ok(true));
    }
    let count = |d: &Diff| (d.added.len(), d.changed.len(), d.removed.len(), d.order, d.settings);
    let s = live_summary(&d);
    let told: Vec<_> = s.versions.iter().map(|v| count(&counts_in(&d, &v.id, v.parent.as_deref()))).collect();
    let whole: Vec<_> = s.versions.iter().map(|v| count(&changes_in(&d, &v.id, v.parent.as_deref()).0)).collect();
    assert_eq!(told, whole);
    let want = [(3, 0, 0, false, false), (1, 1, 0, true, false), (0, 0, 2, true, false), (0, 0, 0, false, true)];
    assert_eq!(told, want);
}

#[test]
fn a_branch_starts_at_the_version_it_is_named_from_and_keeps_its_own_versions() {
    let mut d = part();
    commit(&mut d, "First", 100).unwrap();
    let first = live_summary(&d).versions[0].id.clone();
    d["features"].as_array_mut().unwrap().pop();
    commit(&mut d, "Second", 200).unwrap();

    let s = live_summary(&d);
    assert_eq!(branch_name(&s, "  round  lid "), Ok("round-lid".into()));
    assert!(branch_name(&s, " ").is_err() && branch_name(&s, "main").unwrap_err().contains("main"));
    start_branch(&mut d, "round-lid", &first).unwrap();
    assert_eq!(feature_ids(&d), ["f1", "f2"]);
    d["features"].as_array_mut().unwrap().swap(0, 1);
    assert!(changes_since(&d).unwrap().order);
    commit(&mut d, "Turned", 300).unwrap();
    let s = live_summary(&d);
    let told = |b: &str| branch_log(&s, b).iter().map(|v| v.message.clone()).collect::<Vec<_>>();
    assert_eq!(
        (told("round-lid"), told("main")),
        (vec!["Turned".into(), "First".into()], vec!["Second".into(), "First".into()])
    );
    assert!(start_branch(&mut d, "x", "nowhere").is_err() && !branch_names(&live_summary(&d)).contains(&"x".into()));
}

#[test]
fn a_document_kept_from_before_a_save_does_not_take_the_version_away() {
    let mut now = part();
    commit(&mut now, "First", 100).unwrap();
    let older = now.clone();
    let first = live_summary(&now).versions[0].id.clone();
    start_branch(&mut now, "lid", &first).unwrap();
    now["features"].as_array_mut().unwrap().pop();
    commit(&mut now, "Second", 200).unwrap();
    let mut light = older.clone();
    lighten(&mut light);
    for stale in [older, light, part()] {
        let mut d = stale.clone();
        keep_history(&mut d, &now);
        assert_eq!(d[REPO]["versions"], now[REPO]["versions"]);
        assert_eq!((&d["features"], branch_names(&live_summary(&d)).len()), (&stale["features"], 2));
    }
    let mut grown = now.clone();
    grown.insert("features".into(), json!([]));
    assert_eq!(commit(&mut grown, "Third", 300), Ok(true));
    let was = grown.clone();
    keep_history(&mut grown, &now);
    assert_eq!(grown, was);
}

#[test]
fn a_newer_apps_history_is_left_as_it_is() {
    let mut d = part();
    let later = json!({ "format": 9, "packs": ["AAAA"], "versions": { "v1": {} } });
    d.insert(REPO.into(), later.clone());
    assert!(unread(&d));
    assert!(commit(&mut d, "Mine", 100).is_err());
    assert_eq!(d[REPO], later);
    for empty in [json!(null), json!({}), json!({ "objects": {}, "versions": [], "branches": {}, "current": "main" })] {
        d.insert(REPO.into(), empty);
        assert!(!unread(&d));
    }
    assert_eq!(commit(&mut d, "Mine", 100), Ok(true));
}

#[test]
fn a_version_without_its_settings_is_refused() {
    let mut d = doc();
    d["versions"]["objects"].as_object_mut().unwrap().remove("r1");
    let was = d.clone();
    assert_eq!(restore(&mut d, "v1"), Err(crate::i18n::tr!("versions.error.missingSettings", id = "v1")));
    assert!(switch_branch(&mut d, "Wide").is_err());
    assert_eq!(d, was);
    assert_eq!(counts_in(&d, "v2", Some("v1")).added, ["f2"]);
}

#[test]
fn an_old_version_numbers_its_bodies_as_it_did_when_it_was_saved() {
    let mut d = doc();
    d["versions"]["objects"]["r1"] = json!("{\"version\":8,\"parameters\":{}}");
    d.insert("bodyIds".into(), json!({ "f1:0": "body7" }));
    restore(&mut d, "v1").unwrap();
    assert_eq!(d["bodyIds"], Value::Null);
}

#[test]
fn a_branch_that_cannot_start_leaves_no_branch() {
    let mut d = doc();
    d["versions"]["objects"].as_object_mut().unwrap().remove("f1");
    let was = d.clone();
    assert!(start_branch(&mut d, "lid", "v1").is_err());
    assert_eq!(d, was);
}

#[test]
fn a_history_with_one_unreadable_list_is_never_saved_over() {
    for (part, later) in [("objects", json!(["packed"])), ("branches", json!([["main", "v2"]]))] {
        let mut d = doc();
        d["versions"][part] = later;
        let was = d.clone();
        assert!(commit(&mut d, "Mine", 500).is_err(), "{part}");
        assert_eq!(d, was);
    }
}
