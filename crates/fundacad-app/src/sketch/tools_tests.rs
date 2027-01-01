use glam::DVec2;
use serde_json::{json, Map, Value};

use crate::sketch::plane_edges::PlaneEdge;
use crate::sketch::{add_sketch, escape, modify, Editor, Tool};

const PPM: f64 = 10.0;

fn editor(shapes: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.resolve(false);
    e
}

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn ids(e: &Editor) -> Vec<&str> {
    e.entities.iter().map(|x| x["id"].as_str().unwrap()).collect()
}

fn cross() -> Value {
    json!([
        {"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 30, "y2": 0},
        {"id": "l2", "type": "line", "x1": 10, "y1": -5, "x2": 10, "y2": 5},
        {"id": "l3", "type": "line", "x1": 20, "y1": -5, "x2": 20, "y2": 5}
    ])
}

#[test]
fn trim_splits_the_clicked_line_in_place_and_drops_its_constraints() {
    let mut e = editor(cross());
    e.constraints.push(json!({"type": "horizontal", "line": "l1"}));
    e.arm(Tool::Trim);
    assert_eq!(e.click(p(15.0, 0.0), PPM).as_deref(), Some("Trim"));
    assert_eq!(ids(&e), ["line1", "line2", "l2", "l3"]);
    assert!(e.constraints.is_empty());
    assert_eq!(e.tool, Tool::Trim, "the tool stays armed");
}

#[test]
fn extend_keeps_the_line_id() {
    let mut e = editor(json!([
        {"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0},
        {"id": "l2", "type": "line", "x1": 25, "y1": -5, "x2": 25, "y2": 5}
    ]));
    e.arm(Tool::Extend);
    assert!(e.click(p(9.0, 0.0), PPM).is_some());
    assert_eq!(e.entities[0]["id"], "l1");
    assert!((e.entities[0]["x2"].as_f64().unwrap() - 25.0).abs() < 1e-6);
}

#[test]
fn an_extend_or_break_that_changes_nothing_says_why() {
    let mut e = editor(json!([
        {"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0},
        {"id": "r1", "type": "rectangle", "x": 0, "y": 40, "width": 10, "height": 4}
    ]));
    let before = e.entities.clone();
    e.arm(Tool::Extend);
    assert_eq!(e.click(p(9.0, 0.0), PPM), None);
    assert_eq!(e.notice.take(), Some(crate::i18n::t("sketch.extend.nothing")));
    e.arm(Tool::Break);
    assert_eq!(e.click(p(5.0, 40.0), PPM), None);
    assert_eq!(e.notice.take(), Some(crate::i18n::t("sketch.break.unsupported")));
    assert_eq!(e.entities, before);
    assert_ne!(crate::i18n::t("sketch.extend.nothing"), "sketch.extend.nothing");
}

#[test]
fn fillet_picks_two_lines_then_takes_a_typed_radius() {
    let mut e = editor(json!([
        {"id": "a", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 0},
        {"id": "b", "type": "line", "x1": 20, "y1": 0, "x2": 20, "y2": 20}
    ]));
    e.arm(Tool::Fillet);
    assert!(e.click(p(10.0, 0.0), PPM).is_none());
    assert_eq!(e.first.as_deref(), Some("a"));
    assert!(e.click(p(20.0, 10.0), PPM).is_none());
    assert_eq!(e.entry.as_deref(), Some(""));
    e.entry_key("5", Some("5"));
    assert!(e.entry_key("enter", None).is_some());
    assert_eq!(ids(&e), ["a", "b", "arc1"]);
    assert!((e.entities[0]["x2"].as_f64().unwrap() - 15.0).abs() < 1e-6);
    let kinds: Vec<&Value> = e.constraints.iter().map(|c| &c["type"]).collect();
    assert_eq!(kinds, ["tangent2", "tangent2"]);
    assert_eq!((e.first.as_ref(), e.entry.as_ref()), (None, None));
}

#[test]
fn break_splits_the_clicked_line_in_place_and_drops_its_constraints() {
    let mut e = editor(cross());
    e.constraints.push(json!({"type": "horizontal", "line": "l1"}));
    e.arm(Tool::Break);
    assert_eq!(e.click(p(15.0, 0.0), PPM).as_deref(), Some("Break"));
    assert_eq!(ids(&e), ["line1", "line2", "l2", "l3"]);
    assert!((e.entities[0]["x2"].as_f64().unwrap() - 15.0).abs() < 1e-6);
    assert!(e.constraints.is_empty());
    assert_eq!(e.tool, Tool::Break);
}

#[test]
fn chamfer_picks_two_lines_then_takes_a_typed_setback() {
    let mut e = editor(json!([
        {"id": "a", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 0},
        {"id": "b", "type": "line", "x1": 20, "y1": 0, "x2": 20, "y2": 20}
    ]));
    e.arm(Tool::Chamfer);
    assert!(e.click(p(10.0, 0.0), PPM).is_none());
    assert!(e.click(p(20.0, 10.0), PPM).is_none());
    assert_eq!(e.entry.as_deref(), Some(""));
    e.entry_key("3", Some("3"));
    assert!(e.entry_key("enter", None).is_some());
    assert_eq!(ids(&e), ["a", "b", "line1"]);
    assert!((e.entities[0]["x2"].as_f64().unwrap() - 17.0).abs() < 1e-6);
    assert!((e.entities[1]["y1"].as_f64().unwrap() - 3.0).abs() < 1e-6);
    assert!(e.constraints.iter().all(|c| c["type"] != "tangent2"));
    assert_eq!((e.first.as_ref(), e.entry.as_ref()), (None, None));
}

#[test]
fn offset_follows_the_cursor_and_a_typed_sign_picks_the_side() {
    let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 0, "y": 0, "radius": 5}]));
    e.arm(Tool::Offset);
    assert!(e.click(p(5.0, 0.0), PPM).is_none());
    assert_eq!(e.prompt(), "Move to pick the side, or type a distance · Enter · Esc · C Chain Selection");
    e.hover(p(8.0, 0.0), PPM);
    assert_eq!(e.modify_preview()[0]["radius"], 8.0);
    e.entry_key("-", Some("-"));
    e.entry_key("2", Some("2"));
    assert_eq!(e.modify_preview()[0]["radius"], 3.0);
    assert!(e.entry_key("enter", None).is_some());
    assert_eq!(ids(&e), ["c1", "circle1"]);
    assert_eq!(e.constraints[0]["type"], "offset");
    assert_eq!(e.constraints[0]["value"], -2.0);
    assert_eq!(e.constraints[0]["pairs"], json!([{"src": "c1", "cpy": "circle1"}]));
}

#[test]
fn offset_of_a_rectangle_pairs_its_four_sides() {
    let mut e = editor(json!([{"id": "r1", "type": "rectangle", "x": 0, "y": 0, "width": 10, "height": 4}]));
    e.arm(Tool::Offset);
    e.click(p(5.0, 0.0), PPM);
    assert!(e.click(p(6.0, 0.0), PPM).is_some(), "the second click applies");
    assert_eq!(e.constraints[0]["pairs"].as_array().unwrap().len(), 4);
    assert_eq!(e.constraints[0]["pairs"][2], json!({"src": "r1~2", "cpy": "rect1~2"}));
}

#[test]
fn esc_drops_a_half_placed_offset_then_the_tool() {
    let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 0, "y": 0, "radius": 5}]));
    e.arm(Tool::Offset);
    e.click(p(5.0, 0.0), PPM);
    assert_eq!(escape::action(e.escape_state()), escape::Action::CancelPending);
    e.escape();
    assert_eq!((e.offset.as_ref(), e.entry.as_ref()), (None, None));
    e.escape();
    assert_eq!(e.tool, Tool::Select);
}

#[test]
fn mirror_takes_the_selection_then_a_line_and_enter_applies() {
    let mut e = editor(json!([
        {"id": "c1", "type": "circle", "x": 5, "y": 3, "radius": 1, "construction": true},
        {"id": "ax", "type": "line", "x1": 0, "y1": -10, "x2": 0, "y2": 10}
    ]));
    e.selected = vec!["c1".into()];
    e.arm(Tool::Mirror);
    assert_eq!(e.mirror.as_ref().unwrap().objects, ["c1"]);
    assert!(e.mirror_key("enter").is_none());
    assert!(e.mirror.as_ref().unwrap().picking_line);
    e.click(p(0.0, 5.0), PPM);
    assert_eq!(e.modify_preview()[0]["x"], -5.0);
    assert!(e.mirror_key("enter").is_some());
    let copy = &e.entities[2];
    assert_eq!((copy["x"].as_f64(), copy["construction"].as_bool()), (Some(-5.0), Some(true)));
    assert_eq!(e.tool, Tool::Select);
}

#[test]
fn mirror_across_the_origin_axis_and_a_mirrored_line_leaves_the_objects() {
    let mut e = editor(json!([
        {"id": "c1", "type": "circle", "x": 5, "y": 3, "radius": 1},
        {"id": "l1", "type": "line", "x1": 0, "y1": 8, "x2": 10, "y2": 8}
    ]));
    e.arm(Tool::Mirror);
    e.click(p(5.0, 4.0), PPM);
    e.click(p(5.0, 8.0), PPM);
    e.mirror_key("tab");
    e.click(p(5.0, 8.0), PPM);
    assert_eq!(e.mirror.as_ref().unwrap().objects, ["c1"]);
    assert!(e.notice.take().is_some());
    e.mirror_key("tab");
    e.click(p(30.0, 0.0), PPM);
    assert_eq!(e.modify_preview()[0]["y"], -3.0);
}

#[test]
fn the_mirror_panel_names_its_fields_and_clears_or_removes_them() {
    let mut e = editor(json!([
        {"id": "c1", "type": "circle", "x": 5, "y": 3, "radius": 1},
        {"id": "c2", "type": "circle", "x": 9, "y": 3, "radius": 1}
    ]));
    assert!(e.mirror_view().is_none());
    e.arm(Tool::Mirror);
    e.click(p(5.0, 4.0), PPM);
    e.click(p(9.0, 4.0), PPM);
    e.mirror_activate(true);
    e.click(p(30.0, 0.0), PPM);
    let v = e.mirror_view().unwrap();
    assert_eq!((v.objects.len(), v.line.as_deref(), v.picking_line, v.ready()), (2, Some("X axis"), false, true));
    e.mirror_remove(false, 0);
    assert_eq!(e.mirror.as_ref().unwrap().objects, ["c2"]);
    e.mirror_remove(true, 0);
    assert!(!e.mirror_view().unwrap().ready());
    e.mirror_clear(false);
    let v = e.mirror_view().unwrap();
    assert!(v.objects.is_empty() && !v.picking_line);
    e.mirror_clear(true);
    assert!(e.mirror_view().unwrap().picking_line);
}

#[test]
fn mirror_cancel_and_esc_end_the_run_and_give_back_the_selection() {
    let mut e = editor(json!([
        {"id": "c1", "type": "circle", "x": 5, "y": 3, "radius": 1},
        {"id": "c2", "type": "circle", "x": 9, "y": 3, "radius": 1}
    ]));
    e.selected = vec!["c1".into()];
    e.arm(Tool::Mirror);
    e.mirror_activate(true);
    e.click(p(30.0, 0.0), PPM);
    e.click(p(9.0, 4.0), PPM);
    assert!(e.escape());
    assert!((e.tool, e.mirror_view(), e.single().as_deref()) == (Tool::Select, None, Some("c1")));
    e.arm(Tool::Mirror);
    assert!(e.escape());
    assert!((e.tool, e.mirror_view(), e.single().as_deref()) == (Tool::Select, None, Some("c1")));
    e.arm(Tool::Mirror);
    e.mirror_cancel();
    assert!(e.mirror.is_none() && e.single().as_deref() == Some("c1"));
}

#[test]
fn move_needs_a_selection_then_two_clicks() {
    let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 0, "y": 0, "radius": 2}]));
    e.arm(Tool::Move);
    assert!(e.click(p(0.0, 0.0), PPM).is_none());
    assert!(e.notice.take().is_some());
    e.selected = vec!["c1".into()];
    e.arm(Tool::Move);
    assert_eq!(e.single().as_deref(), Some("c1"));
    assert!(e.click(p(0.0, 0.0), PPM).is_none());
    assert_eq!(e.prompt(), "Click the destination point");
    assert!(e.click(p(10.0, 5.0), PPM).is_some(), "on the grid");
    assert_eq!((e.entities[0]["x"].as_f64(), e.entities[0]["y"].as_f64()), (Some(10.0), Some(5.0)));
    assert_eq!(e.entities[0]["id"], "c1");
}

#[test]
fn projected_geometry_is_refused() {
    let mut e = editor(json!([
        {"id": "p1", "type": "projected", "source": {"kind": "edge", "body": "b1", "sel": {"kind": "edge", "by": "nearest", "point": [0, 0, 0]}},
            "curve": {"kind": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0}},
        {"id": "l2", "type": "line", "x1": 5, "y1": -5, "x2": 5, "y2": 5}
    ]));
    e.arm(Tool::Trim);
    assert!(e.click(p(2.0, 0.0), PPM).is_none());
    assert_eq!(e.notice.as_deref(), Some("Projected geometry is fixed, Break Link to edit it"));
    assert_eq!(e.entities.len(), 2);
}

#[test]
fn fillet_drops_the_snap_join_at_its_corner_and_keeps_an_untouched_one() {
    let mut e = editor(json!([
        {"id": "a", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 0},
        {"id": "b", "type": "line", "x1": 20, "y1": 0, "x2": 20, "y2": 20},
        {"id": "c", "type": "line", "x1": 0, "y1": 0, "x2": -10, "y2": -10}
    ]));
    e.constraints.push(json!({"type": "coincident", "e1": "b", "p1": 0, "e2": "a", "p2": 1, "snap": true}));
    e.constraints.push(json!({"type": "coincident", "e1": "c", "p1": 0, "e2": "a", "p2": 0, "snap": true}));
    e.resolve(false);
    e.arm(Tool::Fillet);
    e.click(p(10.0, 0.0), PPM);
    e.click(p(20.0, 10.0), PPM);
    e.entry_key("2", Some("2"));
    assert!(e.entry_key("enter", None).is_some());
    let kinds: Vec<&Value> = e.constraints.iter().map(|c| &c["type"]).collect();
    assert_eq!(kinds, ["coincident", "tangent2", "tangent2"]);
    assert_eq!(e.constraints[0]["e1"], "c");
    assert!((e.entities[0]["x2"].as_f64().unwrap() - 18.0).abs() < 1e-6, "the corner is not pulled back together");
    assert!((e.entities[1]["y1"].as_f64().unwrap() - 2.0).abs() < 1e-6);
}

#[test]
fn move_keeps_a_size_held_by_a_parameter() {
    let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 0, "y": 0, "radius": "r"}]));
    e.params.insert("r".into(), 2.0);
    e.resolve(false);
    e.selected = vec!["c1".into()];
    e.arm(Tool::Move);
    e.click(p(0.0, 0.0), PPM);
    assert!(e.click(p(5.0, 0.0), PPM).is_some());
    assert_eq!(e.entities[0]["radius"], "r");
    assert_eq!(e.entities[0]["x"].as_f64(), Some(5.0));
}

#[test]
fn offset_takes_the_whole_chain_and_links_each_piece() {
    let mut e = editor(json!([
        {"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0},
        {"id": "l2", "type": "line", "x1": 10, "y1": 0, "x2": 10, "y2": 10}
    ]));
    e.arm(Tool::Offset);
    e.click(p(5.0, 0.0), PPM);
    assert_eq!(e.picked(), ["l1", "l2"]);
    e.hover(p(5.0, 2.0), PPM);
    assert_eq!(e.modify_preview().len(), 2);
    e.entry_key("c", Some("c"));
    assert!(!e.offset_chain);
    assert_eq!(e.modify_preview().len(), 1);
    e.entry_key("c", Some("c"));
    assert!(e.click(p(5.0, 2.0), PPM).is_some());
    assert_eq!(ids(&e), ["l1", "l2", "line1", "line2"]);
    assert_eq!(e.constraints[0]["pairs"], json!([{"src": "l1", "cpy": "line1"}, {"src": "l2", "cpy": "line2"}]));
}

/// Lines into an arc at a corner, centre (4.75, 5) and radius 7.25. Tangent joins leave the corner point rank deficient.
fn u_chain() -> Value {
    json!([
        {"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0},
        {"id": "a1", "type": "arc", "x1": 10, "y1": 0, "x2": 10, "y2": 10, "mx": 12, "my": 5},
        {"id": "l2", "type": "line", "x1": 10, "y1": 10, "x2": 0, "y2": 10}
    ])
}

fn arc_radius(e: &Editor, id: &str) -> f64 {
    match e.solved.entities.iter().find(|x| x.id() == id) {
        Some(fundacad_sketch::Entity::Arc { x1, y1, .. }) => (x1 - 4.75).hypot(y1 - 5.0),
        other => panic!("not an arc: {other:?}"),
    }
}

#[test]
fn a_chained_offset_with_a_flipped_arc_solves_in_place_and_links_every_piece() {
    for (typed, r) in [("1", 6.25), ("-1", 8.25)] {
        let mut e = editor(u_chain());
        let free = e.solved.dof;
        e.arm(Tool::Offset);
        e.click(p(5.0, 0.0), PPM);
        for c in typed.chars() {
            let s = c.to_string();
            e.entry_key(&s, Some(&s));
        }
        assert!(e.entry_key("enter", None).is_some());
        let pairs = e.constraints[0]["pairs"].as_array().unwrap().clone();
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[1]["flip"], true, "{typed}: the arc shrinks for +1 and grows for -1");
        let before = e.entities.clone();
        e.resolve(true);
        assert!(e.solved.ok && e.solved.conflicts.is_empty() && e.solved.over.is_empty(), "{typed}");
        assert_eq!(e.solved.dof, free + 2, "{typed}: only the two open ends of the copy slide");
        for (a, b) in before.iter().zip(&e.entities) {
            for k in ["x1", "y1", "x2", "y2"] {
                let (a, b) = (a[k].as_f64().unwrap(), b[k].as_f64().unwrap());
                assert!((a - b).abs() < 1e-6, "{typed}: {k} moved {a} to {b}");
            }
        }
        let copy = pairs[1]["cpy"].as_str().unwrap();
        assert!((arc_radius(&e, copy) - r).abs() < 1e-6, "{typed}");
    }
}

#[test]
fn copy_adds_a_moved_shape_under_a_new_id_and_keeps_construction() {
    let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 0, "y": 0, "radius": 2, "construction": true}]));
    e.selected = vec!["c1".into()];
    e.arm(Tool::Copy);
    e.click(p(0.0, 0.0), PPM);
    assert_eq!(e.prompt(), "Click the destination point");
    assert!(e.click(p(10.0, 0.0), PPM).is_some());
    assert_eq!(e.entities.len(), 2);
    assert_eq!(e.entities[0]["x"].as_f64(), Some(0.0));
    let copy = &e.entities[1];
    assert_ne!(copy["id"], "c1");
    assert_eq!((copy["x"].as_f64(), copy["construction"].as_bool()), (Some(10.0), Some(true)));
    assert_eq!(e.single().as_deref(), copy["id"].as_str());
}

#[test]
fn rotate_takes_a_centre_then_a_typed_angle_and_keeps_a_parameter_size() {
    let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 10, "y": 0, "radius": "r"}]));
    e.params.insert("r".into(), 2.0);
    e.resolve(false);
    e.arm(Tool::Rotate);
    assert!(e.click(p(0.0, 0.0), PPM).is_none());
    assert!(e.notice.take().is_some());
    e.selected = vec!["c1".into()];
    e.arm(Tool::Rotate);
    e.click(p(0.0, 0.0), PPM);
    assert_eq!(e.prompt(), "Rotate: type an angle in degrees");
    for c in ["9", "0"] {
        e.entry_key(c, Some(c));
    }
    assert_eq!(e.modify_preview().len(), 1);
    assert!(e.entry_key("enter", None).is_some());
    let c = &e.entities[0];
    assert!(c["x"].as_f64().unwrap().abs() < 1e-9 && (c["y"].as_f64().unwrap() - 10.0).abs() < 1e-9);
    assert_eq!(c["radius"], "r");
    assert!(e.clicks.is_empty() && e.entry.is_none());
}

#[test]
fn scale_takes_a_base_then_a_factor_and_esc_drops_the_base() {
    let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 2, "y": 0, "radius": 1}]));
    e.selected = vec!["c1".into()];
    e.arm(Tool::Scale);
    e.click(p(0.0, 0.0), PPM);
    e.entry_key("escape", None);
    assert!(e.clicks.is_empty() && e.entry.is_none());
    e.click(p(0.0, 0.0), PPM);
    assert_eq!(e.prompt(), "Scale: type a factor (e.g. 2 or 0.5)");
    assert!(e.entry_key("enter", None).is_none(), "nothing typed yet");
    e.entry_key("3", Some("3"));
    assert!(e.entry_key("enter", None).is_some());
    assert_eq!((e.entities[0]["x"].as_f64(), e.entities[0]["radius"].as_f64()), (Some(6.0), Some(3.0)));
}

#[test]
fn scale_reads_a_polygon_radius_parameter_instead_of_dropping_it() {
    let mut e = editor(json!([{"id": "p1", "type": "polygon", "x": 2, "y": 0, "radius": "r", "sides": 6, "angle": 0}]));
    e.params.insert("r".into(), 1.5);
    e.resolve(false);
    e.selected = vec!["p1".into()];
    e.arm(Tool::Scale);
    e.click(p(0.0, 0.0), PPM);
    e.entry_key("2", Some("2"));
    assert!(e.entry_key("enter", None).is_some());
    assert_eq!((e.entities[0]["x"].as_f64(), e.entities[0]["radius"].as_f64()), (Some(4.0), Some(3.0)));
}

#[test]
fn transform_previews_leave_projected_shapes_where_they_are() {
    let mut e = editor(json!([
        {"id": "p1", "type": "projected", "source": {"kind": "edge", "body": "b1", "sel": {"kind": "edge", "by": "nearest", "point": [0, 0, 0]}},
            "curve": {"kind": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0}},
        {"id": "l2", "type": "line", "x1": 5, "y1": -5, "x2": 5, "y2": 5}
    ]));
    e.selected = vec!["p1".into(), "l2".into()];
    e.arm(Tool::Rotate);
    e.click(p(0.0, 0.0), PPM);
    for c in ["9", "0"] {
        e.entry_key(c, Some(c));
    }
    let shown = e.modify_preview();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0]["type"], "line");
    e.entry_key("escape", None);
    e.arm(Tool::Move);
    e.click(p(0.0, 0.0), PPM);
    e.hover(p(3.0, 0.0), PPM);
    assert!(e.modify_preview().iter().all(|s| s["type"] == "line"));
}

fn gizmo_circle() -> Editor {
    let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 5, "y": 0, "radius": "r", "construction": true}]));
    e.params.insert("r".into(), 2.0);
    e.resolve(false);
    e.selected = vec!["c1".into()];
    e.arm(Tool::Rotate);
    e
}

#[test]
fn a_gizmo_turn_keeps_a_size_held_by_a_parameter() {
    let mut e = gizmo_circle();
    let s = modify::Similarity { angle: 90.0, ..modify::Similarity::identity(p(0.0, 0.0)) };
    assert!(e.gizmo_apply(s, false).is_some());
    assert_eq!(e.entities.len(), 1);
    assert_eq!(e.entities[0]["radius"], "r");
    assert!(e.entities[0]["y"].as_f64().is_some_and(|y| (y - 5.0).abs() < 1e-9));
}

#[test]
fn a_ctrl_gizmo_drag_adds_moved_copies_and_selects_them() {
    let mut e = gizmo_circle();
    let s = modify::Similarity { t: p(10.0, 0.0), ..modify::Similarity::identity(p(5.0, 0.0)) };
    assert_eq!(e.gizmo_apply(s, true), Some(Tool::Copy.label()));
    assert_eq!(e.entities.len(), 2);
    assert_eq!(e.entities[0]["x"], 5, "the original stays");
    assert_eq!(e.entities[1]["x"].as_f64(), Some(15.0));
    assert_eq!(e.entities[1]["construction"], true);
    assert_eq!(e.selected, [e.entities[1]["id"].as_str().unwrap()]);
}

#[test]
fn each_gizmo_tool_says_what_works_in_a_sketch() {
    let mut e = gizmo_circle();
    for (tool, key) in [
        (Tool::Move, "sketch.modify.moveIdle"),
        (Tool::Rotate, "sketch.modify.rotateIdle"),
        (Tool::Scale, "sketch.modify.scaleIdle"),
    ] {
        e.arm(tool);
        assert!(e.gizmo_shows());
        assert_eq!(e.prompt(), crate::i18n::t(key));
        assert_ne!(e.prompt(), key);
    }
}

#[test]
fn the_gizmo_stands_round_a_polygon_and_a_slot_and_moves_them() {
    let mut e = editor(json!([
        {"id": "p1", "type": "polygon", "x": 12, "y": -7, "radius": 5, "sides": 4, "angle": 0},
        {"id": "s1", "type": "slot", "x1": 30, "y1": 4, "x2": 42, "y2": 4, "width": 6}
    ]));
    let near = |a: DVec2, b: DVec2| assert!(a.distance(b) < 1e-6, "{a} != {b}");
    e.selected = vec!["p1".into()];
    e.arm(Tool::Move);
    let (lo, hi) = e.movable_box().unwrap();
    near(lo, p(7.0, -12.0));
    near(hi, p(17.0, -2.0));
    e.selected = vec!["p1".into(), "s1".into()];
    let (lo, hi) = e.movable_box().unwrap();
    near(lo, p(7.0, -12.0));
    near(hi, p(45.0, 7.0));
    let s = modify::Similarity { t: p(3.0, -2.0), ..modify::Similarity::identity((lo + hi) / 2.0) };
    assert!(e.gizmo_apply(s, false).is_some());
    let (lo, hi) = e.movable_box().unwrap();
    near(lo, p(10.0, -14.0));
    near(hi, p(48.0, 5.0));
}

#[test]
fn the_gizmo_words_wait_for_the_gizmo() {
    // A text whose letters are not laid out yet has no box to stand on.
    let mut e = editor(json!([{"id": "t1", "type": "text", "text": "HAM", "x": 6.5, "y": -9, "height": 14}]));
    e.selected = vec!["t1".into()];
    e.arm(Tool::Move);
    assert!(e.gizmo_shows() && e.movable_box().is_none());
    assert_eq!(e.prompt(), Tool::Move.prompt());
}

/// A host face's outline off the origin, a 20 by 10 rectangle from (3.5, -2.25), as the view reads it from the scene.
fn host_face(e: &mut Editor) {
    let (x0, y0) = (3.5, -2.25);
    let c = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)];
    e.plane_edges = (0..4)
        .map(|k| {
            let (a, b) = (c[k], c[(k + 1) % 4]);
            let poly = vec![p(x0 + a.0, y0 + a.1), p(x0 + b.0, y0 + b.1)];
            let mid = (poly[0] + poly[1]) / 2.0;
            PlaneEdge { body: "b1".into(), probe: [mid.x, mid.y, 0.0], poly }
        })
        .collect();
}

/// The engine's answer for each asked edge: its line, fingerprinted by its midpoint.
fn projected_answer(e: &Editor, asked: &[usize]) -> Vec<(Value, Vec<Value>)> {
    asked
        .iter()
        .map(|&k| {
            let x = &e.plane_edges[k];
            let (a, b) = (x.poly[0], x.poly[1]);
            let d = (b - a).normalize();
            let fp = json!({"mid": x.probe, "dir": [d.x, d.y, 0.0], "length": a.distance(b)});
            let curve = json!({"kind": "line", "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y});
            (x.source(), vec![json!({"fp": fp, "curve": curve})])
        })
        .collect()
}

#[test]
fn offset_hover_lights_a_host_face_edge_and_its_loop_under_chain_selection() {
    let mut e = editor(json!([]));
    host_face(&mut e);
    e.arm(Tool::Offset);
    e.hover(p(13.5, -2.0), PPM);
    assert_eq!(e.edge_hot[0], 0, "the edge under the cursor first");
    assert_eq!(e.edge_hot.len(), 4);
    e.toggle_offset_chain();
    e.hover(p(13.5, -2.0), PPM);
    assert_eq!(e.edge_hot, [0]);
    e.hover(p(13.5, 2.0), PPM);
    assert!(e.edge_hot.is_empty());
    e.arm(Tool::Trim);
    e.hover(p(13.5, -2.0), PPM);
    assert!(e.edge_hot.is_empty(), "only Offset picks plane edges");
}

#[test]
fn a_sketch_curve_on_a_host_face_edge_is_picked_before_the_edge() {
    let mut e = editor(json!([{"id": "l1", "type": "line", "x1": 3.5, "y1": -2.25, "x2": 23.5, "y2": -2.25}]));
    host_face(&mut e);
    e.arm(Tool::Offset);
    e.hover(p(13.5, -2.0), PPM);
    assert!(e.edge_hot.is_empty());
    e.click(p(13.5, -2.0), PPM);
    assert_eq!(e.edge_ask, None);
    assert_eq!(e.offset.as_ref().map(|o| o.id.as_str()), Some("l1"));
}

#[test]
fn offset_on_a_host_face_edge_projects_its_loop_then_places_and_links_like_a_curve() {
    let mut e = editor(json!([]));
    host_face(&mut e);
    e.arm(Tool::Offset);
    assert!(e.click(p(13.5, -2.0), PPM).is_none());
    let asked = e.edge_ask.take().expect("the click asks the view to project the loop");
    assert_eq!((asked[0], asked.len()), (0, 4));
    let req = e.begin_edge_request();
    e.hover(p(13.5, -2.0), PPM);
    assert!(e.edge_hot.is_empty(), "no second pick while the projection is out");
    assert!(e.offset_from_edges(req, &projected_answer(&e, &asked)));
    assert_eq!(e.edge_wait, None);
    assert_eq!(ids(&e), ["projected1", "projected2", "projected3", "projected4"]);
    assert_eq!(e.entities[0]["source"]["sel"]["by"], "match");
    assert_eq!(e.offset.as_ref().map(|o| o.id.as_str()), Some("projected1"));
    assert_eq!(e.entry.as_deref(), Some(""));
    e.hover(p(13.5, 0.75), PPM);
    let preview = e.modify_preview();
    assert_eq!(preview.len(), 4, "the whole loop previews");
    let at = |v: &Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    assert!(preview.iter().any(|l| (at(l, "y1") - 0.75).abs() < 1e-6 && (at(l, "y2") - 0.75).abs() < 1e-6));
    e.entry_key("2", Some("2"));
    assert!(e.entry_key("enter", None).is_some());
    assert_eq!(ids(&e)[4..], ["line1", "line2", "line3", "line4"]);
    let pairs = e.constraints[0]["pairs"].as_array().unwrap();
    assert_eq!(pairs.len(), 4);
    assert!(pairs.iter().all(|q| q["src"].as_str().unwrap().starts_with("projected")));
    assert_eq!(e.constraints[0]["value"], 2.0);
    let bottom = pairs.iter().find(|q| q["src"] == "projected1").unwrap()["cpy"].as_str().unwrap();
    let first = e.solved.entities.iter().find(|x| x.id() == bottom).and_then(|x| x.as_line_seg()).unwrap();
    assert!((first.0.y + 0.25).abs() < 1e-6 && (first.1.y + 0.25).abs() < 1e-6, "2 mm inside the face");
}

#[test]
fn a_cancelled_host_edge_offset_takes_its_projected_edges_away_and_reuses_one_already_there() {
    let mut e = editor(json!([]));
    host_face(&mut e);
    e.toggle_offset_chain();
    e.arm(Tool::Offset);
    e.click(p(13.5, -2.0), PPM);
    let asked = e.edge_ask.take().unwrap();
    assert_eq!(asked, [0]);
    let answer = projected_answer(&e, &asked);
    let req = e.begin_edge_request();
    e.offset_from_edges(req, &answer);
    e.escape();
    assert!(e.entities.is_empty(), "Esc leaves the sketch as it was");
    assert_eq!(e.offset, None);
    e.entities.push(json!({"id": "p9", "type": "projected", "source": {"kind": "edge", "body": "b1",
        "sel": {"kind": "edge", "by": "match", "fp": answer[0].1[0]["fp"]}}, "curve": answer[0].1[0]["curve"]}));
    e.resolve(false);
    let req = e.begin_edge_request();
    e.offset_from_edges(req, &answer);
    assert_eq!(ids(&e), ["p9"]);
    assert_eq!(e.offset.as_ref().map(|o| (o.id.as_str(), o.added.len())), Some(("p9", 0)));
    e.escape();
    assert_eq!(ids(&e), ["p9"], "a projection the sketch already had stays");
}

/// An Offset on the host face's bottom edge with the projection answered, and the document the editor opened from.
fn host_edge_offset(answer: impl Fn(&Editor, &[usize]) -> Vec<(Value, Vec<Value>)>) -> (Editor, Map<String, Value>) {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    host_face(&mut e);
    e.toggle_offset_chain();
    e.arm(Tool::Offset);
    e.click(p(13.5, -2.0), PPM);
    let asked = e.edge_ask.take().unwrap();
    let req = e.begin_edge_request();
    let found = answer(&e, &asked);
    assert!(e.offset_from_edges(req, &found));
    (e, d)
}

#[test]
fn a_host_edge_offset_lives_through_the_reload_each_frame_runs_until_the_document_changes() {
    let (mut e, mut d) = host_edge_offset(projected_answer);
    assert!(e.reload(&d));
    assert!(e.reload(&d));
    assert_eq!(e.offset.as_ref().map(|o| o.id.as_str()), Some("projected1"));
    assert_eq!(ids(&e), ["projected1"]);
    assert_eq!(e.entry.as_deref(), Some(""));
    let line = json!({"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 0});
    let f = d["features"].as_array_mut().unwrap().iter_mut().find(|f| f["id"] == "sketch1").unwrap();
    f["entities"] = json!([line]);
    assert!(e.reload(&d));
    assert_eq!(e.offset, None);
    assert_eq!(ids(&e), ["l1"], "an outside edit replaces the gesture's projected edge");
}

#[test]
fn a_projection_reply_counts_only_for_the_request_still_out() {
    let mut e = editor(json!([]));
    host_face(&mut e);
    e.arm(Tool::Offset);
    let answer = projected_answer(&e, &[0]);
    let old = e.begin_edge_request();
    let new = e.begin_edge_request();
    assert!(!e.offset_from_edges(old, &answer), "a stale reply starts nothing");
    e.edge_request_failed(old);
    assert_eq!(e.edge_wait, Some(new));
    e.edge_request_failed(new);
    assert_eq!(e.edge_wait, None, "a failed projection lets edges pick again");
    assert!(!e.offset_from_edges(new, &answer));
    assert!(e.entities.is_empty() && e.offset.is_none());
    let req = e.begin_edge_request();
    e.arm(Tool::Trim);
    e.arm(Tool::Offset);
    assert!(!e.offset_from_edges(req, &answer), "a tool change drops the projection out");
}

#[test]
fn a_committed_host_edge_offset_keeps_only_the_projected_curves_it_offsets() {
    let split = |e: &Editor, asked: &[usize]| {
        let mut found = projected_answer(e, asked);
        let curve = json!({"kind": "line", "x1": 30, "y1": 30, "x2": 31, "y2": 30});
        let fp = json!({"mid": [30.5, 30, 0], "dir": [1, 0, 0], "length": 1});
        found[0].1.push(json!({"fp": fp, "curve": curve}));
        found
    };
    let (mut e, _) = host_edge_offset(split);
    assert_eq!(ids(&e), ["projected1", "projected2"]);
    e.entry_key("2", Some("2"));
    assert!(e.entry_key("enter", None).is_some());
    assert_eq!(ids(&e), ["projected1", "line1"]);
}

#[test]
fn a_host_edge_with_nothing_in_the_plane_says_so() {
    let mut e = editor(json!([]));
    host_face(&mut e);
    e.arm(Tool::Offset);
    let req = e.begin_edge_request();
    let src = e.plane_edges[0].source();
    assert!(!e.offset_from_edges(req, &[(src, Vec::new())]));
    assert_eq!(e.notice.as_deref(), Some(crate::i18n::t("sketch.offset.edgeEmpty").as_str()));
    assert_eq!(e.edge_wait, None);
}

#[test]
fn a_projected_tessellated_edge_offsets_as_the_spline_through_its_points() {
    let pts: Vec<Value> = (0..=6)
        .map(|i| i as f64 * 15f64.to_radians())
        .map(|t| json!([3.5 + 8.0 * t.cos(), -2.25 + 8.0 * t.sin()]))
        .collect();
    let mut e = editor(json!([{"id": "p1", "type": "projected",
        "source": {"kind": "edge", "body": "b1", "sel": {"kind": "edge", "by": "nearest", "point": [0, 0, 0]}},
        "curve": {"kind": "poly", "pts": pts}}]));
    assert_eq!(e.shape("p1").unwrap()["type"], "spline");
    e.arm(Tool::Offset);
    e.click(p(11.5, -2.25), PPM);
    assert_eq!(e.offset.as_ref().map(|o| o.id.as_str()), Some("p1"));
    e.hover(p(10.5, -2.25), PPM);
    let preview = e.modify_preview();
    assert_eq!(preview[0]["type"], "spline");
    assert_eq!(preview[0]["points"].as_array().unwrap().len(), 7);
}

fn type_in(e: &mut Editor, text: &str) {
    for c in text.chars() {
        let c = c.to_string();
        e.entry_key(&c, Some(&c));
    }
}

fn num(e: &Editor, i: usize, k: &str) -> f64 {
    e.entities[i][k].as_f64().unwrap()
}

/// A corner at (13, 7) with a level and an upright arm of 40.
fn elbow() -> Value {
    json!([
        {"id": "a", "type": "line", "x1": -27, "y1": 7, "x2": 13, "y2": 7},
        {"id": "b", "type": "line", "x1": 13, "y1": 7, "x2": 13, "y2": 47}
    ])
}

#[test]
fn a_typed_offset_fillet_and_chamfer_are_in_the_display_unit() {
    for (unit, mm) in [("mm", 1.0), ("in", 25.4), ("cm", 10.0)] {
        crate::settings::write("unit", &unit);
        for (tool, typed) in [(Tool::Fillet, "0,5"), (Tool::Chamfer, "0.5")] {
            let mut e = editor(elbow());
            e.arm(tool);
            e.click(p(-10.0, 7.0), PPM);
            e.click(p(13.0, 30.0), PPM);
            type_in(&mut e, typed);
            assert!(e.entry_key("enter", None).is_some(), "{tool:?} {unit}");
            let (x, y) = (num(&e, 0, "x2"), num(&e, 1, "y1"));
            assert!((x - (13.0 - 0.5 * mm)).abs() < 1e-6 && (y - (7.0 + 0.5 * mm)).abs() < 1e-6, "{tool:?} {unit}");
        }
        let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 3, "y": -4, "radius": 30}]));
        e.arm(Tool::Offset);
        e.click(p(33.0, -4.0), PPM);
        type_in(&mut e, "-0,5");
        e.hover(p(50.0, -4.0), PPM);
        assert!((e.modify_preview()[0]["radius"].as_f64().unwrap() - (30.0 - 0.5 * mm)).abs() < 1e-9, "{unit}");
        e.flip_offset();
        assert_eq!(e.entry.as_deref(), Some("0.5"));
        assert!(e.entry_key("enter", None).is_some());
        assert!((e.constraints[0]["value"].as_f64().unwrap() - 0.5 * mm).abs() < 1e-9, "{unit}");
    }
    crate::settings::write("unit", &"mm");
}

#[test]
fn a_typed_angle_and_factor_ignore_the_display_unit() {
    crate::settings::write("unit", &"in");
    let circle = json!([{"id": "c1", "type": "circle", "x": 12, "y": 5, "radius": 4}]);
    let mut e = editor(circle.clone());
    e.selected = vec!["c1".into()];
    e.arm(Tool::Scale);
    e.click(p(2.0, -5.0), PPM);
    type_in(&mut e, "0,5");
    assert!(e.entry_key("enter", None).is_some());
    assert_eq!([num(&e, 0, "x"), num(&e, 0, "y"), num(&e, 0, "radius")], [7.0, 0.0, 2.0]);
    let mut e = editor(circle);
    e.selected = vec!["c1".into()];
    e.arm(Tool::Rotate);
    e.click(p(2.0, -5.0), PPM);
    type_in(&mut e, "22,5");
    assert!(e.entry_key("enter", None).is_some());
    let want = p(2.0, -5.0) + DVec2::from_angle(22.5_f64.to_radians()).rotate(p(10.0, 10.0));
    assert!(p(num(&e, 0, "x"), num(&e, 0, "y")).distance(want) < 1e-6);
    crate::settings::write("unit", &"mm");
}

#[test]
fn a_number_that_does_not_read_says_why_and_stays_open() {
    let start = |tool: Tool| {
        let mut e = editor(elbow());
        e.selected = vec!["a".into()];
        e.arm(tool);
        e.click(p(-10.0, 7.0), PPM);
        if matches!(tool, Tool::Fillet | Tool::Chamfer) {
            e.click(p(13.0, 30.0), PPM);
        }
        e
    };
    for tool in [Tool::Fillet, Tool::Chamfer, Tool::Offset, Tool::Rotate, Tool::Scale] {
        let mut e = start(tool);
        let before = e.entities.clone();
        type_in(&mut e, "1.2.3");
        assert_eq!(e.entry_key("enter", None), None, "{tool:?}");
        assert_eq!(e.notice.take(), Some(crate::i18n::t("field.problem.notMeasurement")), "{tool:?}");
        assert_eq!((e.entry.as_deref(), &e.entities), (Some("1.2.3"), &before), "{tool:?}");
    }
    let mut e = start(Tool::Scale);
    type_in(&mut e, "0");
    assert_eq!(e.entry_key("enter", None), None);
    assert_eq!((e.notice.take(), e.entry.as_deref()), (Some(crate::i18n::t("sketch.keys.needSize")), Some("0")));
}

#[test]
fn a_comma_key_stays_a_comma_only_where_the_language_writes_one() {
    assert_eq!([super::number_typed(",", ','), super::number_typed(",", '.')], [",", "."]);
    assert_eq!([super::number_typed("7", ','), super::number_typed("m", '.')], ["7", ""]);
}

#[test]
fn a_typed_number_is_named_by_what_it_sets() {
    let tag = |tool: Tool| {
        let mut e = editor(elbow());
        e.selected = vec!["a".into()];
        e.arm(tool);
        e.click(p(-10.0, 7.0), PPM);
        e.click(p(13.0, 30.0), PPM);
        e.entry_tag()
    };
    assert_eq!([tag(Tool::Chamfer), tag(Tool::Fillet)], ["Distance", "Radius"]);
    let mut e = editor(elbow());
    e.arm(Tool::Offset);
    e.click(p(-10.0, 7.0), PPM);
    assert_eq!(e.entry_tag(), crate::i18n::t("tool.offset"));
}

#[test]
fn a_projected_spline_chain_previews_and_commits_together_without_an_offset_constraint() {
    let mut e = editor(json!([
        {"id":"l1","type":"line","x1":3,"y1":7,"x2":13,"y2":7},
        {"id":"p1","type":"projected",
        "source":{"kind":"edge","body":"b1","sel":{"kind":"edge","by":"nearest","point":[13,12,0]}},
        "curve":{"kind":"poly","pts":[[13,7],[13,12],[13,17]]}},
        {"id":"l2","type":"line","x1":13,"y1":17,"x2":3,"y2":17}
    ]));
    e.arm(Tool::Offset);
    e.click(p(8., 7.), PPM);
    assert_eq!(e.picked(), ["l1", "p1", "l2"]);
    e.hover(p(8., 9.), PPM);
    let preview = e.modify_preview();
    assert_eq!(preview.len(), 3);
    assert_eq!(preview[1]["type"], "spline");
    assert_eq!(preview[1]["points"], json!([{"x":11.0,"y":9.0},{"x":11.0,"y":12.0},{"x":11.0,"y":15.0}]));
    assert!(e.click(p(8., 9.), PPM).is_some());
    assert_eq!(ids(&e), ["l1", "p1", "l2", "line1", "spline1", "line2"]);
    assert!(!e.constraints.iter().any(|c| c["type"] == "offset"));
}

#[test]
fn a_collapsed_spline_chain_does_not_fall_back_to_the_picked_line() {
    let mut e = editor(json!([
        {"id":"l1","type":"line","x1":3,"y1":7,"x2":13,"y2":7},
        {"id":"s1","type":"spline","points":[{"x":13,"y":7},{"x":13,"y":12},{"x":13,"y":17}]},
        {"id":"l2","type":"line","x1":13,"y1":17,"x2":3,"y2":17}
    ]));
    assert_eq!(e.offset_copies("l1", 6.), Err("sketch.offsetSplineOpen"));
    e.toggle_offset_chain();
    assert_eq!(e.offset_copies("l1", 6.).unwrap().0.len(), 1);
}

#[test]
fn an_open_control_spline_joins_the_line_at_the_sampled_offset() {
    let e = editor(json!([
        {"id":"l1","type":"line","x1":3,"y1":7,"x2":13,"y2":7},
        {"id":"b1","type":"bspline","poles":[{"x":13,"y":7},{"x":17,"y":12},{"x":13,"y":17}],"degree":2,"closed":false}
    ]));
    let (pieces, linked) = e.offset_copies("b1", 1.).unwrap();
    assert!(!linked);
    assert_eq!(pieces.len(), 2);
    assert_eq!(pieces[0].0, "l1");
    assert_eq!(pieces[1].0, "b1");
    let end = &pieces[1].1["points"][0];
    assert_eq!(pieces[0].1["x2"], end["x"]);
    assert_eq!(pieces[0].1["y2"], end["y"]);
    assert!((end["y"].as_f64().unwrap() - 8.).abs() < 1e-6);
    assert!(pieces[1].1["points"].as_array().unwrap().len() > 3);
}

#[test]
fn a_slot_offsets_to_either_side_and_is_refused_only_when_nothing_is_left() {
    let slot = json!({"id": "s1", "type": "slot", "x1": 12.0, "y1": -7.0, "x2": 32.0, "y2": 8.0, "width": "w"});
    let start = || {
        let mut e = editor(json!([slot]));
        e.params.insert("w".into(), 6.0);
        e.arm(Tool::Offset);
        // On the slanted side, 3 mm off the axis.
        e.click(p(20.2, 2.9), PPM);
        assert!(e.offset.is_some());
        e
    };
    // Past the far end, 7 mm out of the round.
    let mut e = start();
    e.hover(p(32.0 + 8.0, 8.0 + 6.0), PPM);
    assert_eq!(e.click(p(40.0, 14.0), PPM).as_deref(), Some("Offset"));
    let copy = &e.entities[1];
    let n = |k: &str| copy[k].as_f64().unwrap();
    assert_eq!((copy["type"].as_str(), n("x1"), n("y1"), n("x2"), n("y2")), (Some("slot"), 12.0, -7.0, 32.0, 8.0));
    assert!((n("width") - 20.0).abs() < 1e-6, "{copy}");
    assert_eq!(e.entities[0], slot);
    assert!(e.constraints.is_empty());

    for (typed, width) in [("-2", Some(2.0)), ("-3", None)] {
        let mut e = start();
        for c in typed.chars() {
            e.entry_key(&c.to_string(), Some(&c.to_string()));
        }
        e.entry_key("enter", None);
        assert_eq!(e.entities.get(1).and_then(|c| c["width"].as_f64()), width, "{typed}");
        if width.is_none() {
            assert_eq!(e.notice.as_deref(), Some("Offset: that distance would collapse the shape"));
        }
    }
}

#[test]
fn a_corner_the_user_joined_is_cut_as_one_that_snapped() {
    for (tool, size, x) in [(Tool::Chamfer, "5", 15.0), (Tool::Fillet, "2", 18.0)] {
        let mut e = editor(json!([
            {"id": "a", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 0},
            {"id": "b", "type": "line", "x1": 20, "y1": 0, "x2": 20, "y2": 20}
        ]));
        e.constraints.push(json!({"type": "coincident", "e1": "b", "p1": 0, "e2": "a", "p2": 1}));
        e.resolve(false);
        e.arm(tool);
        e.click(p(10.0, 0.0), PPM);
        e.click(p(20.0, 10.0), PPM);
        e.entry_key(size, Some(size));
        assert!(e.entry_key("enter", None).is_some());
        let at = |i: usize, k: &str| e.entities[i][k].as_f64().unwrap();
        assert!((at(0, "x2") - x).abs() < 1e-6 && (at(1, "y1") - (20.0 - x)).abs() < 1e-6, "{:?}", e.entities);
        assert!(!e.constraints.iter().any(|c| c["type"] == "coincident"));
    }
}
