use glam::DVec2;
use serde_json::{json, Value};

use fundacad_sketch::bspline::Bspline;
use fundacad_sketch::geom::v;

use super::{bspline, pick_path};
use crate::sketch::{add_sketch, Editor};

fn editor(shapes: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.resolve(false);
    e
}

fn quadratic(knots: Option<Vec<f64>>) -> Bspline {
    let poles = [(-9.5, 4.0), (2.0, 18.5), (14.5, 7.0), (23.0, 26.0), (37.5, 11.5)];
    Bspline { poles: poles.iter().map(|&(x, y)| v(x, y)).collect(), degree: Some(2.0), closed: false, knots }
}

#[test]
fn a_degree_2_curve_draws_its_own_polyline_not_a_cubic() {
    let b = quadratic(None);
    let path = bspline(&b);
    let want: Vec<DVec2> = b.polyline(16).iter().map(|p| DVec2::new(p.x, p.y)).collect();
    assert_eq!(path, want);
    assert_ne!(path, bspline(&Bspline { degree: None, ..b.clone() }));
    assert!(
        path[0].distance(DVec2::new(-9.5, 4.0)) < 1e-9 && path[path.len() - 1].distance(DVec2::new(37.5, 11.5)) < 1e-9
    );
}

#[test]
fn the_pick_path_of_a_loaded_curve_follows_its_degree_and_knots() {
    let e = editor(json!([
        {"id": "b1", "type": "bspline", "degree": 2, "knots": [0, 0.3, 2.5, 3],
         "poles": [{"x": -9.5, "y": 4}, {"x": 2, "y": 18.5}, {"x": 14.5, "y": 7}, {"x": 23, "y": 26}, {"x": 37.5, "y": 11.5}]}
    ]));
    let want = bspline(&quadratic(Some(vec![0.0, 0.3, 2.5, 3.0])));
    assert_eq!(pick_path(&e.solved.entities[0]), Some(want.clone()));
    assert_ne!(
        Some(want),
        pick_path(&fundacad_sketch::Entity::Bspline {
            id: "b1".into(),
            poles: quadratic(None).poles,
            degree: Some(2.0),
            closed: false,
            knots: None,
        })
    );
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
    assert_eq!(e.nearest(DVec2::new(10.0, 5.0), 0.5).as_deref(), Some("s1"));
    assert_eq!(e.nearest(DVec2::new(10.0, 25.0), 0.5).as_deref(), Some("b1"));
    assert_eq!(e.nearest(DVec2::new(55.0, 0.0), 0.5).as_deref(), Some("pc"));
    assert_eq!(e.nearest(DVec2::new(40.0, 40.0), 0.5), None);
    e.click(DVec2::new(10.0, 25.0), 10.0);
    assert_eq!(e.selected, ["b1"]);
    e.click_with(DVec2::new(10.0, 5.0), 10.0, true);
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

#[test]
fn a_spline_is_picked_and_boxed_on_its_drawn_bulge_not_on_the_chord() {
    let e = editor(json!([
        {"id": "s1", "type": "spline", "points": [{"x": 4, "y": 3}, {"x": 18, "y": 41}, {"x": 57, "y": 36}, {"x": 71, "y": -6}]}
    ]));
    let chord = DVec2::new(37.5, 38.5);
    let drawn = crate::sketch::loose::polyline(&e.solved.entities[0]).unwrap();
    let bulge = *drawn.iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    assert!(bulge.y > 42.5, "{bulge}");
    assert_eq!(e.nearest(bulge, 0.5).as_deref(), Some("s1"));
    assert_eq!(e.nearest(chord, 0.5), None);
    assert_eq!(e.outlines(), [("s1".to_string(), drawn)]);
}
