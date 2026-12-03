use glam::{DQuat, DVec3, Vec2};
use serde_json::{json, Value};

use super::*;

const ORIGIN: DVec3 = DVec3::new(3.0, -2.0, 5.0);
const PROFILE: DVec3 = DVec3::new(7.0, 1.5, -2.0);

fn dir() -> DVec3 {
    DVec3::new(1.0, 2.0, 2.0) / 3.0
}

fn revolve(angle: Value, pitch: Option<Value>) -> Value {
    let mut f = json!({"id": "r1", "type": "revolve", "sketch": "s1", "axis": {"origin": [3, -2, 5], "dir": [1, 2, 2]},
        "angle": angle, "regions": [[7.0, 1.5, -2.0]]});
    if let Some(p) = pitch {
        f["pitch"] = p;
    }
    f
}

fn near(a: DVec3, b: DVec3) {
    assert!((a - b).abs().max_element() < 1e-9, "{a} != {b}");
}

#[test]
fn a_climbing_revolve_stands_its_arrow_at_the_sweep_end() {
    let f = frame_of(&revolve(json!(-540), Some(json!(4))), PROFILE).unwrap();
    let axial = (PROFILE - ORIGIN).dot(dir());
    let radial = PROFILE - ORIGIN - dir() * axial;
    let end = ORIGIN + dir() * (axial - 6.0) + DQuat::from_axis_angle(dir(), (-540f64).to_radians()) * radial;
    near(f.end, end);
    near(f.dir, dir());
    assert_eq!(
        f,
        Frame { origin: ORIGIN, at: PROFILE, dir: f.dir, angle: -540.0, pitch: 4.0, end: f.end, arrow: -f.dir }
    );
}

#[test]
fn the_arrow_points_up_the_axis_for_a_flat_or_rising_revolve() {
    let flat = frame_of(&revolve(json!(90), None), PROFILE).unwrap();
    assert_eq!(flat.arrow, flat.dir);
    assert_eq!((flat.pitch, flat.angle), (0.0, 90.0));
    let null = frame_of(&revolve(json!(90), Some(Value::Null)), PROFILE).unwrap();
    assert_eq!(null, flat);
    let rising = frame_of(&revolve(json!(-720), Some(json!(-2.5))), PROFILE).unwrap();
    assert_eq!(rising.arrow, rising.dir);
}

#[test]
fn no_handles_for_a_bound_zero_or_degenerate_revolve() {
    assert_eq!(frame_of(&revolve(json!("turn"), None), PROFILE), None);
    assert_eq!(frame_of(&revolve(json!(360), Some(json!("lead"))), PROFILE), None);
    assert_eq!(frame_of(&revolve(json!(0), Some(json!(2))), PROFILE), None);
    assert_eq!(frame_of(&revolve(json!(0.0), None), PROFILE), None);
    assert_eq!(frame_of(&revolve(json!(360), None), ORIGIN + dir() * 7.25), None);
    let mut no_axis = revolve(json!(360), None);
    no_axis.as_object_mut().unwrap().remove("axis");
    assert_eq!(frame_of(&no_axis, PROFILE), None);
}

#[test]
fn pitch_zero_removes_the_key_and_any_other_writes_it() {
    let f = revolve(json!(720), Some(json!(3)));
    let mut flat = f.clone();
    flat.as_object_mut().unwrap().remove("pitch");
    assert_eq!(with_pitch(&f, 0.0), flat);
    assert_eq!(with_pitch(&flat, 0.0), flat);
    assert_eq!(with_pitch(&f, 1e-8), flat);
    let mut out = f.clone();
    out["pitch"] = json!(2.5);
    assert_eq!(with_pitch(&f, 2.5), out);
    out["pitch"] = json!(-1.234568);
    assert_eq!(with_pitch(&flat, -1.2345678), out);
}

fn doc(features: Value) -> Doc {
    json!({"features": features}).as_object().cloned().expect("object")
}

fn sketch() -> Value {
    // Centred rectangles, together 10.5 mm tall from y -5.5 to 5.
    json!({"id": "s1", "type": "sketch", "plane": "XZ", "entities": [
        {"id": "a", "type": "rectangle", "x": 12, "y": 3, "width": 4, "height": 4},
        {"id": "b", "type": "rectangle", "x": 30, "y": -1, "width": 3, "height": 9}
    ]})
}

#[test]
fn the_profile_point_is_the_first_held_region_else_a_sketch_area() {
    let f = revolve(json!(360), None);
    assert_eq!(profile_point(&doc(json!([sketch(), f.clone()])), &f), Some(PROFILE));
    let mut empty = f.clone();
    empty["regions"] = json!([]);
    assert_eq!(profile_point(&doc(json!([sketch(), empty.clone()])), &empty), None);
    let mut whole = f.clone();
    whole.as_object_mut().unwrap().remove("regions");
    let d = doc(json!([sketch(), whole.clone()]));
    let p = profile_point(&d, &whole).unwrap();
    let e = Editor::open(&d, "s1").unwrap();
    assert_eq!(p, DVec3::from_array(e.fill_points()[0]));
    assert_eq!(profile_point(&doc(json!([whole.clone()])), &whole), None);
}

#[test]
fn the_minimum_pitch_is_the_held_profile_height_along_the_axis() {
    let d = doc(json!([sketch()]));
    let e = Editor::open(&d, "s1").unwrap();
    let up = e.plane.to_3d(glam::DVec2::Y) - e.plane.to_3d(glam::DVec2::ZERO);
    let at = |x: f64, y: f64| e.plane.to_3d(glam::DVec2::new(x, y)).to_array();
    let mut f = json!({"type": "revolve", "sketch": "s1", "axis": "Z", "angle": 720, "regions": [at(13.0, 4.0)]});
    assert!((min_pitch(&d, &f, up) - 4.0).abs() < 1e-9);
    f["regions"] = json!([at(31.0, 0.0)]);
    assert!((min_pitch(&d, &f, -up) - 9.0).abs() < 1e-9);
    f["regions"] = json!([at(13.0, 4.0), at(31.0, 0.0)]);
    assert!((min_pitch(&d, &f, up) - 10.5).abs() < 1e-9);
    f["regions"] = json!([at(50.0, 50.0)]);
    assert_eq!(min_pitch(&d, &f, up), 0.0);
    f.as_object_mut().unwrap().remove("regions");
    assert!((min_pitch(&d, &f, up) - 10.5).abs() < 1e-9);
    f["sketch"] = json!("gone");
    assert_eq!(min_pitch(&d, &f, up), 0.0);
}

#[test]
fn the_angle_writes_rounded_and_keeps_every_other_key() {
    let f = revolve(json!(360), Some(json!(3)));
    let mut out = f.clone();
    out["angle"] = json!(-1095.0);
    assert_eq!(with_angle(&f, -1095.0), out);
    out["angle"] = json!(72.123457);
    assert_eq!(with_angle(&f, 72.1234567), out);
    let bound = revolve(json!("turn"), None);
    let mut out = bound.clone();
    out["angle"] = json!(15.0);
    assert_eq!(with_angle(&bound, 15.0), out);
}

#[test]
fn the_arc_is_grabbed_within_nine_pixels_of_its_line() {
    let arc = [Vec2::new(103.0, 41.0), Vec2::new(131.0, 62.0), Vec2::new(140.0, 98.0)];
    assert!(arc_hit(&arc, Vec2::new(117.0, 51.5)));
    let normal = Vec2::new(-21.0, 28.0) / 35.0;
    let mid = Vec2::new(117.0, 51.5);
    assert!(arc_hit(&arc, mid + normal * (ARC_GRAB_PX - 1e-3)));
    assert!(!arc_hit(&arc, mid + normal * (ARC_GRAB_PX + 1e-2)));
    assert!(arc_hit(&arc, Vec2::new(140.0, 98.0 + ARC_GRAB_PX - 1e-3)));
    assert!(!arc_hit(&arc, Vec2::new(140.0, 98.0 + ARC_GRAB_PX + 1e-2)));
    assert!(!arc_hit(&arc[..1], Vec2::new(103.0, 41.0)));
    assert!(!arc_hit(&[], Vec2::new(103.0, 41.0)));
}

fn radial() -> DVec3 {
    let rel = PROFILE - ORIGIN;
    rel - dir() * rel.dot(dir())
}

/// A ray from a slanted eye through the point at `deg` round the axis, `rise` along it from `base`.
fn ray_through(base: DVec3, deg: f64, rise: f64) -> (DVec3, DVec3) {
    let target = base + dir() * rise + DQuat::from_axis_angle(dir(), deg.to_radians()) * radial() * 0.6;
    let eye = target + dir() * 40.0 + DVec3::new(3.0, -1.0, 0.5);
    (eye, target - eye)
}

#[test]
fn the_turn_reads_round_the_axis_from_the_profile_on_the_sweep_end_plane() {
    let base = ORIGIN + dir() * -6.5;
    for deg in [-150.0, -15.0, 37.5, 179.0] {
        let (eye, ray) = ray_through(base, deg, 0.0);
        let turn = cursor_turn(base, dir(), radial(), eye, ray * 2.5).unwrap();
        assert!((turn - deg).abs() < 1e-9, "{turn} != {deg}");
    }
    let (eye, ray) = ray_through(base + dir() * 9.0, 37.5, 0.0);
    let turn = cursor_turn(base, dir(), radial(), eye, ray).unwrap();
    assert!((turn - 37.5).abs() > 1.0);
}

#[test]
fn the_turn_holds_while_the_view_is_edge_on_to_the_plane() {
    let base = ORIGIN + dir() * 2.0;
    let side = radial().cross(dir()).normalize();
    let ray = |k: f64| side + dir() * (k / (1.0 - k * k).sqrt());
    let eye = base + radial() * 0.5 - side * 30.0 + dir() * 4.0;
    assert_eq!(cursor_turn(base, dir(), radial(), eye, ray(0.0)), None);
    assert_eq!(cursor_turn(base, dir(), radial(), eye, ray(-0.099)), None);
    assert!(cursor_turn(base, dir(), radial(), eye, ray(-0.101)).is_some());
    assert_eq!(cursor_turn(base, dir(), radial(), base + dir() * 5.0, -dir()), None);
    let (eye, ray) = ray_through(base, 37.5, 0.0);
    assert_eq!(cursor_turn(base, dir(), radial(), eye, -ray), None);
}
