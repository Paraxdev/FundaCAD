use glam::DVec2;
use serde_json::json;

use super::{pair_type, Kind};
use crate::sketch::{add_sketch, Editor, Tool};

/// l1 along y 0, l2 along y 10, c1 at (40, 0) r 5, c2 at (60, 0) r 3, a1 an arc through (80,0) (90,0) (85,5),
/// pt a point at (30, 30).
fn editor() -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities.push(json!({"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 0}));
    e.entities.push(json!({"id": "l2", "type": "line", "x1": 0, "y1": 10, "x2": 20, "y2": 10}));
    e.entities.push(json!({"id": "c1", "type": "circle", "x": 40, "y": 0, "radius": 5}));
    e.entities.push(json!({"id": "c2", "type": "circle", "x": 60, "y": 0, "radius": 3}));
    e.entities.push(json!({"id": "a1", "type": "arc", "x1": 80, "y1": 0, "x2": 90, "y2": 0, "mx": 85, "my": 5}));
    e.entities.push(json!({"id": "pt", "type": "point", "x": 30, "y": 30}));
    e.resolve(false);
    e
}

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn last(e: &Editor) -> serde_json::Value {
    e.constraints.last().cloned().unwrap_or_default()
}

#[test]
fn pair_types_follow_fundacad_1() {
    use Kind::*;
    assert_eq!(pair_type("tangent", Line, Circle), Some("tangent2"));
    assert_eq!(pair_type("tangent", Arc, Circle), Some("tangent2"));
    assert_eq!(pair_type("tangent", Line, Line), None);
    assert_eq!(pair_type("equal", Line, Line), Some("equal"));
    assert_eq!(pair_type("equal", Arc, Circle), Some("equalRadius"));
    assert_eq!(pair_type("equal", Line, Circle), None);
    assert_eq!(pair_type("concentric", Circle, Arc), Some("concentric"));
    assert_eq!(pair_type("concentric", Line, Arc), None);
}

#[test]
fn curve_kinds_read_rectangle_sides_as_lines() {
    let mut e = editor();
    e.entities.push(json!({"id": "r1", "type": "rectangle", "x": 0, "y": 50, "width": 10, "height": 4}));
    e.resolve(false);
    assert_eq!(e.curve_kind("l1"), Some(Kind::Line));
    assert_eq!(e.curve_kind("r1~2"), Some(Kind::Line));
    assert_eq!(e.curve_kind("c1"), Some(Kind::Circle));
    assert_eq!(e.curve_kind("a1"), Some(Kind::Arc));
    assert_eq!(e.curve_kind("pt"), None);
}

#[test]
fn each_key_arms_its_tool_without_a_selection() {
    for &kind in super::KINDS {
        let mut e = editor();
        assert_eq!(e.pick_key(kind), None, "{kind}");
        assert_eq!(e.tool, Tool::Constrain(kind));
        assert!(e.constraints.is_empty());
        assert_eq!(e.tool.prompt(), crate::i18n::t(&format!("sketch.hint.{kind}")));
    }
}

#[test]
fn fix_applies_at_once_to_a_selected_circle_arc_or_point() {
    for (id, k) in [("c1", 0), ("a1", 2), ("pt", 0)] {
        let mut e = editor();
        e.selected = vec![id.into()];
        assert!(e.pick_key("fix").is_some(), "{id}");
        assert_eq!(last(&e), json!({"type": "fix", "e": id, "p": k}));
        assert_eq!(e.tool, Tool::Select);
    }
    let mut e = editor();
    e.selected = vec!["l1".into()];
    assert_eq!(e.pick_key("fix"), None, "a line has two ends, Fix waits for a click on one");
    assert_eq!((e.tool, e.constraints.len()), (Tool::Constrain("fix"), 0));
}

#[test]
fn fix_only_applies_from_select() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    e.selected = vec!["c1".into()];
    assert_eq!(e.pick_key("fix"), None);
    assert_eq!(e.tool, Tool::Constrain("fix"));
}

#[test]
fn fix_click_locks_the_nearest_point() {
    let mut e = editor();
    e.pick_key("fix");
    assert!(e.pick_click("fix", p(20.2, 0.1), 1.0).is_some());
    assert_eq!(last(&e), json!({"type": "fix", "e": "l1", "p": 1}));
    assert_eq!(e.pick_click("fix", p(10.0, 0.0), 1.0), None, "a line's middle is no point");
}

#[test]
fn coincident_joins_two_points_or_a_point_and_a_curve() {
    let mut e = editor();
    e.pick_key("coincident");
    assert_eq!(e.pick_click("coincident", p(20.0, 0.0), 1.0), None);
    assert_eq!(e.points, vec![("l1".to_string(), 1)]);
    assert!(e.pick_click("coincident", p(0.0, 10.0), 1.0).is_some());
    assert_eq!(last(&e), json!({"type": "coincident", "e1": "l1", "p1": 1, "e2": "l2", "p2": 0}));
    assert!(e.points.is_empty());

    e.pick_click("coincident", p(30.0, 30.0), 1.0);
    assert!(e.pick_click("coincident", p(45.0, 0.0), 1.0).is_some());
    assert_eq!(last(&e), json!({"type": "pointOnCurve", "e": "pt", "p": 0, "curve": "c1"}));
}

#[test]
fn coincident_refuses_two_points_of_one_shape() {
    let mut e = editor();
    e.pick_key("coincident");
    e.pick_click("coincident", p(0.0, 10.0), 1.0);
    assert_eq!(e.pick_click("coincident", p(20.0, 10.0), 1.0), None);
    assert!(e.constraints.is_empty());
}

#[test]
fn a_selected_point_is_the_first_pick_of_a_point_tool() {
    let mut e = editor();
    e.selected = vec!["pt".into()];
    e.pick_key("midpoint");
    assert_eq!(e.points, vec![("pt".to_string(), 0)]);
    assert!(e.pick_click("midpoint", p(10.0, 10.0), 1.0).is_some());
    assert_eq!(last(&e), json!({"type": "midpoint", "e": "pt", "p": 0, "line": "l2"}));

    let mut e = editor();
    e.selected = vec!["l1".into()];
    e.pick_key("coincident");
    assert!(e.points.is_empty(), "a line has two ends, which one is not known");
}

#[test]
fn midpoint_needs_a_line_second() {
    let mut e = editor();
    e.pick_key("midpoint");
    e.pick_click("midpoint", p(30.0, 30.0), 1.0);
    assert_eq!(e.pick_click("midpoint", p(45.0, 0.0), 1.0), None);
    assert!(e.constraints.is_empty() && e.points.is_empty());
}

#[test]
fn symmetric_takes_two_points_then_the_axis() {
    let mut e = editor();
    e.pick_key("symmetric");
    assert_eq!(e.pick_click("symmetric", p(30.0, 30.0), 1.0), None);
    assert_eq!(e.pick_click("symmetric", p(30.0, 30.0), 1.0), None, "the same shape twice is no pair");
    assert_eq!(e.points.len(), 1);
    assert_eq!(e.pick_click("symmetric", p(40.0, 0.0), 1.0), None);
    assert_eq!(e.points.len(), 2);
    assert!(e.pick_click("symmetric", p(10.0, 10.0), 1.0).is_some());
    assert_eq!(last(&e), json!({"type": "symmetric", "e1": "pt", "p1": 0, "e2": "c1", "p2": 0, "line": "l2"}));
}

#[test]
fn tangent_pairs_a_line_and_a_circle_and_warns_on_two_lines() {
    let mut e = editor();
    e.pick_key("tangent");
    assert_eq!(e.pick_click("tangent", p(10.0, 0.0), 1.0), None);
    assert!(e.pick_click("tangent", p(45.0, 0.0), 1.0).is_some());
    assert_eq!(last(&e), json!({"type": "tangent2", "a": "l1", "b": "c1"}));

    e.pick_click("tangent", p(10.0, 0.0), 1.0);
    assert_eq!(e.pick_click("tangent", p(10.0, 10.0), 1.0), None);
    assert_eq!(e.notice, Some(crate::i18n::t("sketch.constraint.lineTangent")));
    assert_eq!(e.first, None);
}

#[test]
fn equal_matches_lines_with_lines_and_rounds_with_rounds() {
    let mut e = editor();
    e.selected = vec!["l1".into()];
    e.pick_key("equal");
    assert_eq!(e.first.as_deref(), Some("l1"));
    assert!(e.pick_click("equal", p(10.0, 10.0), 1.0).is_some());
    assert_eq!(last(&e), json!({"type": "equal", "l1": "l1", "l2": "l2"}));

    e.pick_click("equal", p(45.0, 0.0), 1.0);
    assert!(e.pick_click("equal", p(63.0, 0.0), 1.0).is_some());
    assert_eq!(last(&e), json!({"type": "equalRadius", "a": "c1", "b": "c2"}));

    let n = e.constraints.len();
    e.pick_click("equal", p(10.0, 0.0), 1.0);
    assert_eq!(e.pick_click("equal", p(45.0, 0.0), 1.0), None, "a line and a circle are never equal");
    assert_eq!(e.constraints.len(), n);
}

#[test]
fn concentric_ignores_lines() {
    let mut e = editor();
    e.selected = vec!["l1".into()];
    e.pick_key("concentric");
    assert_eq!(e.first, None, "a line is no first pick");
    assert_eq!(e.pick_click("concentric", p(10.0, 0.0), 1.0), None);
    assert_eq!(e.first, None);
    e.pick_click("concentric", p(45.0, 0.0), 1.0);
    assert!(e.pick_click("concentric", p(63.0, 0.0), 1.0).is_some());
    assert_eq!(last(&e), json!({"type": "concentric", "c1": "c1", "c2": "c2"}));
}

#[test]
fn esc_drops_pending_points_before_the_tool() {
    let mut e = editor();
    e.pick_key("symmetric");
    e.pick_click("symmetric", p(30.0, 30.0), 1.0);
    assert!(e.escape());
    assert!(e.points.is_empty());
    assert_eq!(e.tool, Tool::Constrain("symmetric"));
    assert!(e.escape());
    assert_eq!(e.tool, Tool::Select);
}

#[test]
fn the_click_path_routes_the_point_tools() {
    let mut e = editor();
    e.pick_key("coincident");
    assert_eq!(e.click(p(20.0, 0.0), 10.0), None);
    assert!(e.click(p(0.0, 10.0), 10.0).is_some());
    assert_eq!(last(&e)["type"], json!("coincident"));
}

#[test]
fn a_pending_point_pick_marks_the_point_under_the_cursor() {
    let mut e = editor();
    e.arm(Tool::Constrain("coincident"));
    e.hover(p(19.6, 0.3), 10.0);
    let c = e.cursor.clone().unwrap();
    assert_eq!((c.p, c.kind), (p(20.0, 0.0), crate::sketch::snap::Kind::Endpoint));
    e.hover(p(40.2, 0.0), 10.0);
    assert_eq!(e.cursor.clone().unwrap().kind, crate::sketch::snap::Kind::Center);
    e.hover(p(10.0, 5.0), 10.0);
    assert_eq!(e.cursor.clone().unwrap().kind, crate::sketch::snap::Kind::Free);
}

#[test]
fn midpoint_marks_no_point_once_it_waits_for_the_line() {
    let mut e = editor();
    e.arm(Tool::Constrain("midpoint"));
    e.click(p(30.0, 30.0), 10.0);
    e.hover(p(20.0, 0.0), 10.0);
    assert_eq!(e.cursor.clone().unwrap().kind, crate::sketch::snap::Kind::Free);
    e.arm(Tool::Constrain("parallel"));
    e.hover(p(20.0, 0.0), 10.0);
    assert_eq!(e.cursor.clone().unwrap().kind, crate::sketch::snap::Kind::Free);
}
