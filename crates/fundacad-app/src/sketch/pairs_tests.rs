use glam::DVec2;
use serde_json::{json, Value};

use crate::sketch::menu::Entry;
use crate::sketch::{add_sketch, Editor, Tool};

fn editor(shapes: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.resolve(false);
    e
}

fn shapes() -> Value {
    json!([
        {"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 1},
        {"id": "l2", "type": "line", "x1": 0, "y1": 10, "x2": 20, "y2": 14},
        {"id": "l3", "type": "line", "x1": 0, "y1": 20, "x2": 20, "y2": 26},
        {"id": "c1", "type": "circle", "x": 40, "y": 0, "radius": 5},
        {"id": "c2", "type": "circle", "x": 60, "y": 0, "radius": 4},
        {"id": "p1", "type": "point", "x": 30, "y": 30},
        {"id": "p2", "type": "point", "x": 50, "y": 33},
        {"id": "r1", "type": "rectangle", "x": 0, "y": 50, "width": 10, "height": 4}
    ])
}

fn labels(e: &Editor) -> Vec<&'static str> {
    e.pair_options(None, 1.0).into_iter().map(|o| o.label).collect()
}

fn select(ids: &[&str]) -> Editor {
    let mut e = editor(shapes());
    e.selected = ids.iter().map(|s| s.to_string()).collect();
    e
}

#[test]
fn two_lines_offer_the_line_pairs() {
    let e = select(&["l1", "l2"]);
    assert_eq!(labels(&e), ["horizontal", "vertical", "parallel", "perpendicular", "equal", "collinear"]);
}

#[test]
fn three_lines_chain_to_the_first_and_drop_perpendicular() {
    let mut e = select(&["l1", "l2", "l3"]);
    assert!(!labels(&e).contains(&"perpendicular"));
    let n = e.constraints.len();
    assert!(e.rule_key("parallel").is_some());
    assert_eq!(e.tool, Tool::Select);
    let added = &e.constraints[n..];
    assert_eq!(added.len(), 2);
    assert!(added.iter().all(|c| c["type"] == "parallel" && c["l1"] == "l1"));
}

#[test]
fn a_rectangle_side_is_a_line_but_not_horizontal() {
    let e = select(&["l1", "r1~1"]);
    assert_eq!(labels(&e), ["parallel", "perpendicular", "equal", "collinear"]);
}

#[test]
fn two_circles_offer_concentric_equal_and_tangent() {
    let mut e = select(&["c1", "c2"]);
    assert_eq!(labels(&e), ["concentric", "equal", "tangent", "alignHorizontally", "alignVertically"]);
    let n = e.constraints.len();
    assert!(e.pick_key("equal").is_some());
    assert_eq!(e.constraints[n]["type"], "equalRadius");
}

#[test]
fn a_point_and_a_line_offer_on_curve_and_midpoint() {
    let e = select(&["p1", "l1"]);
    assert_eq!(labels(&e), ["onCurve", "midpoint"]);
}

#[test]
fn two_points_offer_coincident_and_alignment() {
    let mut e = select(&["p1", "p2"]);
    assert_eq!(labels(&e), ["coincident", "alignHorizontally", "alignVertically"]);
    let n = e.constraints.len();
    assert!(e.rule_key("horizontal").is_some());
    assert_eq!(e.constraints[n]["type"], "horizontalPoints");
}

#[test]
fn two_points_and_an_axis_offer_symmetric() {
    let e = select(&["p1", "p2", "l1"]);
    assert!(labels(&e).contains(&"symmetric"));
}

#[test]
fn a_clicked_line_end_makes_the_line_a_point() {
    let e = select(&["p1", "l1"]);
    let near_end = e.pair_options(Some(DVec2::new(20.0, 1.0)), 1.0);
    assert_eq!(near_end.first().map(|o| o.label), Some("coincident"));
    assert_eq!(near_end[0].cs[0]["p2"], 1);
}

#[test]
fn the_menu_lists_the_pairs_for_a_multi_selection() {
    let mut e = select(&["c1", "c2"]);
    let rows = e.menu(None, 1.0);
    assert!(rows.iter().any(|r| matches!(r, Entry::Pair(p) if p.label == "concentric")));
    let row = rows.iter().find(|r| matches!(r, Entry::Pair(_))).unwrap().clone();
    assert!(e.menu_run(&row).is_some());
    assert!(e.constraints.iter().any(|c| c["type"] == "concentric"));
}

#[test]
fn a_key_that_does_not_fit_arms_the_tool() {
    let mut e = select(&["c1", "c2"]);
    e.rule_key("parallel");
    assert_eq!(e.tool, Tool::Constrain("parallel"));
}
