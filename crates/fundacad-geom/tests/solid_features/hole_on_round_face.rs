//! A hole on a curved face starts at the spot nearest its position and runs along the normal there.

use std::f64::consts::PI;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use glam::DVec3;
use serde_json::{json, Value};

fn build(params: Value, features: Value) -> Rebuild {
    let doc = json!({ "parameters": params, "features": features });
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("document parses");
    builder::rebuild(&typed, &doc, &NoWatch).expect("not cancelled")
}

fn volume(r: &Rebuild) -> f64 {
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    assert!(r.bodies[0].shape.is_valid().unwrap());
    kernel::volume(&r.bodies[0].shape)
}

fn rod(radius: f64) -> Value {
    json!({"id": "c", "type": "cylinder", "radius": radius, "height": 40})
}

fn hole(at: [f64; 3], more: Value) -> Value {
    let mut f = json!({"id": "ho", "type": "hole", "diameter": 4, "extent": "blind", "depth": 6, "points": [at],
        "face": {"kind": "face", "by": "nearest", "point": at, "body": "body1"}});
    f.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    f
}

/// What a 4 mm bore across a cylinder of `radius` takes from its rim to `deep` under it.
fn bored(radius: f64, deep: f64) -> f64 {
    let cap = |x: f64| ((radius * radius - x * x).sqrt() - (radius - deep)) * 2.0 * (4.0 - x * x).max(0.0).sqrt();
    let n = 20_000;
    (0..n).map(|i| cap(-2.0 + (f64::from(i) + 0.5) * 4.0 / f64::from(n))).sum::<f64>() * 4.0 / f64::from(n)
}

#[test]
fn a_hole_in_the_side_of_a_cylinder_runs_to_its_axis() {
    let whole = volume(&build(json!({}), json!([rod(14.0)])));
    for turn in [0.0, 0.7, 2.4, 4.0] {
        let at = [14.0 * f64::cos(turn), 14.0 * f64::sin(turn), 5.0];
        let r = build(json!({}), json!([rod(14.0), hole(at, json!({}))]));
        assert!((whole - volume(&r) - bored(14.0, 6.0)).abs() < 0.5, "turn {turn}: {}", whole - volume(&r));
        let over_floor = at.map(|c| c * 9.0 / 14.0);
        let floor = kernel::distance_to_point(&r.bodies[0].shape, [over_floor[0], over_floor[1], 5.0]).unwrap();
        assert!((floor - 1.0).abs() < 1e-4, "turn {turn}: the floor is 6 mm down, {floor}");
        let gone = kernel::distance_to_point(&r.bodies[0].shape, [at[0], at[1], 5.0]).unwrap();
        assert!((gone - 2.0).abs() < 0.03, "turn {turn}: the bore is round the spot, {gone}");
    }
    let off = hole([20.0, 0.0, 5.0], json!({}));
    let r = build(json!({}), json!([rod(14.0), off]));
    assert!((whole - volume(&r) - bored(14.0, 6.0)).abs() < 0.5, "a spot off the face drops onto it");
}

#[test]
fn the_hole_keeps_its_depth_when_the_radius_changes() {
    for radius in [10.0, 14.0, 25.0] {
        let mut c = rod(1.0);
        c["radius"] = json!("r");
        let r = build(json!({"r": radius}), json!([c, hole([14.0, 0.0, 5.0], json!({}))]));
        let gone = PI * radius * radius * 40.0 - volume(&r);
        assert!((gone - bored(radius, 6.0)).abs() < 0.5, "{radius}: {gone} {}", bored(radius, 6.0));
    }
}

#[test]
fn a_hole_from_the_inside_of_a_tube_leaves_no_skin_over_the_hollow() {
    let tube = json!([rod(14.0), {"id": "in", "type": "cylinder", "radius": 6, "height": 40},
        {"id": "cut", "type": "boolean", "operation": "cut", "target": "body1", "tools": ["body2"]}]);
    let mut steps = tube.as_array().unwrap().clone();
    let whole = volume(&build(json!({}), json!(steps)));
    steps.push(hole(
        [6.0, 0.0, 0.0],
        json!({"extent": "through", "holeType": "counterbore", "cbDiameter": 9, "cbDepth": 2}),
    ));
    let r = build(json!({}), json!(steps));
    let left = volume(&r);
    assert!(left < whole);
    assert_eq!(kernel::count(&r.bodies[0].shape, kernel::Kind::Solid), 1, "no sliver is left over the tool");
    // The widest part of the counterbore reaches up to the hollow's wall: nothing stays within its 4.5 mm there.
    let wall = DVec3::new((36.0f64 - 4.4 * 4.4).sqrt(), 4.4, 0.0);
    assert!(kernel::distance_to_point(&r.bodies[0].shape, wall.to_array()).unwrap() > 0.05);
    assert!(kernel::distance_to_point(&r.bodies[0].shape, [-14.0, 0.0, 0.0]).unwrap() < 1e-6, "the far wall is whole");
}

#[test]
fn a_spot_on_the_axis_is_refused_and_leaves_the_body() {
    let mut f = hole([14.0, 0.0, 5.0], json!({}));
    f["points"] = json!([[0, 0, 5]]);
    let r = build(json!({}), json!([rod(14.0), f]));
    let said: Vec<_> = r.errors.iter().map(|e| e.message.as_str()).collect();
    assert!(said.iter().any(|m| m.contains("no one spot of the curved face")), "{said:?}");
}

/// A shaft of radius 8 standing on one of radius 14, the shoulder at 0.
fn stepped() -> Vec<Value> {
    vec![
        json!({"id": "top", "type": "cylinder", "radius": 8, "height": 40}),
        json!({"id": "up", "type": "move", "bodies": ["body1"], "dz": 20}),
        json!({"id": "low", "type": "cylinder", "radius": 14, "height": 20}),
        json!({"id": "down", "type": "move", "bodies": ["body2"], "dz": -10}),
        json!({"id": "both", "type": "boolean", "operation": "join", "target": "body1", "tools": ["body2"]}),
    ]
}

#[test]
fn a_spot_past_the_edge_of_the_face_makes_no_closed_hollow() {
    let whole = volume(&build(json!({}), json!(stepped())));
    let at = |z: f64| {
        let mut f = hole([8.0, 0.0, 5.0], json!({"diameter": 2, "depth": 3}));
        f["points"] = json!([[8.0, 0.0, z]]);
        let mut steps = stepped();
        steps.push(f);
        build(json!({}), json!(steps))
    };
    assert!(volume(&at(5.0)) < whole);
    let r = at(-5.0);
    let said: Vec<_> = r.errors.iter().map(|e| e.message.as_str()).collect();
    assert!(said.iter().any(|m| m.contains("past the edge of the curved face")), "{said:?}");
    assert!((kernel::volume(&r.bodies[0].shape) - whole).abs() < 1e-6, "the body is left as it was");
}

#[test]
fn a_wide_counterbore_in_a_tube_opens_whole_however_the_spot_is_turned() {
    for turn in [0.0, 11.25, 22.5, 37.0] {
        let (s, c) = f64::to_radians(turn).sin_cos();
        let mut steps = vec![
            json!({"id": "c", "type": "cylinder", "radius": 14, "height": 40}),
            json!({"id": "in", "type": "cylinder", "radius": 6, "height": 40}),
            json!({"id": "cut", "type": "boolean", "operation": "cut", "target": "body1", "tools": ["body2"]}),
        ];
        let more = json!({"extent": "through", "holeType": "counterbore", "cbDiameter": 11.6, "cbDepth": 2});
        steps.push(hole([6.0 * c, 6.0 * s, 0.0], more));
        let r = build(json!({}), json!(steps));
        volume(&r);
        // Just outside the hollow's wall, just inside the counterbore's widest.
        for side in [5.77, -5.77] {
            let out = (36.0f64 - 5.77 * 5.77).sqrt() + 0.1;
            let p = [out * c - side * s, out * s + side * c, 0.0];
            let clear = !kernel::point_inside(&r.bodies[0].shape, p, 1e-6);
            assert!(clear, "turn {turn}: a skin is left over the counterbore");
        }
    }
}
