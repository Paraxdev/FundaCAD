use serde_json::{json, Value};

use super::*;
use crate::selection::Pick;
use crate::tools::{started, tool};

fn doc(sketches: usize) -> Doc {
    let line = |id: &str, y: f64, x: f64| json!({"type": "line", "id": id, "x1": -4, "y1": y, "x2": x, "y2": y});
    let list: Vec<Value> = (0..sketches)
        .map(|i| {
            json!({"id": format!("s{i}"), "type": "sketch",
                "plane": {"origin": [7, -3, 11], "normal": [0, -1, 0], "xdir": [1, 0, 0]},
                "entities": [line("short", 2.0, 1.0), line("long", 6.0, 20.0)]})
        })
        .collect();
    json!({ "features": list }).as_object().unwrap().clone()
}

fn from(d: &Doc, picks: Vec<Pick>) -> Value {
    let mut f = started(tool("pipe").unwrap(), d, &Selection { picks }).unwrap().1.feature;
    f.as_object_mut().unwrap().remove("id");
    f
}

#[test]
fn it_runs_along_what_is_picked_else_the_only_line_in_view() {
    let bare = json!({"type": "pipe", "diameter": 10, "operation": "new"});
    assert_eq!(from(&doc(2), vec![]), bare, "two paths in view, one is picked");
    assert!(along::unset(&bare));
    assert_eq!(from(&doc(1), vec![])["path"], json!("s0"));
    assert_eq!(from(&doc(2), vec![Pick::Sketch { feature: "s1".into() }])["path"], json!("s1"));
    let edge = Pick::Edge { body: "body2".into(), edge: 4, mid: [3.0, 2.5, -4.0], dir: None };
    let f = from(&doc(1), vec![edge]);
    assert_eq!((f.get("path"), f["edges"].as_array().map(Vec::len)), (None, Some(1)));
}

#[test]
fn the_arrow_stands_square_on_the_middle_of_the_longest_curve_or_edge() {
    let (at, way) = sketch_frame(&doc(1), "s0").unwrap();
    assert!(at.distance(Vec3::new(15.0, -3.0, 17.0)) < 1e-4, "{at}");
    assert!((way.length() - 1.0).abs() < 1e-5 && way.x.abs() < 1e-5 && way.y.abs() < 1e-5, "{way}");
    let (at, way) = edge_frame(&[Vec3::ZERO, Vec3::X * 3.0, Vec3::new(3.0, 9.0, 0.0)]).unwrap();
    assert!(at.distance(Vec3::new(3.0, 3.0, 0.0)) < 1e-5 && way.dot(Vec3::Y).abs() < 1e-6, "{at} {way}");
    assert_eq!(edge_frame(&[Vec3::ZERO, Vec3::Z]).unwrap().1, Vec3::X, "an upright edge has no level side");
    assert_eq!(edge_frame(&[]), None);
}
