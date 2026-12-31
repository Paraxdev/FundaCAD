//! A field a built-in feature does not read is named in a build diagnostic,
//! so a misspelt `bodies` does not quietly move the active body.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

fn rebuild(doc: &Value) -> Rebuild {
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("parses");
    builder::rebuild(&typed, doc, &NoWatch).expect("not cancelled")
}

fn unread(r: &Rebuild) -> Vec<(String, String)> {
    r.diagnostics
        .iter()
        .filter(|d| d["kind"] == "unreadFields")
        .map(|d| (d["feature_id"].as_str().unwrap_or("").to_owned(), d["reason"].as_str().unwrap_or("").to_owned()))
        .collect()
}

#[test]
fn a_move_with_targets_says_the_field_is_ignored() {
    let r = rebuild(&json!({"features": [
        {"id": "b1", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "b2", "type": "box", "length": 4, "width": 4, "height": 4},
        {"id": "mv", "type": "move", "dx": 20, "targets": ["body1"], "note": 1},
    ]}));
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    assert_eq!(
        unread(&r),
        vec![("mv".to_owned(), "a move has no fields \"targets\", \"note\", the build ignores them".to_owned())]
    );
    let d = r.diagnostics.iter().find(|d| d["kind"] == "unreadFields").expect("one");
    assert_eq!(d["lossy"], false, "an advisory, not a selector note");
}

#[test]
fn one_unread_field_reads_in_the_singular() {
    let r = rebuild(&json!({"features": [
        {"id": "b1", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "sc", "type": "scale", "factor": 2, "targets": ["body1"]},
    ]}));
    assert_eq!(
        unread(&r),
        vec![("sc".to_owned(), "a scale has no field \"targets\", the build ignores it".to_owned())]
    );
}

#[test]
fn a_kind_that_starts_with_a_vowel_reads_an() {
    let r = rebuild(&json!({"features": [
        {"id": "s1", "type": "sketch", "plane": "XY",
         "entities": [{"type": "rectangle", "width": 10, "height": 10, "x": 0, "y": 0}]},
        {"id": "e1", "type": "extrude", "sketch": "s1", "distance": 5, "operation": "new", "futureFlag": true},
    ]}));
    assert_eq!(
        unread(&r),
        vec![("e1".to_owned(), "an extrude has no field \"futureFlag\", the build ignores it".to_owned())]
    );
}

#[test]
fn a_name_an_inactive_feature_and_a_plugin_feature_say_nothing() {
    let r = rebuild(&json!({"features": [
        {"id": "b1", "type": "box", "length": 10, "width": 10, "height": 10, "name": "Base"},
        {"id": "off", "type": "move", "dx": 5, "targets": ["body1"], "activeWhen": 0},
        {"id": "pl", "type": "somePlugin.widget", "size": 3},
    ]}));
    assert_eq!(unread(&r), Vec::<(String, String)>::new());
}

#[test]
fn the_diagnostic_does_not_change_the_geometry() {
    let with = rebuild(&json!({"features": [
        {"id": "b1", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "mv", "type": "move", "dx": 20, "targets": ["body1"]},
    ]}));
    let without = rebuild(&json!({"features": [
        {"id": "b1", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "mv", "type": "move", "dx": 20},
    ]}));
    let bbox = |r: &Rebuild| fundacad_geom::kernel::bbox(&r.bodies[0].shape).expect("a box");
    assert_eq!(bbox(&with), bbox(&without));
    assert!(unread(&without).is_empty());
}

fn unknown_options(r: &Rebuild) -> Vec<(&str, &str)> {
    r.diagnostics
        .iter()
        .filter(|d| d["code"] == "unknownOption")
        .map(|d| (d["feature_id"].as_str().unwrap_or(""), d["reason"].as_str().unwrap_or("")))
        .collect()
}

#[test]
fn an_option_value_from_a_newer_build_is_named_and_the_default_builds() {
    let doc = |continuity: &str, chamfer: &str, extent: &str, style: &str| {
        json!({"features": [
            {"id": "b1", "type": "box", "length": 40, "width": 40, "height": 10},
            {"id": "ro", "type": "fillet", "edges": {"kind": "edge", "by": "axis", "axis": "Z"}, "radius": 3,
             "sizeType": "radius", "continuity": continuity},
            {"id": "ch", "type": "chamfer", "edges": {"kind": "edge", "by": "all"}, "distance": 0.5,
             "chamferType": chamfer, "activeWhen": 0},
            {"id": "ho", "type": "hole", "points": [[0, 0, 5]], "face": {"kind": "face", "by": "axis", "axis": "Z"},
             "holeType": "simple", "standard": "custom", "diameter": 5, "depth": 4, "extent": extent},
            {"id": "sk", "type": "sketch", "plane": "XY", "entities": [
                {"type": "text", "text": "A", "height": 5, "style": style, "align": "left"},
                {"type": "text", "text": "B", "height": 5, "style": style}]},
        ]})
    };
    let known = rebuild(&doc("G1", "equal", "blind", "regular"));
    assert_eq!(unknown_options(&known), []);
    let newer = rebuild(&doc("G4", "angled", "upToNext", "black"));
    let ids: Vec<&str> = unknown_options(&newer).iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, ["ro", "ho", "sk"], "one note each, and none for a step that is switched off");
    assert_eq!(
        unknown_options(&newer)[0].1,
        "this FundaCAD does not know the value \"G4\" of \"continuity\" and builds with G1 instead, a newer one may \
         build it differently"
    );
    let volumes = [&known, &newer].map(|r| fundacad_geom::kernel::volume(&r.bodies[0].shape));
    assert!((volumes[0] - volumes[1]).abs() < 1e-6, "{volumes:?}");
}

#[test]
fn a_freeform_result_from_a_newer_build_is_named_and_a_solid_is_built() {
    let faces = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
    let points = [[0, 0, 0], [9, 0, 0], [9, 8, 0], [0, 8, 0], [0, 0, 7], [9, 0, 7], [9, 8, 7], [0, 8, 7]];
    let doc = |result: &str| json!({"features": [{"id": "fr", "type": "freeform", "points": points, "faces": faces, "result": result}]});
    assert_eq!(unknown_options(&rebuild(&doc("surface"))), []);
    let newer = rebuild(&doc("shell"));
    let notes = unknown_options(&newer);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].1.contains("\"shell\" of \"result\" and builds with solid"), "{notes:?}");
    assert!(fundacad_geom::kernel::volume(&newer.bodies[0].shape) > 1.0);
}
