use serde_json::{json, Value};

use super::{break_links, native};
use crate::sketch::{add_sketch, Editor};

fn projected(id: &str, curve: Value) -> Value {
    let source = json!({"kind": "edge", "body": "b1", "sel": {"kind": "edge", "by": "nearest", "point": [0, 0, 0]}});
    json!({"id": id, "type": "projected", "source": source, "curve": curve})
}

fn editor() -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities.push(json!({"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 3}));
    e.entities.push(projected("p1", json!({"kind": "line", "x1": 0, "y1": 30, "x2": 20, "y2": 30})));
    e.constraints.push(json!({"id": "c1", "type": "parallel", "l1": "l1", "l2": "p1"}));
    e.resolve(false);
    e
}

#[test]
fn each_projected_curve_becomes_its_native_shape_under_the_same_id() {
    let line = native(&projected("a", json!({"kind": "line", "x1": 1, "y1": 2, "x2": 3, "y2": 4}))).unwrap();
    assert_eq!(line, json!({"id": "a", "type": "line", "x1": 1, "y1": 2, "x2": 3, "y2": 4}));
    let circle = native(&projected("b", json!({"kind": "circle", "x": 5, "y": 6, "r": 7}))).unwrap();
    assert_eq!(circle, json!({"id": "b", "type": "circle", "x": 5, "y": 6, "radius": 7}));
    let arc = native(&projected("c", json!({"kind": "arc", "x1": 0, "y1": 0, "x2": 10, "y2": 0, "mx": 5, "my": 5})));
    assert_eq!(arc.unwrap(), json!({"id": "c", "type": "arc", "x1": 0, "y1": 0, "x2": 10, "y2": 0, "mx": 5, "my": 5}));
}

#[test]
fn a_closed_poly_becomes_a_spline_that_keeps_its_closing_point() {
    let poly = projected("d", json!({"kind": "poly", "pts": [[0, 0], [10, 0], [10, 10], [0, 0]]}));
    let s = native(&poly).unwrap();
    assert_eq!(s["type"], "spline");
    assert_eq!(s["points"].as_array().unwrap().len(), 4);
    assert_eq!(s["points"][3], json!({"x": 0, "y": 0}));
}

#[test]
fn construction_carries_over_and_native_shapes_are_left_alone() {
    let mut p = projected("a", json!({"kind": "circle", "x": 0, "y": 0, "r": 2}));
    p["construction"] = json!(true);
    assert_eq!(native(&p).unwrap()["construction"], json!(true));
    assert_eq!(native(&json!({"id": "l", "type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 0})), None);
    let mut ents = vec![
        json!({"id": "l", "type": "line"}),
        projected("a", json!({"kind": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 0})),
    ];
    assert_eq!(break_links(&mut ents, &["l"]), 0);
    assert_eq!(break_links(&mut ents, &["a"]), 1);
    assert_eq!(ents[1]["type"], "line");
}

#[test]
fn break_link_frees_the_selected_projection_and_keeps_its_constraints() {
    let mut e = editor();
    e.selected = vec!["p1".into()];
    assert_eq!(e.break_link().as_deref(), Some("Break Link"));
    let p1 = e.entities.iter().find(|x| x["id"] == "p1").unwrap();
    assert_eq!(p1["type"], "line");
    assert!(p1.get("source").is_none());
    assert_eq!(e.constraints.len(), 1);
    assert_eq!(e.single().as_deref(), Some("p1"));
    assert!(e.solved.ok);
    assert_eq!(e.break_link(), None, "already native");
}

#[test]
fn break_link_does_nothing_without_a_projected_selection() {
    let mut e = editor();
    assert_eq!(e.break_link(), None);
    e.selected = vec!["l1".into()];
    assert_eq!(e.break_link(), None);
    assert_eq!(e.entities[1]["type"], "projected");
}

#[test]
fn a_freed_line_takes_horizontal_where_the_projection_refused_it() {
    let mut e = editor();
    e.constraints.clear();
    e.resolve(false);
    e.rule_key("horizontal");
    assert_eq!(e.click(glam::DVec2::new(10.0, 30.0), 10.0), None);
    e.set_tool(crate::sketch::Tool::Select);
    e.selected = vec!["p1".into()];
    e.break_link();
    assert!(e.rule_key("horizontal").is_some());
}

#[test]
fn the_palette_label_reads_in_the_language_in_use() {
    let label = crate::i18n::Label::With("sketch.menu.breakLink", &[("n", "1")]);
    assert_eq!(label.text(), "Break Link");
}
