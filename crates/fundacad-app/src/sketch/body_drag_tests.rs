use glam::DVec2;
use serde_json::{json, Value};

use crate::i18n::{t, tr};
use crate::sketch::{add_sketch, Editor, Tool};

const PPM: f64 = 10.0;

fn editor(shapes: Value, constraints: Value) -> Editor {
    let mut d = json!({"features": [], "parameters": {"reach": 12.5, "up": 7}}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.constraints = constraints.as_array().unwrap().clone();
    e.resolve(false);
    e
}

/// A drag from `from` by `by`, let go there. The undo label.
fn pull(e: &mut Editor, from: DVec2, by: DVec2) -> Option<String> {
    e.body_start(from, 1.0);
    e.drag_snapped(from + by / 2.0, PPM, false);
    e.drag_snapped(from + by, PPM, false);
    e.drag_end()
}

fn near(e: &Editor, i: usize, want: &[(&str, f64)]) {
    for (k, v) in want {
        let is = e.entities[i][*k].as_f64().unwrap();
        assert!((is - v).abs() < 1e-6, "{k} is {is}, not {v}: {}", e.entities[i]);
    }
}

fn joined() -> Value {
    json!([
        {"id": "l1", "type": "line", "x1": 4, "y1": 3, "x2": 24, "y2": 13},
        {"id": "l2", "type": "line", "x1": 24, "y1": 13, "x2": 31, "y2": -8},
        {"id": "a1", "type": "arc", "x1": 4, "y1": 3, "x2": -6, "y2": -4, "mx": -3, "my": 2}
    ])
}

const MID: DVec2 = DVec2::new(14.0, 8.0);
const BY: DVec2 = DVec2::new(3.5, -5.25);

#[test]
fn a_line_dragged_by_its_middle_moves_whole_and_stretches_the_joined_ends() {
    let mut e = editor(joined(), json!([]));
    assert_eq!(pull(&mut e, MID, BY), Some(t("tool.move")));
    near(&e, 0, &[("x1", 7.5), ("y1", -2.25), ("x2", 27.5), ("y2", 7.75)]);
    near(&e, 1, &[("x1", 27.5), ("y1", 7.75), ("x2", 31.0), ("y2", -8.0)]);
    near(&e, 2, &[("x1", 7.5), ("y1", -2.25), ("x2", -6.0), ("y2", -4.0)]);
}

#[test]
fn a_press_that_stays_within_four_pixels_is_a_click() {
    let mut e = editor(joined(), json!([]));
    let was = e.entities.clone();
    assert_eq!(pull(&mut e, MID, DVec2::new(0.3, -0.2)), None);
    assert_eq!((&e.entities, e.drag.is_none()), (&was, true));
    assert!(pull(&mut e, MID, DVec2::new(0.4, -0.2)).is_some());
}

#[test]
fn escape_puts_a_dragged_shape_back() {
    let mut e = editor(joined(), json!([]));
    let was = e.entities.clone();
    e.body_start(MID, 1.0);
    e.drag_snapped(MID + BY, PPM, false);
    assert_ne!(e.entities, was);
    e.escape();
    assert_eq!((e.drag_end(), &e.entities), (None, &was));
}

#[test]
fn every_kind_of_shape_moves_whole_by_its_body() {
    let mut e = editor(
        json!([
            {"id": "c1", "type": "circle", "x": 11, "y": -7, "radius": 5},
            {"id": "r1", "type": "rectangle", "x": 40, "y": 9, "width": 12, "height": 6, "angle": 30},
            {"id": "p1", "type": "polygon", "x": -30, "y": 8, "radius": 7, "sides": 5, "angle": 12},
            {"id": "s1", "type": "slot", "x1": -40, "y1": -20, "x2": -22, "y2": -31, "width": 6},
            {"id": "f1", "type": "spline", "points": [{"x": 4, "y": 63}, {"x": 18, "y": 101}, {"x": 57, "y": 96}]},
            {"id": "b1", "type": "bspline", "poles": [{"x": 80, "y": 20}, {"x": 90, "y": 40}, {"x": 104, "y": 17}]}
        ]),
        json!([]),
    );
    let was = e.entities.clone();
    let on = |e: &Editor, id: &str| {
        let o = e.outlines().into_iter().find(|(i, _)| i == id).unwrap().1;
        o[0].lerp(o[1], 0.5)
    };
    for (i, id) in ["c1", "r1", "p1", "s1", "f1", "b1"].into_iter().enumerate() {
        let at = on(&e, id);
        assert_eq!(pull(&mut e, at, BY), Some(t("tool.move")), "{id}");
        let want = crate::sketch::modify::translate(&was[i], BY);
        for k in ["x", "y", "x1", "y1", "x2", "y2", "radius", "width", "height", "angle", "sides"] {
            let (a, b) = (e.entities[i][k].as_f64(), want[k].as_f64());
            assert!(a.zip(b).is_none_or(|(a, b)| (a - b).abs() < 1e-6) && a.is_some() == b.is_some(), "{id} {k}");
        }
        for k in ["points", "poles"] {
            for (a, b) in
                e.entities[i][k].as_array().into_iter().flatten().zip(want[k].as_array().into_iter().flatten())
            {
                let d = |c: &str| a[c].as_f64().unwrap() - b[c].as_f64().unwrap();
                assert!(d("x").abs() < 1e-6 && d("y").abs() < 1e-6, "{id} {a} {b}");
            }
        }
    }
}

#[test]
fn constraints_hold_while_a_body_is_dragged() {
    let mut e = editor(
        json!([
            {"id": "l1", "type": "line", "x1": 4, "y1": 3, "x2": 24, "y2": 3},
            {"id": "l2", "type": "line", "x1": 24, "y1": 3, "x2": 24, "y2": -18}
        ]),
        json!([{"type": "horizontal", "line": "l1"}, {"type": "vertical", "line": "l2"},
            {"type": "distance", "id": "d1", "line": "l1", "value": 20}]),
    );
    assert!(pull(&mut e, DVec2::new(13.0, 3.0), BY).is_some());
    near(&e, 0, &[("x1", 7.5), ("y1", -2.25), ("x2", 27.5), ("y2", -2.25)]);
    near(&e, 1, &[("x1", 27.5), ("y1", -2.25), ("x2", 27.5)]);
    assert_eq!((e.constraints.len(), e.solved.conflicts.len(), e.solved.ok), (3, 0, true));
}

#[test]
fn a_line_fixed_at_one_end_turns_about_it() {
    let mut e = editor(joined(), json!([{"type": "fix", "e": "l1", "p": 0}]));
    assert!(pull(&mut e, MID, BY).is_some());
    near(&e, 0, &[("x1", 4.0), ("y1", 3.0), ("x2", 27.5), ("y2", 7.75)]);
}

#[test]
fn a_fixed_or_projected_shape_stays_and_says_why_once() {
    let fixed = json!([{"type": "fix", "e": "l1", "p": 0}, {"type": "fix", "e": "l1", "p": 1}]);
    let projected = json!([{"id": "pr", "type": "projected",
        "source": {"kind": "edge", "body": "b1", "sel": {"kind": "edge", "by": "nearest", "point": [0, 0, 0]}},
        "curve": {"kind": "line", "x1": 4, "y1": 3, "x2": 24, "y2": 13}}]);
    for (shapes, cs, why) in
        [(joined(), fixed, "sketch.mode.pointFixed"), (projected, json!([]), "sketch.projectedFixed")]
    {
        let mut e = editor(shapes, cs);
        let was = e.entities.clone();
        e.body_start(MID, 1.0);
        e.drag_snapped(MID + BY, PPM, false);
        assert_eq!(e.notice.take(), Some(t(why)));
        e.drag_snapped(MID + BY * 2.0, PPM, false);
        assert_eq!((e.notice.take(), e.drag_end(), &e.entities), (None, None, &was));
    }
}

#[test]
fn a_coordinate_that_is_a_parameter_holds_its_axis() {
    let circle = |y: Value| json!([{"id": "c1", "type": "circle", "x": "reach", "y": y, "radius": 5}]);
    let mut e = editor(circle(json!(7)), json!([]));
    assert!(pull(&mut e, DVec2::new(12.5, 12.0), BY).is_some());
    assert_eq!(e.entities[0]["x"], "reach");
    near(&e, 0, &[("y", 1.75)]);
    let mut e = editor(circle(json!("up")), json!([]));
    assert_eq!(pull(&mut e, DVec2::new(12.5, 12.0), BY), None);
    assert_eq!(e.notice, Some(tr!("sketch.problem.boundParameter", name = "reach")));
    assert_eq!(e.entities, *circle(json!("up")).as_array().unwrap());
}

#[test]
fn only_select_takes_hold_of_a_body() {
    let mut e = editor(joined(), json!([]));
    e.set_tool(Tool::Line);
    e.body_start(MID, 1.0);
    assert!(e.drag.is_none());
    e.set_tool(Tool::Select);
    e.body_start(DVec2::new(14.0, 40.0), 1.0);
    assert!(e.drag.is_none());
}
