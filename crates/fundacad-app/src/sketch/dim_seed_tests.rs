use glam::DVec2;
use serde_json::{json, Value};

use super::signed_angle;
use crate::sketch::{add_sketch, Editor, Tool};

fn editor() -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = json!([
        {"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 0},
        {"id": "l2", "type": "line", "x1": 0, "y1": 0, "x2": 0, "y2": 15},
        {"id": "l3", "type": "line", "x1": 0, "y1": 8, "x2": 20, "y2": 8},
        {"id": "c1", "type": "circle", "x": 40, "y": 0, "radius": 5},
        {"id": "c2", "type": "circle", "x": 60, "y": 0, "radius": 4},
        {"id": "a1", "type": "arc", "x1": 80, "y1": 0, "x2": 90, "y2": 0, "mx": 85, "my": 5},
        {"id": "p1", "type": "point", "x": 30, "y": 30},
        {"id": "p2", "type": "point", "x": 33, "y": 34},
        {"id": "r1", "type": "rectangle", "x": 0, "y": 50, "width": 10, "height": 4}
    ])
    .as_array()
    .unwrap()
    .clone();
    e.resolve(false);
    e
}

fn arm_with(ids: &[&str]) -> (Editor, Vec<Value>) {
    let mut e = editor();
    e.selected = ids.iter().map(|s| s.to_string()).collect();
    let n = e.constraints.len();
    e.arm(Tool::Dimension);
    let added = e.constraints[n..].to_vec();
    (e, added)
}

#[test]
fn a_line_gets_its_length() {
    let (e, added) = arm_with(&["l1"]);
    assert_eq!(e.tool, Tool::Dimension);
    assert_eq!(added[0]["type"], "distance");
    assert_eq!(added[0]["value"], 20.0);
}

#[test]
fn a_circle_gets_its_diameter_and_an_arc_its_radius() {
    assert_eq!(arm_with(&["c1"]).1[0]["type"], "diameter");
    assert_eq!(arm_with(&["a1"]).1[0]["type"], "radius");
}

#[test]
fn two_crossing_lines_get_an_angle() {
    let added = arm_with(&["l1", "l2"]).1;
    assert_eq!(added[0]["type"], "angle");
    assert_eq!(added[0]["value"], 90.0);
}

#[test]
fn two_parallel_lines_get_their_distance_held_parallel() {
    let added = arm_with(&["l3", "l1"]).1;
    assert_eq!(added[0]["type"], "p2lDistance");
    assert_eq!(added[0]["e"], "l1");
    assert_eq!(added[0]["value"], 8.0);
    assert_eq!(added[1]["type"], "parallel");
}

#[test]
fn two_points_get_their_distance() {
    let added = arm_with(&["p1", "p2"]).1;
    assert_eq!(added[0]["type"], "p2pDistance");
    assert_eq!(added[0]["value"], 5.0);
}

#[test]
fn a_point_and_a_line_get_the_distance_to_it() {
    let added = arm_with(&["l1", "p1"]).1;
    assert_eq!(added[0]["type"], "p2lDistance");
    assert_eq!(added[0]["value"], 30.0);
}

#[test]
fn two_circles_get_their_rim_gap() {
    let added = arm_with(&["c1", "c2"]).1;
    assert_eq!(added[0]["type"], "c2cDistance");
    assert_eq!(added[0]["value"], 11.0);
}

#[test]
fn a_rectangle_or_three_shapes_start_empty() {
    assert!(arm_with(&["r1~0"]).1.is_empty());
    assert!(arm_with(&["l1", "l2", "l3"]).1.is_empty());
}

#[test]
fn the_signed_angle_wraps_into_the_half_turn() {
    let l = |a: (f64, f64), b: (f64, f64)| (DVec2::new(a.0, a.1), DVec2::new(b.0, b.1));
    assert_eq!(signed_angle(l((0.0, 0.0), (1.0, 0.0)), l((0.0, 0.0), (0.0, -1.0))), -90.0);
    assert_eq!(signed_angle(l((0.0, 0.0), (-1.0, 0.0)), l((0.0, 0.0), (1.0, 0.0))), 180.0);
}
