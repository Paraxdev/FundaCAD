use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::super::{add_sketch, dims, Editor};
use super::DimRow;

fn editor(entities: Value, constraints: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = entities.as_array().unwrap().clone();
    e.constraints = constraints.as_array().unwrap().clone();
    e.resolve(false);
    e
}

fn row(e: &Editor, slot: &str) -> DimRow {
    e.dim_rows().into_iter().find(|r| r.slot == slot).unwrap_or_else(|| panic!("a row for {slot}"))
}

#[test]
fn shapes_count_by_kind_and_say_what_holds_them() {
    let e = editor(
        json!([
            {"id": "a", "type": "line", "x1": 0, "y1": 0, "x2": 30, "y2": 0},
            {"id": "c", "type": "circle", "x": 50, "y": 0, "radius": 4, "construction": true},
            {"id": "b", "type": "line", "x1": 0, "y1": 20, "x2": 30, "y2": 20}
        ]),
        json!([{"type": "fix", "e": "a", "p": 0}, {"type": "fix", "e": "a", "p": 1}]),
    );
    let rows = e.shape_rows();
    assert_eq!(rows.iter().map(|r| r.name()).collect::<Vec<_>>(), ["Line 1", "Circle 1", "Line 2"]);
    assert_eq!(rows[0].hint(), "fixed");
    assert_eq!(rows[1].hint(), "construction, free in X, Y and size");
}

#[test]
fn dimensions_follow_the_drawing_and_keep_their_slot_when_a_side_becomes_a_constraint() {
    let mut e = editor(
        json!([
            {"id": "c", "type": "circle", "x": 80, "y": 0, "radius": 4},
            {"id": "r", "type": "rectangle", "x": 0, "y": 0, "width": 30, "height": 20}
        ]),
        json!([]),
    );
    let slots = |e: &Editor| e.dim_rows().into_iter().map(|r| r.slot).collect::<Vec<_>>();
    let before = slots(&e);
    assert_eq!(&before[1..], ["r.width", "r.height"]);
    let key = row(&e, "r.width").dim.key;
    e.set_dim(&key, 34.).unwrap();
    assert_eq!(slots(&e), before);
    assert!((row(&e, "r.width").dim.value - 34.).abs() < 1e-6);
    assert_eq!(row(&e, "r.width").shapes, ["r"]);
}

#[test]
fn a_dimension_between_shapes_can_measure_only_and_drive_again_with_the_live_value() {
    let mut e = editor(
        json!([
            {"id": "a", "type": "line", "x1": 0, "y1": 0, "x2": 30, "y2": 0},
            {"id": "b", "type": "line", "x1": 0, "y1": 20, "x2": 30, "y2": 20}
        ]),
        json!([{"type": "p2pDistance", "id": "d1", "e1": "a", "p1": 0, "e2": "b", "p2": 0, "value": 20}]),
    );
    let of = |e: &Editor| e.dim_rows().into_iter().find(|r| r.dim.constraint == Some(0)).unwrap();
    assert_eq!(of(&e).shapes, ["a", "b"]);
    e.toggle_driven(0).unwrap();
    assert!(of(&e).dim.driven);
    e.entities[1]["y1"] = json!(26);
    e.entities[1]["y2"] = json!(26);
    e.resolve(false);
    assert!((of(&e).dim.value - 26.).abs() < 1e-6, "a measured number follows the drawing");
    e.toggle_driven(0).unwrap();
    assert!(!of(&e).dim.driven);
    assert!((e.constraints[0]["value"].as_f64().unwrap() - 26.).abs() < 1e-6);
}

#[test]
fn a_measured_angle_drives_again_on_the_side_its_lines_were_dragged_to() {
    let mut e = editor(
        json!([
            {"id": "a", "type": "line", "x1": 0, "y1": 0, "x2": 30, "y2": 0},
            {"id": "b", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 20}
        ]),
        json!([{"type": "angle", "id": "d1", "l1": "a", "l2": "b", "value": 45}]),
    );
    e.toggle_driven(0).unwrap();
    (e.entities[1]["x2"], e.entities[1]["y2"]) = (json!(20), json!(-20));
    e.resolve(false);
    let lines = |e: &Editor| ["a", "b"].map(|id| dims::span_of(&e.solved.entities, id).unwrap());
    let was = lines(&e);
    e.toggle_driven(0).unwrap();
    assert!(e.solved.ok && e.solved.conflicts.is_empty());
    assert_eq!(e.constraints[0]["value"], 45.0);
    for (now, was) in lines(&e).into_iter().zip(was) {
        assert!(now.0.distance(was.0) < 1e-6 && now.1.distance(was.1) < 1e-6, "{now:?}");
    }
}

#[test]
fn deleting_a_row_keeps_what_else_is_selected() {
    let mut e = editor(
        json!([
            {"id": "a", "type": "line", "x1": 0, "y1": 0, "x2": 30, "y2": 0},
            {"id": "b", "type": "line", "x1": 0, "y1": 20, "x2": 30, "y2": 20}
        ]),
        json!([]),
    );
    e.toggle_shape("a");
    e.toggle_shape("b");
    e.delete_shape("a").unwrap();
    assert_eq!(e.entities.len(), 1);
    assert_eq!(e.selected, ["b"]);
}

#[test]
fn two_thousand_shapes_list_fast() {
    let shapes: Vec<Value> = (0..2000)
        .map(|i| match i % 2 {
            0 => json!({"id": format!("l{i}"), "type": "line", "x1": i * 40, "y1": 0, "x2": i * 40 + 30, "y2": 9}),
            _ => json!({"id": format!("c{i}"), "type": "circle", "x": i * 40, "y": 0, "radius": 5}),
        })
        .collect();
    let began = Instant::now();
    let mut e = editor(json!([]), json!([]));
    e.entities = shapes;
    e.resolve(false);
    println!("2000 shapes resolved in {:?}", began.elapsed());
    let began = Instant::now();
    let (shapes, dims) = (e.shape_rows(), e.dim_rows());
    let took = began.elapsed();
    println!("2000 shapes listed in {took:?}");
    assert_eq!((shapes.len(), dims.len()), (2000, 2000));
    assert!(took < Duration::from_millis(400), "{took:?}");
}
