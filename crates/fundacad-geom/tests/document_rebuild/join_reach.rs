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
