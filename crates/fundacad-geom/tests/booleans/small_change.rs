//! A change that is small beside the bodies it happens on is still a change. Two 10 kg plates may meet in a corner
//! of a cubic centimeter.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

const PLATE: f64 = 1000.0 * 500.0 * 20.0;

/// The plate, z -10..10, and then `tail`.
fn plate_then(tail: Value) -> Rebuild {
    let mut features = vec![json!({"id": "plate", "type": "box", "length": 1000, "width": 500, "height": 20})];
    features.extend(tail.as_array().expect("a feature list").iter().cloned());
    let raw = json!({"parameters": {}, "features": features});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

/// A second block as large as the plate from `z` up, over its corner by 10 x 10 mm.
fn corner(z: f64, operation: &str) -> Value {
    json!([
        {"id": "sk", "type": "sketch", "plane": {"origin": [0, 0, z], "normal": [0, 0, 1], "xdir": [1, 0, 0]},
         "entities": [{"type": "rectangle", "width": 1000, "height": 500, "x": 990, "y": 490, "angle": 0}]},
        {"id": "block", "type": "extrude", "sketch": "sk", "distance": 20, "operation": operation},
    ])
}

fn changed(r: &Rebuild) -> f64 {
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    assert_eq!(r.bodies.len(), 1);
    kernel::volume_precise(&r.bodies[0].shape).abs() - PLATE
}

fn refused(r: &Rebuild, what: &str) {
    let said: Vec<_> = r.errors.iter().map(|e| e.message.as_str()).collect();
    assert!(said.len() == 1 && said[0].contains(what), "{said:?}");
}

#[test]
fn a_large_tool_that_clips_a_corner_cuts_it() {
    let got = changed(&plate_then(corner(1.0, "cut")));
    assert!((got + 900.0).abs() < 1.0, "{got}");
    refused(&plate_then(corner(10.0, "cut")), "Cut removed nothing");
}

#[test]
fn a_large_body_that_clips_a_corner_is_subtracted() {
    let subtract = |z: f64| {
        let mut tail = corner(z, "new");
        tail.as_array_mut().unwrap().push(
            json!({"id": "sub", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body2"]}),
        );
        plate_then(tail)
    };
    let got = changed(&subtract(1.0));
    assert!((got + 900.0).abs() < 1.0, "{got}");
    refused(&subtract(10.0), "removed nothing");
}

/// What the tools take counts together, no single one takes all of it.
#[test]
fn large_bodies_that_clip_a_corner_each_are_subtracted_at_once() {
    let block = |id: &str, x: i32, y: i32| {
        [
            json!({"id": format!("{id}s"), "type": "sketch",
                   "plane": {"origin": [0, 0, 1], "normal": [0, 0, 1], "xdir": [1, 0, 0]},
                   "entities": [{"type": "rectangle", "width": 1000, "height": 500, "x": x, "y": y, "angle": 0}]}),
            json!({"id": id, "type": "extrude", "sketch": format!("{id}s"), "distance": 20, "operation": "new"}),
        ]
    };
    let mut tail = [block("a", 990, 490), block("b", -990, 490), block("c", 990, -490)].concat();
    tail.push(json!({"id": "sub", "type": "boolean", "operation": "subtract", "target": "body1",
                     "tools": ["body2", "body3", "body4"]}));
    let got = changed(&plate_then(json!(tail)));
    assert!((got + 2700.0).abs() < 1.0, "{got}");
}

#[test]
fn a_large_tool_that_adds_a_thin_strip_is_joined() {
    let join = |x: f64| {
        plate_then(json!([
            {"id": "sk", "type": "sketch", "plane": {"origin": [0, 0, -10], "normal": [0, 0, 1], "xdir": [1, 0, 0]},
             "entities": [{"type": "rectangle", "width": 900, "height": 500, "x": x, "y": 0, "angle": 0}]},
            {"id": "strip", "type": "extrude", "sketch": "sk", "distance": 20, "operation": "join"},
        ]))
    };
    let got = changed(&join(50.08));
    assert!((got - 800.0).abs() < 1.0, "{got}");
    refused(&join(40.0), "added no material");
}
