use glam::{DVec2, DVec3};

use super::{click_on, edge_on, plane_facing, too_edge_on, MIN_PLANE_FACING};
use crate::sketch::plane::Plane;

const Z: DVec3 = DVec3::Z;
const MIN: f64 = MIN_PLANE_FACING;

fn off(deg: f64) -> DVec3 {
    let r = deg.to_radians();
    DVec3::new(r.sin(), 0.0, r.cos())
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-12, "{a} vs {b}");
}

#[test]
fn facing_is_1_looking_at_the_plane_and_0_along_it() {
    close(plane_facing(Z, Z), 1.0);
    close(plane_facing(DVec3::X, Z), 0.0);
}

#[test]
fn facing_does_not_care_which_side_the_camera_is_on() {
    close(plane_facing(-Z, Z), 1.0);
    close(plane_facing(off(150.0), Z), plane_facing(off(30.0), Z));
}

#[test]
fn facing_does_not_depend_on_either_length() {
    close(plane_facing(DVec3::new(0.0, 0.0, 7.0), DVec3::new(0.0, 0.0, 0.001)), 1.0);
    close(plane_facing(DVec3::new(3.0, 0.0, 4.0), Z), 0.8);
}

#[test]
fn a_vector_with_no_direction_faces_nothing() {
    assert_eq!(plane_facing(DVec3::ZERO, Z), 0.0);
    assert_eq!(plane_facing(Z, DVec3::ZERO), 0.0);
    assert!(too_edge_on(DVec3::ZERO, Z, MIN));
}

#[test]
fn a_plane_the_user_looks_at_is_allowed() {
    assert!(!too_edge_on(Z, Z, MIN));
    assert!(!too_edge_on(off(45.0), Z, MIN));
    assert!(!too_edge_on(off(75.0), Z, MIN));
}

#[test]
fn cameras_that_put_the_point_off_the_side_of_the_world_are_declined() {
    assert!(too_edge_on(off(89.94), Z, MIN));
    assert!(too_edge_on(off(90.0), Z, MIN));
    assert!(too_edge_on(DVec3::X, Z, MIN));
}

#[test]
fn turns_over_at_the_stated_threshold() {
    let edge = 90.0 - MIN.acos().to_degrees();
    assert!((edge - 5.74).abs() < 0.005, "{edge}");
    assert!(!too_edge_on(off(90.0 - edge - 0.01), Z, MIN));
    assert!(too_edge_on(off(90.0 - edge + 0.01), Z, MIN));
}

#[test]
fn takes_a_callers_own_threshold() {
    assert!(!too_edge_on(off(80.0), Z, MIN));
    assert!(too_edge_on(off(80.0), Z, 0.5));
}

#[test]
fn a_tilted_plane_is_judged_by_its_own_normal() {
    let n = DVec3::new(0.0, 1.0, 1.0).normalize();
    assert!(!too_edge_on(n, n, MIN));
    close(plane_facing(Z, n), std::f64::consts::FRAC_1_SQRT_2);
    assert!(too_edge_on(DVec3::new(0.0, 1.0, -1.0).normalize(), n, MIN));
}

// A datum plane tilted 30 degrees about X, its origin off the world origin.
fn tilted() -> Plane {
    let (s, c) = (30f64.to_radians().sin(), 30f64.to_radians().cos());
    Plane { origin: DVec3::new(12.0, -7.0, 3.0), u: DVec3::X, v: DVec3::new(0.0, c, s), n: DVec3::new(0.0, -s, c) }
}

#[test]
fn a_click_lands_on_a_plane_seen_well_off_square() {
    let p = tilted();
    let target = p.origin + p.u * 4.0 + p.v * -9.0;
    let view = (p.n * -1.0 + p.v * 2.0).normalize();
    let eye = target - view * 130.0;
    let at = click_on(&p, eye.as_vec3(), view.as_vec3(), view).unwrap();
    assert!((at - DVec2::new(4.0, -9.0)).length() < 1e-3, "{at}");
}

#[test]
fn a_click_on_a_plane_seen_nearly_edge_on_is_declined() {
    let p = tilted();
    let target = p.origin + p.u * 4.0 + p.v * -9.0;
    let view = (p.n * -0.05 + p.v).normalize();
    let ray = (view + p.n * -0.01).normalize();
    let eye = target - view * 130.0;
    assert!(p.hit(eye.as_vec3(), ray.as_vec3()).is_some(), "the ray itself still meets the plane");
    assert_eq!(click_on(&p, eye.as_vec3(), ray.as_vec3(), view), None);
}

#[test]
fn a_camera_just_inside_the_threshold_still_clicks() {
    let p = tilted();
    let target = p.origin + p.u * -3.0 + p.v * 5.0;
    let view = (p.n * -0.11 + p.v * (1.0f64 - 0.11 * 0.11).sqrt()).normalize();
    let eye = target - view * 130.0;
    let at = click_on(&p, eye.as_vec3(), view.as_vec3(), view).unwrap();
    assert!((at - DVec2::new(-3.0, 5.0)).length() < 1e-2, "{at}");
}

#[test]
fn a_slanted_plane_is_edge_on_just_under_the_facing_floor_from_either_side() {
    let n = glam::Vec3::new(1., 2., 2.) / 3.;
    let plane = Plane::on_face(glam::Vec3::new(4., -7., 2.5), n);
    let perp = DVec3::new(2., 1., -2.) / 3.;
    let view = |c: f64| n.as_dvec3() * c + perp * (1. - c * c).sqrt();
    let got: Vec<bool> =
        [0.1001, 0.0999, -0.0999, -0.1001, 0.73].iter().map(|&c| edge_on(&plane, view(c) * 140.)).collect();
    assert_eq!(got, vec![false, true, true, false, false]);
}
