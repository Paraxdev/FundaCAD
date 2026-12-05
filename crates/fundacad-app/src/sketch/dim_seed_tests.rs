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
    assert_eq!(added[0], json!({"type": "parallel", "l1": "l1", "l2": "l3"}), "added before the dimension");
    assert_eq!(added[1]["type"], "p2lDistance");
    assert_eq!(added[1]["e"], "l1");
    assert_eq!(added[1]["value"], 8.0);
}

#[test]
fn a_reference_distance_between_parallel_lines_holds_nothing_parallel() {
    let mut e = editor();
    e.reference = true;
    e.selected = vec!["l1".into(), "l3".into()];
    e.arm(Tool::Dimension);
    assert!(e.constraints.iter().all(|c| c["type"] != "parallel"));
    assert_eq!(e.constraints.last().unwrap()["driven"], true);
}

#[test]
fn a_reference_length_and_diameter_are_driven_and_hold_no_shape() {
    for id in ["l1", "c1"] {
        let mut e = editor();
        e.reference = true;
        e.selected = vec![id.into()];
        e.arm(Tool::Dimension);
        let dim = e.constraints.last_mut().unwrap();
        assert_eq!(dim["driven"], true, "{id}");
        dim["value"] = json!(50.0);
        e.resolve(false);
        let size = match e.solved.entities.iter().find(|x| x.id() == id).unwrap() {
            fundacad_sketch::Entity::Line { x1, y1, x2, y2, .. } => (x2 - x1).hypot(y2 - y1),
            fundacad_sketch::Entity::Circle { radius, .. } => radius * 2.0,
            _ => unreachable!(),
        };
        assert!((size - 50.0).abs() > 1.0, "{id} was resized to its reference value");
    }
}

#[test]
fn parallel_lines_already_both_horizontal_take_no_parallel() {
    let mut e = editor();
    e.constraints.push(json!({"type": "horizontal", "line": "l1"}));
    e.constraints.push(json!({"type": "horizontal", "line": "l3"}));
    e.selected = vec!["l1".into(), "l3".into()];
    e.arm(Tool::Dimension);
    assert!(e.constraints.iter().all(|c| c["type"] != "parallel"));
}

#[test]
fn seeding_the_same_pair_again_replaces_its_dimension_and_keeps_the_id() {
    let mut e = editor();
    for pair in [["c2", "c1"], ["c1", "c2"]] {
        e.set_tool(Tool::Select);
        e.selected = pair.iter().map(|s| s.to_string()).collect();
        e.arm(Tool::Dimension);
    }
    let gaps: Vec<&Value> = e.constraints.iter().filter(|c| c["type"] == "c2cDistance").collect();
    assert_eq!(gaps.len(), 1);
    assert_eq!((&gaps[0]["c1"], &gaps[0]["c2"]), (&json!("c1"), &json!("c2")), "ordered by id as FundaCAD 1");
}

fn seeded(extra: Value, ids: [&str; 2]) -> Vec<Value> {
    let mut e = editor();
    e.entities.push(extra);
    e.resolve(false);
    e.selected = ids.iter().map(|s| s.to_string()).collect();
    let n = e.constraints.len();
    e.arm(Tool::Dimension);
    e.constraints[n..].to_vec()
}

#[test]
fn a_circle_inside_another_gets_its_minimum_clearance() {
    let added = seeded(json!({"id": "c3", "type": "circle", "x": 41, "y": 0, "radius": 2}), ["c3", "c1"]);
    assert_eq!(added[0]["type"], "c2cDistance");
    assert_eq!(added[0]["value"], 2.0);
}

#[test]
fn concentric_circles_get_their_radial_gap_held_concentric() {
    let added = seeded(json!({"id": "c3", "type": "circle", "x": 40, "y": 0, "radius": 2}), ["c1", "c3"]);
    assert_eq!(added[0], json!({"type": "concentric", "c1": "c3", "c2": "c1"}));
    assert_eq!(
        (&added[1]["type"], &added[1]["inner"], &added[1]["outer"]),
        (&json!("radialGap"), &json!("c3"), &json!("c1"))
    );
    assert_eq!(added[1]["value"], 3.0);
}

#[test]
fn a_circle_and_a_line_or_a_point_get_the_distance_to_its_rim() {
    let added = arm_with(&["c1", "l3"]).1;
    assert_eq!(added[0]["type"], "c2lDistance");
    assert_eq!((&added[0]["circle"], &added[0]["line"], &added[0]["value"]), (&json!("c1"), &json!("l3"), &json!(3.0)));
    let added = arm_with(&["p1", "c1"]).1;
    assert_eq!(added[0]["type"], "p2cDistance");
    assert_eq!((&added[0]["e"], &added[0]["p"], &added[0]["circle"]), (&json!("p1"), &json!(0), &json!("c1")));
}

#[test]
fn overlapping_circles_start_empty() {
    assert!(seeded(json!({"id": "c3", "type": "circle", "x": 46, "y": 0, "radius": 3}), ["c1", "c3"]).is_empty());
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

#[test]
fn the_radius_or_diameter_choice_lasts_for_one_dimension() {
    let mut e = editor();
    e.set_tool(Tool::Dimension);
    e.dim_round = Some("radius");
    e.dimension("c1");
    assert_eq!(e.constraints.last().unwrap()["type"], "radius");
    assert_eq!(e.dim_round, None, "FundaCAD 1's resetDimPicks clears it");
    e.dimension("c2");
    assert_eq!(e.constraints.last().unwrap()["type"], "diameter");
}
