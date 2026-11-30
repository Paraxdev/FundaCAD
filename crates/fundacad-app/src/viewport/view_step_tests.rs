use glam::Vec3;

use super::*;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

#[test]
fn a_step_is_fifteen_degrees_and_a_fine_one_five() {
    assert!(close(step_angles(StepDir::Left, false).0, 15f32.to_radians()));
    assert!(close(step_angles(StepDir::Right, true).0, -(5f32.to_radians())));
    assert_eq!(step_angles(StepDir::Up, false).0, 0.0);
    assert_eq!(step_angles(StepDir::Left, false).1, 0.0);
}

#[test]
fn up_lowers_the_eye_as_a_drag_up_does() {
    let cam = Camera { target: Vec3::ZERO, yaw: 0.0, pitch: 0.3, distance: 10.0 };
    let up = stepped(&cam, Vec3::ZERO, StepDir::Up, false);
    assert!(close(up.pitch, 0.3 - 15f32.to_radians()));
    let mut dragged = cam.clone();
    dragged.orbit_about(Vec3::ZERO, glam::Vec2::new(0.0, -10.0), 600.0);
    assert!(dragged.pitch < cam.pitch, "a drag up lowers the eye the same way");
    let right = stepped(&cam, Vec3::ZERO, StepDir::Right, false);
    let mut dragged = cam.clone();
    dragged.orbit_about(Vec3::ZERO, glam::Vec2::new(10.0, 0.0), 600.0);
    assert!(right.yaw < cam.yaw && dragged.yaw < cam.yaw, "right turns the way a drag right does");
}

#[test]
fn the_pitch_stops_at_the_poles_and_the_turn_still_goes() {
    let top = Camera { target: Vec3::ZERO, yaw: 0.4, pitch: PITCH_LIMIT - 0.05, distance: 10.0 };
    let down = stepped(&top, Vec3::ZERO, StepDir::Down, false);
    assert_eq!(down.pitch, PITCH_LIMIT);
    let turned = stepped(&down, Vec3::ZERO, StepDir::Left, false);
    assert_eq!(turned.pitch, PITCH_LIMIT);
    assert!(close(turned.yaw, 0.4 + 15f32.to_radians()));
    let bottom = Camera { pitch: -PITCH_LIMIT, ..top };
    assert_eq!(stepped(&bottom, Vec3::ZERO, StepDir::Up, false).pitch, -PITCH_LIMIT);
}

#[test]
fn a_step_about_a_pivot_keeps_the_pivot_where_it_was_on_screen() {
    let cam = Camera { target: Vec3::new(5.0, 0.0, 0.0), yaw: 0.2, pitch: 0.4, distance: 30.0 };
    let pivot = Vec3::new(-3.0, 2.0, 1.0);
    let to = stepped(&cam, pivot, StepDir::Left, false);
    let size = glam::Vec2::new(800.0, 600.0);
    let (a, b) = (cam.pixel(pivot, size).unwrap(), to.pixel(pivot, size).unwrap());
    assert!(a.distance(b) < 0.05, "{a} {b}");
    assert!(close(to.distance, cam.distance));
}
