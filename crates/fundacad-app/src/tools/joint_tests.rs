use glam::DVec3;
use serde_json::{json, Value};

use super::*;
use crate::tools::run::Run;

fn doc(features: Value) -> Doc {
    json!({"features": features}).as_object().cloned().expect("object")
}

fn face(body: &str, at: [f64; 3]) -> Value {
    json!({"kind": "face", "by": "nearest", "body": body, "point": at})
}

fn begun() -> (Run, Doc) {
    let before = doc(json!([{"id": "f1", "type": "box"}]));
    let mut d = before.clone();
    let mut s = start(&d, &Selection::default()).unwrap();
    s.feature["id"] = json!("f2");
    crate::tools::insert(&mut d, s.feature.clone()).unwrap();
    let mut run = Run::new(before, "Joint".into(), "Add Joint 1".into(), "f2".into(), s.need.clone());
    let arm = s.arm();
    run.set_arm(&mut d, arm);
    (run, d)
}

#[test]
fn two_faces_on_two_bodies_make_one_rigid_joint() {
    let (mut run, mut d) = begun();
    let (a, b) = (face("body2", [3.5, -2.0, 7.25]), face("body1", [-1.0, 4.0, 0.5]));
    assert_eq!(run.arm, Some(MATE));
    run.pick(&mut d, a.clone(), None).unwrap();
    assert_eq!((run.arm, run.missing(&d).is_some()), (Some(TO), true));
    run.pick(&mut d, b.clone(), None).unwrap();
    assert_eq!((run.arm, run.missing(&d)), (None, None));
    let (before, label) = run.finish(&mut d, true).unwrap().unwrap();
    assert_eq!((before, label), (doc(json!([{"id": "f1", "type": "box"}])), "Add Joint 1".to_string()));
    let joint = json!({"id": "f2", "type": "joint", "mode": "rigid", "moving": "body2",
        "mate": {"body": "body2", "face": a}, "to": {"body": "body1", "face": b}});
    assert_eq!(d, doc(json!([{"id": "f1", "type": "box"}, joint])));
}

#[test]
fn a_face_without_a_body_or_on_the_same_one_keeps_waiting() {
    let (mut run, mut d) = begun();
    let was = d.clone();
    let loose = json!({"kind": "face", "by": "nearest", "point": [1.0, 2.0, 3.0]});
    assert_eq!(run.pick(&mut d, loose, None), Err(i18n::t("tool.joint.noBody")));
    assert_eq!(run.pick(&mut d, face("", [1.0, 2.0, 3.0]), None), Err(i18n::t("tool.joint.noBody")));
    assert_eq!((&d, run.arm), (&was, Some(MATE)));
    run.pick(&mut d, face("body2", [3.5, -2.0, 7.25]), None).unwrap();
    let was = d.clone();
    assert_eq!(run.pick(&mut d, face("body2", [0.0, 9.0, 1.0]), None), Err(i18n::t("tool.joint.sameBody")));
    assert_eq!((&d, run.arm), (&was, Some(TO)));
}

fn placed(values: Value) -> Doc {
    let mut j = json!({"id": "f2", "type": "joint", "moving": "body2", "mate": {}, "to": {}});
    j.as_object_mut().unwrap().extend(values.as_object().unwrap().clone());
    doc(json!([j]))
}

#[test]
fn a_value_bound_to_a_parameter_cannot_be_dragged() {
    assert_eq!(values(&placed(json!({})), "f2"), Some([0.0, 0.0]));
    assert_eq!(values(&placed(json!({"offset": -3.5, "angle": 725})), "f2"), Some([-3.5, 725.0]));
    assert_eq!(values(&placed(json!({"offset": "gap"})), "f2"), None);
    assert_eq!(values(&placed(json!({"angle": "turn"})), "f2"), None);
    let mut d = placed(json!({"offset": 4.0}));
    let def = |field: &str| {
        json!({"gap": {"expr": "4", "value": 4.0,
        "target": {"kind": "feature", "feature": "f2", "field": field}}})
    };
    d.insert("paramDefs".into(), def("offset"));
    assert_eq!(values(&d, "f2"), None);
    d.insert("paramDefs".into(), def("name"));
    assert_eq!(values(&d, "f2"), Some([4.0, 0.0]));
    assert_eq!(values(&doc(json!([{"id": "f2", "type": "move", "offset": 1.0}])), "f2"), None);
}

#[test]
fn zero_values_go_when_the_placing_ends_with_a_change() {
    let before = placed(json!({"offset": 0, "angle": 20.0}));
    let run = || Run::new(before.clone(), "Joint".into(), "Edit".into(), "f2".into(), Vec::new());
    let mut d = before.clone();
    assert_eq!(run().finish(&mut d, true), Ok(None));
    assert_eq!(d, before, "a run that changed nothing writes nothing");
    let mut d = placed(json!({"offset": 0.0, "angle": 0.0}));
    assert_eq!(run().finish(&mut d, true), Ok(Some((before.clone(), "Edit".into()))));
    assert_eq!(d, placed(json!({})));
    let mut d = placed(json!({"offset": 2.5, "angle": 0.0}));
    assert_eq!(run().finish(&mut d, false), Ok(None));
    assert_eq!(d, before);
}

#[test]
fn the_axis_reads_from_the_builds_mark() {
    let result = |mark: Value| json!({"datumMarks": {"f2": mark}}).as_object().unwrap().clone();
    let good = result(json!({"kind": "axis", "origin": [3.0, -2.0, 5.5], "dir": [2.0, 4.0, 4.0]}));
    let (at, dir) = axis(&good, "f2").unwrap();
    assert_eq!(at, DVec3::new(3.0, -2.0, 5.5));
    assert!((dir - DVec3::new(1.0, 2.0, 2.0) / 3.0).length() < 1e-12);
    assert_eq!(axis(&good, "f3"), None);
    assert_eq!(axis(&result(json!({"origin": [3.0, -2.0, 5.5], "dir": [0.0, 0.0, 0.0]})), "f2"), None);
    assert_eq!(axis(&result(json!({"origin": [3.0, -2.0], "dir": [0.0, 0.0, 1.0]})), "f2"), None);
    assert_eq!(axis(&Map::new(), "f2"), None);
}

#[test]
fn a_side_gives_its_face_and_any_other_entry_itself() {
    let f = face("body2", [3.5, -2.0, 7.25]);
    assert_eq!(face_of(&json!({"body": "body2", "face": f})), &f);
    assert_eq!(face_of(&f), &f);
}
