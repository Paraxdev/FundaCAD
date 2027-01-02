//! The server over a real pipe to a real client, since stray stdout writes, replies to notifications and tools
//! that fail instead of returning isError only show at the protocol. The geometry group spawns the engine.

mod common;

use std::collections::BTreeMap;

use common::{env, Mcp, ToolReply};
use serde_json::{json, Value};

fn drive(steps: &[(&str, Value)]) -> Vec<ToolReply> {
    let cwd = std::env::temp_dir();
    drive_in(&cwd, steps)
}

fn drive_in(cwd: &std::path::Path, steps: &[(&str, Value)]) -> Vec<ToolReply> {
    let mut mcp = Mcp::start(&BTreeMap::new(), cwd);
    steps.iter().map(|(name, args)| mcp.call(name, args.clone())).collect()
}

fn one(name: &str, args: Value) -> ToolReply {
    drive(&[(name, args)]).remove(0)
}

#[test]
fn the_server_initializes_and_lists_its_tools() {
    let mut mcp = Mcp::start(&BTreeMap::new(), &std::env::temp_dir());
    let tools = mcp.tools();
    let names: Vec<&str> = tools.iter().filter_map(|t| t.get("name").and_then(Value::as_str)).collect();
    for want in ["schema", "build", "inspect", "measure", "view", "feature_add", "param_set", "doc_save"] {
        assert!(names.contains(&want), "{want} is not offered: {names:?}");
    }
    for t in &tools {
        let name = t["name"].as_str().unwrap_or_default();
        assert!(t.get("description").and_then(Value::as_str).is_some_and(|d| !d.is_empty()), "{name}");
        assert_eq!(t["inputSchema"]["type"], json!("object"), "{name}");
        for req in t["inputSchema"]["required"].as_array().map_or(&[][..], Vec::as_slice) {
            let key = req.as_str().unwrap_or_default();
            assert!(t["inputSchema"]["properties"].get(key).is_some(), "{name}: {key}");
        }
    }
}

#[test]
fn a_notification_gets_no_reply() {
    // Answering a notification desynchronises every reply after it. `Mcp::start` sends `initialized`,
    // so the first tool call coming back right is the assertion.
    let r = one("schema", json!({"type": "box"}));
    assert!(!r.is_error && r.text.contains("box"));
}

#[test]
fn an_unknown_tool_is_an_is_error_result_and_not_a_crash() {
    let r = one("no_such_tool", json!({}));
    assert!(r.is_error && r.text.contains("no_such_tool"), "{}", r.text);
}

#[test]
fn a_tool_that_fails_comes_back_as_is_error_with_the_reason() {
    let r = one("feature_add", json!({"feature": {"nope": 1}}));
    assert!(r.is_error && r.text.contains("type"), "{}", r.text);
}

#[test]
fn the_server_survives_a_failed_call_and_keeps_answering() {
    // The property that makes isError worth having: the session continues.
    let rs = drive(&[
        ("feature_add", json!({"feature": {}})),
        ("feature_add", json!({"feature": {"type": "box", "length": 1, "width": 1, "height": 1}})),
        ("doc_get", json!({})),
    ]);
    assert!(rs[0].is_error);
    assert!(!rs[1].is_error, "{}", rs[1].text);
    assert!(rs[2].text.contains("bx1"), "{}", rs[2].text);
}

#[test]
fn an_argument_the_tool_does_not_take_is_refused_by_name() {
    let rs = drive(&[("doc_get", json!({"feature_only": true})), ("doc_get", json!({"features_only": true}))]);
    assert!(rs[0].is_error, "{}", rs[0].text);
    assert!(rs[0].text.contains("'feature_only'"), "{}", rs[0].text);
    assert!(rs[0].text.contains("'features_only'"), "{}", rs[0].text);
    assert!(!rs[1].is_error, "{}", rs[1].text);
}

#[test]
fn a_document_round_trips_through_a_file() {
    let tmp = tempfile::tempdir().expect("a temp dir");
    let path = tmp.path().join("part.funda");
    let path_text = path.to_string_lossy().replace('\\', "/");
    let rs = drive(&[
        ("param_set", json!({"name": "h", "expr": 12})),
        (
            "feature_add",
            json!({"feature": {"id": "bx1", "type": "box", "length": 40, "width": 30,
                               "height": "h"}}),
        ),
        ("doc_save", json!({"path": path_text})),
    ]);
    for r in &rs {
        assert!(!r.is_error, "{}", r.text);
    }
    let doc: Value =
        serde_json::from_str(&fundacad_format::read_document(&path, tmp.path()).expect("it was saved")).expect("JSON");
    assert_eq!(doc["features"][0]["height"], json!("h"), "the parameter reference was flattened");
    assert_eq!(doc["parameters"]["h"], json!(12.0), "the derived cache the engine reads is missing");
    assert_eq!(doc["paramDefs"]["h"]["expr"], json!("12"));

    let back =
        drive(&[("doc_open", json!({"path": path.to_string_lossy().replace('\\', "/")})), ("doc_get", json!({}))]);
    assert!(!back[0].is_error, "{}", back[0].text);
    assert!(back[1].text.contains("bx1"));
}

#[test]
fn a_relative_path_lands_where_the_caller_is_standing() {
    // A relative path resolves against the SERVER's working directory, so a part saved from an agent's scratch
    // directory once landed in the repository while the reply echoed the relative path.
    let tmp = tempfile::tempdir().expect("a temp dir");
    let rs = drive_in(
        tmp.path(),
        &[
            (
                "feature_add",
                json!({"feature": {"id": "bx1", "type": "box", "length": 4, "width": 4,
                                   "height": 4}}),
            ),
            ("doc_save", json!({"path": "part.funda"})),
        ],
    );
    let last = rs.last().expect("two steps");
    assert!(!last.is_error, "{}", last.text);
    let landed = tmp.path().join("part.funda");
    assert!(landed.exists(), "not in the caller's directory");
    // and the reply says WHERE, so a caller never has to go looking
    assert!(last.text.contains(&landed.to_string_lossy().into_owned()), "{}", last.text);
}

#[test]
fn a_refused_edit_leaves_the_document_alone() {
    let rs = drive(&[
        (
            "feature_add",
            json!({"feature": {"id": "bx1", "type": "box", "length": 1, "width": 1,
                               "height": 1}}),
        ),
        ("feature_add", json!({"feature": {"id": "bx1", "type": "sphere", "radius": 2}})),
        ("doc_get", json!({"features_only": true})),
    ]);
    assert!(rs[1].is_error, "{}", rs[1].text);
    let doc: Value = serde_json::from_str(&rs[2].text).expect("doc_get is JSON");
    assert_eq!(doc["features"].as_array().map(Vec::len), Some(1));
    assert_eq!(doc["features"][0]["type"], json!("box"));
}

#[test]
fn an_expression_in_a_feature_field_is_named_as_such() {
    // The mistake that looks like it ought to work. The app evaluates
    // expressions in the parameter table and writes numbers into fields, so a
    // field holds a number or a bare parameter NAME.
    let rs = drive(&[
        ("param_set", json!({"name": "d", "expr": 20})),
        (
            "feature_add",
            json!({"feature": {"id": "cy1", "type": "cylinder", "radius": "d/2",
                               "height": 30}}),
        ),
    ]);
    assert!(rs[1].text.contains("expression"), "{}", rs[1].text);
    assert!(rs[1].text.contains("param_set"), "{}", rs[1].text);
}

#[test]
fn a_document_problem_is_reported_before_a_build_is_attempted() {
    let r = one(
        "feature_add",
        json!({"feature": {"id": "ex1", "type": "extrude", "sketch": "nothing",
                           "distance": 1, "operation": "new"}}),
    );
    assert!(r.text.contains("nothing"), "{}", r.text);
}

#[test]
fn a_pattern_naming_a_missing_feature_is_reported_before_a_build() {
    let r = one(
        "feature_add",
        json!({"feature": {"id": "pc1", "type": "patternCircular", "count": 6, "angle": 360,
                           "axis": "Z", "features": ["hole9"]}}),
    );
    assert!(r.text.contains("hole9") && r.text.contains("not in the document"), "{}", r.text);
}

#[test]
fn a_circular_pattern_axis_naming_no_datum_is_reported_before_a_build() {
    let rs = drive(&[
        (
            "feature_add",
            json!({"feature": {"id": "pc1", "type": "patternCircular", "count": 6, "angle": 360,
                               "axis": {"datum": "ax9"}}}),
        ),
        ("feature_add", json!({"feature": {"id": "ax9", "type": "datumAxis", "origin": [0, 0, 0], "dir": [0, 0, 1]}})),
    ]);
    assert!(rs[0].text.contains("ax9") && rs[0].text.contains("names no datumAxis in the document"), "{}", rs[0].text);
    assert!(rs[1].text.contains("ax9") && rs[1].text.contains("comes AFTER it"), "{}", rs[1].text);
}

/// Forms a build from before placed axes would turn about world Z without a
/// word: a bare datum id, and `axisRef` over a bare X, Y or Z.
#[test]
fn a_circular_pattern_axis_an_older_build_would_misread_is_reported() {
    let rs = drive(&[
        ("feature_add", json!({"feature": {"id": "ax1", "type": "datumAxis", "origin": [0, 0, 0], "dir": [0, 0, 1]}})),
        (
            "feature_add",
            json!({"feature": {"id": "pc1", "type": "patternCircular", "count": 6, "angle": 360, "axis": "ax1"}}),
        ),
        (
            "feature_update",
            json!({"id": "pc1", "patch": {"axis": "Z",
                   "axisRef": {"kind": "edge", "by": "nearest", "point": [0, 0, 0]}}}),
        ),
    ]);
    assert!(rs[1].text.contains(r#"a datum axis is {"datum": "ax1"}"#), "{}", rs[1].text);
    assert!(rs[2].text.contains("with axisRef, axis must be the line"), "{}", rs[2].text);
}

/// A box drawn from its corner: turned about world Z most copies of its hole
/// land off it, which the build says, and turned about a line through its
/// middle every copy cuts.
#[test]
fn a_circular_pattern_about_a_placed_axis_cuts_every_copy() {
    let base = [
        (
            "feature_add",
            json!({"feature": {"id": "sk1", "type": "sketch", "plane": "XY", "entities": [
                {"type": "rectangle", "width": 60, "height": 60, "x": 30, "y": 30, "angle": 0}]}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "ex1", "type": "extrude", "sketch": "sk1", "distance": 10,
                                           "operation": "new"}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "hole1", "type": "hole", "diameter": 4, "extent": "through",
                               "face": {"kind": "face", "by": "nearest", "point": [45, 30, 10],
                                        "body": "body1"},
                               "points": [[45, 30, 10]]}}),
        ),
    ];
    let with = |axis: Value| {
        let mut steps: Vec<(&str, Value)> = base.to_vec();
        steps.push((
            "feature_add",
            json!({"feature": {"id": "pc1", "type": "patternCircular", "count": 6, "angle": 360,
                               "axis": axis, "features": ["hole1"]}}),
        ));
        steps.push(("build", json!({})));
        drive(&steps).pop().expect("the build")
    };
    let world = with(json!("Z"));
    assert!(world.text.contains("warning (pc1): 5 of 6 copies miss body1"), "{}", world.text);
    let placed = with(json!({"origin": [30, 30, 0], "dir": [0, 0, 1]}));
    assert!(!placed.is_error && !placed.text.contains("warning"), "{}", placed.text);
    let want = 36000.0 - 6.0 * std::f64::consts::PI * 4.0 * 10.0;
    assert!(placed.text.contains(&format!("vol {want:.0}")), "{}", placed.text);
}

/// A join that only merged once its tool was sliced says so in the build reply.
#[test]
fn a_join_that_needed_a_fallback_warns_in_the_build_reply() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/golden/corpus/corpus_engines.json");
    let corpus: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("the corpus")).expect("json");
    let mut doc = corpus["documents"]
        .as_array()
        .expect("documents")
        .iter()
        .find(|d| d["name"] == "sweep_join_tangent_tubes")
        .map(|d| d["document"].clone())
        .expect("the tangent tubes");
    // The corpus holds the evaluated parameters, the server takes them as expressions.
    doc["parameters"] = json!({});
    let steps = [
        ("doc_set", json!({"document": doc})),
        ("param_set", json!({"name": "tube_r", "expr": 26})),
        ("build", json!({})),
    ];
    let built = drive(&steps).pop().expect("the build");
    assert!(!built.is_error, "{}", built.text);
    assert!(built.text.contains("warning (sw_down): joined with the tool split into 2 pieces"), "{}", built.text);
}

#[test]
fn a_hole_patterned_by_feature_builds_six_holes() {
    let rs = drive(&[
        (
            "feature_add",
            json!({"feature": {"id": "bx1", "type": "box", "length": 80, "width": 80,
                               "height": 10}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "hole1", "type": "hole", "diameter": 6, "extent": "through",
                               "face": {"kind": "face", "by": "nearest", "point": [25, 0, 5],
                                        "body": "body1"},
                               "points": [[25, 0, 5]]}}),
        ),
        ("param_set", json!({"name": "n", "expr": 6})),
        (
            "feature_add",
            json!({"feature": {"id": "pc1", "type": "patternCircular", "count": "n",
                               "angle": 360, "axis": "Z", "features": ["hole1"]}}),
        ),
        ("build", json!({})),
    ]);
    for r in &rs {
        assert!(!r.is_error, "{}", r.text);
    }
    // 80 * 80 * 10 less six 6 mm through holes.
    let want = 64000.0 - 6.0 * std::f64::consts::PI * 9.0 * 10.0;
    assert!(rs[4].text.contains(&format!("vol {want:.1} mm3")), "{}", rs[4].text);
}

#[test]
fn a_hole_repeats_along_a_path_sketch() {
    let hole = json!({"id": "hole1", "type": "hole", "diameter": 6, "extent": "through",
                      "face": {"kind": "face", "by": "nearest", "point": [-30, 0, 5], "body": "body1"},
                      "points": [[-30, 0, 5]]});
    let path = json!({"id": "sk1", "type": "sketch", "plane": "XY",
                      "entities": [{"type": "line", "id": "l", "x1": -30, "y1": 0, "x2": 30, "y2": 0}]});
    let along = |more: Value| {
        let mut f = json!({"id": "pp1", "type": "patternPath", "path": "sk1", "count": "n", "features": ["hole1"]});
        f.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({"feature": f})
    };
    let rs = drive(&[
        ("feature_add", json!({"feature": {"id": "bx1", "type": "box", "length": 80, "width": 80, "height": 10}})),
        ("feature_add", json!({"feature": hole})),
        ("feature_add", json!({"feature": path})),
        ("param_set", json!({"name": "n", "expr": 4})),
        ("feature_add", along(json!({}))),
        ("build", json!({})),
        ("feature_update", json!({"id": "pp1", "patch": {"spacing": 25}})),
        ("build", json!({})),
        ("feature_update", json!({"id": "pp1", "patch": {"path": "nope"}})),
    ]);
    // 80 * 80 * 10 less four 6 mm through holes.
    assert!(rs[5].text.contains("vol 62869 mm3"), "{}", rs[5].text);
    assert!(rs[7].text.contains("room for 3"), "{}", rs[7].text);
    assert!(rs[8].text.contains("nope"), "{}", rs[8].text);
}

#[test]
fn a_pipe_runs_along_a_path_sketch() {
    let path = json!({"id": "sk1", "type": "sketch", "plane": "XY", "entities": [
        {"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 40, "y2": 0},
        {"type": "line", "id": "m", "x1": 40, "y1": 0, "x2": 40, "y2": 30}]});
    let rs = drive(&[
        ("feature_add", json!({"feature": path})),
        ("param_set", json!({"name": "d", "expr": 8})),
        (
            "feature_add",
            json!({"feature": {"id": "pi1", "type": "pipe", "path": "sk1", "diameter": "d",
                                                "operation": "new"}}),
        ),
        ("build", json!({})),
        ("feature_update", json!({"id": "pi1", "patch": {"thickness": 5}})),
        ("build", json!({})),
        ("feature_update", json!({"id": "pi1", "patch": {"path": "nope"}})),
    ]);
    // A slice of 16 pi mm2 times 70 mm of path.
    assert!(rs[3].text.contains("vol 3518.58 mm3"), "{}", rs[3].text);
    assert!(rs[5].text.contains("it has to be thinner than 4 mm"), "{}", rs[5].text);
    assert!(rs[6].text.contains("nope"), "{}", rs[6].text);
}

#[test]
fn a_pipe_runs_along_a_curve_in_space() {
    let rs = drive(&[
        ("param_set", json!({"name": "h", "expr": 30})),
        (
            "feature_add",
            json!({"feature": {"id": "cv1", "type": "curve", "points": [
                {"x": 0, "y": 0, "z": 0}, {"x": 40, "y": 0, "z": 0}, {"x": 40, "y": 0, "z": "h"}]}}),
        ),
        ("build", json!({})),
        (
            "feature_add",
            json!({"feature": {"id": "pi1", "type": "pipe", "path": "cv1", "diameter": 8,
                                                "operation": "new"}}),
        ),
        ("build", json!({})),
        (
            "feature_add",
            json!({"feature": {"id": "ex1", "type": "extrude", "sketch": "cv1", "distance": 5,
                                                "operation": "new"}}),
        ),
    ]);
    assert!(!rs[2].text.contains("body1"), "{}", rs[2].text);
    // A slice of 16 pi mm2 times 70 mm of path.
    assert!(rs[4].text.contains("vol 3518.58 mm3"), "{}", rs[4].text);
    assert!(rs[5].text.contains("which is a curve and not a sketch"), "{}", rs[5].text);
}

#[test]
fn a_sweep_twists_and_grows_along_its_path() {
    let rs = drive(&[
        (
            "feature_add",
            json!({"feature": {"id": "sk1", "type": "sketch", "plane": "XY", "entities": [
            {"type": "circle", "id": "c", "x": 0, "y": 0, "radius": 6}]}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "sk2", "type": "sketch", "plane": "XZ", "entities": [
            {"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 0, "y2": 30}]}}),
        ),
        ("param_set", json!({"name": "k", "expr": 0.5})),
        (
            "feature_add",
            json!({"feature": {"id": "sw1", "type": "sweep", "profile": "sk1", "path": "sk2",
                                           "endScale": "k", "operation": "new"}}),
        ),
        ("build", json!({})),
        ("feature_update", json!({"id": "sw1", "patch": {"twist": 40000}})),
        ("build", json!({})),
    ]);
    // A cone from 6 to 3 mm, 30 high: 630 pi.
    assert!(rs[4].text.contains("vol 1979.2 mm3"), "{}", rs[4].text);
    assert!(rs[6].text.contains("twist must be at most 36000 degrees"), "{}", rs[6].text);
}

#[test]
fn a_loft_holds_its_ends_straight() {
    let circle = |id: &str, up: f64| {
        json!({"feature": {"id": id, "type": "sketch",
            "plane": {"origin": [0, 0, up], "normal": [0, 0, 1], "xdir": [1, 0, 0]},
            "entities": [{"type": "circle", "id": "c", "x": 0, "y": 0, "radius": 6}]}})
    };
    let rs = drive(&[
        ("feature_add", circle("sk1", 0.0)),
        ("feature_add", circle("sk2", 20.0)),
        ("param_set", json!({"name": "k", "expr": 0.7})),
        (
            "feature_add",
            json!({"feature": {"id": "lo1", "type": "loft", "start": "straight", "startStrength": "k",
            "end": "straight", "operation": "new",
            "profiles": [{"sketch": "sk1", "region": [0, 0, 0]}, {"sketch": "sk2", "region": [0, 0, 20]}]}}),
        ),
        ("build", json!({})),
        ("feature_update", json!({"id": "lo1", "patch": {"end": "tangent"}})),
        ("build", json!({})),
    ]);
    // A cylinder, 6 round and 20 high: 720 pi.
    assert!(rs[4].text.contains("vol 2261.95 mm3"), "{}", rs[4].text);
    assert!(rs[6].text.contains("the end profile does not lie on a flat face"), "{}", rs[6].text);
}

#[test]
fn a_split_cuts_with_a_sketch_and_a_plane_at_once() {
    let rs = drive(&[
        ("feature_add", json!({"feature": {"id": "bx1", "type": "box", "length": 40, "width": 30, "height": 20}})),
        (
            "feature_add",
            json!({"feature": {"id": "sk1", "type": "sketch", "plane": "XY",
                "entities": [{"type": "line", "id": "l", "x1": 5, "y1": -40, "x2": 5, "y2": 40}]}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "sp1", "type": "split", "keep": "both", "cutters": [{"sketch": "sk1"}]}}),
        ),
        ("build", json!({})),
        ("feature_update", json!({"id": "sp1", "patch": {"cutters": [{"sketch": "sk1"}, {"plane": "XY"}]}})),
        ("build", json!({})),
    ]);
    for (at, volume) in [(3, "vol 15000 mm3"), (3, "vol 9000 mm3"), (5, "vol 7500 mm3"), (5, "vol 4500 mm3")] {
        assert!(rs[at].text.contains(volume), "{}", rs[at].text);
    }
}

/// The build writes the tracked face's extent in, and the hole then rides the
/// top of the box up when its height parameter grows.
#[test]
fn a_hole_on_a_tracked_face_follows_it_through_a_parameter_change() {
    let rs = drive(&[
        ("param_set", json!({"name": "h", "expr": 10})),
        ("feature_add", json!({"feature": {"id": "bx1", "type": "box", "length": 40, "width": 20, "height": "h"}})),
        (
            "feature_add",
            json!({"feature": {"id": "hole1", "type": "hole", "diameter": 4, "extent": "blind", "depth": 3,
                               "face": {"kind": "face", "by": "tracked", "point": [3, 2, 5],
                                        "normal": [0, 0, 1], "body": "body1"},
                               "points": [[3, 2, 5]]}}),
        ),
        ("build", json!({})),
        ("doc_get", json!({})),
        ("param_set", json!({"name": "h", "expr": 200})),
        ("build", json!({})),
    ]);
    for r in &rs {
        assert!(!r.is_error, "{}", r.text);
    }
    let doc: Value = serde_json::from_str(&rs[4].text).expect("JSON");
    assert_eq!(doc["features"][1]["face"]["extent"], json!([-20.0, 20.0, -10.0, 10.0]), "{}", rs[4].text);
    // 40 * 20 * 200 less a 4 mm hole 3 deep, still in the top: its wall and floor.
    assert!(rs[6].text.contains("vol 159962 mm3, 8 faces"), "{}", rs[6].text);
}

#[test]
fn an_empty_document_can_be_taken_all_the_way_to_a_solid() {
    let rs = drive(&[
        ("param_set", json!({"name": "d", "expr": 20})),
        ("param_set", json!({"name": "r", "expr": "d/2"})),
        (
            "feature_add",
            json!({"feature": {"id": "cy1", "type": "cylinder", "radius": "r",
                               "height": 30}}),
        ),
        ("build", json!({})),
        ("inspect", json!({})),
        ("view", json!({"view": "front", "width": 160, "height": 120})),
    ]);
    for (name, r) in ["param_set", "param_set", "feature_add", "build", "inspect", "view"].iter().zip(&rs) {
        assert!(!r.is_error, "{name}: {}", r.text);
    }
    assert!(rs[3].text.contains("20.0 x 20.0 x 30.0"), "{}", rs[3].text);
    assert!(rs[4].text.contains("cylinder"), "{}", rs[4].text);
    let png = rs[5].images.first().expect("a render came back");
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(png.len() > 200);
}

#[test]
fn a_failed_feature_is_reported_and_not_passed_off_as_a_no_op() {
    // A failed feature is in `featureErrors` beside the geometry that built, not under `errors`, and isError is
    // true so an agent gating on it sees the wrong document; the full text still comes back.
    let rs = drive(&[
        (
            "feature_add",
            json!({"feature": {"id": "bx1", "type": "box", "length": 20, "width": 20,
                               "height": 20}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "fil1", "type": "fillet",
                               "edges": {"kind": "edge", "by": "all", "body": "body1"},
                               "radius": 500}}),
        ),
        ("build", json!({})),
    ]);
    assert!(rs[2].is_error, "{}", rs[2].text);
    assert!(rs[2].text.contains("FEATURE FAILED"), "{}", rs[2].text);
    assert!(rs[2].text.contains("fil1"), "{}", rs[2].text);
    assert!(rs[2].text.contains("body1"), "{}", rs[2].text);
}

#[test]
fn a_feature_of_a_type_this_version_does_not_know_is_reported_as_skipped() {
    let tmp = tempfile::tempdir().expect("a temp dir");
    let path = tmp.path().join("newer.funda");
    std::fs::write(
        &path,
        json!({"version": 99, "parameters": {}, "features": [
            {"id": "bx1", "type": "box", "length": 20, "width": 20, "height": 20},
            {"id": "w1", "type": "futureWidget"}
        ]})
        .to_string(),
    )
    .unwrap();
    let rs = drive(&[("doc_open", json!({"path": path.to_string_lossy().replace('\\', "/")})), ("build", json!({}))]);
    assert!(!rs[0].is_error, "{}", rs[0].text);
    assert!(rs[1].is_error, "the model built is not the whole document: {}", rs[1].text);
    assert!(
        rs[1].text.contains("SKIPPED (w1): unknown feature type: futureWidget, kept in the document but not built"),
        "{}",
        rs[1].text
    );
    assert!(!rs[1].text.contains("FEATURE FAILED"), "{}", rs[1].text);
    assert!(rs[1].text.contains("body1"), "{}", rs[1].text);
}

#[test]
fn view_still_draws_a_partial_build() {
    // A partial build's isError must not make `view` refuse: a picture of what DID build matters most when
    // a fillet failed. `view` rebuilds by itself when stale, so `build` is never called.
    let rs = drive(&[
        (
            "feature_add",
            json!({"feature": {"id": "bx1", "type": "box", "length": 20, "width": 20,
                               "height": 20}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "fil1", "type": "fillet",
                               "edges": {"kind": "edge", "by": "all", "body": "body1"},
                               "radius": 500}}),
        ),
        ("view", json!({"view": "iso", "width": 96, "height": 96})),
    ]);
    assert!(!rs[2].is_error, "{}", rs[2].text);
    assert!(rs[2].text.contains("FEATURE FAILED"), "{}", rs[2].text);
    assert!(rs[2].text.contains("fil1"), "{}", rs[2].text);
    let png = rs[2].images.first().expect("a render came back");
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
}

/// Width over height of what was drawn, the corner pixel taken as background.
fn drawn_aspect(png_bytes: &[u8]) -> f64 {
    let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).unwrap();
    let px = info.color_type.samples();
    let at = |x: usize, y: usize| &buf[(y * info.width as usize + x) * px..][..3];
    let bg = at(0, 0).to_vec();
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for y in 0..info.height as usize {
        for x in 0..info.width as usize {
            if at(x, y) != bg.as_slice() {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    (x1 - x0 + 1) as f64 / (y1 - y0 + 1) as f64
}

#[test]
fn view_draws_from_the_angle_it_was_given_and_says_which() {
    let size = json!({"width": 320, "height": 320});
    let with = |extra: Value| {
        let mut a = size.clone();
        a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        ("view", a)
    };
    let rs = drive(&[
        ("feature_add", json!({"feature": {"type": "box", "length": 40, "width": 20, "height": 10}})),
        with(json!({})),
        with(json!({"az": 180, "el": 80})),
        with(json!({"azimuth": 180, "elevation": 80})),
        with(json!({"elevation": 90})),
        with(json!({"az": -90, "el": 0})),
        with(json!({"view": "sideways"})),
        with(json!({"azimuth": "steep"})),
    ]);
    for r in &rs[1..6] {
        assert!(!r.is_error, "{}", r.text);
    }
    assert!(rs[1].text.starts_with("iso view"), "{}", rs[1].text);
    assert!(rs[2].text.starts_with("az 180 el 80 view"), "{}", rs[2].text);
    assert_eq!(rs[2].images, rs[3].images, "az and azimuth drew different pictures");
    assert_ne!(rs[1].images, rs[2].images, "the angle was ignored");
    let top = drawn_aspect(&rs[4].images[0]);
    let front = drawn_aspect(&rs[5].images[0]);
    assert!((top - 2.0).abs() < 0.15, "top view of 40x20 drew {top}");
    assert!((front - 4.0).abs() < 0.4, "front view of 40x10 drew {front}");
    assert!(rs[6].is_error && rs[6].text.contains("sideways"), "{}", rs[6].text);
    assert!(rs[7].is_error && rs[7].text.contains("azimuth"), "{}", rs[7].text);
}

fn box_and_broken_fillet() -> Vec<(&'static str, Value)> {
    vec![
        (
            "feature_add",
            json!({"feature": {"id": "bx1", "type": "box", "length": 20, "width": 20,
                               "height": 20}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "fil1", "type": "fillet",
                               "edges": {"kind": "edge", "by": "all", "body": "body1"},
                               "radius": 500}}),
        ),
    ]
}

#[test]
fn inspect_names_a_failed_feature_without_refusing() {
    // Unlike `build`, an inspection of a partial build stays isError:false
    // (it is a measurement, not a build attempt), but it must not go silent
    // about the failure either.
    let mut steps = box_and_broken_fillet();
    steps.push(("inspect", json!({})));
    let rs = drive(&steps);
    assert!(!rs[2].is_error, "{}", rs[2].text);
    assert!(rs[2].text.contains("FEATURE FAILED"), "{}", rs[2].text);
    assert!(rs[2].text.contains("fil1"), "{}", rs[2].text);
    assert!(rs[2].text.contains("body1"), "{}", rs[2].text);
}

#[test]
fn export_refuses_a_partial_build_unless_told_to_write_it_anyway() {
    let tmp = tempfile::tempdir().expect("a temp dir");
    let path = tmp.path().join("partial.step");
    let path_text = path.to_string_lossy().replace('\\', "/");

    let mut refused = box_and_broken_fillet();
    refused.push(("export", json!({"path": path_text, "format": "step"})));
    let rs = drive(&refused);
    assert!(rs[2].is_error, "{}", rs[2].text);
    assert!(rs[2].text.contains("fil1"), "{}", rs[2].text);
    assert!(rs[2].text.contains("allowPartial"), "{}", rs[2].text);
    assert!(!path.exists(), "a refused export left a file behind");

    let mut allowed = box_and_broken_fillet();
    allowed.push(("export", json!({"path": path_text, "format": "step", "allowPartial": true})));
    let rs2 = drive(&allowed);
    assert!(!rs2[2].is_error, "{}", rs2[2].text);
    assert!(rs2[2].text.contains("Wrote"), "{}", rs2[2].text);
    assert!(rs2[2].text.contains("FEATURE FAILED"), "{}", rs2[2].text);
    assert!(rs2[2].text.contains("fil1"), "{}", rs2[2].text);
    assert!(path.exists(), "allowPartial:true did not write the file");
}

#[test]
fn a_sketch_exports_to_svg_and_dxf_at_true_size() {
    let tmp = tempfile::tempdir().expect("a temp dir");
    let svg = tmp.path().join("plate.svg").to_string_lossy().replace('\\', "/");
    let dxf = tmp.path().join("plate.dxf").to_string_lossy().replace('\\', "/");
    let rs = drive(&[
        (
            "feature_add",
            json!({"feature": {"id": "s1", "type": "sketch", "name": "Plate", "plane": "XY", "entities": [
                {"id": "r", "type": "rectangle", "width": 40, "height": 20, "x": 20, "y": 10}]}}),
        ),
        ("export", json!({"path": svg, "format": "svg", "sketch": "Plate"})),
        ("export", json!({"path": dxf, "format": "dxf", "sketch": "s1"})),
        ("export", json!({"path": dxf, "format": "dxf", "body": "body1"})),
    ]);
    assert!(!rs[1].is_error, "{}", rs[1].text);
    let text = std::fs::read_to_string(&svg).expect("the svg");
    assert!(text.contains("width=\"41mm\" height=\"21mm\""), "{text}");
    assert!(!rs[2].is_error, "{}", rs[2].text);
    assert!(std::fs::read_to_string(&dxf).expect("the dxf").contains("AC1009"));
    assert!(rs[3].is_error && rs[3].text.contains("`sketch` or"), "{}", rs[3].text);
}

#[test]
fn a_refused_export_leaves_an_existing_file_untouched() {
    // export writes to a temporary sibling and only renames it over `path`
    // once accepted, so a refusal (which removes the temporary file) must
    // never touch a good export already sitting at that path.
    let tmp = tempfile::tempdir().expect("a temp dir");
    let path = tmp.path().join("existing.step");
    let path_text = path.to_string_lossy().replace('\\', "/");

    let mut good = vec![(
        "feature_add",
        json!({"feature": {"id": "bx1", "type": "box", "length": 20, "width": 20,
                           "height": 20}}),
    )];
    good.push(("export", json!({"path": path_text, "format": "step"})));
    let rs = drive(&good);
    assert!(!rs[1].is_error, "{}", rs[1].text);
    let before = std::fs::read(&path).expect("the good export wrote a file");

    let mut refused = box_and_broken_fillet();
    refused.push(("export", json!({"path": path_text, "format": "step"})));
    let rs2 = drive(&refused);
    assert!(rs2[2].is_error, "{}", rs2[2].text);

    let after = std::fs::read(&path).expect("the existing file is still there");
    assert_eq!(before, after, "a refused export changed the existing file");
    let leftovers: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".partial-"))
        .collect();
    assert!(leftovers.is_empty(), "a temporary export file was left behind: {leftovers:?}");
}

#[test]
fn a_fillet_patched_into_a_chamfer_builds_as_a_chamfer() {
    let rs = drive(&[
        (
            "feature_add",
            json!({"feature": {"id": "bx1", "type": "box", "length": 20, "width": 20,
                               "height": 20}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "chute_edges", "type": "fillet",
                               "edges": {"kind": "edge", "by": "all", "body": "body1"},
                               "radius": 2}}),
        ),
        (
            "feature_update",
            json!({"id": "chute_edges",
                   "patch": {"type": "chamfer", "distance": 0.8, "radius": null}}),
        ),
        ("feature_update", json!({"id": "chute_edges", "patch": {"type": "fillet"}})),
        ("build", json!({})),
        ("doc_get", json!({"features_only": true})),
    ]);
    assert!(!rs[2].is_error, "{}", rs[2].text);
    assert!(rs[3].is_error, "a fillet with no radius was accepted: {}", rs[3].text);
    assert!(rs[3].text.contains("radius"), "{}", rs[3].text);
    assert!(!rs[4].is_error, "{}", rs[4].text);
    assert!(!rs[4].text.contains("FEATURE FAILED"), "{}", rs[4].text);
    let doc: Value = serde_json::from_str(&rs[5].text).expect("doc_get is JSON");
    assert_eq!(doc["features"][1]["type"], json!("chamfer"));
}

#[test]
fn a_cut_that_splits_a_body_is_reported() {
    let rs = drive(&[
        (
            "feature_add",
            json!({"feature": {"id": "bx1", "type": "box", "length": 200, "width": 200,
                               "height": 10}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "sk1", "type": "sketch", "plane": "XY", "entities": [
                {"type": "rectangle", "id": "r", "x": 99.8, "y": 0, "width": 0.2, "height": 220}]}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "cut1", "type": "extrude", "sketch": "sk1", "distance": 20,
                               "symmetric": true, "operation": "cut", "targets": ["body1"]}}),
        ),
        ("build", json!({})),
    ]);
    assert!(rs[3].text.contains("warning (cut1): the cut split Box into 2 pieces"), "{}", rs[3].text);
}

#[test]
fn inspect_hands_back_a_selector_that_addresses_the_face_it_names() {
    // The point of inspect: an agent that never clicked can write the next feature, proven by press/pulling
    // a face through a returned selector.
    let rs = drive(&[
        (
            "feature_add",
            json!({"feature": {"id": "bx1", "type": "box", "length": 20, "width": 20,
                               "height": 20}}),
        ),
        ("build", json!({})),
        ("inspect", json!({"detail": true, "selectors": true})),
    ]);
    assert!(!rs[2].is_error, "{}", rs[2].text);
    let (_, tail) = rs[2].text.split_once("selectors:").unwrap_or_else(|| panic!("{}", rs[2].text));
    let body: Value = serde_json::from_str(tail.trim()).expect("the selectors are JSON");
    let top = body["body1"]["faces"]
        .as_object()
        .expect("a face map")
        .values()
        .find(|sel| sel["fp"]["normal"] == json!([0.0, 0.0, 1.0]))
        .cloned()
        .expect("no face selector reported an upward normal");

    let rs2 = drive(&[
        (
            "feature_add",
            json!({"feature": {"id": "bx1", "type": "box", "length": 20, "width": 20,
                               "height": 20}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "pp1", "type": "press-pull", "face": top,
                               "distance": 5, "operation": "join"}}),
        ),
        ("build", json!({})),
    ]);
    assert!(!rs2[2].text.contains("FEATURE FAILED"), "{}", rs2[2].text);
    assert!(rs2[2].text.contains("20.0 x 20.0 x 25.0"), "{}", rs2[2].text);
}

#[test]
fn a_press_pull_along_the_axis_deepens_a_drilled_hole() {
    let drill = [[0.0, -11.0], [2.0, -11.0], [2.0, 4.0], [0.0, 6.0]];
    let entities: Vec<Value> = (0..4)
        .map(|i| {
            let (a, b) = (drill[i], drill[(i + 1) % 4]);
            json!({"type": "line", "id": format!("l{i}"), "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]})
        })
        .collect();
    let rs = drive(&[
        ("param_set", json!({"name": "deeper", "expr": -2})),
        ("feature_add", json!({"feature": {"id": "bx1", "type": "box", "length": 20, "width": 20, "height": 20}})),
        ("feature_add", json!({"feature": {"id": "sk1", "type": "sketch", "plane": "XZ", "entities": entities}})),
        (
            "feature_add",
            json!({"feature": {"id": "drill", "type": "revolve", "sketch": "sk1", "axis": "Z", "angle": 360,
                               "operation": "cut", "targets": ["body1"]}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "pp1", "type": "press-pull", "direction": "axis",
                               "face": {"kind": "face", "by": "nearest", "point": [0.7071, 0.7071, 5.0], "body": "body1"},
                               "distance": "deeper", "operation": "cut", "body": "body1"}}),
        ),
        ("build", json!({})),
    ]);
    for r in &rs {
        assert!(!r.is_error, "{}", r.text);
    }
    assert!(!rs[4].text.to_lowercase().contains("problem"), "{}", rs[4].text);
    assert!(!rs[5].text.contains("FEATURE FAILED"), "{}", rs[5].text);
    assert!(rs[5].text.contains("vol 7790.56 mm3, 8 faces"), "{}", rs[5].text);
}

#[test]
fn the_schema_is_also_a_resource() {
    // `fundacad://schema` is what a host reads without spending a tool call.
    let mut mcp = Mcp::start(&env(&[]), &std::env::temp_dir());
    let listed = mcp.rpc("resources/list", json!({}));
    assert_eq!(listed["result"]["resources"][0]["uri"], json!("fundacad://schema"));
    let read = mcp.rpc("resources/read", json!({"uri": "fundacad://schema"}));
    let text = read["result"]["contents"][0]["text"].as_str().unwrap_or_default();
    assert!(text.contains("FundaCAD document schema"), "{text:.120}");
    let missing = mcp.rpc("resources/read", json!({"uri": "fundacad://nope"}));
    assert!(missing.get("error").is_some(), "{missing}");
}

fn box_60_40_20() -> (&'static str, Value) {
    ("feature_add", json!({"feature": {"id": "bx", "type": "box", "length": 60, "width": 40, "height": 20}}))
}

fn right_z_edge() -> Value {
    json!({"kind": "edge", "by": "match", "body": "body1",
           "fp": {"mid": [30, 20, 0], "dir": [0, 0, 1], "length": 20, "curve": "line"}})
}

#[test]
fn a_match_whose_edge_a_chamfer_took_warns_which_edge_it_now_fillets() {
    let rs = drive(&[
        box_60_40_20(),
        ("feature_add", json!({"feature": {"id": "ch", "type": "chamfer", "distance": 5, "edges": right_z_edge()}})),
        ("feature_add", json!({"feature": {"id": "f", "type": "fillet", "radius": 3, "edges": right_z_edge()}})),
        ("build", json!({})),
    ]);
    let t = &rs[3].text;
    assert!(t.contains("warning (f):"), "{t}");
    assert!(t.contains("(30, 20, 0)"), "{t}");
    assert!(t.contains("(25, 20, 0)") || t.contains("(30, 15, 0)"), "{t}");
    assert!(t.contains("inspect"), "{t}");
}

#[test]
fn a_match_picked_where_no_edge_is_warns_instead_of_taking_one_quietly() {
    let rs = drive(&[
        box_60_40_20(),
        (
            "feature_add",
            json!({"feature": {"id": "f", "type": "fillet", "radius": 2, "edges":
            {"kind": "edge", "by": "match", "body": "body1", "fp": {"mid": [1, 2, 3], "dir": [0, 0, 1]}}}}),
        ),
        ("build", json!({})),
    ]);
    assert!(rs[2].text.contains("warning (f):") && rs[2].text.contains("(1, 2, 3)"), "{}", rs[2].text);
}

#[test]
fn a_match_whose_edge_drifted_with_the_box_stays_quiet() {
    let rs = drive(&[
        ("feature_add", json!({"feature": {"id": "bx", "type": "box", "length": 59, "width": 40, "height": 20}})),
        ("feature_add", json!({"feature": {"id": "f", "type": "fillet", "radius": 3, "edges": right_z_edge()}})),
        ("build", json!({})),
    ]);
    assert!(!rs[2].is_error && !rs[2].text.contains("warning"), "{}", rs[2].text);
}

#[test]
fn inspect_of_a_body_that_does_not_exist_names_the_ones_that_do() {
    let rs = drive(&[box_60_40_20(), ("inspect", json!({"body": "body9"}))]);
    let t = &rs[1].text;
    assert!(rs[1].is_error, "{t}");
    assert!(t.contains("body9") && t.contains("body1"), "{t}");
    assert!(!t.contains("No bodies"), "{t}");
}

#[test]
fn removing_a_step_names_the_later_steps_that_needed_it() {
    let sketch = json!({"id": "base", "type": "sketch", "plane": "XY", "entities": [
        {"id": "c1", "type": "circle", "x": 7.0, "y": -3.0, "radius": 4.0}]});
    let rs = drive(&[
        ("feature_add", json!({"feature": sketch})),
        (
            "feature_add",
            json!({"feature": {"id": "pin", "type": "extrude", "sketch": "base", "distance": 6, "operation": "new"}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "row", "type": "patternCircular", "features": ["pin"], "axis": "Z", "count": 5, "angle": 360}}),
        ),
        (
            "feature_add",
            json!({"feature": {"id": "lone", "type": "box", "length": 5, "width": 5, "height": 5, "operation": "new"}}),
        ),
        ("feature_remove", json!({"id": "lone"})),
        ("feature_remove", json!({"id": "base"})),
    ]);
    assert!(rs.iter().all(|r| !r.is_error), "{:?}", rs.iter().map(|r| &r.text).collect::<Vec<_>>());
    assert!(rs[4].text.contains("Removed lone") && !rs[4].text.contains("Later steps"), "{}", rs[4].text);
    assert!(rs[5].text.contains("can now fail: pin, row."), "{}", rs[5].text);
}

#[test]
fn a_missing_argument_is_named_in_plain_words() {
    let r = one("feature_remove", json!({}));
    assert!(r.is_error, "{}", r.text);
    assert!(!r.text.contains("KeyError") && r.text.contains("`id`"), "{}", r.text);
}

#[test]
fn an_extrude_of_an_open_sketch_points_at_sketch_tie() {
    let line = |id: &str, x1: f64, y1: f64, x2: f64, y2: f64| json!({"id": id, "type": "line", "x1": x1, "y1": y1, "x2": x2, "y2": y2});
    let ents = [
        line("o1", 0.0, 0.0, 30.0, 0.0),
        line("o2", 30.001, 0.0, 30.0, 20.0),
        line("o3", 30.0, 20.0, 0.0, 20.0),
        line("o4", 0.0, 20.0, 0.0, 0.0),
    ];
    let rs = drive(&[
        ("feature_add", json!({"feature": {"id": "sk", "type": "sketch", "plane": "XY", "entities": ents}})),
        (
            "feature_add",
            json!({"feature": {"id": "ex", "type": "extrude", "sketch": "sk", "distance": 10,
                                           "operation": "new"}}),
        ),
        ("build", json!({})),
    ]);
    let t = &rs[2].text;
    assert!(rs[2].is_error && t.contains("no closed profile"), "{t}");
    assert!(t.contains("sketch_tie") && t.contains("inspect"), "{t}");
}

#[test]
fn a_fillet_too_large_for_its_neighbours_is_refused_with_the_size_that_fits() {
    let rs = drive(&[
        box_60_40_20(),
        (
            "feature_add",
            json!({"feature": {"id": "f", "type": "fillet", "radius": 21,
                                           "edges": {"kind": "edge", "by": "axis", "axis": "Z", "body": "body1"}}}),
        ),
        ("build", json!({})),
    ]);
    let t = &rs[2].text;
    assert!(rs[2].is_error, "{t}");
    assert!(t.contains("neighboring edge") && t.contains("fits up to 20"), "{t}");
}

#[test]
fn a_lone_fillet_larger_than_its_face_warns_in_the_build_reply() {
    let rs = drive(&[
        box_60_40_20(),
        (
            "feature_add",
            json!({"feature": {"id": "f", "type": "fillet", "radius": 45, "edges":
            {"kind": "edge", "by": "nearest", "point": [30, 20, 0], "body": "body1"}}}),
        ),
        ("build", json!({})),
    ]);
    let t = &rs[2].text;
    assert!(t.contains("warning (f):") && t.contains("runs past") && t.contains("fits up to 39.99mm"), "{t}");
}

#[test]
fn a_match_whose_edge_a_parameter_moved_far_says_that_can_be_right() {
    let rs = drive(&[
        ("feature_add", json!({"feature": {"id": "bx", "type": "box", "length": 100, "width": 40, "height": 20}})),
        ("feature_add", json!({"feature": {"id": "f", "type": "fillet", "radius": 3, "edges": right_z_edge()}})),
        ("build", json!({})),
    ]);
    let t = &rs[2].text;
    assert!(t.contains("warning (f):") && t.contains("(50, 20, 0)"), "{t}");
    assert!(t.contains("a parameter moved") && !t.contains("no longer matches"), "{t}");
}

#[test]
fn a_view_with_a_wrong_section_side_answers_without_python_words() {
    let rs = drive(&[box_60_40_20(), ("view", json!({"section": {"axis": "Y", "keep": "middle"}}))]);
    assert!(rs[1].is_error && rs[1].text.contains("keep='middle'"), "{}", rs[1].text);
    assert!(!rs[1].text.contains("ValueError"), "{}", rs[1].text);
}
