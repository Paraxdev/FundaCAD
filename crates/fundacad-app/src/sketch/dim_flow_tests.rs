use glam::DVec2;
use serde_json::{json, Value};

use super::DimStep;
use crate::i18n::t;
use crate::sketch::{add_sketch, Editor, Tool};

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn editor() -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = json!([
        {"id": "l1", "type": "line", "x1": 5, "y1": 3, "x2": 45, "y2": 33},
        {"id": "l2", "type": "line", "x1": 2, "y1": 17, "x2": 34, "y2": 41},
        {"id": "l3", "type": "line", "x1": 45, "y1": -20, "x2": 60, "y2": 0},
        {"id": "c1", "type": "circle", "x": -30, "y": -12, "radius": 8},
        {"id": "c2", "type": "circle", "x": -60, "y": 28, "radius": 5},
        {"id": "p1", "type": "point", "x": -20, "y": 30},
        {"id": "r1", "type": "rectangle", "x": 100, "y": 50, "width": 30, "height": 14},
        {"id": "b1", "type": "spline", "points": [{"x": 0, "y": -60}, {"x": 20, "y": -50}, {"x": 40, "y": -70}]}
    ])
    .as_array()
    .unwrap()
    .clone();
    e.resolve(false);
    e.set_tool(Tool::Dimension);
    e
}

const L1: DVec2 = DVec2::new(25.0, 18.0);
const L2: DVec2 = DVec2::new(18.0, 29.0);
const L3: DVec2 = DVec2::new(52.5, -10.0);
const C1: DVec2 = DVec2::new(-22.0, -12.0);
const C2: DVec2 = DVec2::new(-55.0, 28.0);
const P1: DVec2 = DVec2::new(-20.0, 30.0);

/// Clicks at `at`, what the field to open is and how the step ends.
fn click(e: &mut Editor, at: DVec2) -> Option<(String, DimStep)> {
    e.click(at, 10.0);
    e.dim_ask.take().map(|a| (a.key, a.step))
}

fn asks(key: &str, step: DimStep) -> Option<(String, DimStep)> {
    Some((format!("constraints.{key}.value"), step))
}

fn types(e: &Editor) -> Vec<&str> {
    e.constraints.iter().map(|c| c["type"].as_str().unwrap()).collect()
}

#[test]
fn a_second_shape_turns_the_length_into_the_distance_or_angle_between_both() {
    let mut e = editor();
    let drawn = e.entities.clone();
    assert_eq!(click(&mut e, L1), asks("d1", DimStep::New));
    assert_eq!((types(&e), e.first.as_deref()), (vec!["distance"], Some("l1")));
    assert_eq!(click(&mut e, L2), asks("d1", DimStep::Swap));
    assert_eq!(types(&e), ["parallel", "p2lDistance"]);
    assert_eq!(e.first, None);
    assert_eq!(e.entities, drawn);

    let mut e = editor();
    click(&mut e, L1);
    assert_eq!(click(&mut e, L3), asks("d1", DimStep::Swap));
    let angle = e.constraints[0]["value"].as_f64().unwrap();
    assert!((angle - (20f64.atan2(15.0) - 30f64.atan2(40.0)).to_degrees()).abs() < 1e-3, "{angle}");
    assert_eq!(click(&mut e, C1), asks("d2", DimStep::New), "the third shape starts over");
    assert_eq!(types(&e), ["angle", "diameter"]);
}

#[test]
fn every_pair_has_a_label_that_spans_its_value() {
    let edge = p(100.0, 43.0);
    for (a, b, ty, name) in [
        (L1, L2, "p2lDistance", "Distance between Line 1 and Line 2"),
        (P1, L1, "p2lDistance", "Distance between Point 1 and Line 1"),
        (edge, P1, "p2lDistance", "Distance between Point 1 and Rectangle 1 edge 1"),
        (C1, L1, "c2lDistance", "Distance between Circle 1 and Line 1"),
        (P1, C1, "p2cDistance", "Distance between Point 1 and Circle 1"),
        (C2, C1, "c2cDistance", "Distance between Circle 1 and Circle 2"),
    ] {
        let mut e = editor();
        click(&mut e, a);
        let (key, _) = click(&mut e, b).unwrap();
        assert_eq!(e.constraints.last().unwrap()["type"], ty, "{name}");
        let dim = e.dims(0.0).into_iter().find(|d| d.key == key).expect(name);
        assert_eq!(dim.label, name);
        assert!(dim.value > 0.0 && (dim.from.distance(dim.to) - dim.value).abs() < 1e-3, "{name} {dim:?}");
        let to = dim.value + 2.5;
        assert!(e.set_dim(&key, to).is_ok(), "{name}");
        let dim = e.dims(0.0).into_iter().find(|d| d.key == key).unwrap();
        assert!((dim.from.distance(dim.to) - to).abs() < 1e-3, "{name} {dim:?}");
    }
}

#[test]
fn nested_circles_and_two_points_have_their_label_too() {
    for (extra, ids, ty, value) in [
        (json!({"id": "x1", "type": "circle", "x": -30, "y": -12, "radius": 3}), ["c1", "x1"], "radialGap", 5.0),
        (json!({"id": "x1", "type": "circle", "x": -27, "y": -12, "radius": 2}), ["c1", "x1"], "c2cDistance", 3.0),
        (json!({"id": "x1", "type": "point", "x": -17, "y": 34}), ["p1", "x1"], "p2pDistance", 5.0),
    ] {
        let mut e = editor();
        e.entities.push(extra);
        e.resolve(false);
        e.selected = ids.map(String::from).to_vec();
        e.arm(Tool::Dimension);
        let key = e.dim_ask.take().unwrap().key;
        assert_eq!(e.constraints.last().unwrap()["type"], ty);
        let dim = e.dims(0.0).into_iter().find(|d| d.key == key).expect(ty);
        assert!((dim.value - value).abs() < 1e-6 && (dim.from.distance(dim.to) - value).abs() < 1e-6, "{ty} {dim:?}");
    }
}

#[test]
fn a_shape_or_pair_with_a_dimension_opens_that_one() {
    let mut e = editor();
    click(&mut e, L1);
    e.end_dim();
    let held = e.constraints.clone();
    assert_eq!(click(&mut e, L1), asks("d1", DimStep::Same));
    assert_eq!(e.constraints, held);
    assert_eq!(click(&mut e, L3), asks("d2", DimStep::New), "a length made before stays beside the angle");
    assert_eq!(types(&e), ["distance", "angle"]);
    let held = e.constraints.clone();
    assert_eq!(click(&mut e, L3), asks("d3", DimStep::New));
    assert_eq!(click(&mut e, L1), asks("d2", DimStep::Back));
    assert_eq!(e.constraints, held, "the length made on the way is gone again");
}

#[test]
fn shapes_without_a_dimension_between_them_are_dimensioned_one_by_one() {
    let mut e = editor();
    click(&mut e, p(100.0, 43.0));
    assert_eq!(click(&mut e, p(115.0, 50.0)), asks("d2", DimStep::New), "two sides of one rectangle");
    assert_eq!(types(&e), ["distance", "distance"]);

    let mut e = editor();
    click(&mut e, L1);
    e.end_dim();
    assert_eq!(click(&mut e, L2), asks("d2", DimStep::New), "the first was settled");
    assert_eq!(click(&mut e, p(-90.0, -90.0)), None);
    assert_eq!(click(&mut e, C1), asks("d3", DimStep::New), "a click beside everything drops the first");
    e.dim_round = Some("radius");
    assert_eq!(click(&mut e, C2), asks("d4", DimStep::New));
    assert_eq!(types(&e), ["distance", "distance", "diameter", "radius"]);
}

#[test]
fn a_point_first_asks_for_the_second_and_esc_forgets_it() {
    let mut e = editor();
    assert_eq!(click(&mut e, P1), None);
    assert_eq!((e.first.as_deref(), e.notice.take()), (Some("p1"), Some(t("sketch.dim.pickSecond"))));
    assert!(e.escape());
    assert_eq!((e.first.as_deref(), e.tool), (None, Tool::Dimension));
    assert_eq!(click(&mut e, L1), asks("d1", DimStep::New));
    assert_eq!(types(&e), ["distance"]);
}

#[test]
fn rectangle_sides_facing_each_other_measure_without_an_extra_parallel() {
    let mut e = editor();
    click(&mut e, p(100.0, 43.0));
    assert_eq!(click(&mut e, p(100.0, 57.0)), asks("d1", DimStep::Swap));
    assert_eq!(types(&e), ["p2lDistance"]);
    assert_eq!(e.constraints[0]["value"], 14.0);
    assert!(e.solved.over.is_empty() && e.solved.conflicts.is_empty());
    e.set_dim("constraints.d1.value", 20.0).unwrap();
    let height: Vec<&Value> = e.entities.iter().filter(|x| x["id"] == "r1").map(|x| &x["height"]).collect();
    assert!((height[0].as_f64().unwrap() - 20.0).abs() < 1e-6);
}
