//! A sweep that twists or grows along its path, measured against the integral of its slices: a slice whose middle lies
//! on the path counts by its area times the length it is carried.

use std::f64::consts::PI;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use glam::{DQuat, DVec3};
use serde_json::{json, Value};

const START: DVec3 = DVec3::new(13.0, -7.0, 4.0);
const SIDE: DVec3 = DVec3::new(0.0, 0.8, 0.6);
const UP: DVec3 = DVec3::new(0.0, -0.6, 0.8);

fn outline(id: &str, (x, y): (f64, f64), (w, h): (f64, f64)) -> Vec<Value> {
    let p = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    (0..4)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % 4]);
            json!({"type": "line", "id": format!("{id}{i}"), "x1": a.0, "y1": a.1, "x2": b.0, "y2": b.1})
        })
        .collect()
}

/// 10 wide, 4 high, its middle on the path.
fn bar() -> Vec<Value> {
    outline("o", (-5.0, -2.0), (10.0, 4.0))
}

/// The path runs on a slanted plane from `START` along X, the profile stands across it `back` behind that point.
fn build_at(back: f64, profile: Vec<Value>, path: Value, more: Value) -> Rebuild {
    let at = |p: DVec3| p.to_array();
    let mut sweep = json!({"id": "w", "type": "sweep", "profile": "a", "path": "s", "operation": "new"});
    sweep.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let raw = json!({"version": 10, "parameters": {"half": 0.5}, "bodyIds": {}, "features": [
        {"id": "a", "type": "sketch", "entities": profile, "fillRule": "evenodd",
         "plane": {"origin": at(START - DVec3::X * back), "normal": [1, 0, 0], "xdir": at(SIDE)}},
        {"id": "s", "type": "sketch", "entities": path,
         "plane": {"origin": at(START), "normal": at(UP), "xdir": [1, 0, 0]}},
        sweep,
    ]});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

fn volume(r: &Rebuild) -> f64 {
    let said: Vec<_> = r.errors.iter().map(|e| &e.message).collect();
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(r.bodies.len(), 1);
    kernel::volume_precise(&r.bodies[0].shape)
}

fn swept(profile: Vec<Value>, path: Value, more: Value) -> f64 {
    volume(&build_at(0.0, profile, path, more))
}

fn close(got: f64, want: f64) {
    assert!((got - want).abs() < want.abs() * 2e-4, "got {got}, want {want}");
}

fn line() -> Value {
    json!([{"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 60, "y2": 0}])
}

fn bend() -> Value {
    json!([{"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 20, "y2": 0},
           {"type": "arc", "id": "a", "x1": 20, "y1": 0, "x2": 50, "y2": 30, "mx": 20.0 + 30.0 * (PI / 4.0).sin(),
            "my": 30.0 - 30.0 * (PI / 4.0).cos()}])
}

const BEND: f64 = 20.0 + 15.0 * PI;

/// The mean of the squared size on the way from 1 to `k`.
fn grown(k: f64) -> f64 {
    (1.0 + k + k * k) / 3.0
}

#[test]
fn a_twisted_or_growing_sweep_is_as_big_as_its_slices() {
    close(swept(bar(), line(), json!({"twist": 90})), 40.0 * 60.0);
    close(swept(bar(), line(), json!({"twist": -765})), 40.0 * 60.0);
    close(swept(bar(), line(), json!({"endScale": "half"})), 2400.0 * grown(0.5));
    close(swept(bar(), line(), json!({"twist": 200, "endScale": 1.8})), 2400.0 * grown(1.8));
    close(swept(bar(), bend(), json!({"twist": 120})), 40.0 * BEND);
    close(swept(bar(), bend(), json!({"endScale": 2})), 40.0 * BEND * grown(2.0));
    close(swept(bar(), bend(), json!({"twist": -45, "endScale": 0.3})), 40.0 * BEND * grown(0.3));
}

#[test]
fn a_hole_and_a_second_area_are_carried_along() {
    let mut holed = bar();
    holed.push(json!({"type": "circle", "id": "h", "x": 2, "y": 0.5, "radius": 1}));
    close(swept(holed.clone(), line(), json!({"twist": 90})), (40.0 - PI) * 60.0);
    close(swept(holed, line(), json!({"endScale": 0.5})), (40.0 - PI) * 60.0 * grown(0.5));
    let mut two = bar();
    two.extend(outline("q", (8.0, -1.0), (3.0, 3.0)));
    for more in [json!({"twist": 60}), json!({"endScale": 1.5, "twist": 0})] {
        let k = more["endScale"].as_f64().unwrap_or(1.0);
        let r = build_at(0.0, two.clone(), line(), more);
        close(volume(&r), 49.0 * 60.0 * grown(k));
        assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Solid), 2);
    }
}

#[test]
fn the_twist_is_right_handed_about_the_way_from_the_profile() {
    let corner = SIDE * 5.0 + UP * 2.0;
    let far = |r: &Rebuild, deg: f64, end: DVec3, along: DVec3| {
        let p = end + DQuat::from_axis_angle(along, deg.to_radians()) * corner;
        kernel::distance_to_point(&r.bodies[0].shape, p.to_array()).unwrap()
    };
    let r = build_at(0.0, bar(), line(), json!({"twist": 30}));
    let end = START + DVec3::X * 60.0;
    assert!(far(&r, 30.0, end, DVec3::X) < 1e-6);
    assert!(far(&r, -30.0, end, DVec3::X) > 0.5);
    // The profile at the path's other end turns about the way back.
    let r = build_at(-60.0, bar(), line(), json!({"twist": 30}));
    close(volume(&r), 2400.0);
    assert!(far(&r, 30.0, START, -DVec3::X) < 1e-6);
}

#[test]
fn no_twist_and_full_size_is_the_plain_sweep() {
    let shape = |more: Value| {
        let r = build_at(0.0, bar(), bend(), more);
        close(volume(&r), 40.0 * BEND);
        let s = &r.bodies[0].shape;
        let mut kinds: Vec<String> = kernel::subshapes(s, Kind::Face)
            .iter()
            .map(|f| format!("{:?}", opencascade::select_access::face_probe(f).unwrap().surface))
            .collect();
        kinds.sort();
        (kinds, kernel::volume_precise(s))
    };
    assert_eq!(shape(json!({"twist": 0, "endScale": 1})), shape(json!({})));
    let r = build_at(0.0, bar(), line(), json!({"endScale": 0.5}));
    let faces = kernel::subshapes(&r.bodies[0].shape, Kind::Face);
    assert_eq!(faces.len(), 6);
    assert!(faces.iter().all(|f| kernel::face_plane_normal(f).is_some()), "a straight taper keeps its sides flat");
}

#[test]
fn a_sweep_that_cannot_turn_or_grow_says_why() {
    let ring = json!([{"type": "arc", "id": "c", "x1": 0, "y1": 0, "x2": 0, "y2": 60, "mx": 30, "my": 30},
                      {"type": "arc", "id": "d", "x1": 0, "y1": 60, "x2": 0, "y2": 0, "mx": -30, "my": 30}]);
    let elbow = json!([{"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 40, "y2": 0},
                       {"type": "line", "id": "m", "x1": 40, "y1": 0, "x2": 40, "y2": 30}]);
    let tight = json!([{"type": "arc", "id": "a", "x1": 0, "y1": 0, "x2": 4, "y2": 4, "mx": 4.0 * (PI / 4.0).sin(),
                        "my": 4.0 - 4.0 * (PI / 4.0).cos()}]);
    for (back, path, more, words) in [
        (0.0, line(), json!({"endScale": 0}), "endScale must be greater than 0"),
        (0.0, line(), json!({"twist": 36001}), "twist must be at most 36000 degrees"),
        (0.0, ring, json!({"twist": 90}), "a closed path has no end"),
        (0.0, elbow, json!({"twist": 90}), "a sharp corner at (53, -7, 4)"),
        (5.0, line(), json!({"twist": 90}), "it is 5 mm away"),
        (0.0, tight, json!({"endScale": 1.5}), "folds over itself where the path bends"),
    ] {
        let r = build_at(back, bar(), path, more);
        assert!(r.bodies.is_empty(), "{words}");
        assert!(r.errors.len() == 1 && r.errors[0].message.contains(words), "{words}: {:?}", r.errors);
    }
}
