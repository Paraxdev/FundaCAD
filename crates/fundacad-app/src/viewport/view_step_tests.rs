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

fn right(c: &Camera) -> Vec3 {
    c.view().row(0).truncate()
}

#[test]
fn a_touchpad_pan_still_easing_goes_on_across_the_screen_after_a_step() {
    use std::time::{Duration, Instant};

    use crate::viewport::motion::Motion;

    let mut cam = Camera { target: Vec3::new(2.0, 1.0, 0.0), yaw: 0.3, pitch: 0.4, distance: 40.0 };
    let mut m = Motion::default();
    m.smooth = Some(crate::viewport::motion::SMOOTH_TIME);
    m.goal(&cam).pan(glam::Vec2::new(-120.0, 0.0), 600.0);
    let t0 = Instant::now();
    m.step(&mut cam, t0, false);
    let left = (m.heading().unwrap().target - cam.target).dot(right(&cam));
    assert!(left > 0.1, "the pan has a way to go: {left}");

    let to = stepped(&cam, Vec3::ZERO, StepDir::Left, false);
    m.turned(&cam, &to, None);
    cam = to.clone();
    assert!(m.moving() && !m.orbiting());
    let goal = m.heading().expect("the pan goes on").clone();
    assert!(close((goal.target - to.target).dot(right(&to)), left), "the same way across the screen");
    assert!(close(goal.yaw, to.yaw) && close(goal.pitch, to.pitch), "the step's turn stays");
    let mut frames = 1;
    while m.step(&mut cam, t0 + Duration::from_micros(16_667 * frames), false) {
        frames += 1;
        assert!(frames < 600);
    }
    assert!((cam.target - goal.target).length() < 1e-3, "it lands where it was heading");
    assert!(close(cam.yaw, to.yaw));
}

#[test]
fn a_step_still_stops_an_easing_orbit() {
    use crate::viewport::motion::Motion;

    let cam = Camera { target: Vec3::ZERO, yaw: 0.0, pitch: 0.3, distance: 10.0 };
    let mut m = Motion::default();
    m.orbit_about(&cam, Vec3::new(1.0, 0.0, 0.0), glam::Vec2::new(80.0, 0.0), 600.0);
    let to = stepped(&cam, Vec3::ZERO, StepDir::Up, false);
    m.turned(&cam, &to, None);
    assert!(!m.orbiting() && !m.moving() && m.heading().is_none());
}

fn settle(m: &mut crate::viewport::motion::Motion, cam: &mut Camera) {
    let t0 = std::time::Instant::now();
    let mut frames = 0;
    while m.step(cam, t0 + std::time::Duration::from_micros(16_667 * frames), false) {
        frames += 1;
        assert!(frames < 600);
    }
}

fn near(a: Vec3, b: Vec3) -> bool {
    a.distance(b) < 1e-3
}

#[test]
fn a_drag_pan_pulls_its_grab_back_under_the_cursor_after_a_step() {
    use crate::viewport::motion::Motion;

    let size = glam::Vec2::new(800.0, 600.0);
    let mut cam = Camera { target: Vec3::new(2.0, 1.0, 0.0), yaw: 0.3, pitch: 0.4, distance: 40.0 };
    let grab = Vec3::new(6.0, -2.0, 3.0);
    let cursor = cam.pixel(grab, size).unwrap() + glam::Vec2::new(-120.0, 40.0);
    let mut m = Motion::default();
    m.smooth = Some(crate::viewport::motion::SMOOTH_TIME);
    m.pan_to(&cam, grab, cursor, size);
    m.step(&mut cam, std::time::Instant::now(), false);

    let to = stepped(&cam, Vec3::ZERO, StepDir::Left, false);
    m.turned(&cam, &to, None);
    cam = to.clone();
    assert!(m.moving() && !m.orbiting());
    let goal = m.heading().unwrap().clone();
    assert!(goal.pixel(grab, size).unwrap().distance(cursor) < 0.05, "the goal has the grab under the cursor");
    settle(&mut m, &mut cam);
    assert!(cam.pixel(grab, size).unwrap().distance(cursor) < 0.05, "and the view lands there");
    assert!(close(cam.yaw, to.yaw) && close(cam.pitch, to.pitch), "the step's turn stays");
}

#[test]
fn a_held_orbit_easing_turns_back_to_its_own_angles_after_a_step() {
    use crate::viewport::motion::Motion;

    let cam = Camera { target: Vec3::new(1.0, 0.0, 0.5), yaw: 0.2, pitch: 0.3, distance: 10.0 };
    let (orbit, step) = (Vec3::new(1.0, 0.0, 0.0), Vec3::new(-2.0, 1.0, 0.0));
    let delta = glam::Vec2::new(80.0, -30.0);
    let mut m = Motion::default();
    m.orbit_about(&cam, orbit, delta, 600.0);
    let to = stepped(&cam, step, StepDir::Left, false);
    m.turned(&cam, &to, Some(orbit));
    assert!(m.orbiting(), "the drag's orbit goes on");
    let mut shown = to.clone();
    settle(&mut m, &mut shown);
    // FundaCAD 1 turns the stepped pose about the orbit pivot to the drag's angles.
    let mut want = Camera { target: to.target_turned(orbit, cam.yaw, cam.pitch), ..cam.clone() };
    want.orbit_about(orbit, delta, 600.0);
    assert!(close(shown.yaw, want.yaw) && close(shown.pitch, want.pitch), "{shown:?} {want:?}");
    assert!(near(shown.target, want.target), "{shown:?} {want:?}");
}

#[test]
fn a_held_orbit_at_rest_keeps_a_step_until_it_moves_again() {
    use crate::viewport::motion::Motion;

    let mut cam = Camera { target: Vec3::ZERO, yaw: 0.2, pitch: 0.3, distance: 10.0 };
    let orbit = Vec3::new(0.5, 0.0, 0.0);
    let mut m = Motion::default();
    m.orbit_about(&cam, orbit, glam::Vec2::new(60.0, 0.0), 600.0);
    settle(&mut m, &mut cam);
    let from = cam.clone();
    let to = stepped(&cam, Vec3::ZERO, StepDir::Up, false);
    m.turned(&from, &to, Some(orbit));
    cam = to.clone();
    assert!(!m.step(&mut cam, std::time::Instant::now(), false));
    assert_eq!(cam, to, "held still, the step shows");

    let delta = glam::Vec2::new(10.0, 0.0);
    m.orbit_about(&cam, orbit, delta, 600.0);
    settle(&mut m, &mut cam);
    let mut want = Camera { target: to.target_turned(orbit, from.yaw, from.pitch), ..from.clone() };
    want.orbit_about(orbit, delta, 600.0);
    assert!(close(cam.yaw, want.yaw) && close(cam.pitch, want.pitch), "the drag's angles again");
    assert!(near(cam.target, want.target));
}

#[test]
fn an_orbit_let_go_at_rest_keeps_the_step() {
    use crate::viewport::motion::Motion;

    let cam = Camera { target: Vec3::ZERO, yaw: 0.2, pitch: 0.3, distance: 10.0 };
    let orbit = Vec3::new(0.5, 0.0, 0.0);
    let mut m = Motion::default();
    let to = stepped(&cam, Vec3::ZERO, StepDir::Left, false);
    m.turned(&cam, &to, Some(orbit));
    m.let_go();
    let mut shown = to.clone();
    let delta = glam::Vec2::new(10.0, 0.0);
    m.orbit_about(&shown, orbit, delta, 600.0);
    settle(&mut m, &mut shown);
    let mut want = to.clone();
    want.orbit_about(orbit, delta, 600.0);
    assert!(close(shown.yaw, want.yaw) && near(shown.target, want.target));
}

mod in_the_view {
    use gpui::{point, px, size, AppContext as _, Bounds, TestAppContext};

    use super::*;
    use crate::selection::Mods;
    use crate::viewport::choice::EdgeChoice;
    use crate::viewport::Viewport;

    #[test]
    fn an_edge_choice_open_keeps_the_arrow_keys() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
                let before = v.win.camera.clone();
                v.picking.choice =
                    Some(EdgeChoice { at: point(px(10.), px(10.)), rows: Vec::new(), mods: Mods::default() });
                v.step_view(StepDir::Left, false, cx);
                assert_eq!(v.win.camera, before, "the menu has the keys");
                v.picking.choice = None;
                v.step_view(StepDir::Left, false, cx);
                assert!(close(v.win.camera.yaw, before.yaw + 15f32.to_radians()));
            })
        });
    }
}
