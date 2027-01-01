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
