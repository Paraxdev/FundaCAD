use glam::DVec2;
use serde_json::{json, Value};

use crate::sketch::{add_sketch, escape, Editor, Tool};

const PPM: f64 = 10.0;

fn editor(shapes: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.resolve(false);
    e
}

fn three() -> Value {
    json!([
        {"id": "c1", "type": "circle", "x": 0, "y": 0, "radius": 1},
        {"id": "c2", "type": "circle", "x": 10, "y": 0, "radius": 1},
        {"id": "r1", "type": "rectangle", "x": 20, "y": 0, "width": 4, "height": 2}
    ])
}

#[test]
fn a_click_picks_one_and_shift_click_toggles_it_in_and_out() {
    let mut e = editor(three());
    e.click(DVec2::new(1.0, 0.0), PPM);
    assert_eq!(e.selected, ["c1"]);
    e.click_with(DVec2::new(11.0, 0.0), PPM, true);
    assert_eq!(e.selected, ["c1", "c2"]);
    assert_eq!(e.single(), None);
    e.click_with(DVec2::new(1.0, 0.0), PPM, true);
    assert_eq!(e.selected, ["c2"]);
    e.click(DVec2::new(1.0, 0.0), PPM);
    assert_eq!(e.selected, ["c1"], "a plain click replaces the selection");
}

#[test]
fn an_empty_click_clears_unless_shift_is_held_and_esc_clears_all() {
    let mut e = editor(three());
    e.selected = vec!["c1".into(), "c2".into()];
    e.click_with(DVec2::new(5.0, 30.0), PPM, true);
    assert_eq!(e.selected.len(), 2);
    assert_eq!(escape::action(e.escape_state()), escape::Action::ClearSelection);
    e.escape();
    assert!(e.selected.is_empty());
    e.selected = vec!["c1".into()];
    e.click(DVec2::new(5.0, 30.0), PPM);
    assert!(e.selected.is_empty());
}

#[test]
fn a_rectangle_side_toggles_as_its_rectangle() {
    let mut e = editor(three());
    e.selected = vec!["r1~0".into()];
    assert!(e.is_selected("r1~2") && e.is_selected("r1"));
    e.select_click(Some("r1~1".into()), true);
    assert!(e.selected.is_empty());
    e.selected = vec!["r1~0".into(), "r1~1".into(), "c1".into()];
    assert_eq!(e.selected_bases(), ["r1", "c1"]);
}

#[test]
fn delete_and_construction_take_every_selected_shape() {
    let mut e = editor(three());
    e.constraints.push(json!({"type": "radius", "e": "c2", "value": 1}));
    e.selected = vec!["c1".into(), "c2".into()];
    assert_eq!(e.toggle_construction().as_deref(), Some("Construction 2 items"));
    assert!(e.is_construction("c1") && e.is_construction("c2"));
    assert_eq!(e.toggle_construction().as_deref(), Some("Normal 2 items"));
    assert_eq!(e.delete_selected().as_deref(), Some("Delete 2 entities"));
    assert_eq!(e.entities.len(), 1);
    assert!(e.constraints.is_empty() && e.selected.is_empty());
}

#[test]
fn arming_a_transform_keeps_the_whole_selection() {
    let mut e = editor(three());
    e.selected = vec!["c1".into(), "r1~2".into()];
    e.arm(Tool::Move);
    assert_eq!(e.selected, ["c1", "r1"]);
    e.arm(Tool::Line);
    assert!(e.selected.is_empty());
}

fn x(e: &Editor, id: &str) -> f64 {
    e.entities.iter().find(|s| s["id"] == id).unwrap()["x"].as_f64().unwrap()
}

#[test]
fn move_translates_every_selected_shape_as_one_step() {
    let mut e = editor(three());
    e.selected = vec!["c1".into(), "r1~0".into()];
    e.arm(Tool::Move);
    e.click(DVec2::new(0.0, 0.0), PPM);
    assert_eq!(e.modify_preview().len(), 2);
    assert_eq!(e.click(DVec2::new(5.0, 0.0), PPM).as_deref(), Some("Move/Rotate"));
    assert_eq!((x(&e, "c1"), x(&e, "c2"), x(&e, "r1")), (5.0, 10.0, 25.0));
    assert_eq!(e.selected, ["c1", "r1"]);
}

#[test]
fn copy_adds_one_copy_per_selected_shape_and_selects_the_copies() {
    let mut e = editor(three());
    e.selected = vec!["c1".into(), "c2".into()];
    e.arm(Tool::Copy);
    e.click(DVec2::new(0.0, 0.0), PPM);
    assert!(e.click(DVec2::new(0.0, 5.0), PPM).is_some());
    assert_eq!(e.entities.len(), 5);
    assert_eq!(e.selected.len(), 2);
    assert!(e.selected.iter().all(|id| id != "c1" && id != "c2"));
    assert!(e.selected.iter().all(|id| e.entities.iter().any(|s| s["id"] == *id && s["y"] == 5.0)));
}

#[test]
fn rotate_and_scale_turn_every_selected_shape_about_one_centre() {
    let mut e = editor(three());
    e.selected = vec!["c1".into(), "c2".into()];
    e.arm(Tool::Scale);
    e.click(DVec2::new(0.0, 0.0), PPM);
    e.entry_key("2", Some("2"));
    assert_eq!(e.modify_preview().len(), 2);
    assert_eq!(e.entry_key("enter", None).as_deref(), Some("Scale"));
    assert_eq!((x(&e, "c2"), e.entities[0]["radius"].as_f64()), (20.0, Some(2.0)));
    e.arm(Tool::Rotate);
    e.click(DVec2::new(0.0, 0.0), PPM);
    for c in ["1", "8", "0"] {
        e.entry_key(c, Some(c));
    }
    assert!(e.entry_key("enter", None).is_some());
    assert!((x(&e, "c2") + 20.0).abs() < 1e-9 && x(&e, "c1").abs() < 1e-9);
}

#[test]
fn a_projected_shape_in_the_selection_stays_while_the_rest_moves() {
    let mut e = editor(json!([
        {"id": "c1", "type": "circle", "x": 0, "y": 0, "radius": 1},
        {"id": "p1", "type": "projected", "source": {"kind": "edge", "body": "b1", "sel": {"kind": "edge", "by": "nearest", "point": [0, 0, 0]}}, "curve": {"kind": "line", "x1": 0, "y1": 5, "x2": 10, "y2": 5}}
    ]));
    e.selected = vec!["c1".into(), "p1".into()];
    e.arm(Tool::Move);
    e.click(DVec2::new(0.0, 0.0), PPM);
    assert!(e.click(DVec2::new(10.0, 0.0), PPM).is_some());
    assert_eq!(x(&e, "c1"), 10.0);
    assert!(e.notice.is_some());
    assert_eq!(e.entities[1]["curve"]["x1"], 0);
}

#[test]
fn mirror_takes_every_selected_shape_as_its_objects() {
    let mut e = editor(three());
    e.selected = vec!["c1".into(), "c2".into()];
    e.arm(Tool::Mirror);
    assert_eq!(e.mirror.as_ref().unwrap().objects, ["c1", "c2"]);
    e.mirror_cancel();
    assert_eq!(e.selected, ["c1", "c2"]);
}

#[test]
fn an_undo_that_removes_selected_shapes_drops_them_from_the_selection() {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = three().as_array().unwrap().clone();
    e.resolve(false);
    e.selected = vec!["c1".into(), "c2".into(), "r1~2".into()];
    crate::sketch::write(&mut d, "sketch1", &three().as_array().unwrap()[..1], &[]).unwrap();
    assert!(e.reload(&d));
    assert_eq!(e.selected, ["c1"]);
}

#[test]
fn a_point_is_picked_by_a_click_before_a_line_through_it() {
    let mut e = editor(json!([
        {"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 0},
        {"id": "p1", "type": "point", "x": 10, "y": 0},
        {"id": "p2", "type": "point", "x": 5, "y": 8}
    ]));
    e.click(DVec2::new(10.05, 0.0), PPM);
    assert_eq!(e.selected, ["p1"]);
    e.click_with(DVec2::new(5.0, 8.1), PPM, true);
    assert_eq!(e.selected, ["p1", "p2"]);
    e.click(DVec2::new(15.0, 0.05), PPM);
    assert_eq!(e.selected, ["l1"]);
    e.menu(Some(DVec2::new(5.0, 8.05)), 0.5);
    assert_eq!(e.selected, ["p2"]);
}
