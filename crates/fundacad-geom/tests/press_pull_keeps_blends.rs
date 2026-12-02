//! A flat face ringed by fillets or chamfers moves as a direct edit: the blends come off, the face is pushed and
//! the same blends go back on, so they follow the face at the size they had.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, Kind};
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
