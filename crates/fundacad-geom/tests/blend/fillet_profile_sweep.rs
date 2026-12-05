//! The fillet profile from the chamfer at -1 to the circular round at 0 builds at every step, on a lone cube edge,
//! on three edges meeting at a corner and on a cylinder's rim, and each step towards the round keeps more material.
//! On to the sharp corner at 1 it keeps building and keeping more, on a 90 and a 120 degree edge.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

fn volume(doc: &Value) -> Result<f64, String> {
    measured(doc, false)
}

// Note: the fast volume samples each knot span, and a nearly sharp conic packs its flanks into slivers of them, so it
// reads hundreds of mm3 light past 0.9.
fn precise(doc: &Value) -> Result<f64, String> {
    measured(doc, true)
}

fn measured(doc: &Value, exact: bool) -> Result<f64, String> {
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("document parses");
    let r = builder::rebuild(&typed, doc, &NoWatch).expect("not cancelled");
    if !r.errors.is_empty() {
        return Err(r.errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>().join("; "));
    }
    let s = &r.bodies[0].shape;
    Ok(if exact { kernel::volume_precise(s) } else { kernel::volume(s) })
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

fn prism(corners: &[(f64, f64)], edge: [f64; 3], profile: f64) -> Value {
    let n = corners.len();
    let lines: Vec<Value> = (0..n)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % n]);
            json!({"type": "line", "id": format!("l{i}"), "x1": a.0, "y1": a.1, "x2": b.0, "y2": b.1})
        })
        .collect();
    json!({"features": [
        {"id": "s", "type": "sketch", "plane": "XY", "entities": lines},
        {"id": "e", "type": "extrude", "sketch": "s", "distance": 20, "operation": "new"},
        {"id": "f", "type": "fillet", "radius": 3, "profile": profile, "edges": [
            {"kind": "edge", "by": "nearest", "point": edge}
        ]},
    ]})
}

fn ring(sides: usize, radius: f64) -> Vec<(f64, f64)> {
    (0..sides)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / sides as f64;
            (radius * a.cos(), radius * a.sin())
        })
        .collect()
}

/// The chamfer at -1 removes what the nearly flat conic next to it removes, whatever the angle the faces meet at.
fn flat_end_is_continuous(name: &str, sides: usize) {
    let corners = ring(sides, 15.0);
    let doc = |p: f64| prism(&corners, [15.0, 0.0, 10.0], p);
    let sharp = volume(&json!({"features": [doc(0.0)["features"][0], doc(0.0)["features"][1]]})).unwrap();
    let removed = |p: f64| sharp - volume(&doc(p)).unwrap_or_else(|e| panic!("{name} at {p}: {e}"));
    let (flat, next) = (removed(-1.0), removed(-0.99));
    assert!(flat > 0.0 && next > 0.0, "{name}: {flat} {next}");
    assert!((flat - next).abs() < 0.03 * next, "{name}: the chamfer removes {flat}, the profile next to it {next}");
}

#[test]
fn the_flat_end_follows_the_round_on_a_120_degree_edge() {
    flat_end_is_continuous("hexagon", 6);
}

#[test]
fn the_flat_end_follows_the_round_on_a_60_degree_edge() {
    flat_end_is_continuous("triangle", 3);
}

/// The shown profile 0 to 1, stored as 2 * shown - 1, from the chamfer through the round to the sharp corner: every
/// step builds and removes no more than the one before, and the sharp end removes next to nothing.
fn full_sweep(name: &str, doc: impl Fn(f64) -> Value, sharp: f64) {
    let steps = 40;
    let mut last = 0.0;
    let mut failed = Vec::new();
    for i in 0..=steps {
        let shown = i as f64 / steps as f64;
        match precise(&doc(2.0 * shown - 1.0)) {
            Ok(vol) => {
                // Note: the precise volume of the 120 degree conic wobbles by about 2e-3 mm3 from step to step.
                assert!(vol >= last - 1e-2 && vol < sharp, "{name} at {shown}: {vol} after {last}, sharp {sharp}");
                last = vol;
            }
            Err(e) => failed.push(format!("{shown}: {e}")),
        }
    }
    assert!(failed.is_empty(), "{name} failed at {failed:?}");
    assert!(
        sharp - last < 0.01 * (sharp - precise(&doc(-1.0)).unwrap()),
        "{name}: the sharp end keeps {last} of {sharp}"
    );
}

#[test]
fn one_cube_edge_builds_from_chamfer_to_sharp() {
    let edge = json!([{"kind": "edge", "by": "nearest", "point": [0, 10, 20]}]);
    full_sweep("one edge", |p| cube(edge.clone(), p), 8000.0);
}

#[test]
fn a_120_degree_edge_builds_from_chamfer_to_sharp() {
    let corners = ring(6, 15.0);
    let doc = |p: f64| prism(&corners, [15.0, 0.0, 10.0], p);
    let sharp = precise(&json!({"features": [doc(0.0)["features"][0], doc(0.0)["features"][1]]})).unwrap();
    full_sweep("hexagon", doc, sharp);
}
