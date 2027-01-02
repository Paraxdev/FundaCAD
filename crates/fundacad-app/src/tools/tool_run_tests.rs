use serde_json::{json, Value};

use super::*;
use crate::selection::PickKind;

fn doc(v: Value) -> Doc {
    v.as_object().unwrap().clone()
}

const TARGET: Target = Target { field: "target", kind: PickKind::Body, many: false };
const TOOLS: Target = Target { field: "tools", kind: PickKind::Body, many: true };
const EDGES: Target = Target { field: "edges", kind: PickKind::Edge, many: true };

fn edge_at(x: f64) -> Value {
    json!({"kind": "edge", "by": "nearest", "point": [x, -3.5, 7.25], "body": "body2"})
}

fn union_run() -> (Run, Doc) {
    let before = doc(json!({"features": [{"id": "f1"}, {"id": "f2"}, {"id": "f3"}]}));
    let mut now = before.clone();
    crate::tools::insert(&mut now, json!({"id": "f4", "type": "boolean", "operation": "union", "tools": []})).unwrap();
    let run = Run::new(before, "Union".into(), "Add Union 1".into(), "f4".into(), vec![TARGET, TOOLS]);
    (run, now)
}

#[test]
fn arming_rolls_the_build_back_to_just_before_the_feature_and_disarming_puts_the_marker_back() {
    let mut d = doc(json!({"features": [{"id": "f1"}, {"id": "f2"}, {"id": "f3"}]}));
    let mut r = Run::new(d.clone(), "Edges of Fillet 1".into(), "edges of Fillet 1".into(), "f2".into(), Vec::new());
    r.set_arm(&mut d, Some(EDGES));
    assert_eq!(d["rollback"], json!(1));
    r.set_arm(&mut d, None);
    assert_eq!(d, r.before);

    let mut d = doc(json!({"features": [{"id": "f1"}, {"id": "f2"}, {"id": "f3"}], "rollback": 3.0}));
    let mut r = Run::new(d.clone(), "t".into(), "l".into(), "f3".into(), Vec::new());
    r.set_arm(&mut d, Some(EDGES));
    assert_eq!(d["rollback"], json!(2));
    r.set_arm(&mut d, Some(TOOLS));
    assert_eq!(d["rollback"], json!(2));
    r.set_arm(&mut d, None);
    assert_eq!(d["rollback"], json!(3.0));

    let mut d = doc(json!({"features": [{"id": "f1"}, {"id": "f2"}, {"id": "f3"}], "rollback": 1}));
    let mut r = Run::new(d.clone(), "t".into(), "l".into(), "f3".into(), Vec::new());
    r.set_arm(&mut d, Some(EDGES));
    assert_eq!(d["rollback"], json!(1));
}

#[test]
fn a_suppressed_feature_stays_suppressed_through_arming_and_ok() {
    let mut d = doc(json!({"features": [{"id": "f1"}, {"id": "f2", "type": "fillet", "edges": [edge_at(4.5)]}],
        "suppressed": ["f2"]}));
    let mut r = Run::new(d.clone(), "t".into(), "edges of Fillet 1".into(), "f2".into(), Vec::new());
    r.set_arm(&mut d, Some(EDGES));
    assert_eq!(d["suppressed"], json!(["f2"]));
    r.pick(&mut d, edge_at(-6.0), None).unwrap();
    let (before, label) = r.finish(&mut d, true).unwrap().unwrap();
    assert_eq!(d["suppressed"], json!(["f2"]));
    assert!(d.get("rollback").is_none());
    assert_eq!(d["features"][1]["edges"], json!([edge_at(4.5), edge_at(-6.0)]));
    assert_eq!((before, label.as_str()), (r.before.clone(), "edges of Fillet 1"));
}

#[test]
fn a_union_moves_from_the_kept_body_to_the_used_ones_and_refuses_the_kept_one_as_a_tool() {
    let (mut r, mut d) = union_run();
    r.set_arm(&mut d, Some(TARGET));
    assert_eq!(d["rollback"], json!(3));
    r.pick(&mut d, json!("body1"), None).unwrap();
    assert_eq!(d["features"][3]["target"], json!("body1"));
    assert_eq!(r.arm, Some(TOOLS));
    assert_eq!(d["rollback"], json!(3));

    let was = d.clone();
    assert_eq!(r.pick(&mut d, json!("body1"), None), Err("That body is the one kept, pick another".into()));
    assert_eq!(d, was);

    r.pick(&mut d, json!("body2"), None).unwrap();
    r.pick(&mut d, json!("body3"), None).unwrap();
    assert_eq!(d["features"][3]["tools"], json!(["body2", "body3"]));
    assert_eq!(r.arm, Some(TOOLS));
    r.pick(&mut d, json!("body2"), Some(json!("body2"))).unwrap();
    assert_eq!(d["features"][3]["tools"], json!(["body3"]));

    r.set_arm(&mut d, Some(TARGET));
    assert_eq!(r.pick(&mut d, json!("body3"), None), Err("That body is already used, pick another".into()));
}

#[test]
fn a_single_pick_with_nothing_left_to_fill_disarms_so_the_preview_builds() {
    let (mut r, mut d) = union_run();
    r.set_arm(&mut d, Some(TARGET));
    r.pick(&mut d, json!("body1"), None).unwrap();
    r.pick(&mut d, json!("body2"), None).unwrap();
    r.set_arm(&mut d, Some(TARGET));
    r.pick(&mut d, json!("body4"), None).unwrap();
    assert_eq!(r.arm, None);
    assert!(d.get("rollback").is_none());
    assert_eq!(d["features"][3]["target"], json!("body4"));
}

#[test]
fn a_click_on_a_held_edge_drops_that_entry_and_clear_empties_the_field() {
    let mut d = doc(json!({"features": [{"id": "f1", "type": "fillet", "edges": [edge_at(4.5), edge_at(9.0)]}]}));
    let mut r = Run::new(d.clone(), "t".into(), "l".into(), "f1".into(), vec![EDGES]);
    r.set_arm(&mut d, Some(EDGES));
    r.pick(&mut d, edge_at(4.75), Some(edge_at(4.5))).unwrap();
    assert_eq!(d["features"][0]["edges"], json!([edge_at(9.0)]));
    r.clear(&mut d).unwrap();
    assert_eq!(d["features"][0]["edges"], json!([]));

    let mut d = doc(json!({"features": [{"id": "f1", "type": "boolean", "target": "body1", "tools": ["body2"]}]}));
    let mut r = Run::new(d.clone(), "t".into(), "l".into(), "f1".into(), vec![TARGET, TOOLS]);
    r.set_arm(&mut d, Some(TARGET));
    r.clear(&mut d).unwrap();
    assert_eq!(d["features"][0], json!({"id": "f1", "type": "boolean", "tools": ["body2"]}));
}

#[test]
fn ok_waits_for_each_needed_target_and_cancel_puts_the_document_back() {
    let (mut r, mut d) = union_run();
    assert_eq!(r.missing(&d), Some("Pick the body first".into()));
    r.set_arm(&mut d, Some(TARGET));
    let was = d.clone();
    assert_eq!(r.finish(&mut d, true), Err("Pick the body first".into()));
    assert_eq!((d.clone(), r.arm), (was, Some(TARGET)));
    r.pick(&mut d, json!("body1"), None).unwrap();
    assert_eq!(r.missing(&d), Some("Pick the bodies first".into()));
    r.pick(&mut d, json!("body2"), None).unwrap();
    assert_eq!(r.missing(&d), None);

    let mut cancelled = d.clone();
    let mut c = Run::new(r.before.clone(), "t".into(), "l".into(), "f4".into(), vec![TARGET, TOOLS]);
    c.set_arm(&mut cancelled, Some(TOOLS));
    assert_eq!(c.finish(&mut cancelled, false), Ok(None));
    assert_eq!(cancelled, r.before);

    let (before, label) = r.finish(&mut d, true).unwrap().unwrap();
    assert_eq!((before, label.as_str(), r.arm), (r.before.clone(), "Add Union 1", None));
    assert!(d.get("rollback").is_none());
    assert_eq!(
        d["features"][3],
        json!({"id": "f4", "type": "boolean", "operation": "union", "target": "body1", "tools": ["body2"]})
    );
}

#[test]
fn ok_on_a_repick_that_changed_nothing_records_no_step() {
    let mut d = doc(json!({"features": [{"id": "f1", "type": "fillet", "edges": [edge_at(4.5)]}], "rollback": 1}));
    let mut r = Run::new(d.clone(), "t".into(), "l".into(), "f1".into(), Vec::new());
    r.set_arm(&mut d, Some(EDGES));
    assert_eq!(d["rollback"], json!(0));
    assert_eq!(r.finish(&mut d, true), Ok(None));
    assert_eq!(d, r.before);
}

#[test]
fn nouns_follow_the_count_a_field_takes() {
    assert_eq!(noun(PickKind::Body, false), "body");
    assert_eq!(noun(PickKind::Body, true), "bodies");
    assert_eq!(noun(PickKind::Face, false), "face");
    assert_eq!(noun(PickKind::Edge, true), "edges");
}

const PLANE: Target = Target { field: "plane", kind: PickKind::Plane, many: false };

fn split_run() -> (Run, Doc) {
    let before = doc(json!({"features": [{"id": "f1"}]}));
    let mut now = before.clone();
    crate::tools::insert(&mut now, json!({"id": "f2", "type": "split", "plane": "XY"})).unwrap();
    (Run::new(before, "Split Body".into(), "Add Split 1".into(), "f2".into(), Vec::new()), now)
}

#[test]
fn an_offered_pick_rolls_back_and_ends_when_the_feature_changes_another_way() {
    let (mut r, mut d) = split_run();
    r.offer(&mut d, PLANE);
    assert_eq!((r.arm, d.get("rollback")), (Some(PLANE), Some(&json!(1))));
    r.settle(&mut d);
    assert_eq!(r.arm, Some(PLANE));
    crate::tools::replace(&mut d, "f2", json!({"id": "f2", "type": "split", "plane": "XZ"})).unwrap();
    r.settle(&mut d);
    assert_eq!((r.arm, d.get("rollback")), (None, None));
    assert_eq!(r.missing(&d), None);
    assert_eq!(r.finish(&mut d, true).unwrap().map(|(_, l)| l), Some("Add Split 1".into()));
}

#[test]
fn an_offered_pick_ends_on_a_click_and_a_plain_arm_does_not_settle() {
    let (mut r, mut d) = split_run();
    r.offer(&mut d, PLANE);
    r.pick(&mut d, json!({"origin": [0, 0, 4]}), None).unwrap();
    assert_eq!((r.arm, d.get("rollback")), (None, None));
    assert_eq!(d["features"][1], json!({"id": "f2", "type": "split", "plane": {"origin": [0, 0, 4]}}));
    r.set_arm(&mut d, Some(PLANE));
    crate::tools::replace(&mut d, "f2", json!({"id": "f2", "type": "split", "plane": "YZ"})).unwrap();
    r.settle(&mut d);
    assert_eq!(r.arm, Some(PLANE));
}

#[test]
fn a_mirror_plane_click_is_remembered_and_hands_the_clicks_back_to_objects() {
    let before = doc(json!({"features": [{"id": "f1", "type": "box"}]}));
    let mut d = before.clone();
    crate::tools::insert(&mut d, json!({"id": "f2", "type": "mirror", "plane": {"name": "XY"}, "bodies": ["f1"]}))
        .unwrap();
    let mut r =
        Run::new(before, "Mirror".into(), "Add Mirror 1".into(), "f2".into(), vec![crate::tools::MIRROR_BODIES]);
    r.offer(&mut d, crate::tools::PLANE_PICK);
    assert!(r.picked.is_empty());
    r.pick(&mut d, json!({"name": "YZ"}), None).unwrap();
    assert_eq!(r.picked, vec!["plane"]);
    assert_eq!(r.arm, Some(crate::tools::MIRROR_BODIES));
    assert_eq!(crate::tools::feature(&d, "f2").unwrap()["plane"], json!({"name": "YZ"}));
}

#[test]
fn showing_through_lifts_the_rollback_and_puts_the_users_marker_back_after() {
    let before = doc(json!({"features": [{"id": "f1", "type": "box"}, {"id": "f3", "type": "box"}], "rollback": 2}));
    let mut d = before.clone();
    let mut r = Run::new(before, "Mirror".into(), "Add Mirror 1".into(), "f2".into(), vec![]);
    r.show_through(&mut d, true);
    assert_eq!(d.get("rollback"), Some(&json!(2)));
    crate::tools::insert(&mut d, json!({"id": "f2", "type": "mirror"})).unwrap();
    r.set_arm(&mut d, Some(crate::tools::PLANE_PICK));
    assert_eq!(d.get("rollback"), Some(&json!(2)));
    r.show_through(&mut d, true);
    assert_eq!(d.get("rollback"), Some(&json!(3)));
    r.show_through(&mut d, false);
    assert_eq!(d.get("rollback"), Some(&json!(2)));
    r.set_arm(&mut d, None);
    assert_eq!(d.get("rollback"), Some(&json!(3)));
}

#[test]
fn a_new_run_is_not_ambient() {
    let (run, _) = union_run();
    assert!(!run.ambient);
}

fn wall(value: f64) -> Value {
    json!({"wall": {"expr": value.to_string(), "value": value, "unit": "mm"}})
}

#[test]
fn a_parameter_the_running_step_reads_is_an_edit_of_its_own() {
    let defs = json!({
        "wall": {"expr": "2", "value": 2.0, "unit": "mm"},
        "d1": {"expr": "wall * 2", "value": 4.0, "unit": "mm", "target": {"kind": "feature", "feature": "b1", "field": "width"}},
    });
    let step = json!({"id": "b1", "type": "box", "width": 4.0, "height": 7, "depth": 5});
    let with = doc(json!({"features": [step], "paramDefs": defs, "parameters": {"wall": 2.0, "d1": 4.0}}));
    let thicker = |d: &mut Doc| fundacad_core::params::edit::set_param_expr(d, "wall", "3").map(drop);

    let run = Run::new(with.clone(), "t".into(), "l".into(), "b1".into(), Vec::new());
    let beside = run.beside(&with, &thicker).expect("an edit of its own");
    assert_eq!((&beside.now["features"][0]["width"], &beside.before["features"][0]["width"]), (&json!(6), &json!(6)));
    let retyped = |d: &mut Doc| fundacad_core::params::edit::set_param_expr(d, "d1", "9").map(drop);
    assert!(run.beside(&with, &retyped).is_none(), "the step's own value belongs to the tool");

    let new = doc(json!({"features": [], "paramDefs": wall(2.0), "parameters": {"wall": 2.0}}));
    let run = Run::new(new, "t".into(), "l".into(), "b1".into(), Vec::new());
    let beside = run.beside(&with, &thicker).expect("an edit of its own");
    assert_eq!(beside.now["features"][0]["width"], json!(6));
    assert_eq!(beside.before["features"], json!([]), "Cancel still takes the new step out");
    assert_eq!(beside.before["parameters"], json!({"wall": 3}));
}

#[test]
fn a_step_added_beside_a_new_one_has_the_same_id_after_cancel() {
    let (run, now) = union_run();
    let add = |d: &mut Doc| {
        let taken: Vec<String> = crate::tools::features(d).iter().map(|f| f["id"].as_str().unwrap().into()).collect();
        let id = (1..).map(|n| format!("f{n}")).find(|id| !taken.contains(id)).unwrap();
        crate::tools::insert(d, json!({"id": id, "type": "import"}))
    };
    let beside = run.beside(&now, &add).expect("an edit of its own");
    let ids = |d: &Doc| -> Vec<String> {
        crate::tools::features(d).iter().map(|f| f["id"].as_str().unwrap().into()).collect()
    };
    assert_eq!(ids(&beside.now), ["f1", "f2", "f3", "f4", "f5"]);
    assert_eq!(ids(&beside.before), ["f1", "f2", "f3", "f5"]);
}

/// Each parameter a new step brings may read another of its own, so they only go one after the other.
#[test]
fn an_edit_beside_a_new_step_whose_values_read_each_other_is_its_own() {
    let defs = json!({
        "wall": {"expr": "2", "value": 2.0, "unit": "mm"},
        "side": {"expr": "37", "value": 37.0, "unit": "mm", "target": {"kind": "feature", "feature": "b1", "field": "width"}},
        "d2": {"expr": "side * 2", "value": 74.0, "unit": "mm", "target": {"kind": "feature", "feature": "b1", "field": "height"}},
        "d3": {"expr": "d2 - 9", "value": 65.0, "unit": "mm", "target": {"kind": "feature", "feature": "b1", "field": "depth"}},
    });
    let step = json!({"id": "b1", "type": "box", "width": 37.0, "height": 74.0, "depth": 65.0});
    let values = json!({"wall": 2.0, "side": 37.0, "d2": 74.0, "d3": 65.0});
    let with = doc(json!({"features": [step], "paramDefs": defs, "parameters": values}));
    let new = doc(json!({"features": [], "paramDefs": wall(2.0), "parameters": {"wall": 2.0}}));
    let run = Run::new(new, "t".into(), "l".into(), "b1".into(), Vec::new());
    let thicker = |d: &mut Doc| fundacad_core::params::edit::set_param_expr(d, "wall", "3").map(drop);
    let beside = run.beside(&with, &thicker).expect("an edit of its own");
    assert_eq!(beside.now["parameters"]["wall"], json!(3));
    assert_eq!(beside.before["parameters"], json!({"wall": 3}), "Cancel keeps the new wall");

    let reads = |d: &mut Doc| fundacad_core::params::edit::set_param_expr(d, "wall", "side / 10").map(drop);
    assert!(run.beside(&with, &reads).is_none(), "it reads the new step's own value");
}
