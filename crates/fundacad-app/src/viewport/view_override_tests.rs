use std::f32::consts::FRAC_PI_2;

use glam::Vec3;
use serde_json::{json, Map, Value};

use super::{angles, get, of_face, set};
use crate::sketch::Plane;
use crate::viewport::camera::Camera;
use crate::viewport::View;

fn doc(v: Value) -> Map<String, Value> {
    v.as_object().cloned().expect("object")
}

fn cam((yaw, pitch): (f32, f32)) -> Camera {
    Camera { yaw, pitch, ..Camera::default() }
}

fn near(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < 1e-5
}

#[test]
fn a_side_from_its_own_axis_matches_the_standard_view() {
    let front = angles(Vec3::NEG_Y, Vec3::Z).unwrap();
    assert!((front.0 - View::Front.angles().0).abs() < 1e-6 && front.1.abs() < 1e-6);
    assert_eq!(angles(Vec3::Z * 3., Vec3::Y), Some(View::Top.angles()));
    assert_eq!(angles(Vec3::NEG_Z, Vec3::NEG_Y), Some(View::Bottom.angles()));
    assert!(near(cam(View::Top.angles()).up(), Vec3::Y));
}

#[test]
fn straight_down_the_stored_up_sets_the_yaw() {
    let up = Vec3::new(0.6, -0.8, 0.);
    for n in [Vec3::Z, Vec3::new(0.01, -0.02, 1.), Vec3::NEG_Z] {
        let c = cam(angles(n, up).unwrap());
        assert!(near(c.up(), up), "{n} gave up {}", c.up());
    }
    assert!(near(cam(angles(Vec3::Z, Vec3::X).unwrap()).up(), Vec3::X));
}

#[test]
fn just_short_of_the_pole_the_face_normal_sets_the_view() {
    let n = Vec3::new(0.05, 0.03, 0.998).normalize();
    assert!(n.z < 0.999);
    let c = cam(angles(n, Vec3::X).unwrap());
    assert!(near((c.eye() - c.target).normalize(), n));
}

#[test]
fn a_pole_up_with_nothing_flat_falls_back_to_the_top_yaw() {
    assert_eq!(angles(Vec3::Z, Vec3::Z), Some((-FRAC_PI_2, FRAC_PI_2)));
    assert_eq!(angles(Vec3::NEG_Z, Vec3::new(f32::NAN, 0., 0.)), Some((-FRAC_PI_2, -FRAC_PI_2)));
}

#[test]
fn a_slanted_face_is_looked_at_from_outside() {
    for n in [Vec3::new(1., 0., 1.), Vec3::new(-0.3, 0.7, -0.4), Vec3::new(1., 1., 0.)] {
        let c = cam(angles(n, Vec3::Z).unwrap());
        assert!(near((c.eye() - c.target).normalize(), n.normalize()), "{n}");
    }
}

#[test]
fn no_normal_is_no_override() {
    assert_eq!(angles(Vec3::ZERO, Vec3::Z), None);
    assert_eq!(angles(Vec3::new(f32::NAN, 1., 0.), Vec3::Z), None);
    assert_eq!(angles(Vec3::new(f32::INFINITY, 1., 0.), Vec3::Z), None);
}

fn face(normal: Vec3) -> (Vec3, Vec3) {
    let p = Plane::on_face(Vec3::new(12.5, -7., 3.25), normal);
    of_face(p.n.as_vec3(), p.u.as_vec3()).unwrap()
}

#[test]
fn a_top_face_gives_the_standard_top() {
    let (n, up) = face(Vec3::Z);
    assert!(near(n, Vec3::Z) && near(up, Vec3::Y), "{n} {up}");
    let (n, up) = face(Vec3::NEG_Z);
    assert!(near(n, Vec3::NEG_Z) && near(up, Vec3::NEG_Y), "{n} {up}");
}

#[test]
fn a_face_override_stores_the_up_the_camera_shows() {
    for normal in [Vec3::new(1., 1., 0.), Vec3::new(0.3, 0.2, 0.93), Vec3::new(-2., 0.5, -1.)] {
        let (n, up) = face(normal);
        let c = cam(angles(n, up).unwrap());
        assert!(near(n, normal.normalize()));
        assert!(near(c.up(), up), "{normal}: stored {up}, shown {}", c.up());
        assert!(near((c.eye() - c.target).normalize(), n));
    }
}

#[test]
fn set_writes_one_side_and_clearing_the_last_drops_the_map() {
    let mut d = doc(json!({"features": []}));
    set(&mut d, "front", Some((Vec3::new(0.6, -0.8, 0.), Vec3::Z)));
    set(&mut d, "top", Some((Vec3::Z, Vec3::new(1., 0., 0.))));
    assert_eq!(
        d["viewOverrides"],
        json!({"front": {"normal": [0.6f32, -0.8f32, 0.0], "up": [0.0, 0.0, 1.0]}, "top": {"normal": [0.0, 0.0, 1.0], "up": [1.0, 0.0, 0.0]}})
    );
    assert_eq!(get(&d, "front"), Some((Vec3::new(0.6, -0.8, 0.), Vec3::Z)));
    set(&mut d, "front", None);
    assert_eq!(get(&d, "front"), None);
    assert_eq!(get(&d, "top"), Some((Vec3::Z, Vec3::X)));
    set(&mut d, "top", None);
    assert_eq!(d, doc(json!({"features": []})));
    set(&mut d, "left", None);
    assert_eq!(d, doc(json!({"features": []})));
}

#[test]
fn set_replaces_a_map_that_is_not_one() {
    let mut d = doc(json!({"viewOverrides": 7}));
    set(&mut d, "back", Some((Vec3::Y, Vec3::Z)));
    assert_eq!(d, doc(json!({"viewOverrides": {"back": {"normal": [0.0, 1.0, 0.0], "up": [0.0, 0.0, 1.0]}}})));
}

#[test]
fn reading_keeps_only_the_six_sides_with_finite_vectors() {
    let d = doc(json!({"viewOverrides": {
        "front": {"normal": [0.5, -2, 0.25], "up": [0, 0, 1]},
        "iso": {"normal": [1, 1, 1], "up": [0, 0, 1]},
        "left": {"normal": [1, "x", 0], "up": [0, 0, 1]},
        "right": {"normal": [1, 0], "up": [0, 0, 1]},
        "top": {"normal": [0, 0, 1]},
        "bottom": {"normal": [0, 0, -1], "up": [0, null, 0]}
    }}));
    assert_eq!(get(&d, "front"), Some((Vec3::new(0.5, -2., 0.25), Vec3::Z)));
    for side in ["iso", "left", "right", "top", "bottom", "back"] {
        assert_eq!(get(&d, side), None, "{side}");
    }
    let other = doc(json!({"features": []}));
    assert_eq!(get(&other, "front"), None, "a second document shares nothing with the first");
}

#[test]
fn every_side_view_names_its_side_and_back() {
    for v in [View::Front, View::Back, View::Left, View::Right, View::Top, View::Bottom] {
        assert_eq!(View::of_side(v.side().unwrap()), Some(v));
    }
    assert_eq!(View::Iso.side(), None);
    assert_eq!(View::of_side("iso"), None);
}
