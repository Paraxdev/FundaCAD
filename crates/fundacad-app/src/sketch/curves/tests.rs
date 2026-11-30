use glam::DVec2;
use serde_json::{json, Value};

use super::bspline;
use crate::sketch::{add_sketch, Editor};

fn editor(shapes: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.resolve(false);
    e
}

#[test]
fn an_open_bspline_starts_and_ends_on_its_end_poles() {
    let poles = [DVec2::ZERO, DVec2::new(10.0, 10.0), DVec2::new(20.0, -10.0), DVec2::new(30.0, 0.0)];
    let pts = bspline(&poles, false);
    assert!(pts[0].distance(poles[0]) < 1e-9 && pts.last().unwrap().distance(poles[3]) < 1e-9);
    let closed = bspline(&poles, true);
    assert!(closed[0].distance(*closed.last().unwrap()) < 1e-9);
}

#[test]
fn splines_control_point_curves_and_projected_circles_can_be_picked_but_a_point_cannot() {
    let mut e = editor(json!([
        {"id": "s1", "type": "spline", "points": [{"x": 0, "y": 0}, {"x": 10, "y": 5}, {"x": 20, "y": 0}]},
        {"id": "b1", "type": "bspline", "poles": [{"x": 0, "y": 20}, {"x": 10, "y": 30}, {"x": 20, "y": 20}]},
        {"id": "pc", "type": "projected", "source": {"kind": "edge", "body": "b1", "sel": {"kind": "edge", "by": "nearest", "point": [0, 0, 0]}},
         "curve": {"kind": "circle", "x": 50, "y": 0, "r": 5}},
        {"id": "pt", "type": "point", "x": 40, "y": 40}
    ]));
    assert_eq!(e.nearest(DVec2::new(5.0, 2.5), 0.5).as_deref(), Some("s1"));
    assert_eq!(e.nearest(DVec2::new(10.0, 25.0), 0.5).as_deref(), Some("b1"));
    assert_eq!(e.nearest(DVec2::new(55.0, 0.0), 0.5).as_deref(), Some("pc"));
    assert_eq!(e.nearest(DVec2::new(40.0, 40.0), 0.5), None);
    e.click(DVec2::new(10.0, 25.0), 10.0);
    assert_eq!(e.selected, ["b1"]);
    e.click_with(DVec2::new(5.0, 2.5), 10.0, true);
    assert_eq!(e.selected, ["b1", "s1"]);
}

#[test]
fn outlines_close_closed_shapes_and_keep_a_point_as_one_vertex() {
    let e = editor(json!([
        {"id": "r1", "type": "rectangle", "x": 0, "y": 0, "width": 4, "height": 2},
        {"id": "pt", "type": "point", "x": 40, "y": 40},
        {"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 5, "y2": 0}
    ]));
    let o = e.outlines();
    let get = |id: &str| o.iter().find(|(i, _)| i == id).map(|(_, p)| p.clone()).unwrap();
    let r = get("r1");
    assert_eq!((r.len(), r[0]), (5, r[4]));
    assert_eq!(get("pt"), [DVec2::new(40.0, 40.0)]);
    assert_eq!(get("l1").len(), 2);
}
