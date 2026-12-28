//! The `bodyOutline` op against a real build: what is seen, what is hidden and where round faces have their middle.

use fundacad_geom::builder::NoWatch;
use fundacad_geom::outline::body_outline_result;
use fundacad_protocol::JobResult;
use serde_json::{json, Value};

fn ask(features: Value, extra: Value) -> Value {
    let mut req = json!({"document": {"version": 1, "parameters": {}, "features": features}});
    for (k, v) in extra.as_object().unwrap() {
        req[k] = v.clone();
    }
    match body_outline_result(req.as_object().unwrap(), &NoWatch) {
        JobResult::Json(m) => Value::Object(m),
        JobResult::Mesh(_) => panic!("a JSON reply"),
    }
}

/// A 60 by 40 by 20 plate with a hole of radius 5 through it, off the middle.
fn holed() -> Value {
    json!([
        {"id": "b", "type": "box", "length": 60, "width": 40, "height": 20},
        {"id": "c", "type": "cylinder", "radius": 5, "height": 60},
        {"id": "m", "type": "move", "dx": -15.0, "dy": 5.0, "bodies": ["body2"]},
        {"id": "h", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body2"]},
    ])
}

fn top() -> Value {
    json!({"from": [0, 0, 1], "up": [0, 1, 0]})
}

fn front() -> Value {
    json!({"from": [0, -1, 0], "up": [0, 0, 1]})
}

fn of_kind<'a>(rows: &'a Value, kind: &str) -> Vec<&'a Value> {
    rows.as_array().unwrap().iter().filter(|r| r[0] == kind).collect()
}

fn length(rows: &Value) -> f64 {
    let n = |v: &Value| v.as_f64().unwrap();
    of_kind(rows, "line").iter().map(|l| (n(&l[3]) - n(&l[1])).hypot(n(&l[4]) - n(&l[2]))).sum()
}

#[test]
fn a_plate_from_above_is_its_outline_a_true_circle_and_a_center() {
    let r = ask(holed(), json!({"views": [top()]}));
    let v = &r["views"][0];
    assert_eq!(v["bounds"], json!([-30.0, -20.0, 30.0, 20.0]), "{r}");
    assert_eq!(v["exact"], json!(true));
    assert!((length(&v["visible"]) - 200.0).abs() < 1e-3, "{v}");
    let circles = of_kind(&v["visible"], "circle").len() + of_kind(&v["visible"], "arc").len();
    assert!(circles >= 1 && of_kind(&v["visible"], "poly").is_empty(), "{v}");
    assert_eq!(v["centers"], json!([[-15.0, 5.0, 5.0]]));
    assert_eq!(v["axes"], json!([]));
    assert_eq!(r["bodies"], json!(["body1"]));
}

#[test]
fn from_the_front_the_hole_is_two_hidden_lines_and_an_axis() {
    let r = ask(holed(), json!({"views": [front(), front()]}));
    assert_eq!(r["views"].as_array().unwrap().len(), 2);
    let v = &r["views"][0];
    assert_eq!(v["bounds"], json!([-30.0, -10.0, 30.0, 10.0]), "{r}");
    let upright: Vec<f64> = of_kind(&v["hidden"], "line")
        .iter()
        .filter(|l| l[1] == l[3] && l[1].as_f64().unwrap().abs() < 29.0)
        .map(|l| l[1].as_f64().unwrap())
        .collect();
    assert!(upright.contains(&-20.0) && upright.contains(&-10.0), "{v}");
    let a: Vec<f64> = v["axes"][0].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    assert_eq!((a[0], a[2], (a[3] - a[1]).abs()), (-15.0, -15.0, 20.0));
    let plain = ask(holed(), json!({"views": [front()], "hidden": false}));
    assert_eq!(plain["views"][0]["hidden"], json!([]));
}

#[test]
fn a_body_in_front_hides_the_one_behind_and_only_picked_bodies_are_drawn() {
    let two = json!([
        {"id": "a", "type": "box", "length": 40, "width": 10, "height": 40},
        {"id": "b", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "m", "type": "move", "dy": 30.0, "bodies": ["body2"]},
    ]);
    let both = ask(two.clone(), json!({"views": [front()]}));
    assert!((length(&both["views"][0]["visible"]) - 160.0).abs() < 1e-3, "{both}");
    assert!(length(&both["views"][0]["hidden"]) >= 40.0 - 1e-3);
    let one = ask(two, json!({"views": [front()], "bodies": ["body2"]}));
    assert_eq!(one["views"][0]["bounds"], json!([-5.0, -5.0, 5.0, 5.0]));
}

#[test]
fn a_part_of_many_faces_is_drawn_from_its_mesh() {
    let grid = json!([
        {"id": "b", "type": "box", "length": 200, "width": 200, "height": 5},
        {"id": "h", "type": "hole", "diameter": 4, "extent": "through",
         "face": {"kind": "face", "by": "nearest", "point": [-95.0, -95.0, 2.5], "body": "body1"},
         "points": [[-95.0, -95.0, 2.5]]},
        {"id": "p", "type": "patternRect", "countX": 26, "countY": 26, "spacingX": 7.5, "spacingY": 7.5, "features": ["h"]},
    ]);
    let r = ask(grid, json!({"views": [top()]}));
    let v = &r["views"][0];
    assert_eq!(r["errors"], json!([]), "{}", r["errors"]);
    assert_eq!(v["exact"], json!(false));
    assert_eq!(v["centers"].as_array().unwrap().len(), 26 * 26);
    let b: Vec<f64> = v["bounds"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    assert!(b.iter().zip([-100.0, -100.0, 100.0, 100.0]).all(|(x, y)| (x - y).abs() < 0.01), "{b:?}");
}

#[test]
fn a_request_it_cannot_draw_says_why() {
    let says = |extra: Value| ask(holed(), extra)["error"].to_string();
    assert!(says(json!({})).contains("views"));
    assert!(says(json!({"views": [{"from": [0, 0, 1], "up": [0, 0, 1]}]})).contains("not parallel"));
    assert!(says(json!({"views": [top()], "bodies": ["body9"]})).contains("no body body9"));
    assert!(says(json!({"views": vec![top(); 25]})).contains("at most 24"));
}
