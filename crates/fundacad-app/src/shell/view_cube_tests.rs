use glam::{Vec2, Vec3};

use super::{hit, layout, nub_dirs, rotation, Part, Side, SIZE};
use crate::viewport::Camera;

fn cam(yaw: f32, pitch: f32) -> Camera {
    Camera { yaw, pitch, ..Camera::default() }
}

#[test]
fn the_home_view_shows_front_right_and_top() {
    let cube = layout(rotation(&Camera::default()));
    let mut seen: Vec<Side> = cube.labels.iter().map(|l| l.0).collect();
    seen.sort_by_key(|s| s.label());
    assert_eq!(seen, vec![Side::Front, Side::Right, Side::Top]);
}

#[test]
fn looking_from_the_front_shows_front_whole_in_the_middle() {
    let cube = layout(rotation(&cam(-std::f32::consts::FRAC_PI_2, 0.)));
    let middle = Vec2::splat(SIZE / 2.);
    assert_eq!(hit(&cube, middle), Some(Part::Plate(Side::Front)));
    let (_, at, facing) = cube.labels.iter().find(|l| l.0 == Side::Front).copied().unwrap();
    assert!((at - middle).length() < 0.5 && facing > 0.99);
}

#[test]
fn a_corner_nub_turns_to_its_diagonal() {
    let c = Camera::default();
    let cube = layout(rotation(&c));
    let corner = c.eye() - c.target;
    let dir = Vec3::new(corner.x.signum(), corner.y.signum(), corner.z.signum());
    let rot = rotation(&c);
    let k = SIZE / (2. * 1.15);
    let p = rot * (dir * 0.5);
    let at = Vec2::new(SIZE / 2. + p.x * k, SIZE / 2. - p.y * k);
    assert_eq!(hit(&cube, at), Some(Part::Nub(dir.normalize())));
}

#[test]
fn the_box_corner_outside_the_cube_takes_no_click() {
    let cube = layout(rotation(&cam(-std::f32::consts::FRAC_PI_2, 0.)));
    assert_eq!(hit(&cube, Vec2::new(2., 2.)), None);
}

#[test]
fn twenty_nubs_twelve_edges_and_eight_corners() {
    let nubs = nub_dirs();
    assert_eq!(nubs.len(), 20);
    assert_eq!(nubs.iter().filter(|n| n.0.abs().min_element() == 0.).count(), 12);
}
