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

fn turned(more: Value) -> Editor {
    let mut e = editor();
    e.entities =
        vec![json!({"id": "r1", "type": "rectangle", "x": 12, "y": -7, "width": 30, "height": 18, "angle": 20})];
    e.entities.extend(more.as_array().unwrap().clone());
    e.resolve(false);
    e
}

/// The rectangle's corners as solved, and its numbers as stored.
fn box_of(e: &Editor) -> ([DVec2; 4], [f64; 3]) {
    let r = &e.entities[0];
    let [x, y, w, h, a] = ["x", "y", "width", "height", "angle"].map(|k| r[k].as_f64().unwrap());
    (fundacad_sketch::geom::rect_corners(x, y, w, h, a).map(|q| p(q.x, q.y)), [w, h, a])
}

#[test]
fn a_typed_distance_between_two_sides_of_a_turned_rectangle_sizes_it() {
    for (pair, size) in [([0, 2], [30.0, 25.0, 20.0]), ([1, 3], [25.0, 18.0, 20.0])] {
        for pair in [pair, [pair[1], pair[0]]] {
            let mut e = turned(json!([]));
            let (was, _) = box_of(&e);
            let mid = |k: usize| (was[k] + was[(k + 1) % 4]) / 2.0;
            click(&mut e, mid(pair[0]));
            assert_eq!(click(&mut e, mid(pair[1])), asks("d1", DimStep::Swap));
            let start = e.dims(0.0)[0].from;
            e.set_dim("constraints.d1.value", 25.0).unwrap();
            let (now, sizes) = box_of(&e);
            assert_eq!(sizes, size, "{pair:?}");
            assert!((e.dims(0.0)[0].value - 25.0).abs() < 1e-9 && e.solved.conflicts.is_empty());
            assert!(now.iter().any(|q| q.distance(start) < 1e-6), "{pair:?} the first side stays");
        }
    }
}

#[test]
fn a_typed_side_length_sizes_a_turned_rectangle_and_what_hangs_on_it_follows() {
    let mut e = turned(json!([{"id": "l1", "type": "line", "x1": 50, "y1": 3, "x2": 70, "y2": 21}]));
    let (was, _) = box_of(&e);
    e.constraints = vec![json!({"type": "coincident", "e1": "l1", "p1": 0, "e2": "r1", "p2": 2})];
    e.resolve(false);
    click(&mut e, (was[0] + was[1]) / 2.0);
    e.set_dim("constraints.d1.value", 41.5).unwrap();
    let (now, sizes) = box_of(&e);
    assert_eq!(sizes, [41.5, 18.0, 20.0]);
    assert!(now[0].distance(was[0]) < 1e-6);
    let l = &e.entities[1];
    assert!(p(l["x1"].as_f64().unwrap(), l["y1"].as_f64().unwrap()).distance(now[2]) < 1e-6);
}

#[test]
fn a_turned_rectangle_two_distances_disagree_on_refuses_and_stays() {
    let mut e = turned(json!([]));
    e.constraints = vec![
        json!({"type": "distance", "id": "d1", "line": "r1~1", "value": 18}),
        json!({"type": "p2lDistance", "id": "d2", "e": "r1", "p": 0, "line": "r1~2", "value": 18}),
    ];
    e.resolve(false);
    let was = (e.entities.clone(), e.constraints.clone());
    assert_eq!(e.set_dim("constraints.d2.value", 22.0), Err(t("sketch.problem.conflicts")));
    assert_eq!((e.entities.clone(), e.constraints.clone()), was);
}

#[test]
fn a_typed_distance_moves_circles_and_keeps_their_size() {
    for (a, b) in [(C2, C1), (P1, C1), (C1, L1)] {
        for to in [9.0, 40.0] {
            let mut e = editor();
            click(&mut e, a);
            let (key, _) = click(&mut e, b).unwrap();
            e.set_dim(&key, to).unwrap();
            let dim = e.dims(0.0).into_iter().find(|d| d.key == key).unwrap();
            assert!((dim.from.distance(dim.to) - to).abs() < 1e-6, "{key} {to}");
            for (i, r) in [(3, 8.0), (4, 5.0)] {
                assert!((e.entities[i]["radius"].as_f64().unwrap() - r).abs() < 1e-6, "{} {to}", e.entities[i]);
            }
        }
    }
}

/// The turned rectangle with `cs` and a distance of its size across the sides facing along `side`.
fn sized_turned(side: usize, more: Value, cs: Value) -> Editor {
    let mut e = turned(more);
    e.constraints = cs.as_array().unwrap().clone();
    let size = if side == 1 { 18 } else { 30 };
    e.constraints.push(json!({"type": "distance", "id": "d1", "line": format!("r1~{side}"), "value": size}));
    e.resolve(false);
    e
}

#[test]
fn a_typed_distance_keeps_a_fixed_corner_of_a_turned_rectangle() {
    let at = box_of(&turned(json!([]))).0;
    for (side, size) in [(1, [30.0, 25.5, 20.0]), (2, [25.5, 18.0, 20.0])] {
        for k in 0..4 {
            let end = json!([{"id": "l1", "type": "line", "x1": 70, "y1": 21, "x2": at[k].x, "y2": at[k].y}]);
            for (more, cs) in [
                (json!([]), json!([{"type": "fix", "e": "r1", "p": k}])),
                (end.clone(), json!([{"type": "fix", "e": "l1", "p": 1}])),
            ] {
                let mut e = sized_turned(side, more, cs);
                e.set_dim("constraints.d1.value", 25.5).unwrap();
                let (now, sizes) = box_of(&e);
                assert!(now[k].distance(at[k]) < 1e-6, "side {side} corner {k} moved to {}", now[k]);
                assert_eq!(sizes, size, "side {side} corner {k}");
                assert!((e.dims(0.0)[0].value - 25.5).abs() < 1e-9);
            }
        }
    }
}

#[test]
fn a_typed_distance_between_two_fixed_corners_of_a_turned_rectangle_refuses() {
    for (a, b, side, free) in [(0, 2, 1, false), (0, 2, 2, false), (1, 2, 1, false), (1, 2, 2, true), (3, 2, 1, true)] {
        let cs = json!([{"type": "fix", "e": "r1", "p": a}, {"type": "fix", "e": "r1", "p": b}]);
        let mut e = sized_turned(side, json!([]), cs);
        let (was, _) = box_of(&e);
        let held = (e.entities.clone(), e.constraints.clone());
        let r = e.set_dim("constraints.d1.value", 25.5);
        if free {
            r.unwrap();
            let (now, _) = box_of(&e);
            assert!([a, b].iter().all(|&k| now[k].distance(was[k]) < 1e-6), "{a} {b} side {side}");
        } else {
            assert_eq!(r, Err(t("sketch.problem.conflicts")), "{a} {b} side {side}");
            assert_eq!((e.entities.clone(), e.constraints.clone()), held);
        }
    }
}
