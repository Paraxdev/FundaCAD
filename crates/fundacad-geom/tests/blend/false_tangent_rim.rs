//! A fillet that rolls over a rim beside it leaves its piece of the rim flagged tangent though it is sharp, and the
//! rim's own fillet was then refused at every size.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::features::blend::ops;
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use opencascade::primitives::Shape;
use serde_json::{json, Value};

const C: [f64; 2] = [17.0, -9.0];
const R: f64 = 30.0;
const H: f64 = 40.0;
/// The arm's way out of the can in plan, a turn of about 37 degrees.
const OUT: [f64; 2] = [0.8, 0.6];
const ARM_Z: f64 = 31.5;

/// A point `out` along the arm's way and `side` across it.
fn at(out: f64, side: f64, z: f64) -> [f64; 3] {
    [C[0] + out * OUT[0] - side * OUT[1], C[1] + out * OUT[1] + side * OUT[0], z]
}

fn pick(p: [f64; 3]) -> Value {
    json!({"kind": "edge", "by": "nearest", "point": p})
}

/// A can with a round arm close under its rim, the joint filleted until the round reaches over the rim, and a bore
/// of radius `bore` through the top.
fn can(bore: Option<f64>, last: Option<Value>) -> Value {
    let mut features = vec![
        json!({"id": "s1", "type": "sketch", "plane": "XY", "entities": [
            {"type": "circle", "id": "c", "x": C[0], "y": C[1], "radius": R}]}),
        json!({"id": "e1", "type": "extrude", "sketch": "s1", "distance": H, "operation": "new"}),
        json!({"id": "s2", "type": "sketch",
            "plane": {"origin": at(20.0, 0.0, ARM_Z), "normal": [OUT[0], OUT[1], 0.0], "xdir": [-OUT[1], OUT[0], 0.0]},
            "entities": [{"type": "circle", "id": "c", "x": 0, "y": 0, "radius": 6}]}),
        json!({"id": "e2", "type": "extrude", "sketch": "s2", "distance": 40, "operation": "join"}),
        json!({"id": "joint", "type": "fillet", "radius": 4, "edges": [pick(at((R * R - 36.0_f64).sqrt(), 6.0, ARM_Z))]}),
    ];
    if let Some(r) = bore {
        features.push(json!({"id": "s3", "type": "sketch",
            "plane": {"origin": [C[0], C[1], H], "normal": [0, 0, 1], "xdir": [1, 0, 0]},
            "entities": [{"type": "circle", "id": "c", "x": 0, "y": 0, "radius": r}]}));
        features.push(json!({"id": "e3", "type": "extrude", "sketch": "s3", "distance": -10, "operation": "cut"}));
    }
    features.extend(last);
    json!({"parameters": {}, "features": features})
}

fn build(doc: &Value) -> Rebuild {
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("document parses");
    builder::rebuild(&typed, doc, &NoWatch).expect("not cancelled")
}

fn built(doc: &Value) -> Shape {
    let r = build(doc);
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    assert_eq!(r.bodies.len(), 1);
    assert!(ops::is_valid(&r.bodies[0].shape));
    r.bodies[0].shape.clone()
}

/// The middles of the edges that make up the circle of radius `r` around the can's axis at its top.
fn rim(s: &Shape, r: f64) -> Vec<[f64; 3]> {
    fundacad_geom::select::entity::edges_of(s)
        .expect("edges")
        .iter()
        .map(|e| e.mid.to_array())
        .filter(|m| (m[2] - H).abs() < 1e-3 && ((m[0] - C[0]).hypot(m[1] - C[1]) - r).abs() < 1e-3)
        .collect()
}

/// What a round or a flat of size `r` takes off the rim of a plain can.
fn off_plain_rim(corner: f64, arm: f64) -> f64 {
    2.0 * std::f64::consts::PI * (R - arm) * corner
}

fn rim_blend(kind: &str, size: f64, picks: &[[f64; 3]], more: Value) -> Value {
    let mut f = json!({"id": "rim", "type": kind, "edges": picks.iter().map(|p| pick(*p)).collect::<Vec<_>>()});
    f[if kind == "fillet" { "radius" } else { "distance" }] = json!(size);
    f.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    f
}

#[test]
fn a_rim_an_earlier_fillet_reached_over_is_filleted() {
    let base = built(&can(None, None));
    let edges = rim(&base, R);
    assert_eq!(edges.len(), 3, "the joint's round no longer reaches over the rim: {edges:?}");
    for size in [0.1, 1.56, 3.0] {
        let plain = off_plain_rim((1.0 - std::f64::consts::FRAC_PI_4) * size * size, 0.2234 * size);
        let mut took = Vec::new();
        for picks in [&edges[..], &edges[..1], &edges[1..2], &edges[2..]] {
            let out = built(&can(None, Some(rim_blend("fillet", size, picks, json!({})))));
            assert_eq!(rim(&out, R).len(), 0, "{size}mm left a piece of the rim sharp");
            took.push(kernel::volume(&base) - kernel::volume(&out));
        }
        // Beside the arm the wall leans out, so a little less comes off there than off a plain rim.
        assert!(took[0] < plain && took[0] > 0.93 * plain, "{size}mm took {took:?} of {plain}");
        assert!(took.iter().all(|t| (t - took[0]).abs() < 1e-3 * plain), "{size}mm took {took:?}");
    }
}

#[test]
fn a_chamfer_and_a_profiled_round_run_along_that_rim_too() {
    let base = built(&can(None, None));
    let edges = rim(&base, R);
    let volume = |last: Value| kernel::volume(&base) - kernel::volume(&built(&can(None, Some(last))));
    let flat = volume(rim_blend("chamfer", 1.5, &edges, json!({})));
    let round = volume(rim_blend("fillet", 1.5, &edges, json!({})));
    let profiled = volume(rim_blend("fillet", 1.5, &edges, json!({"profile": 0.5})));
    let plain = off_plain_rim(0.5 * 1.5 * 1.5, 0.5);
    assert!(flat < plain && flat > 0.93 * plain, "{flat} of {plain}");
    // The profile cannot follow this rim, so it falls back on the plain round instead of being refused.
    assert!(profiled > 0. && profiled <= round + 1e-6 && round < 0.5 * flat, "{profiled} {round} {flat}");
}

/// Both rims of a thin wall at a size they have no room for together: refused with the size that does fit.
#[test]
fn both_rims_of_a_thin_wall_are_offered_the_size_that_fits() {
    let base = built(&can(Some(27.5), None));
    let mut edges = rim(&base, R);
    edges.extend(rim(&base, 27.5));
    assert_eq!(edges.len(), 4, "{edges:?}");
    let with = |size: f64| can(Some(27.5), Some(rim_blend("fillet", size, &edges, json!({}))));
    let r = build(&with(1.56));
    let said: Vec<(&str, Option<&str>)> = r.errors.iter().map(|e| (e.message.as_str(), e.code.as_deref())).collect();
    // Two rounds of 1.25 use the wall's 2.5 up.
    let want =
        "Fillet failed on Body1: at 1.56mm it does not fit here. It fits up to 1.24mm, so try that or a smaller value.";
    assert_eq!(said, vec![(want, Some("blendTooLarge"))]);
    assert_eq!(kernel::count(&built(&with(1.24)), Kind::Solid), 1);
}
