//! Exercise variants through the shipped command, including both file formats.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};

fn run(dir: &Path, args: &[&str], code: i32) -> String {
    let output =
        Command::new(env!("CARGO_BIN_EXE_fundacad-engine")).current_dir(dir).arg("params").args(args).output().unwrap();
    let err = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{args:?}: {err}");
    err.into_owned()
}

fn part() -> Value {
    json!({
        "features": [{"id": "a", "type": "box", "length": 10, "width": 10, "height": 10}],
        "parameters": {"w": 4, "margin": 2, "span": 10},
        "paramDefs": {
            "w": {"expr": "4", "value": 4, "unit": "mm"},
            "margin": {"expr": "2", "value": 2, "unit": "mm"},
            "span": {"expr": "w * 2 + margin", "value": 10, "unit": "mm",
                     "target": {"kind": "feature", "feature": "a", "field": "length"}}
        }
    })
}

#[test]
fn edits_recompute_dependents_and_keep_the_original_and_metadata() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let original = json!({"document": part(), "extra": [1,2]}).to_string();
    fs::write(dir.join("part.funda"), &original).unwrap();
    run(dir, &["part.funda", "--set", "w=6", "--set", "margin=w / 2", "--out", "big.funda"], 0);
    assert!(fundacad_format::fnda::looks_like_fnda(&dir.join("big.funda")));
    let saved: Value =
        serde_json::from_str(&fundacad_format::read_document(&dir.join("big.funda"), dir).unwrap()).unwrap();
    assert_eq!(saved["extra"], json!([1, 2]));
    assert_eq!(saved["document"]["parameters"], json!({"w":6, "margin":3, "span":15}));
    assert_eq!(saved["document"]["paramDefs"]["margin"]["expr"], "w / 2");
    assert_eq!(saved["document"]["features"][0]["length"], 15);
    assert!(!saved["document"]["bodyIds"].as_object().unwrap().is_empty());
    assert!(saved.get("bodyIds").is_none());
    assert_eq!(fs::read_to_string(dir.join("part.funda")).unwrap(), original);
}

#[test]
fn plain_parameters_and_embedded_geometry_survive_a_binary_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let original = json!({
        "features": [], "parameters": {"scale": 1},
        "geometry": {"cf4ab791c62b8d2b2109c90275287816": "YWJj"}
    });
    fs::write(dir.join("part.funda"), original.to_string()).unwrap();
    run(dir, &["part.funda", "--set", "scale=2", "-o", "large.fundab"], 0);
    assert!(fundacad_format::fnda::looks_like_fnda(&dir.join("large.fundab")));
    run(dir, &["large.fundab", "--set", "scale=0.5", "-o", "small.funda.json"], 0);
    let saved: Value = serde_json::from_slice(&fs::read(dir.join("small.funda.json")).unwrap()).unwrap();
    assert_eq!(saved["geometry"], original["geometry"]);
    assert_eq!(saved["parameters"]["scale"], 0.5);
    assert_eq!(saved["paramDefs"]["scale"]["expr"], "0.5");
}

#[test]
fn invalid_arguments_and_existing_destinations_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let original = part().to_string();
    fs::write(dir.join("part.funda"), &original).unwrap();
    fs::write(dir.join("kept.funda"), "keep").unwrap();
    run(dir, &["part.funda", "--set", "w=6"], 2);
    run(dir, &["part.funda", "-o", "new.funda"], 2);
    run(dir, &["part.funda", "-o", "new.funda", "--set", "w="], 2);
    run(dir, &["part.funda", "-o", "new.funda", "--set", "w=1", "--set", "w=2"], 2);
    for dest in ["part.funda", "kept.funda", "new.stl", "new.json"] {
        run(dir, &["part.funda", "--set", "w=6", "--out", dest], 2);
    }
    assert_eq!(fs::read_to_string(dir.join("kept.funda")).unwrap(), "keep");
    assert_eq!(fs::read_to_string(dir.join("part.funda")).unwrap(), original);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
}

#[test]
fn a_bad_edit_or_failed_rebuild_publishes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let mut doc = part();
    fs::write(dir.join("part.funda"), doc.to_string()).unwrap();
    for edit in ["missing=1", "margin=span", "margin=3+"] {
        run(dir, &["part.funda", "--set", "w=6", "--set", edit, "--out", "new.funda"], 1);
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    }
    doc["features"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "f", "type": "fillet", "edges": ["no-such-edge"], "radius": 1}));
    fs::write(dir.join("part.funda"), doc.to_string()).unwrap();
    let err = run(dir, &["part.funda", "--set", "w=6", "--out", "new.funda"], 1);
    assert!(err.contains("rebuild failed at feature f"), "{err}");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}

#[test]
fn sketch_variants_solve_the_final_dimensions_and_preserve_the_original() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let source = json!({
        "parameters": {"width": 10, "span": 5},
        "paramDefs": {
            "width": {"expr":"10", "value":10, "unit":"mm"},
            "span": {"expr":"width / 2", "value":5, "unit":"mm",
                     "target":{"kind":"constraint", "sketch":"s4", "constraint":"c3"}}
        },
        "features":[
            {"id":"s4", "type":"sketch", "plane":"XY", "entities":[
                {"id":"r3", "type":"rectangle", "x":11, "y":-6, "width":5, "height":9, "angle":27,
                 "annotation":{"label":"keep"}}
            ], "constraints":[{"id":"c3", "type":"distance", "line":"r3~0", "value":5}]},
            {"id":"e5", "type":"extrude", "sketch":"s4", "distance":7}
        ]
    });
    let original = source.to_string();
    fs::write(dir.join("part.funda"), &original).unwrap();
    run(dir, &["part.funda", "--set", "width=26", "-o", "variant.funda"], 0);
    let saved: Value =
        serde_json::from_str(&fundacad_format::read_document(&dir.join("variant.funda"), dir).unwrap()).unwrap();
    let entity = &saved["features"][0]["entities"][0];
    assert_eq!(saved["features"][0]["constraints"][0]["value"], 13);
    assert!((entity["width"].as_f64().unwrap() - 13.).abs() < 1e-8);
    assert!((entity["height"].as_f64().unwrap() - 9.).abs() < 1e-8);
    assert_eq!(entity["annotation"], json!({"label":"keep"}));
    assert_eq!(fs::read_to_string(dir.join("part.funda")).unwrap(), original);

    // A relation a snap implied gives way to the new number, as in the app.
    let mut snapped = source.clone();
    snapped["features"][0]["entities"].as_array_mut().unwrap().extend([
        json!({"id":"a","type":"point","x":0,"y":0}),
        json!({"id":"l","type":"line","x1":0,"y1":0,"x2":5,"y2":0}),
        json!({"id":"w","type":"line","x1":5,"y1":-3,"x2":5,"y2":3}),
    ]);
    snapped["features"][0]["constraints"] = json!([
        {"id":"d1","type":"fix","e":"a","p":0}, {"id":"d2","type":"fix","e":"w","p":0},
        {"id":"d3","type":"fix","e":"w","p":1}, {"id":"h1","type":"horizontal","line":"l"},
        {"id":"r1","type":"coincident","e1":"l","p1":0,"e2":"a","p2":0},
        {"id":"r2","type":"pointOnCurve","e":"l","p":1,"curve":"w","soft":true},
        {"id":"c3","type":"distance","line":"l","value":5}
    ]);
    fs::write(dir.join("snapped.funda"), snapped.to_string()).unwrap();
    run(dir, &["snapped.funda", "--set", "width=26", "-o", "loose.funda"], 0);
    let saved: Value =
        serde_json::from_str(&fundacad_format::read_document(&dir.join("loose.funda"), dir).unwrap()).unwrap();
    let left: Vec<_> =
        saved["features"][0]["constraints"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(left, ["d1", "d2", "d3", "h1", "r1", "c3"]);

    // Points at one position are one point to the solver, so a snapped corner refuses instead of opening the outline.
    let mut corner = snapped;
    corner["features"][0]["entities"][3] = json!({"id":"w","type":"line","x1":5,"y1":0,"x2":5,"y2":3});
    corner["features"][0]["constraints"][5] =
        json!({"id":"r2","type":"coincident","e1":"l","p1":1,"e2":"w","p2":0,"soft":true});
    fs::write(dir.join("corner.funda"), corner.to_string()).unwrap();
    let error = run(dir, &["corner.funda", "--set", "width=26", "-o", "torn.funda"], 1);
    assert!(error.contains("sketch s4"), "{error}");
    assert!(!dir.join("torn.funda").exists());

    let mut fixed = source;
    let constraints = fixed["features"][0]["constraints"].as_array_mut().unwrap();
    constraints.extend([json!({"type":"fix","e":"r3","p":0}), json!({"type":"fix","e":"r3","p":1})]);
    fs::write(dir.join("fixed.funda"), fixed.to_string()).unwrap();
    let error = run(dir, &["fixed.funda", "--set", "width=26", "-o", "failed.funda"], 1);
    assert!(error.contains("sketch s4"), "{error}");
    assert!(!dir.join("failed.funda").exists());
    assert_eq!(fs::read_to_string(dir.join("fixed.funda")).unwrap(), fixed.to_string());
}
