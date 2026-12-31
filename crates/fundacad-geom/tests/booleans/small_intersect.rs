//! An intersect keeps an overlap that is small beside the target, and still says so when there is none.

use std::f64::consts::PI;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

/// A disc of 542 cm3 and the feature `by` acting on it with a probe of radius 3 standing `out` from the middle.
fn meet(out: f64, by: Value) -> Rebuild {
    let raw = json!({"parameters": {}, "features": [
        {"id": "disc", "type": "cylinder", "radius": 67.4, "height": 38.2, "operation": "new"},
        {"id": "ring", "type": "sketch", "plane": "XY", "entities": [{"type": "circle", "radius": 3, "x": out, "y": 0}]},
        {"id": "probe", "type": "extrude", "sketch": "ring", "distance": 1, "operation": "new"},
        by,
    ]});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

#[test]
fn a_small_probe_in_the_rim_of_a_large_disc_is_kept() {
    let ways = [
        json!({"id": "x", "type": "boolean", "operation": "intersect", "target": "body1", "tools": ["body2"]}),
        json!({"id": "x", "type": "extrude", "sketch": "ring", "distance": 1, "operation": "intersect", "targets": ["body1"]}),
    ];
    for by in ways {
        let r = meet(67.4, by.clone());
        assert!(r.errors.is_empty(), "{by}: {}", r.errors[0].message);
        let kept = kernel::volume_precise(&r.bodies[0].shape).abs();
        let half = PI * 9.0 / 2.0;
        assert!(kept > 12.0 && kept < half, "{by}: {kept}");

        let r = meet(75.0, by.clone());
        let said = &r.errors[0].message;
        assert!(said.contains("overlap"), "{by}: {said}");
        let whole = kernel::volume_precise(&r.bodies[0].shape).abs();
        assert!((whole - PI * 67.4 * 67.4 * 38.2).abs() < 1.0, "a refusal leaves the disc whole");
    }
}
