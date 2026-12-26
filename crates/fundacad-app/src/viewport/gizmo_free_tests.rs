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
    struct Flat;
    impl Drop for Flat {
        fn drop(&mut self) {
            crate::viewport::display::set_sketch_flat(false);
        }
    }
    crate::viewport::display::set_sketch_flat(true);
    let _flat = Flat;
    let cam = slanted();
    assert!(cam.ortho_now());
    holds_the_grab(&cam);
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

#[test]
fn a_press_on_the_centre_keeps_the_arrow_armed_and_an_arrow_or_ring_arms_itself() {
    assert_eq!(last_at_press(Some(Handle::Arrow(0)), Handle::Free), Some(Handle::Arrow(0)));
    assert_eq!(last_at_press(Some(Handle::Arrow(1)), Handle::Origin), Some(Handle::Arrow(1)));
    assert_eq!(last_at_press(None, Handle::Free), None);
    assert_eq!(last_at_press(Some(Handle::Free), Handle::Ring(2)), Some(Handle::Ring(2)));
}

#[test]
fn a_move_carries_its_named_bodies_else_what_its_features_made_else_the_last_shown() {
    use std::sync::Arc;

    use crate::viewport::scene::Body;
    let made = |id: &str, owner: &str| {
        Arc::new(Body { id: id.into(), face_owners: vec![Some(owner.into()), None], ..Default::default() })
    };
    let shown = vec![made("b1", "ex1"), made("b2", "ex2"), made("b3", "ex1")];
    assert_eq!(carried(&json!({ "features": ["ex1"] }), &shown), ["b1", "b3"]);
    assert_eq!(carried(&json!({ "bodies": ["b2"] }), &shown), ["b2"]);
    assert_eq!(carried(&json!({}), &shown), ["b3"]);
    assert!(carried(&json!({}), &[]).is_empty());
}

#[test]
fn a_snapped_light_stays_in_the_view_plane_and_moves_whole_steps_from_its_grab() {
    let cam = slanted();
    let view = cam.view();
    let (right, up) = (view.row(0).truncate().normalize(), view.row(1).truncate().normalize());
    let travel = right * 7.3 + up * -2.6;
    let got = snapped_in_plane(travel, right, up, Some(1.0));
    assert!(got.dot(facing(&cam)).abs() < 1e-4, "{got:?} leaves the view plane");
    assert!((got.dot(right) - 7.0).abs() < 1e-4 && (got.dot(up) + 3.0).abs() < 1e-4, "{got:?}");
    assert!((snapped_in_plane(travel, right, up, None) - travel).length() < 1e-4);
}

fn escape_after(handle: Handle) -> (Option<Handle>, Option<DVec3>, bool, Vec3) {
    use gpui::AppContext as _;
    let mut app = gpui::TestAppContext::single();
    let v = app.update(|cx| cx.new(|_| Viewport::new()));
    v.update(&mut app, |v, cx| {
        let kept = (Some(Handle::Arrow(0)), Some(DVec3::X), false);
        v.gizmo.pivot = Vec3::ONE;
        v.gizmo.drag = Some(super::super::Drag {
            handle,
            start: json!({ "type": "move", "id": "m1" }),
            at: Vec3::ONE,
            last: 0.0,
            travel: 0.0,
            first: 0.0,
            point: Vec3::ONE,
            turned: 0.0,
            axis: Vec3::Z,
            step: None,
            resize: None,
            pressed: None,
            edge_on: None,
            down: Vec2::ZERO,
            moved: true,
            cursor: Vec2::ZERO,
            points: Vec::new(),
            snapped: false,
            pivot: Vec3::ONE,
            kept,
        });
        (v.gizmo.last, v.gizmo.free_dir, v.gizmo.snapped, v.gizmo.pivot) =
            (Some(Handle::Free), Some(DVec3::Y), true, Vec3::new(4.0, 5.0, 6.0));
        assert!(v.gizmo_escape(cx));
        assert!(v.gizmo.drag.is_none());
        (v.gizmo.last, v.gizmo.free_dir, v.gizmo.snapped, v.gizmo.pivot)
    })
}

#[test]
fn esc_on_a_centre_drag_puts_back_the_armed_handle_the_way_and_the_snap() {
    for handle in [Handle::Free, Handle::Origin] {
        let (last, dir, snapped, _) = escape_after(handle);
        assert_eq!((last, dir, snapped), (Some(Handle::Arrow(0)), Some(DVec3::X), false), "{handle:?}");
    }
    assert_eq!(escape_after(Handle::Origin).3, Vec3::ONE);
}
