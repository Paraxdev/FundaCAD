use std::cell::Cell;
use std::sync::Arc;

use glam::DVec3;
use serde_json::{json, Value};

use super::*;
use crate::viewport::round_face::Round;
use crate::viewport::scene::Body;

fn press_pull() -> Value {
    json!({"id": "pp2", "type": "press-pull", "distance": 1.5, "mode": "auto",
        "face": {"kind": "face", "by": "nearest", "point": [6.5, -2.25, 3.75], "body": "b7"}, "body": "b7"})
}

fn with(key: &str, v: Value) -> Value {
    let mut f = press_pull();
    f[key] = v;
    f
}

#[test]
fn a_plain_press_pull_on_one_face_is_taken() {
    let want = Some((DVec3::new(6.5, -2.25, 3.75), "b7".to_owned()));
    assert_eq!(eligible(&press_pull()), want);
    assert_eq!(eligible(&with("taper", json!(0))), want);
    assert_eq!(eligible(&with("direction", json!("normal"))), want);
    let listed = with("face", json!([press_pull()["face"]]));
    assert_eq!(eligible(&listed), want);
    let mut bare = press_pull();
    bare["face"].as_object_mut().unwrap().remove("body");
    assert_eq!(eligible(&bare), want, "the feature's body stands in");
}

#[test]
fn a_shaped_press_pull_is_refused() {
    assert_eq!(eligible(&with("taper", json!(3))), None);
    assert_eq!(eligible(&with("taper", json!("$draft"))), None);
    assert_eq!(eligible(&with("mode", json!("cut"))), None);
    assert_eq!(eligible(&with("direction", json!("axis"))), None);
    assert_eq!(eligible(&with("upTo", json!({"kind": "face", "point": [0, 0, 9]}))), None);
    assert_eq!(eligible(&with("distance", json!("$p"))), None);
    let two = with("face", json!([press_pull()["face"], press_pull()["face"]]));
    assert_eq!(eligible(&two), None);
    assert_eq!(eligible(&with("face", json!([]))), None);
    assert_eq!(eligible(&with("type", json!("offsetFace"))), None);
}

fn fit(radius: f64) -> Fit {
    let round = Round::Cylinder { point: DVec3::new(1.0, -4.0, 2.5), axis: DVec3::Z, radius };
    Fit { round, solid_inside: true, full: true }
}

#[test]
fn the_fit_cache_keeps_two_features_apart() {
    let cache = FitCache::default();
    let reads = Cell::new(0);
    let read = |r: f64| {
        reads.set(reads.get() + 1);
        Some(fit(r))
    };
    assert_eq!(cache.get("pp1 face", 7, || read(3.0)), Some(fit(3.0)));
    assert_eq!(cache.get("pp1 face", 7, || read(99.0)), Some(fit(3.0)));
    assert_eq!(reads.get(), 1);
    assert_eq!(cache.get("pp2 face", 7, || read(4.25)), Some(fit(4.25)));
    assert_eq!(cache.get("pp1 face", 7, || read(3.5)), Some(fit(3.5)));
    assert_eq!(cache.get("pp1 face", 8, || None), None, "a new mesh reads again");
    assert_eq!(reads.get(), 3);
}

#[test]
fn the_arrow_stands_on_the_face_as_resized() {
    let shaft = frame_of(fit(9.0), DVec3::new(4.0, 0.0, 7.0), 1.5).unwrap();
    let want = RoundFrame {
        fit: fit(9.0),
        base: 5.0,
        anchor: DVec3::new(4.9, 1.2, 7.0),
        out: DVec3::new(0.6, 0.8, 0.0),
        delta: 1.5,
    };
    assert!((shaft.anchor - want.anchor).length() < 1e-9 && (shaft.out - want.out).length() < 1e-9, "{shaft:?}");
    assert_eq!((shaft.fit, shaft.base, shaft.delta), (want.fit, want.base, want.delta));
    let bore = Fit { solid_inside: false, ..fit(9.0) };
    let hole = frame_of(bore, DVec3::new(4.0, 0.0, 7.0), 1.5).unwrap();
    assert_eq!(hole.delta, -1.5);
    assert!((hole.anchor - DVec3::new(3.1, -1.2, 7.0)).length() < 1e-9, "{hole:?}");
    assert_eq!(frame_of(fit(9.0), DVec3::new(1.0, -4.0, -3.0), 0.0), None, "on the axis");
}

/// A shaft of radius 2.5 round (5, 5) along Z as face 0 and a flat cap at z = 10 as face 1, the shaft owned by
/// `shaft`.
fn shaft_body(shaft: &str) -> SceneBody {
    let (mut positions, mut normals, mut indices) = (vec![], vec![], vec![]);
    let n = 12u32;
    for i in 0..=n {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        let out = glam::Vec3::new(a.cos(), a.sin(), 0.0);
        for z in [0.0, 10.0] {
            positions.extend((glam::Vec3::new(5.0, 5.0, z) + out * 2.5).to_array());
            normals.extend(out.to_array());
        }
        if i < n {
            let b = 2 * i;
            indices.extend([b, b + 2, b + 3, b, b + 3, b + 1]);
        }
    }
    let side = indices.len() / 3;
    let cap = positions.len() as u32 / 3;
    for p in [[2.0f32, 2.0, 10.0], [8.0, 2.0, 10.0], [8.0, 8.0, 10.0]] {
        positions.extend(p);
        normals.extend([0.0, 0.0, 1.0]);
    }
    indices.extend([cap, cap + 1, cap + 2]);
    let mut face_ids = vec![0; side];
    face_ids.push(1);
    SceneBody::new(Arc::new(Body {
        positions,
        normals: Some(normals),
        indices,
        face_ids,
        face_owners: vec![Some(shaft.into()), Some("ex1".into())],
        ..Default::default()
    }))
}

#[test]
fn the_round_is_read_off_the_nearest_face() {
    let near_cap = DVec3::new(7.0, 3.0, 9.95);
    let own = round_of(&shaft_body("pp2"), "pp2", near_cap).unwrap();
    assert!(matches!(own.round, Round::Cylinder { radius, .. } if (radius - 2.5).abs() < 1e-4), "{own:?}");
    assert_eq!(round_of(&shaft_body("ex1"), "pp2", near_cap), None, "the flat cap is nearest");
    assert!(round_of(&shaft_body("ex1"), "pp2", DVec3::new(2.4, 5.6, 4.0)).is_some());
}
