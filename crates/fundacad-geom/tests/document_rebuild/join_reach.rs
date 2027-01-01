//! A join that names no bodies merges the ones its shape meets. A body that only stands inside the bounding box
//! of the new shape stays a body of its own.

use std::f64::consts::PI;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

const PLATE: f64 = 60.0 * 50.0 * 10.0;
const PIN: f64 = PI * 9.0 * 20.0;
const RING: f64 = PI * (100.0 - 36.0) * 10.0;
const AT: [f64; 2] = [12.0, -9.0];

fn build(features: Value) -> Rebuild {
    let raw = json!({"parameters": {}, "features": features});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

fn volumes(r: &Rebuild) -> Vec<f64> {
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    let mut all: Vec<f64> = r.bodies.iter().map(|b| kernel::volume_precise(&b.shape).abs()).collect();
    all.sort_by(f64::total_cmp);
    all
}

/// A plate with its top at z 5 and a pin over its middle with its foot at `foot`, then a ring on the plate
/// around that pin.
fn ring_around_a_pin(foot: f64) -> Value {
    json!([
        {"id": "plate", "type": "box", "length": 60, "width": 50, "height": 10},
        {"id": "pin", "type": "cylinder", "radius": 3, "height": 20, "operation": "new"},
        {"id": "place", "type": "move", "bodies": ["body2"], "dx": AT[0], "dy": AT[1], "dz": foot + 10.0},
        {"id": "sk", "type": "sketch", "fillRule": "evenodd",
         "plane": {"origin": [0, 0, 5], "normal": [0, 0, 1], "xdir": [1, 0, 0]},
         "entities": [{"type": "circle", "radius": 10, "x": AT[0], "y": AT[1]},
                      {"type": "circle", "radius": 6, "x": AT[0], "y": AT[1]}]},
        {"id": "ring", "type": "extrude", "sketch": "sk", "distance": 10, "operation": "join"},
    ])
}

#[test]
fn a_body_inside_the_box_of_a_joined_ring_stays_its_own() {
    for foot in [6.0, 5.0] {
        let got = volumes(&build(ring_around_a_pin(foot)));
        let want = [PIN, PLATE + RING];
        assert_eq!(got.len(), 2, "foot at {foot}: {got:?}");
        assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-2), "foot at {foot}: {got:?}, not {want:?}");
    }
}

#[test]
fn a_join_that_crosses_two_bodies_still_merges_both() {
    let r = build(json!([
        {"id": "a", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "b", "type": "box", "length": 10, "width": 10, "height": 10, "operation": "new"},
        {"id": "place", "type": "move", "bodies": ["body2"], "dx": 30},
        {"id": "sk", "type": "sketch", "plane": "XY",
         "entities": [{"type": "rectangle", "width": 24, "height": 4, "x": 15, "y": 0, "angle": 0}]},
        {"id": "bar", "type": "extrude", "sketch": "sk", "distance": 3, "operation": "join"},
    ]));
    let got = volumes(&r);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Solid), 1);
    assert!((got[0] - 2000.0 - 20.0 * 4.0 * 3.0).abs() < 1e-3, "{got:?}");
}

/// A ball dips into a cube on either side with no edge or corner of the one inside the other.
#[test]
fn a_ball_that_dips_into_two_bodies_merges_both() {
    for axis in ["dx", "dy"] {
        let r = build(json!([
            {"id": "a", "type": "box", "length": 20, "width": 20, "height": 20},
            {"id": "b", "type": "box", "length": 20, "width": 20, "height": 20, "operation": "new"},
            {"id": "pa", "type": "move", "bodies": ["body1"], axis: -15},
            {"id": "pb", "type": "move", "bodies": ["body2"], axis: 15},
            {"id": "ball", "type": "sphere", "radius": 5.5, "operation": "join"},
        ]));
        let got = volumes(&r);
        let cap = PI * 0.25 * (3.0 * 5.5 - 0.5) / 3.0;
        assert_eq!(got.len(), 1, "{axis}: {got:?}");
        assert!((got[0] - 16000.0 - 4.0 / 3.0 * PI * 5.5f64.powi(3) + 2.0 * cap).abs() < 1e-2, "{axis}: {got:?}");
    }
}

/// The same with rounded bodies of any size, whose faces the kernel holds as splines.
#[test]
fn a_ball_that_dips_into_two_rounded_bodies_merges_both() {
    let mut apart = Vec::new();
    for depth in [0.05, 0.5, 2.0] {
        for (axis, reach) in [("dx", 13.0), ("dy", 9.0), ("dz", 11.0)] {
            let away = reach + 5.5 - depth;
            let egg = |id: &str, body: &str| json!({"id": id, "type": "scale", "bodies": [body], "factor": 1, "sx": 1.3, "sy": 0.9, "sz": 1.1});
            let r = build(json!([
                {"id": "a", "type": "sphere", "radius": 10},
                {"id": "b", "type": "sphere", "radius": 10, "operation": "new"},
                egg("sa", "body1"),
                egg("sb", "body2"),
                {"id": "pa", "type": "move", "bodies": ["body1"], axis: -away},
                {"id": "pb", "type": "move", "bodies": ["body2"], axis: away},
                {"id": "ball", "type": "sphere", "radius": 5.5, "operation": "join"},
            ]));
            if volumes(&r).len() != 1 {
                apart.push((axis, depth));
            }
        }
    }
    assert!(apart.is_empty(), "{apart:?}");
}
