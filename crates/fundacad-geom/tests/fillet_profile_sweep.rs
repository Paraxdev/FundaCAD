//! The fillet profile from the chamfer at -1 to the circular round at 0 builds at every step, on a lone cube edge,
//! on three edges meeting at a corner and on a cylinder's rim, and each step towards the round keeps more material.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::kernel;
use serde_json::{json, Value};

fn volume(doc: &Value) -> Result<f64, String> {
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("document parses");
    let r = builder::rebuild(&typed, doc, &NoWatch).expect("not cancelled");
    if !r.errors.is_empty() {
        return Err(r.errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>().join("; "));
    }
    Ok(kernel::volume(&r.bodies[0].shape))
}

fn cube(edges: Value, profile: f64) -> Value {
    json!({"features": [
        {"id": "s", "type": "sketch", "plane": "XY", "entities": [{"type": "rectangle", "width": 20, "height": 20, "x": 0, "y": 0}]},
        {"id": "e", "type": "extrude", "sketch": "s", "distance": 20, "operation": "new"},
        {"id": "f", "type": "fillet", "radius": 4, "profile": profile, "edges": edges},
    ]})
}

fn rim(profile: f64) -> Value {
    json!({"features": [
        {"id": "s", "type": "sketch", "plane": "XY", "entities": [{"type": "circle", "id": "c", "x": 0, "y": 0, "radius": 10}]},
        {"id": "e", "type": "extrude", "sketch": "s", "distance": 12, "operation": "new"},
        {"id": "f", "type": "fillet", "radius": 3, "profile": profile, "edges": [
            {"kind": "edge", "by": "nearest", "point": [10, 0, 12]}
        ]},
    ]})
}

fn sweep(name: &str, doc: impl Fn(f64) -> Value, sharp: f64, slack: f64) {
    let steps = 40;
    let mut last = 0.0;
    let mut failed = Vec::new();
    for i in 0..=steps {
        let v = i as f64 / steps as f64;
        match volume(&doc(v - 1.0)) {
            Ok(vol) => {
                assert!(vol >= last - slack && vol < sharp, "{name} at {v}: {vol} after {last}, sharp {sharp}");
                last = vol;
            }
            Err(e) => failed.push(format!("{v}: {e}")),
        }
    }
    assert!(failed.is_empty(), "{name} failed at {failed:?}");
}

#[test]
fn one_cube_edge_builds_from_chamfer_to_round() {
    let edge = json!([{"kind": "edge", "by": "nearest", "point": [0, 10, 20]}]);
    sweep("one edge", |p| cube(edge.clone(), p), 8000.0, 1e-3);
}

#[test]
fn three_edges_at_a_corner_build_from_chamfer_to_round() {
    let edges = json!([
        {"kind": "edge", "by": "nearest", "point": [0, 10, 20]},
        {"kind": "edge", "by": "nearest", "point": [-10, 0, 20]},
        {"kind": "edge", "by": "nearest", "point": [-10, 10, 10]}
    ]);
    sweep("corner", |p| cube(edges.clone(), p), 8000.0, 1e-3);
}

#[test]
fn a_cylinder_rim_builds_from_chamfer_to_round() {
    // Note: on a curved edge the conic section next to the round keeps about 7 mm3 more than the rolling ball round
    // it hands over to at 1, so the last step may fall by that much.
    sweep("rim", rim, std::f64::consts::PI * 100.0 * 12.0, 10.0);
}

#[test]
fn the_flat_end_matches_a_chamfer_of_the_same_size() {
    let edge = json!([{"kind": "edge", "by": "nearest", "point": [0, 10, 20]}]);
    let flat = volume(&cube(edge.clone(), -1.0)).unwrap();
    let chamfer = volume(&json!({"features": [
        {"id": "s", "type": "sketch", "plane": "XY", "entities": [{"type": "rectangle", "width": 20, "height": 20, "x": 0, "y": 0}]},
        {"id": "e", "type": "extrude", "sketch": "s", "distance": 20, "operation": "new"},
        {"id": "f", "type": "chamfer", "distance": 4, "edges": edge},
    ]}))
    .unwrap();
    assert!((flat - chamfer).abs() < 1e-3, "{flat} vs {chamfer}");
    assert!((flat - (8000.0 - 8.0 * 20.0)).abs() < 1e-3, "{flat}");
}
