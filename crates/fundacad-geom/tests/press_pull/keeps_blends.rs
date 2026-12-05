//! A flat face ringed by fillets or chamfers moves as a direct edit: the blends come off, the face is pushed and
//! the same blends go back on, so they follow the face at the size they had.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use opencascade::primitives::{Shape, SurfaceType};
use serde_json::{json, Value};

const SIDE: f64 = 20.0;
const TOP: f64 = SIDE / 2.0;

fn top_edges() -> Vec<Value> {
    [[0.0, TOP], [0.0, -TOP], [TOP, 0.0], [-TOP, 0.0]]
        .iter()
        .map(|[x, y]| json!({"kind": "edge", "by": "nearest", "point": [x, y, TOP]}))
        .collect()
}

fn cube_with(blend: Value) -> Vec<Value> {
    vec![json!({"id": "cube", "type": "box", "length": SIDE, "width": SIDE, "height": SIDE}), blend]
}

fn filleted(r: f64) -> Vec<Value> {
    cube_with(json!({"id": "round", "type": "fillet", "radius": r, "edges": top_edges()}))
}

fn chamfered(d: f64) -> Vec<Value> {
    cube_with(json!({"id": "bevel", "type": "chamfer", "distance": d, "edges": top_edges()}))
}

/// The press-pull a drag on the top face adds, its face tracked as the viewport writes it.
fn dragged(mut features: Vec<Value>, distance: f64) -> Value {
    features.push(json!({"id": "pp1", "type": "press-pull",
        "face": {"kind": "face", "by": "tracked", "point": [1.0, 1.0, TOP], "normal": [0.0, 0.0, 1.0]},
        "distance": distance, "operation": if distance < 0.0 { "cut" } else { "join" }, "body": "body1",
        "keepBlends": true}));
    json!({"parameters": {}, "features": features})
}

fn build(raw: &Value) -> Shape {
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    let r: Rebuild = builder::rebuild(&doc, raw, &NoWatch).expect("not cancelled");
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let shape = r.bodies[0].shape.clone();
    assert!(shape.is_valid().unwrap_or(false), "the body is valid");
    assert_eq!(kernel::count(&shape, Kind::Solid), 1);
    shape
}

/// The faces a blend left: curved ones, or flat ones square to no axis.
fn blend_faces(shape: &Shape) -> Vec<Shape> {
    kernel::subshapes(shape, Kind::Face)
        .into_iter()
        .filter(|f| {
            let face = f.as_face().expect("a face");
            if face.surface_type() != SurfaceType::Plane {
                return true;
            }
            let n = kernel::face_normal_mid(f).expect("a normal");
            n.iter().filter(|c| c.abs() > 1e-6).count() > 1
        })
        .collect()
}

/// Each blend face's height, from the top of the body down, and their total area.
fn blend_profile(shape: &Shape) -> (Vec<(f64, f64)>, f64) {
    let faces = blend_faces(shape);
    let spans = faces
        .iter()
        .map(|f| {
            let b = kernel::bbox(f).expect("a box");
            (b[5], b[5] - b[2])
        })
        .collect();
    (spans, faces.iter().map(kernel::area).sum())
}

fn check_follows(features: Vec<Value>, size: f64, d: f64) {
    let before = build(&json!({"parameters": {}, "features": features.clone()}));
    let after = build(&dragged(features, d));
    let (b0, b1) = (kernel::bbox(&before).unwrap(), kernel::bbox(&after).unwrap());
    assert!((b1[5] - (TOP + d)).abs() < 1e-6, "top at {}", b1[5]);
    for i in [0, 1, 3, 4] {
        assert!((b1[i] - b0[i]).abs() < 1e-6, "the sides stay: {b0:?} to {b1:?}");
    }
    let grown = kernel::volume(&after) - kernel::volume(&before);
    assert!((grown - SIDE * SIDE * d).abs() < 1e-3, "the whole section moves: {grown}");
    let ((spans0, area0), (spans1, area1)) = (blend_profile(&before), blend_profile(&after));
    assert_eq!(spans0.len(), spans1.len(), "as many blend faces");
    assert!((area0 - area1).abs() < 1e-4, "the blends keep their area: {area0} to {area1}");
    for (top, span) in spans1 {
        assert!((top - (TOP + d)).abs() < 1e-6, "a blend stayed behind at {top}");
        assert!((span - size).abs() < 1e-6, "a blend {span} high, not {size}");
    }
}

#[test]
fn pulling_a_filleted_face_carries_the_fillets_at_their_radius() {
    check_follows(filleted(2.0), 2.0, 5.0);
}

#[test]
fn pushing_a_filleted_face_in_carries_the_fillets_down() {
    check_follows(filleted(2.0), 2.0, -6.0);
}

#[test]
fn pulling_a_chamfered_face_keeps_the_chamfer_size() {
    check_follows(chamfered(1.5), 1.5, 4.0);
}

/// The push is a feature: the cube grown upstream regenerates it with the fillets still following.
#[test]
fn the_push_regenerates_after_an_upstream_edit() {
    let mut features = filleted(2.0);
    features[0]["height"] = json!("h");
    let mut raw = dragged(features, 5.0);
    for h in [SIDE, 24.0] {
        raw["parameters"] = json!({"h": h});
        let shape = build(&raw);
        let top = kernel::bbox(&shape).unwrap()[5];
        assert!((top - (h / 2.0 + 5.0)).abs() < 1e-6, "{h}: top at {top}");
        let (spans, _) = blend_profile(&shape);
        assert!(spans.iter().all(|(t, s)| (t - top).abs() < 1e-6 && (s - 2.0).abs() < 1e-6), "{h}: {spans:?}");
    }
}

fn press_pull(features: Vec<Value>, faces: Value, distance: f64, keep: bool) -> Value {
    let mut features = features;
    features.push(json!({"id": "pp1", "type": "press-pull", "face": faces, "distance": distance,
        "operation": "join", "body": "body1", "keepBlends": keep}));
    json!({"parameters": {}, "features": features})
}

fn tracked(p: [f64; 3], n: [f64; 3]) -> Value {
    json!({"kind": "face", "by": "tracked", "point": p, "normal": n})
}

/// The radius of each cylindrical face and how high it reaches.
fn cylinders(shape: &Shape) -> Vec<(f64, f64)> {
    kernel::subshapes(shape, Kind::Face)
        .iter()
        .filter_map(|f| Some((f.as_face()?.cylinder_radius()?, kernel::bbox(f)?[5])))
        .collect()
}

/// A bar whose flat top meets one side at 120 degrees and the other at 60, both top edges filleted.
#[test]
fn a_fillet_on_a_slanted_wall_keeps_its_radius() {
    let lean = 10.0 / 60f64.to_radians().tan();
    let corners = [[0.0, 0.0], [30.0, 0.0], [30.0 + lean, 10.0], [lean, 10.0]];
    let lines: Vec<Value> = (0..4)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            json!({"type": "line", "id": format!("l{i}"), "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]})
        })
        .collect();
    let features = vec![
        json!({"id": "sk", "type": "sketch", "plane": "XZ", "entities": lines}),
        json!({"id": "bar", "type": "extrude", "sketch": "sk", "distance": 20, "symmetric": true, "operation": "new"}),
        json!({"id": "round", "type": "fillet", "radius": 2.0, "edges": [
            {"kind": "edge", "by": "nearest", "point": [lean, 0.0, 10.0]},
            {"kind": "edge", "by": "nearest", "point": [30.0 + lean, 0.0, 10.0]}]}),
    ];
    let before = build(&json!({"parameters": {}, "features": features.clone()}));
    assert!((kernel::bbox(&before).unwrap()[5] - 10.0).abs() < 1e-6, "the top sits at 10");
    let after = build(&press_pull(features, tracked([15.0, 0.0, 10.0], [0.0, 0.0, 1.0]), 4.0, true));
    assert!((kernel::bbox(&after).unwrap()[5] - 14.0).abs() < 1e-6);
    let rounds = cylinders(&after);
    assert_eq!(rounds.len(), 2, "{rounds:?}");
    for (r, top) in rounds {
        assert!((r - 2.0).abs() < 1e-6, "a fillet of radius {r}");
        assert!((top - 14.0).abs() < 1e-6, "a fillet stayed behind at {top}");
    }
}

/// The round ends of a slot are tangent to its flat sides but no fillet made them, so they are not carried.
#[test]
fn a_tangent_design_cylinder_is_not_a_fillet() {
    let features = vec![
        json!({"id": "sk", "type": "sketch", "plane": "XY", "entities": [
            {"type": "slot", "id": "s", "x1": -10, "y1": 0, "x2": 10, "y2": 0, "width": 10}]}),
        json!({"id": "bar", "type": "extrude", "sketch": "sk", "distance": 10, "operation": "new"}),
    ];
    let side = tracked([0.0, 5.0, 5.0], [0.0, 1.0, 0.0]);
    let kept = build(&press_pull(features.clone(), side.clone(), 3.0, true));
    let plain = build(&press_pull(features, side, 3.0, false));
    assert!((kernel::volume(&kept) - kernel::volume(&plain)).abs() < 1e-6);
    assert_eq!(kernel::count(&kept, Kind::Face), kernel::count(&plain, Kind::Face));
    assert_eq!(cylinders(&kept).len(), cylinders(&plain).len());
}

/// Two faces in one press-pull each carry their own fillets.
#[test]
fn two_faces_pushed_at_once_both_carry_their_fillets() {
    let mut edges = top_edges();
    edges.extend(top_edges().into_iter().map(|mut e| {
        e["point"][2] = json!(-TOP);
        e
    }));
    let features = cube_with(json!({"id": "round", "type": "fillet", "radius": 2.0, "edges": edges}));
    let faces = json!([tracked([1.0, 1.0, TOP], [0.0, 0.0, 1.0]), tracked([1.0, 1.0, -TOP], [0.0, 0.0, -1.0])]);
    let before = build(&json!({"parameters": {}, "features": features.clone()}));
    let after = build(&press_pull(features, faces, 3.0, true));
    let b = kernel::bbox(&after).unwrap();
    assert!((b[2] + TOP + 3.0).abs() < 1e-6 && (b[5] - TOP - 3.0).abs() < 1e-6, "{b:?}");
    let grown = kernel::volume(&after) - kernel::volume(&before);
    assert!((grown - SIDE * SIDE * 6.0).abs() < 1e-3, "the whole section moves: {grown}");
    let rounds = cylinders(&after);
    assert_eq!(rounds.len(), 8, "{rounds:?}");
    for (r, top) in rounds {
        assert!((r - 2.0).abs() < 1e-6, "a fillet of radius {r}");
        assert!((top.abs() - (TOP + 3.0)).abs() < 1e-6 || (top - (-TOP - 1.0)).abs() < 1e-6, "a fillet at {top}");
    }
}

/// Fillets on two sides of the top and chamfers on the other two do not come off together, so the face is pushed as
/// it would be without keepBlends.
#[test]
fn a_ring_of_fillets_and_chamfers_falls_back() {
    let edges = top_edges();
    let mut features = cube_with(json!({"id": "round", "type": "fillet", "radius": 2.0, "edges": edges[..2]}));
    features.push(json!({"id": "bevel", "type": "chamfer", "distance": 1.5, "edges": edges[2..]}));
    let top = tracked([1.0, 1.0, TOP], [0.0, 0.0, 1.0]);
    let kept = build(&press_pull(features.clone(), top.clone(), 5.0, true));
    let plain = build(&press_pull(features, top, 5.0, false));
    assert!((kernel::volume(&kept) - kernel::volume(&plain)).abs() < 1e-6);
    assert_eq!(kernel::count(&kept, Kind::Face), kernel::count(&plain, Kind::Face));
}
