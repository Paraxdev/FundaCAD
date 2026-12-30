use glam::DVec2;
use serde_json::{json, Map, Value};

use super::solve::{drop_released, is_soft, Solved};
use super::*;

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn doc_with(entities: Value, constraints: Value) -> Map<String, Value> {
    let mut d = json!({"features": [], "parameters": {}}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let f = feature_mut(&mut d, "sketch1").unwrap();
    f.insert("entities".into(), entities);
    f.insert("constraints".into(), constraints);
    d
}

fn editor_with(entities: Value, constraints: Value) -> Editor {
    let mut e = Editor::open(&doc_with(entities, constraints), "sketch1").unwrap();
    e.pick_tol = 1.0;
    e
}

fn end(e: &Editor, id: &str) -> DVec2 {
    let l = e.entities.iter().find(|l| l["id"] == id).unwrap();
    p(l["x2"].as_f64().unwrap(), l["y2"].as_f64().unwrap())
}

/// Line l1 held in place, l2 standing on it with its foot at (25, 0), its top fixed and its height a number.
fn standing(on_curve: Value) -> Editor {
    editor_with(
        json!([
            {"id": "l1", "type": "line", "x1": 0.0, "y1": 0.0, "x2": 40.0, "y2": 0.0},
            {"id": "l2", "type": "line", "x1": 25.0, "y1": 20.0, "x2": 25.0, "y2": 0.0},
        ]),
        json!([
            held("l1", 0),
            held("l1", 1),
            held("l2", 0),
            {"type": "vertical", "line": "l2"},
            {"type": "distance", "id": "d1", "line": "l2", "value": 20.0},
            on_curve,
        ]),
    )
}

fn held(e: &str, p: i64) -> Value {
    json!({"type": "fix", "e": e, "p": p})
}

fn on_curve(soft: bool) -> Value {
    let mut c = json!({"type": "pointOnCurve", "e": "l2", "p": 1, "curve": "l1"});
    if soft {
        (c["id"], c["soft"]) = (json!("r1"), json!(true));
    }
    c
}

#[test]
fn a_snap_while_drawing_records_a_soft_relation() {
    let mut e = editor_with(json!([]), json!([]));
    e.set_tool(Tool::Line);
    e.click(p(0.0, 0.0), 10.0);
    e.click(p(40.0, 0.0), 10.0);
    e.escape();
    e.click(p(20.0, 0.1), 10.0);
    e.click(p(20.0, 15.0), 10.0);
    e.escape();
    e.click(p(31.0, 0.2), 10.0);
    e.click(p(31.0, -12.0), 10.0);
    let kinds: Vec<(&str, bool)> = e.constraints.iter().map(|c| (c["type"].as_str().unwrap(), is_soft(c))).collect();
    assert!(kinds.contains(&("midpoint", true)), "{kinds:?}");
    assert!(kinds.contains(&("pointOnCurve", true)), "{kinds:?}");
    assert!(kinds.contains(&("horizontal", true)), "{kinds:?}");
    assert!(kinds.contains(&("vertical", true)), "{kinds:?}");
    // The end on the origin is the one thing held for good.
    assert!(kinds.iter().all(|(k, soft)| *soft != (*k == "fix")), "{kinds:?}");
    e.constraints.retain(is_soft);
    let ids: Vec<&str> = e.constraints.iter().filter_map(|c| c["id"].as_str()).collect();
    assert_eq!(ids.len(), e.constraints.len(), "{:?}", e.constraints);
    assert!(ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id)), "{ids:?}");
}

#[test]
fn a_soft_relation_holds_through_an_edit_that_keeps_it() {
    let mut e = editor_with(
        json!([
            {"id": "l1", "type": "line", "x1": 0.0, "y1": 0.0, "x2": 40.0, "y2": 0.0},
            {"id": "l2", "type": "line", "x1": 10.0, "y1": 20.0, "x2": 25.0, "y2": 0.0},
            {"id": "c1", "type": "circle", "x": 60.0, "y": 10.0, "radius": 5.0},
        ]),
        json!([held("l1", 0), held("l1", 1), on_curve(true)]),
    );
    e.set_dim("entities.c1.diameter", 14.0).unwrap();
    assert!(e.drag_start(p(25.0, 0.0), 0.5));
    e.drag_to(p(32.0, 0.4));
    e.drag_end();
    assert_eq!(e.constraints, vec![held("l1", 0), held("l1", 1), on_curve(true)]);
    assert!(end(&e, "l2").distance(p(32.0, 0.0)) < 1e-6, "slid along l1: {:?}", end(&e, "l2"));
    assert!(e.notice.is_none());
}

#[test]
fn a_conflicting_edit_lets_a_soft_relation_go_without_an_error() {
    let mut e = standing(on_curve(true));
    let label = e.set_dim("constraints.d1.value", 30.0);
    assert!(label.is_ok(), "{label:?}");
    assert!(!e.constraints.iter().any(|c| c["type"] == "pointOnCurve"), "{:?}", e.constraints);
    assert!(end(&e, "l2").distance(p(25.0, -10.0)) < 1e-6, "{:?}", end(&e, "l2"));
    assert!(e.solved.conflicts.is_empty());
    assert!(e.notice.as_deref().is_some_and(|n| n.contains("On curve")), "{:?}", e.notice);
}

#[test]
fn dragging_against_a_soft_relation_lets_it_go() {
    let mut e = editor_with(
        json!([
            {"id": "l1", "type": "line", "x1": 0.0, "y1": 0.0, "x2": 40.0, "y2": 0.0},
            {"id": "l2", "type": "line", "x1": 10.0, "y1": 20.0, "x2": 25.0, "y2": 0.0},
            {"id": "l3", "type": "line", "x1": 0.0, "y1": 30.0, "x2": 40.0, "y2": 30.0},
        ]),
        json!([held("l1", 0), held("l1", 1), on_curve(true), {"type": "horizontal", "line": "l3", "id": "r2", "soft": true}]),
    );
    assert!(e.drag_start(p(25.0, 0.0), 0.5));
    e.drag_to(p(25.0, 8.0));
    assert!(e.drag_end().is_some());
    assert!(end(&e, "l2").distance(p(25.0, 8.0)) < 1e-6, "{:?}", end(&e, "l2"));
    assert_eq!(e.constraints[2], json!({"type": "horizontal", "line": "l3", "id": "r2", "soft": true}));
    assert_eq!(e.constraints.len(), 3);
    assert!(e.notice.is_some());
}

#[test]
fn a_kept_relation_is_hard_and_refuses_the_conflicting_edit() {
    let mut e = standing(on_curve(true));
    let i = e.constraints.iter().position(|c| c["type"] == "pointOnCurve").unwrap();
    assert_eq!(e.promote(i).as_deref(), Some("Keep On curve"));
    assert!(!is_soft(&e.constraints[i]));
    assert_eq!(e.promote(i), None, "already hard");
    assert!(e.set_dim("constraints.d1.value", 30.0).is_err());
    assert!(e.constraints.iter().any(|c| c["type"] == "pointOnCurve"));
}

#[test]
fn old_files_with_hard_snaps_load_and_behave_unchanged() {
    let snapped = json!({"type": "coincident", "e1": "l2", "p1": 0, "e2": "l1", "p2": 1, "snap": true});
    let d = doc_with(
        json!([
            {"id": "l1", "type": "line", "x1": 0.0, "y1": 0.0, "x2": 40.0, "y2": 0.0},
            {"id": "l2", "type": "line", "x1": 40.0, "y1": 0.0, "x2": 40.0, "y2": 20.0},
        ]),
        json!([snapped.clone(), {"type": "horizontal", "line": "l1"}]),
    );
    let mut e = Editor::open(&d, "sketch1").unwrap();
    assert_eq!(e.constraints, vec![snapped, json!({"type": "horizontal", "line": "l1"})]);
    let mut out = d.clone();
    e.write(&mut out).unwrap();
    assert_eq!(out, d);
    e.pick_tol = 1.0;
    assert!(e.drag_start(p(0.0, 0.0), 0.5));
    e.drag_to(p(0.0, 8.0));
    e.drag_end();
    assert_eq!(e.constraints.len(), 2, "a hard horizontal never lets go");
    let l1 = &e.entities[0];
    assert!((l1["y1"].as_f64().unwrap() - l1["y2"].as_f64().unwrap()).abs() < 1e-6, "{l1}");

    let mut hard = standing(on_curve(false));
    assert!(hard.set_dim("constraints.d1.value", 30.0).is_err());
    assert!(hard.constraints.iter().any(|c| c["type"] == "pointOnCurve"));
}

#[test]
fn the_soft_flag_survives_the_engine_schema() {
    for c in [on_curve(true), json!({"type": "tangent2", "a": "a1", "b": "l1", "soft": true})] {
        let typed: fundacad_core::schema::sketch::SketchConstraint = serde_json::from_value(c.clone()).unwrap();
        assert_eq!(serde_json::to_value(typed).unwrap(), c);
    }
}

#[test]
fn dropping_released_relations_renumbers_what_the_solve_blamed() {
    let mut cs: Vec<Value> = (0..5).map(|i| json!({"type": "fix", "e": format!("p{i}"), "p": 0})).collect();
    let mut solved = Solved {
        released: vec![3, 1],
        conflicts: [4].into_iter().collect(),
        over: [0, 2].into_iter().collect(),
        ..Default::default()
    };
    let gone = drop_released(&mut cs, &mut solved);
    assert_eq!(gone.iter().map(|c| c["e"].as_str().unwrap()).collect::<Vec<_>>(), ["p1", "p3"]);
    assert_eq!(cs.iter().map(|c| c["e"].as_str().unwrap()).collect::<Vec<_>>(), ["p0", "p2", "p4"]);
    assert_eq!(solved.conflicts, [2].into_iter().collect());
    assert_eq!(solved.over, [0, 1].into_iter().collect());
    assert!(solved.released.is_empty());
}

fn standing_free() -> Editor {
    editor_with(
        json!([
            {"id": "l4", "type": "line", "x1": 40.0, "y1": 20.0, "x2": 25.0, "y2": 0.0},
            {"id": "l1", "type": "line", "x1": 0.0, "y1": 0.0, "x2": 40.0, "y2": 0.0},
            {"id": "l2", "type": "line", "x1": 10.0, "y1": 20.0, "x2": 25.0, "y2": 0.0},
        ]),
        json!([held("l1", 0), held("l1", 1), on_curve(true)]),
    )
}

#[test]
fn esc_during_a_drag_brings_back_the_relation_it_let_go() {
    let mut e = standing_free();
    let before = (e.entities.clone(), e.constraints.clone());
    assert!(e.drag_start(p(25.0, 0.0), 0.5));
    e.drag_to(p(25.0, 8.0));
    assert_eq!(e.constraints.len(), 2, "let go mid drag");
    assert!(e.escape());
    assert!(e.drag.is_none());
    assert_eq!((e.entities.clone(), e.constraints.clone()), before);
    assert_eq!(e.notice, None);
}

#[test]
fn a_drag_that_lets_go_and_comes_back_is_still_an_undo_step() {
    let mut e = standing_free();
    let entities = e.entities.clone();
    assert!(e.drag_start(p(25.0, 0.0), 0.5));
    e.drag_to(p(25.0, 8.0));
    e.drag_to(p(25.0, 0.0));
    let xy = |es: &[Value]| -> Vec<f64> {
        es.iter().flat_map(|l| ["x1", "y1", "x2", "y2"].map(|k| l[k].as_f64().unwrap())).collect()
    };
    assert!(xy(&e.entities).iter().zip(xy(&entities)).all(|(a, b)| (a - b).abs() < 1e-6), "{:?}", e.entities);
    assert_eq!(e.drag_end().as_deref(), Some("Drag sketch point"));
    assert_eq!(e.constraints.len(), 2);
}

#[test]
fn a_drag_of_an_endpoint_two_shapes_share_lets_go_of_either_one_s_relation() {
    let mut e = standing_free();
    assert!(e.drag_start(p(25.0, 0.0), 0.5));
    e.drag_to(p(25.0, 8.0));
    e.drag_end();
    assert_eq!(e.constraints, vec![held("l1", 0), held("l1", 1)]);
    assert!(end(&e, "l2").distance(p(25.0, 8.0)) < 1e-6, "{:?}", end(&e, "l2"));
    assert!(end(&e, "l4").distance(p(25.0, 8.0)) < 1e-6, "{:?}", end(&e, "l4"));
}

#[test]
fn a_parameter_change_names_the_soft_relations_it_let_go() {
    let mut d = doc_with(
        json!([
            {"id": "l1", "type": "line", "x1": 0.0, "y1": 0.0, "x2": 40.0, "y2": 0.0},
            {"id": "l2", "type": "line", "x1": 25.0, "y1": 20.0, "x2": 25.0, "y2": 0.0},
        ]),
        json!([
            held("l1", 0),
            held("l1", 1),
            held("l2", 0),
            {"type": "vertical", "line": "l2"},
            {"type": "distance", "id": "d1", "line": "l2", "value": 30.0},
            on_curve(true),
        ]),
    );
    let names = solve::resolve_feature(&mut d, "sketch1", Some("constraints.d1.value"));
    assert_eq!(names, ["On curve"]);
    let f = feature(&d, "sketch1").unwrap();
    assert!(!f["constraints"].as_array().unwrap().iter().any(|c| c["type"] == "pointOnCurve"));
    assert_eq!(solve::let_go_line(&names).as_deref(), Some("Let go of On curve, the edit pulled it apart"));
}
