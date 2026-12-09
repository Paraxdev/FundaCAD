use glam::{DVec3, Vec2, Vec3};
use serde_json::json;

use super::*;
use crate::viewport::camera::Camera;
use crate::viewport::gizmo::typed::{shown, typed, Typed};

const SIZE: Vec2 = Vec2::new(900.0, 600.0);

fn slanted() -> Camera {
    Camera { target: Vec3::new(14.6, -8.4, 3.6), yaw: 0.7, pitch: 0.3, distance: 90.0 }
}

fn ray(cam: &Camera, px: Vec2) -> (Vec3, Vec3) {
    let ndc = Vec2::new(px.x / SIZE.x * 2.0 - 1.0, 1.0 - px.y / SIZE.y * 2.0);
    cam.ray(ndc, SIZE.x / SIZE.y)
}

fn facing(cam: &Camera) -> Vec3 {
    cam.view().row(2).truncate().normalize()
}

/// A free drag from `press` to `now` with the gizmo centre at `centre`: where the grabbed point and the centre land.
fn dragged(cam: &Camera, centre: Vec3, press: Vec2, now: Vec2) -> (Vec3, Vec3) {
    let (o, d) = ray(cam, press);
    let grabbed = view_plane_point(o, d, centre, facing(cam)).unwrap();
    let (o, d) = ray(cam, now);
    let to = view_plane_point(o, d, centre, facing(cam)).unwrap();
    let travel = to - grabbed;
    (grabbed + travel, centre + travel)
}

fn holds_the_grab(cam: &Camera) {
    let centre = Vec3::new(18.0, -5.0, 6.0);
    let at = cam.pixel(centre, SIZE).unwrap();
    let press = at + Vec2::new(3.0, -2.0);
    for now in [Vec2::new(120.0, 80.0), Vec2::new(780.0, 530.0), press + Vec2::new(0.5, 0.0)] {
        let (grabbed, moved) = dragged(cam, centre, press, now);
        let under = cam.pixel(grabbed, SIZE).unwrap();
        assert!(under.distance(now) < 0.05, "the grabbed point is at {under}, the cursor at {now}");
        let kept = cam.pixel(moved, SIZE).unwrap() - now;
        assert!(kept.distance(at - press) < 0.05, "the centre sits {kept} off the cursor, it was {}", at - press);
        assert!((moved - centre).dot(facing(cam)).abs() < 1e-3, "the centre left the view plane");
    }
}

#[test]
fn a_free_drag_keeps_the_grabbed_point_under_the_cursor_in_perspective() {
    holds_the_grab(&slanted());
}

#[test]
fn a_free_drag_keeps_the_grabbed_point_under_the_cursor_in_orthographic() {
    let _b = crate::viewport::clip::tests::Boxes::set(vec![(Vec3::new(14.0, -9.0, 3.0), Vec3::new(15.2, -7.8, 4.2))]);
    crate::viewport::clip::set_view_height(1000.0);
    crate::viewport::display::set_sketch_flat(true);
    let cam = slanted();
    assert!(cam.ortho_now());
    holds_the_grab(&cam);
    crate::viewport::display::set_sketch_flat(false);
}

#[test]
fn the_view_plane_is_not_met_edge_on_or_behind_the_ray() {
    assert_eq!(view_plane_point(Vec3::ZERO, Vec3::X, Vec3::new(0.0, 0.0, 5.0), Vec3::Z), None);
    assert_eq!(view_plane_point(Vec3::ZERO, Vec3::Z, Vec3::new(0.0, 0.0, -5.0), Vec3::Z), None);
    assert_eq!(
        view_plane_point(Vec3::ZERO, Vec3::Z, Vec3::new(1.0, 2.0, 5.0), -Vec3::Z),
        Some(Vec3::new(0.0, 0.0, 5.0))
    );
}

#[test]
fn shift_at_the_press_drags_the_pivot_and_a_plain_press_carries_the_bodies() {
    assert_eq!(centre_grab(true), Handle::Origin);
    assert_eq!(centre_grab(false), Handle::Free);
    let ctrl = Modifiers { control: true, ..Default::default() };
    assert!(loose(&ctrl));
    assert!(!loose(&Modifiers { shift: true, ..Default::default() }));
}

#[test]
fn a_free_drag_lands_the_pivot_on_whole_steps_and_ctrl_follows_exactly() {
    let start = json!({"id": "m", "type": "move", "dx": 1.5, "dy": 0, "dz": 0, "rz": 30});
    let pivot = Vec3::new(10.0, 0.0, 0.0);
    let (_, before) = decompose(&start, pivot.as_dvec3());
    let snapped = free_moved(&start, pivot, DVec3::new(3.7, -2.2, 0.4), Some(1.0));
    let (_, after) = decompose(&snapped, pivot.as_dvec3());
    for k in 0..3 {
        assert!((after[k] - after[k].round()).abs() < 1e-3, "axis {k} landed at {}", after[k]);
        assert!((after[k] - before[k] - [3.7, -2.2, 0.4][k]).abs() <= 0.5 + 1e-9);
    }
    assert_eq!(snapped["rz"], json!(30));
    let exact = free_moved(&start, pivot, DVec3::new(3.7, -2.2, 0.4), None);
    assert_eq!((exact["dx"].as_f64(), exact["dy"].as_f64(), exact["dz"].as_f64()), (Some(5.2), Some(-2.2), Some(0.4)));
}

#[test]
fn move_shows_and_takes_the_distance_along_the_way_the_centre_last_ran() {
    let f = json!({"type": "move", "dx": 3, "dy": 4});
    let dir = Some(DVec3::new(0.6, 0.8, 0.0));
    let free = Some(Handle::Free);
    assert!((shown(&f, None, DVec3::ZERO, [1.0; 3], free, dir)[0] - 5.0).abs() < 1e-9);
    let out = typed(&f, None, DVec3::ZERO, free, dir, Typed::Move, 10.0).unwrap();
    assert_eq!((out["dx"].as_f64(), out["dy"].as_f64()), (Some(6.0), Some(8.0)));
    assert!(typed(&f, None, DVec3::ZERO, free, None, Typed::Move, 10.0).is_err());
}
