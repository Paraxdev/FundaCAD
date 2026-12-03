use fundacad_sketch::bspline::Bspline;
use fundacad_sketch::geom::v;
use glam::DVec2;
use serde_json::{json, Value};

use super::{control_points, remap_pole_refs};
use crate::sketch::draw::spline_polyline_n;
use crate::sketch::menu::Entry;
use crate::sketch::{add_sketch, Editor};

fn editor(shapes: Value, constraints: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.constraints = constraints.as_array().unwrap().clone();
    e.resolve(false);
    e
}

fn pts(v: &Value) -> Vec<DVec2> {
    v.as_array().unwrap().iter().map(|p| DVec2::new(p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap())).collect()
}

const WAVY: &str = r#"[{"x": -12.5, "y": 4.0}, {"x": 3.0, "y": 17.5}, {"x": 21.5, "y": 9.25}, {"x": 36.0, "y": 28.0}, {"x": 55.5, "y": 19.0}]"#;

#[test]
fn remap_renumbers_later_poles_drops_the_removed_one_and_leaves_other_shapes_alone() {
    let mut cs = vec![
        json!({"type": "coincident", "e1": "b1", "p1": 0, "e2": "l1", "p2": 1}),
        json!({"type": "p2pDistance", "id": "d1", "e1": "b1", "p1": 4, "e2": "b1", "p2": 1, "value": 12.5}),
        json!({"type": "fix", "e": "b1", "p": 3}),
        json!({"type": "p2lDistance", "id": "d2", "e": "b1", "p": 5.0, "line": "l1", "value": 4}),
        json!({"type": "midpoint", "e": "pt", "p": 0, "line": "l1"}),
        json!({"type": "fix", "e": "b2", "p": 3}),
        json!({"type": "radius", "id": "d3", "e": "b1", "value": 3}),
    ];
    let mut other = cs.clone();
    remap_pole_refs(&mut other, "b9", 6, 5, |_| None);
    assert_eq!(other, cs, "no constraint names b9");
    remap_pole_refs(&mut cs, "b1", 6, 5, |i| match i {
        2 => None,
        i if i > 2 => Some(i - 1),
        i => Some(i),
    });
    assert_eq!(
        cs,
        vec![
            json!({"type": "coincident", "e1": "b1", "p1": 0, "e2": "l1", "p2": 1}),
            json!({"type": "p2pDistance", "id": "d1", "e1": "b1", "p1": 3, "e2": "b1", "p2": 1, "value": 12.5}),
            json!({"type": "p2lDistance", "id": "d2", "e": "b1", "p": 4, "line": "l1", "value": 4}),
            json!({"type": "midpoint", "e": "pt", "p": 0, "line": "l1"}),
            json!({"type": "fix", "e": "b2", "p": 3}),
            json!({"type": "radius", "id": "d3", "e": "b1", "value": 3}),
        ]
    );
}

#[test]
fn control_points_need_two_points_and_keep_a_two_point_spline_as_its_points() {
    let two = [DVec2::new(3.5, -8.0), DVec2::new(17.0, 6.25)];
    assert_eq!(control_points(&two[..1]), None);
    assert_eq!(control_points(&[]), None);
    assert_eq!(control_points(&two), Some((two.to_vec(), false)));
}

#[test]
fn three_points_with_the_first_on_the_last_stay_open() {
    let p = [DVec2::new(3.5, -8.0), DVec2::new(17.0, 6.25), DVec2::new(3.5, -8.0)];
    assert!(!control_points(&p).unwrap().1);
}

#[test]
fn an_open_spline_becomes_poles_that_keep_its_ends_and_its_constraints() {
    let shapes = json!([
        {"id": "s1", "type": "spline", "points": serde_json::from_str::<Value>(WAVY).unwrap(), "construction": true},
        {"id": "l1", "type": "line", "x1": 55.5, "y1": 19.0, "x2": 70.0, "y2": 31.5}
    ]);
    let cs = json!([
        {"type": "coincident", "e1": "s1", "p1": 1, "e2": "l1", "p2": 0},
        {"type": "fix", "e": "s1", "p": 0}
    ]);
    let mut e = editor(shapes, cs.clone());
    e.selected = vec!["s1".into(), "l1".into()];
    let line = e.entities[1].clone();
    assert_eq!(e.edit_as_control_points().as_deref(), Some("Edit as Control Points"));
    let b = &e.entities[0];
    let poles = pts(&b["poles"]);
    let keys: Vec<&String> = b.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["id", "type", "poles", "construction"]);
    assert_eq!(
        (b["id"].clone(), b["type"].clone(), b["construction"].clone()),
        (json!("s1"), json!("bspline"), json!(true))
    );
    assert_eq!(poles.len(), 16);
    assert_eq!((poles[0], poles[15]), (DVec2::new(-12.5, 4.0), DVec2::new(55.5, 19.0)));
    let curve =
        Bspline { poles: poles.iter().map(|p| v(p.x, p.y)).collect(), degree: None, closed: false, knots: None };
    let worst = spline_polyline_n(&pts(&serde_json::from_str(WAVY).unwrap()), 24)
        .iter()
        .map(|q| {
            let on = curve.point(curve.nearest_param(v(q.x, q.y)));
            DVec2::new(on.x, on.y).distance(*q)
        })
        .fold(0.0, f64::max);
    assert!(worst <= 0.002 * DVec2::new(68.0, 24.0).length(), "worst {worst}");
    assert_eq!(e.entities[1], line, "the line is not a spline and stays");
    assert_eq!(Value::Array(e.constraints.clone()), cs);
    assert!(e.solved.ok);
}

#[test]
fn a_closed_spline_becomes_a_closed_curve_without_its_point_constraints() {
    let ring = json!([{"x": 8.0, "y": 2.5}, {"x": 31.0, "y": 6.0}, {"x": 27.5, "y": 24.0}, {"x": 5.5, "y": 19.5}, {"x": 8.0, "y": 2.5}]);
    let shapes = json!([
        {"id": "s1", "type": "spline", "points": ring},
        {"id": "l1", "type": "line", "x1": 40.0, "y1": 3.0, "x2": 52.5, "y2": 11.0}
    ]);
    let cs = json!([
        {"type": "fix", "e": "s1", "p": 0},
        {"type": "coincident", "e1": "l1", "p1": 0, "e2": "s1", "p2": 1},
        {"type": "horizontal", "line": "l1"}
    ]);
    let mut e = editor(shapes, cs);
    e.selected = vec!["s1".into()];
    assert!(e.edit_as_control_points().is_some());
    let b = &e.entities[0];
    assert_eq!(b["closed"], json!(true));
    assert_eq!(b.get("construction"), None);
    assert!(pts(&b["poles"]).len() >= 5);
    assert_eq!(e.constraints, vec![json!({"type": "horizontal", "line": "l1"})]);
}

#[test]
fn nothing_converts_without_a_selected_spline() {
    let shapes = json!([
        {"id": "s1", "type": "spline", "points": serde_json::from_str::<Value>(WAVY).unwrap()},
        {"id": "l1", "type": "line", "x1": 40.0, "y1": 3.0, "x2": 52.5, "y2": 11.0}
    ]);
    let mut e = editor(shapes.clone(), json!([]));
    e.selected = vec!["l1".into()];
    assert_eq!(e.edit_as_control_points(), None);
    assert_eq!(Value::Array(e.entities.clone()), shapes);
}

#[test]
fn the_menu_offers_edit_as_control_points_only_with_a_spline_selected() {
    let shapes = json!([
        {"id": "s1", "type": "spline", "points": serde_json::from_str::<Value>(WAVY).unwrap()},
        {"id": "s2", "type": "spline", "points": [{"x": 3.5, "y": -8.0}, {"x": 17.0, "y": 6.25}]},
        {"id": "l1", "type": "line", "x1": 40.0, "y1": 3.0, "x2": 52.5, "y2": 11.0}
    ]);
    let mut e = editor(shapes, json!([]));
    e.selected = vec!["l1".into()];
    assert!(!e.menu(None, 1.0).contains(&Entry::EditAsControlPoints));
    e.selected = vec!["l1".into(), "s2".into()];
    let rows = e.menu(None, 1.0);
    assert_eq!(rows[0], Entry::EditAsControlPoints);
    assert_eq!(e.menu_run(&Entry::EditAsControlPoints).as_deref(), Some("Edit as Control Points"));
    assert_eq!(
        e.entities[1],
        json!({"id": "s2", "type": "bspline", "poles": [{"x": 3.5, "y": -8.0}, {"x": 17.0, "y": 6.25}]})
    );
    assert_eq!(e.entities[0]["type"], json!("spline"));
    assert!(!e.menu(None, 1.0).contains(&Entry::EditAsControlPoints), "a control point spline is done");
}
