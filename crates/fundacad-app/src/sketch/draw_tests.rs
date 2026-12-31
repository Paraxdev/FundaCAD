use glam::DVec2;
use serde_json::{json, Value};

use super::*;
use crate::sketch::{add_sketch, Editor, Tool};

const PPM: f64 = 10.0;

fn editor(shapes: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.resolve(false);
    e.snap_grid = false;
    e
}

fn norm(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        _ => v.clone(),
    }
}

fn shapes(e: &Editor) -> Value {
    norm(&json!(e.entities))
}

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn near(a: DVec2, b: DVec2) -> bool {
    a.distance(b) < 1e-9
}

fn drawn(tool: Tool, clicks: &[(f64, f64)]) -> Editor {
    let mut e = editor(json!([]));
    e.arm(tool);
    for (i, &(x, y)) in clicks.iter().enumerate() {
        let label = e.click(p(x, y), PPM);
        assert_eq!(label.is_some(), i + 1 == clicks.len(), "click {i} of {tool:?}");
    }
    e
}

#[test]
fn a_centre_rectangle_is_twice_the_centre_to_corner_span() {
    assert_eq!(center_rect(p(1.0, 2.0), p(4.0, -2.0)), p(6.0, 8.0));
}

#[test]
fn a_three_point_rectangle_stands_on_its_first_edge_towards_the_third_click() {
    let (c, w, h, ang) = rect3(p(0.0, 0.0), p(0.0, 10.0), p(-4.0, 3.0)).unwrap();
    assert!(near(c, p(-2.0, 5.0)));
    assert_eq!((w, h, ang), (10.0, 4.0, 90.0));
    assert!(rect3(p(0.0, 0.0), p(10.0, 0.0), p(5.0, 0.0)).is_none());
    assert!(rect3(p(1.0, 1.0), p(1.0, 1.0), p(5.0, 3.0)).is_none());
}

#[test]
fn the_two_and_three_point_circles_pass_through_their_clicks() {
    assert_eq!(circle2(p(0.0, 0.0), p(10.0, 0.0)), (p(5.0, 0.0), 5.0));
    let (c, r) = circle3(p(-5.0, 0.0), p(5.0, 0.0), p(0.0, 5.0)).unwrap();
    assert!(near(c, p(0.0, 0.0)) && (r - 5.0).abs() < 1e-9);
    assert!(circle3(p(0.0, 0.0), p(1.0, 1.0), p(2.0, 2.0)).is_none());
}

#[test]
fn a_slot_is_as_wide_as_twice_the_cursor_off_its_axis_and_at_least_a_millimetre() {
    assert_eq!(slot_half(p(0.0, 0.0), p(10.0, 0.0), p(3.0, -2.0)), 2.0);
    assert_eq!(slot_half(p(0.0, 0.0), p(10.0, 0.0), p(3.0, 0.1)), 0.5);
    let o = slot_outline(p(0.0, 0.0), p(10.0, 0.0), 4.0);
    assert!(near(o[0], p(10.0, -2.0)) && near(*o.last().unwrap(), p(0.0, -2.0)));
    assert!(o.iter().all(|q| q.x >= -2.0 - 1e-9 && q.x <= 12.0 + 1e-9 && q.y.abs() <= 2.0 + 1e-9));
}

#[test]
fn a_spline_passes_through_its_fit_points() {
    let pts = [p(0.0, 0.0), p(5.0, 5.0), p(10.0, 0.0)];
    let line = spline_polyline(&pts);
    assert!(pts.iter().all(|q| line.iter().any(|l| near(*l, *q))));
    assert_eq!(spline_polyline(&pts[..2]), pts[..2].to_vec());
}

#[test]
fn a_spline_polyline_takes_its_segment_count_per_fit_point_gap() {
    let pts = [p(-6.5, 3.0), p(4.0, 11.5), p(17.25, 6.0), p(29.0, 15.5)];
    let fine = spline_polyline_n(&pts, 24);
    assert_eq!(fine.len(), 3 * 24 + 1);
    assert_eq!((fine[24], fine[48], fine[72]), (pts[1], pts[2], pts[3]));
    assert_eq!(spline_polyline(&pts), spline_polyline_n(&pts, 16));
    assert_eq!(spline_polyline_n(&pts, 1), pts.to_vec());
}

#[test]
fn a_tangent_arc_leaves_its_start_along_the_direction_given() {
    let m = tangent_arc_mid(p(0.0, 0.0), p(1.0, 0.0), p(10.0, 10.0)).unwrap();
    assert!(near(m, p(10.0 * std::f64::consts::FRAC_1_SQRT_2, 10.0 - 10.0 * std::f64::consts::FRAC_1_SQRT_2)));
    assert!(tangent_arc_mid(p(0.0, 0.0), p(1.0, 0.0), p(10.0, 0.0)).is_none());
}

#[test]
fn a_line_and_an_arc_are_left_into_the_curve() {
    let l = Entity::Line { id: "l".into(), x1: 0.0, y1: 0.0, x2: 10.0, y2: 0.0 };
    assert_eq!(leave_direction(&l, 1), Some(p(-1.0, 0.0)));
    let a = Entity::Arc {
        id: "a".into(),
        x1: 10.0,
        y1: 0.0,
        x2: 0.0,
        y2: 10.0,
        mx: 7.0710678118654755,
        my: 7.0710678118654755,
    };
    assert!(near(leave_direction(&a, 0).unwrap(), p(0.0, 1.0)));
    assert!(near(leave_direction(&a, 1).unwrap(), p(1.0, 0.0)));
}

#[test]
fn the_rectangle_variants_write_one_rectangle() {
    let e = drawn(Tool::CenterRectangle, &[(10.0, 10.0), (13.0, 12.0)]);
    assert_eq!(
        shapes(&e),
        json!([json!({"id": "rect1", "type": "rectangle", "x": 10.0, "y": 10.0, "width": 6.0, "height": 4.0})])
    );
    let e = drawn(Tool::Rectangle3, &[(0.0, 0.0), (10.0, 0.0), (3.0, 4.0)]);
    assert_eq!(
        shapes(&e),
        json!([json!({"id": "rect1", "type": "rectangle", "x": 5.0, "y": 2.0, "width": 10.0, "height": 4.0})])
    );
    let e = drawn(Tool::Rectangle3, &[(0.0, 0.0), (0.0, 10.0), (-4.0, 3.0)]);
    assert_eq!(e.entities[0]["angle"].as_f64(), Some(90.0));
    assert!(e.constraints.iter().all(|c| c["type"] == "fix"), "{:?}", e.constraints);
}

#[test]
fn the_circle_variants_write_one_circle() {
    let e = drawn(Tool::Circle2, &[(0.0, 0.0), (10.0, 0.0)]);
    assert_eq!(shapes(&e), json!([json!({"id": "circle1", "type": "circle", "x": 5.0, "y": 0.0, "radius": 5.0})]));
    let e = drawn(Tool::Circle3, &[(-5.0, 0.0), (5.0, 0.0), (0.0, 5.0)]);
    assert_eq!(shapes(&e), json!([json!({"id": "circle1", "type": "circle", "x": 0.0, "y": 0.0, "radius": 5.0})]));
}

#[test]
fn three_points_in_line_make_no_circle() {
    let mut e = editor(json!([]));
    e.arm(Tool::Circle3);
    for x in [0.0, 5.0, 10.0] {
        assert_eq!(e.click(p(x, 0.0), PPM), None);
    }
    assert_eq!((e.entities.len(), e.clicks.len()), (0, 2), "the two good points stay for another third");
}

#[test]
fn a_point_is_one_click() {
    let e = drawn(Tool::Point, &[(3.0, 4.0)]);
    assert_eq!(shapes(&e), json!([json!({"id": "point1", "type": "point", "x": 3.0, "y": 4.0})]));
}

#[test]
fn a_slot_is_two_centres_and_a_width() {
    let e = drawn(Tool::Slot, &[(0.0, 0.0), (20.0, 0.0), (5.0, 3.0)]);
    assert_eq!(
        shapes(&e),
        json!([json!({"id": "slot1", "type": "slot", "x1": 0.0, "y1": 0.0, "x2": 20.0, "y2": 0.0, "width": 6.0})])
    );
    assert_eq!(e.polygons()[0].0, "slot1");
}

#[test]
fn the_slot_previews_its_axis_then_itself() {
    let mut e = editor(json!([]));
    e.arm(Tool::Slot);
    e.click(p(0.0, 0.0), PPM);
    e.hover(p(10.0, 0.0), PPM);
    assert_eq!(e.preview().unwrap()["type"], "line");
    e.click(p(10.0, 0.0), PPM);
    e.hover(p(5.0, 2.0), PPM);
    assert_eq!(e.preview().unwrap()["width"], json!(4.0));
}

#[test]
fn a_spline_takes_fit_points_until_the_last_is_clicked_again() {
    let e = drawn(Tool::Spline, &[(0.0, 0.0), (10.0, 5.0), (20.0, 0.0), (20.0, 0.0)]);
    assert_eq!(
        shapes(&e),
        json!([
            json!({"id": "spline1", "type": "spline", "points": [{"x": 0.0, "y": 0.0}, {"x": 10.0, "y": 5.0}, {"x": 20.0, "y": 0.0}]})
        ])
    );
}

#[test]
fn enter_ends_a_spline_and_one_point_is_not_one() {
    let mut e = editor(json!([]));
    e.arm(Tool::Spline);
    e.click(p(0.0, 0.0), PPM);
    assert_eq!(e.finish_curve(false), None);
    assert!(e.entities.is_empty());
    e.click(p(0.0, 0.0), PPM);
    e.click(p(9.0, 3.0), PPM);
    assert!(e.finish_curve(false).is_some());
    assert_eq!(e.entities[0]["points"].as_array().unwrap().len(), 2);
}

#[test]
fn a_control_point_spline_closes_on_its_first_pole_and_is_left_selected() {
    let e = drawn(Tool::Bspline, &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.2, 0.1)]);
    assert_eq!(e.entities[0]["type"], "bspline");
    assert_eq!(e.entities[0]["closed"], json!(true));
    assert_eq!(e.entities[0]["poles"].as_array().unwrap().len(), 3);
    assert_eq!(e.selected, ["bspline1"]);
    let e = drawn(Tool::Bspline, &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (10.0, 10.0)]);
    assert_eq!(e.entities[0].get("closed"), None);
}

#[test]
fn the_control_point_preview_shuts_when_the_cursor_is_on_the_first_pole() {
    let mut e = editor(json!([]));
    e.arm(Tool::Bspline);
    for q in [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)] {
        e.click(q, PPM);
    }
    e.hover(p(0.1, 0.0), PPM);
    let pv = e.preview().unwrap();
    assert_eq!((pv["closed"].clone(), pv["poles"].as_array().unwrap().len()), (json!(true), 3));
}

#[test]
fn only_the_arc_key_again_toggles_the_tangent_arc_a_rail_click_just_arms() {
    let mut e = editor(line_to_ten());
    e.arm_command(Tool::Arc, false);
    e.arm_command(Tool::Arc, false);
    assert_eq!((e.tool, e.tangent_arc), (Tool::Arc, false));
    e.arm_command(Tool::Arc, true);
    assert!(e.tangent_arc);
    e.arm_command(Tool::Arc, true);
    assert!(!e.tangent_arc);
    e.arm_command(Tool::Line, true);
    assert_eq!(e.tool, Tool::Line);
}

#[test]
fn a_key_command_reads_as_keyed_only_while_it_runs() {
    assert!(!crate::commands::keyed());
    assert!(crate::commands::as_keyed(crate::commands::keyed));
    assert!(!crate::commands::keyed());
}

fn line_to_ten() -> Value {
    json!([{"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0}])
}

#[test]
fn a_tangent_arc_from_a_line_end_carries_on_tangent_and_coincident() {
    let mut e = editor(line_to_ten());
    e.arm(Tool::Arc);
    e.toggle_tangent_arc();
    assert_eq!(e.prompt(), crate::i18n::t("sketch.mode.tangentArc"));
    assert_eq!(e.click(p(10.0, 0.0), PPM), None);
    e.hover(p(20.0, 10.0), PPM);
    assert_eq!(e.preview().unwrap()["type"], "arc");
    assert!(e.click(p(20.0, 10.0), PPM).is_some());
    let arc = &e.entities[1];
    assert_eq!((arc["x2"].as_f64(), arc["y2"].as_f64()), (Some(20.0), Some(10.0)));
    let m = p(arc["mx"].as_f64().unwrap(), arc["my"].as_f64().unwrap());
    assert!((m.distance(p(10.0, 10.0)) - 10.0).abs() < 1e-3);
    assert!(e.constraints.iter().any(|c| c["type"] == "tangent2" && c["a"] == "arc1" && c["b"] == "l1"));
    assert!(e.constraints.iter().any(|c| c["type"] == "coincident" && c["e1"] == "arc1" && c["e2"] == "l1"));
}

#[test]
fn a_tangent_arc_straight_ahead_is_refused_and_one_off_a_line_is_a_plain_arc() {
    let mut e = editor(line_to_ten());
    e.arm(Tool::Arc);
    e.toggle_tangent_arc();
    e.click(p(10.0, 0.0), PPM);
    assert_eq!(e.click(p(20.0, 0.0), PPM), None);
    assert!(e.notice.is_some() && e.entities.len() == 1 && e.clicks.len() == 1);
    let mut e = editor(line_to_ten());
    e.arm(Tool::Arc);
    e.toggle_tangent_arc();
    e.click(p(30.0, 30.0), PPM);
    assert_eq!(e.click(p(40.0, 30.0), PPM), None);
    assert_eq!(e.clicks.len(), 2);
}

#[test]
fn another_tool_turns_the_tangent_arc_off() {
    let mut e = editor(json!([]));
    e.arm(Tool::Arc);
    e.toggle_tangent_arc();
    e.arm(Tool::Line);
    e.arm(Tool::Arc);
    assert!(!e.tangent_arc);
}

#[test]
fn every_new_tool_has_its_rail_action_and_fundacad_1_prompt() {
    for (tool, action) in [
        (Tool::Spline, "spline"),
        (Tool::Bspline, "bspline"),
        (Tool::Point, "point"),
        (Tool::Slot, "slot"),
        (Tool::CenterRectangle, "centerRectangle"),
        (Tool::Rectangle3, "rectangle3"),
        (Tool::Circle2, "circle2"),
        (Tool::Circle3, "circle3"),
    ] {
        assert_eq!(tool.action(), Some(action));
        assert_ne!(tool.prompt(), format!("sketch.hint.{action}"));
    }
}

#[test]
fn a_closed_control_point_spline_is_an_area_to_extrude() {
    let e = drawn(Tool::Bspline, &[(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0), (0.0, 0.0)]);
    let regions = e.regions();
    assert_eq!(regions.len(), 1);
    assert!(crate::sketch::regions::contains(&regions[0], p(10.0, 10.0)));
    assert_eq!(e.fill_points().len(), 1);
}

#[test]
fn a_spline_closed_by_a_line_is_an_area_and_an_open_one_is_not() {
    let mut e = drawn(Tool::Spline, &[(0.0, 0.0), (10.0, 8.0), (20.0, 0.0), (20.0, 0.0)]);
    assert!(e.regions().is_empty());
    e.entities.push(json!({"id": "l1", "type": "line", "x1": 20, "y1": 0, "x2": 0, "y2": 0}));
    e.resolve(false);
    assert_eq!(e.regions().len(), 1);
    let mut e = drawn(Tool::Bspline, &[(0.0, 0.0), (10.0, 8.0), (20.0, 0.0), (20.0, 0.0)]);
    e.entities.push(json!({"id": "l1", "type": "line", "x1": 20, "y1": 0, "x2": 0, "y2": 0}));
    e.resolve(false);
    assert_eq!(e.regions().len(), 1);
}

#[test]
fn the_control_point_preview_carries_its_control_polygon() {
    let mut e = editor(json!([]));
    e.arm(Tool::Bspline);
    for q in [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)] {
        e.click(q, PPM);
    }
    e.hover(p(0.0, 10.0), PPM);
    let ring = control_polygon(&e.preview().unwrap()).unwrap();
    assert_eq!(ring, vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)]);
    e.hover(p(0.1, 0.0), PPM);
    let ring = control_polygon(&e.preview().unwrap()).unwrap();
    assert_eq!(ring, vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 0.0)]);
}

#[test]
fn a_tangent_arc_to_a_point_almost_straight_ahead_or_behind_is_none() {
    let (a, dir) = (p(3.5, -8.0), p(0.8, 0.6));
    for along in [24.0, -24.0] {
        let end = |off: f64| a + dir * along + dir.perp() * off;
        assert_eq!(tangent_arc_mid(a, dir, end(1e-6)), None, "{along}");
        assert_eq!(tangent_arc_mid(a, dir, end(-7e-3)), None, "{along}");
        assert!(tangent_arc_mid(a, dir, end(0.05)).is_some(), "{along}");
    }
}

#[test]
fn a_center_or_a_slot_end_drawn_on_the_origin_snap_is_held_there_until_its_fix_goes() {
    let (o, far) = (p(0.3, -0.2), p(18.3, 13.9));
    for (tool, clicks, held, at) in [
        (Tool::CenterRectangle, vec![o, far], 4, far),
        (Tool::Polygon, vec![o, far], 0, far),
        (Tool::Slot, vec![o, p(20.0, 0.0), p(10.0, 5.0)], 0, p(10.0, 5.0)),
        (Tool::Slot, vec![p(20.0, 0.0), o, p(10.0, 5.0)], 1, p(10.0, 5.0)),
    ] {
        let mut e = drawn(tool, &[]);
        for q in clicks {
            e.click(q, PPM);
        }
        let id = e.entities[0]["id"].as_str().unwrap().to_string();
        assert_eq!(e.constraints, [json!({"type": "fix", "e": id, "p": held})], "{tool:?}");
        assert!(e.solved.ok && e.solved.conflicts.is_empty() && e.solved.over.is_empty());
        assert_eq!(e.fix_points(&id).iter().find(|(k, _)| *k == held).unwrap().1, DVec2::ZERO);
        let was = e.entities.clone();
        let pull = |e: &mut Editor| {
            e.arm(Tool::Select);
            e.body_start(at, 1.0);
            e.drag_snapped(at + p(9.0, 4.0), PPM, false);
            e.drag_end()
        };
        assert_eq!((pull(&mut e), &e.entities), (None, &was), "{tool:?}");
        assert_eq!(e.notice.take(), Some(crate::i18n::t("sketch.mode.pointFixed")));
        e.constraints.clear();
        e.resolve(false);
        assert!(pull(&mut e).is_some() && e.entities != was, "{tool:?}");
    }
}

#[test]
fn a_slot_keeps_its_fixed_end_when_its_length_is_typed() {
    for (clicks, ends) in
        [([p(0.3, -0.2), p(20.0, 0.0)], [0.0, 0.0, 34.0, 0.0]), ([p(20.0, 0.0), p(0.3, -0.2)], [34.0, 0.0, 0.0, 0.0])]
    {
        let mut e = drawn(Tool::Slot, &[]);
        for q in clicks.into_iter().chain([p(10.0, 5.0)]) {
            e.click(q, PPM);
        }
        let id = e.entities[0]["id"].as_str().unwrap().to_string();
        e.set_dim(&format!("entities.{id}.length"), 34.0).unwrap();
        let at = ["x1", "y1", "x2", "y2"].map(|k| e.entities[0][k].as_f64().unwrap());
        assert!(at.iter().zip(ends).all(|(a, b)| (a - b).abs() < 1e-9), "{at:?}");
    }
}

#[test]
fn a_point_drawn_on_the_origin_snap_is_held_there() {
    // The world origin lies at (-3, 4) of this sketch.
    let plane = json!({"origin": [3.0, 0.0, -4.0], "normal": [0.0, -1.0, 0.0], "xdir": [1.0, 0.0, 0.0]});
    let start = || {
        let mut d = json!({"features": []}).as_object().cloned().unwrap();
        add_sketch(&mut d, plane.clone()).unwrap();
        let mut e = Editor::open(&d, "sketch1").unwrap();
        e.snap_grid = false;
        e
    };
    let fixes = |e: &Editor| -> Vec<Value> { e.constraints.iter().filter(|c| c["type"] == "fix").cloned().collect() };
    let far = p(18.3, 13.9);
    for (tool, clicks, held) in [
        (Tool::Line, vec![p(-2.6, 4.3), far], 0),
        (Tool::Line, vec![far, p(-2.6, 4.3)], 1),
        (Tool::Rectangle, vec![p(-2.6, 4.3), far], 0),
        (Tool::Circle, vec![p(-2.6, 4.3), far], 0),
        (Tool::Point, vec![p(-2.6, 4.3)], 0),
    ] {
        let mut e = start();
        e.arm(tool);
        for q in clicks {
            e.click(q, PPM);
        }
        assert_eq!(fixes(&e), [json!({"type": "fix", "e": e.entities[0]["id"], "p": held})], "{tool:?}");
        assert!(e.solved.conflicts.is_empty() && e.solved.over.is_empty());
        e.arm(Tool::Select);
        assert!(e.drag_start(p(-3.0, 4.0), 1.0));
        e.drag_to(p(-9.0, 1.5));
        let at = e.solved.entities[0].ref_point(held).unwrap();
        assert!(p(at.x, at.y).distance(p(-3.0, 4.0)) < 1e-6, "{tool:?} left the origin for {at:?}");
    }

    let mut e = start();
    e.arm(Tool::Line);
    for q in [p(-2.6, 4.3), far, p(30.2, -6.1)] {
        e.click(q, PPM);
    }
    assert_eq!(fixes(&e).len(), 1);
    // A shape given up at the origin leaves nothing for the next one.
    e.arm(Tool::Line);
    e.click(p(-2.6, 4.3), PPM);
    e.escape();
    e.click(p(40.0, 41.0), PPM);
    e.click(p(61.0, 52.0), PPM);
    assert_eq!(fixes(&e).len(), 1);
}
