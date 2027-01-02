use glam::{dvec3, vec3};
use serde_json::{json, Value};

use super::*;
use crate::tools::{started, tool};

fn doc(points: Value) -> Doc {
    json!({"features": [{"id": "c1", "type": "curve", "points": points}]}).as_object().unwrap().clone()
}

#[test]
fn a_new_curve_waits_for_its_points_even_with_something_picked() {
    let body = Selection { picks: vec![crate::selection::Pick::Body { body: "body1".into() }] };
    let start = started(tool("curve").unwrap(), &Doc::new(), &body).unwrap().1;
    assert_eq!((start.feature["points"].clone(), start.need), (json!([]), vec![POINTS]));
}

#[test]
fn a_point_is_numbered_on_from_the_last_and_keeps_what_it_follows() {
    let mut d = doc(json!([{"id": "p7", "x": 1, "y": 2, "z": 3}, {"id": "p2", "x": 4, "y": 5, "z": 6}]));
    let on = json!({"datum": "pt"});
    add(&mut d, "c1", &Spot { at: vec3(1.23456, -7.5, 9.0), by: Some(on.clone()) }).unwrap();
    add(&mut d, "c1", &typed_after(Some(dvec3(3.5, 4.0, -5.0)))).unwrap();
    let f = &d["features"][0];
    assert_eq!(points(f)[2], json!({"id": "p8", "x": 1.2346, "y": -7.5, "z": 9.0, "on": on}));
    assert_eq!(points(f)[3], json!({"id": "p9", "x": 13.5, "y": 4.0, "z": -5.0}));
    assert_eq!((follows(&points(f)[2]), follows(&points(f)[3])), (true, false));
}

#[test]
fn a_curve_stands_from_two_points_and_a_closed_one_from_three() {
    let p = |n: usize| (0..n).map(|i| json!({"id": format!("p{i}"), "x": i, "y": 0, "z": 0})).collect::<Value>();
    let holds = |n: usize, closed: bool| stands(&json!({"type": "curve", "points": p(n), "closed": closed}));
    assert_eq!([holds(1, false), holds(2, false), holds(2, true), holds(3, true)], [false, true, false, true]);
}

#[test]
fn a_path_is_a_shown_curve_or_sketch_above_the_marker() {
    let curve = |id: &str| json!({"id": id, "type": "curve", "points": []});
    let mut d = json!({
        "features": [curve("a"), curve("hid"), curve("off"), curve("late")],
        "rollback": 3,
        "suppressed": ["off"],
        "planeVisibility": {"hid": false},
    });
    let d = d.as_object_mut().unwrap();
    assert_eq!(build::path_candidates(d, false, None), ["a"]);
    assert_eq!(build::path_candidates(d, true, None), ["a", "hid"]);
}

#[test]
fn a_crossing_takes_what_is_picked_but_no_part_twice_and_no_two_planes() {
    let body = |b: &str| Pick::Body { body: b.into() };
    let plane = |p: &str| Pick::Plane { id: p.into() };
    let of = |picks: Vec<Pick>| {
        let f = started(tool("curve-cross").unwrap(), &Doc::new(), &Selection { picks }).unwrap().1.feature;
        (f["first"].clone(), f["second"].clone())
    };
    let (a, b, xy) = (json!({"body": "a"}), json!({"body": "b"}), json!({"plane": "XY"}));
    assert_eq!(of(vec![]), (Value::Null, Value::Null));
    assert_eq!(of(vec![body("a"), body("a"), body("b")]), (a.clone(), b));
    assert_eq!(of(vec![plane("XY"), plane("XZ"), body("a")]), (xy, a));
}

#[test]
fn the_second_side_of_a_crossing_is_refused_in_words() {
    let f = json!({"id": "c1", "type": "curve", "kind": "cross", "first": {"body": "a"}});
    let mut d = json!({"features": [f]}).as_object().unwrap().clone();
    let mut r = crate::tools::run::Run::new(d.clone(), "".into(), "".into(), "c1".into(), vec![FIRST, SECOND]);
    r.set_arm(&mut d, Some(SECOND));
    let mut take = |v: Value| r.pick(&mut d, v, None);
    assert_eq!(take(json!({"body": "a"})), Err(i18n::t("tool.curve.sameBody")));
    assert_eq!(take(json!({"plane": "XZ"})), Ok(()));
    assert!(stands(&d["features"][0]));
    r.set_arm(&mut d, Some(FIRST));
    assert_eq!(r.pick(&mut d, json!({"plane": "XY"}), None), Err(i18n::t("tool.curve.twoPlanes")));
}

#[test]
fn a_bridge_waits_for_two_ends_and_takes_no_end_twice() {
    let (id, start) = started(tool("curve-bridge").unwrap(), &Doc::new(), &Selection { picks: vec![] }).unwrap();
    let mut f = start.feature.clone();
    f["id"] = json!(id);
    let mut d = json!({"features": [f]}).as_object().unwrap().clone();
    let mut r = crate::tools::run::Run::new(d.clone(), "".into(), "".into(), id, start.need);
    r.set_arm(&mut d, Some(FROM));
    let (a, b) = (json!({"curve": "c0", "end": "end"}), json!({"sketch": "s", "entity": "l", "p": 0}));
    assert_eq!((step_of(&a), step_of(&b), step_of(&json!({"sketch": "s"}))), (Some("c0"), Some("s"), None));
    r.pick(&mut d, a.clone(), None).unwrap();
    assert_eq!((r.arm, stands(&d["features"][0])), (Some(TO), false));
    assert_eq!(r.pick(&mut d, a, None), Err(i18n::t("tool.curve.sameEnd")));
    r.pick(&mut d, b, None).unwrap();
    assert_eq!((r.arm, stands(&d["features"][0])), (None, true));
}

#[test]
fn a_new_point_is_not_driven_by_the_parameter_of_a_deleted_one() {
    use fundacad_core::params::edit::{recompute, set_param_expr};
    let p = |id: &str| json!({"id": id, "x": 1, "y": 2, "z": 3});
    let mut d = doc(json!([p("p1"), p("p2"), p("p3")]));
    let target = json!({"kind": "feature", "feature": "c1", "field": "points.p3.z"});
    d.insert("parameters".into(), json!({"span": 5.0, "d1": 10.0}));
    d.insert(
        "paramDefs".into(),
        json!({"span": {"expr": "5", "value": 5.0, "unit": "mm"},
            "d1": {"expr": "span * 2", "value": 10.0, "unit": "mm", "target": target}}),
    );
    recompute(&mut d);
    assert_eq!(points(&d["features"][0])[2]["z"], json!(10));
    d["features"][0]["points"].as_array_mut().unwrap().pop();
    add(&mut d, "c1", &Spot { at: vec3(4.0, 5.0, 6.0), by: None }).unwrap();
    set_param_expr(&mut d, "span", "20").unwrap();
    assert_eq!(points(&d["features"][0])[2], json!({"id": "p4", "x": 4.0, "y": 5.0, "z": 6.0}));
}
