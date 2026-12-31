//! A split says so when its plane passes a body by.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

/// Two 10 mm cubes, body2 with its middle at z 40, split by a plane at `z`.
fn split(z: f64, keep: &str, bodies: Value) -> Rebuild {
    let raw = json!({"parameters": {}, "features": [
        {"id": "low", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "high", "type": "box", "length": 10, "width": 10, "height": 10, "operation": "new"},
        {"id": "place", "type": "move", "bodies": ["body2"], "dx": 7, "dz": 40},
        {"id": "cut", "type": "split", "plane": "XY", "offset": z, "keep": keep, "bodies": bodies},
    ]});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

fn notes(r: &Rebuild) -> Vec<&str> {
    let of_cut = r.diagnostics.iter().filter(|d| d["feature_id"] == "cut");
    of_cut.filter_map(|d| d["reason"].as_str()).collect()
}

#[test]
fn a_plane_that_misses_a_body_is_noted_and_changes_nothing() {
    for (z, keep, bodies, missed) in [
        (80.0, "both", json!(["body1"]), &["body1"][..]),
        (80.0, "bottom", json!(["body1"]), &["body1"]),
        (2.0, "both", json!(["body1", "body2"]), &["body2"]),
        (80.0, "top", json!(["body1", "body2"]), &["body1", "body2"]),
        (2.0, "both", json!(["body1"]), &[]),
    ] {
        let r = split(z, keep, bodies.clone());
        assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
        let said = notes(&r);
        assert_eq!(said.len(), usize::from(!missed.is_empty()), "{keep} at {z} of {bodies}: {said:?}");
        assert!(missed.iter().all(|m| said[0].contains(m)), "{keep} at {z} of {bodies}: {said:?}");
        let total: f64 = r.bodies.iter().map(|b| kernel::volume_precise(&b.shape).abs()).sum();
        assert!((total - 2000.0).abs() < 1e-6, "{keep} at {z} of {bodies} leaves {total}");
    }
}
