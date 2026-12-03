use super::*;

#[test]
fn an_eased_orbit_holds_its_pivot_on_every_frame() {
    let size = glam::Vec2::new(1000.0, 700.0);
    let mut cam = Camera { target: glam::Vec3::new(5.0, -3.0, 2.0), distance: 80.0, ..Default::default() };
    let pivot = glam::Vec3::new(30.0, 12.0, -6.0);
    let at = cam.pixel(pivot, size).unwrap();
    let mut m = Motion::default();
    m.orbit_about(&cam, pivot, glam::Vec2::new(180.0, -60.0), size.y);
    let t0 = Instant::now();
    let mut frames = 0;
    while m.step(&mut cam, t0 + Duration::from_micros(16_667 * frames), false) {
        let now = cam.pixel(pivot, size).unwrap();
        assert!(now.distance(at) < 0.05, "frame {frames}: {now} vs {at}");
        frames += 1;
        assert!(frames < 600);
    }
    assert!(frames > 3, "it eased over {frames} frames");
}

fn run(m: &mut Motion, cam: &mut Camera, frames: usize) -> usize {
    let t0 = Instant::now();
    for i in 0..frames {
        if !m.step(cam, t0 + Duration::from_micros(16_667 * i as u64), false) {
            return i;
        }
    }
    frames
}

#[test]
fn no_smoothing_lands_on_the_goal_with_no_speed_left() {
    let mut s = Spring { v: 0.0 };
    let x = s.follow(0.0, 1.0, 0.125, 1.0 / 60.0);
    assert!(x > 0.0 && x < 1.0 && s.v != 0.0);
    assert_eq!(s.follow(x, 1.0, 0.0, 1.0 / 60.0), 1.0);
    assert_eq!(s.v, 0.0);
}

#[test]
fn ease_is_flat_at_both_ends() {
    assert_eq!(ease(0.0), 0.0);
    assert_eq!(ease(1.0), 1.0);
    assert!((ease(0.5) - 0.5).abs() < 1e-6);
    assert!(ease(0.01) < 0.001);
}

#[test]
fn a_flight_lands_exactly_and_takes_its_time() {
    let mut cam = Camera::default();
    let mut to = cam.clone();
    to.yaw += 3.0;
    to.target = Vec3::new(1.0, 2.0, 3.0);
    let mut m = Motion::default();
    m.fly(&mut cam, to.clone(), false);
    assert!(m.moving());
    let frames = run(&mut m, &mut cam, 200);
    assert!((10..40).contains(&frames), "{frames}");
    assert!((cam.target - to.target).length() < 1e-6);
    assert!((cam.yaw - to.yaw).abs() < 1e-6);
}

#[test]
fn a_flight_turns_the_short_way() {
    let mut cam = Camera { yaw: 3.0, ..Default::default() };
    let to = Camera { yaw: -3.0, ..Default::default() };
    let mut m = Motion::default();
    m.fly(&mut cam, to, false);
    run(&mut m, &mut cam, 200);
    assert!((cam.yaw - (-3.0 + 2.0 * PI)).abs() < 1e-5, "{}", cam.yaw);
}

#[test]
fn reduced_motion_lands_at_once() {
    let mut cam = Camera::default();
    let to = Camera { yaw: 1.0, ..Default::default() };
    let mut m = Motion::default();
    m.fly(&mut cam, to, true);
    assert!(!m.moving());
    assert_eq!(cam.yaw, 1.0);
}

#[test]
fn a_gesture_eases_onto_its_goal_and_stops() {
    let mut cam = Camera::default();
    let mut m = Motion::default();
    m.goal(&cam).orbit(glam::Vec2::new(100.0, 0.0), 785.0);
    let want = cam.yaw - 100.0 * (2.0 * PI / 785.0);
    let t0 = Instant::now();
    m.step(&mut cam, t0, false);
    assert!(cam.yaw > want + 0.1, "the first frame is part way");
    let frames = run(&mut m, &mut cam, 600);
    assert!(frames < 120, "{frames}");
    assert_eq!(cam.yaw, want);
    assert!(!m.moving());
}

#[test]
fn a_camera_written_directly_is_kept() {
    let mut cam = Camera::default();
    let mut m = Motion::default();
    m.goal(&cam).yaw += 1.0;
    m.step(&mut cam, Instant::now(), false);
    cam = Camera { yaw: 5.0, ..Default::default() };
    assert!(!m.step(&mut cam, Instant::now(), false));
    assert_eq!(cam.yaw, 5.0);
}

#[test]
fn a_gesture_far_from_the_origin_settles() {
    let mut cam =
        Camera { target: Vec3::new(20_000.0, 5_000.0, 1_000.0), yaw: 200.0, distance: 10.0, ..Default::default() };
    let mut m = Motion::default();
    let goal = m.goal(&cam);
    goal.orbit(glam::Vec2::new(37.0, 11.0), 700.0);
    goal.pan(glam::Vec2::new(13.0, -7.0), 700.0);
    assert!(run(&mut m, &mut cam, 2000) < 300);
    assert!(!m.moving());
}

#[test]
fn reduced_motion_takes_a_gesture_at_once() {
    let mut cam = Camera::default();
    let mut m = Motion::default();
    m.goal(&cam).yaw += 1.0;
    let want = cam.yaw + 1.0;
    assert!(!m.step(&mut cam, Instant::now(), true));
    assert_eq!(cam.yaw, want);
}

#[test]
fn input_stops_a_flight_where_it_is() {
    let mut cam = Camera::default();
    let mut m = Motion::default();
    m.fly(&mut cam, Camera { yaw: 2.0, ..Default::default() }, false);
    run(&mut m, &mut cam, 5);
    let mid = cam.yaw;
    assert_eq!(m.goal(&cam).yaw, mid);
}

#[test]
fn a_ramp_lands_at_once_on_a_new_key() {
    let mut r = Ramp::default();
    let t0 = Instant::now();
    assert!(!r.step(0, false, t0));
    r.step(1, false, t0);
    assert_eq!(r.t, 1.0);
    r.step(2, true, t0);
    assert_eq!(r.t, 1.0);
}

#[test]
fn a_hover_shows_and_clears_at_once_as_fundacad_1s_does() {
    let mut f = Fade::default();
    f.set(Some(1), false);
    assert_eq!(f.on, Some((1, 1.0)));
    f.set(Some(2), false);
    assert_eq!(f.on, Some((2, 1.0)));
    assert!(f.off.is_none());
    let t0 = Instant::now();
    assert!(!f.step(t0));
    f.set(None, false);
    assert!(f.on.is_none() && f.off.is_none());
}

#[test]
fn a_hard_flight_is_locked_until_it_lands() {
    let mut cam = Camera::default();
    let mut m = Motion::default();
    m.fly_hard(&mut cam, Camera { yaw: 2.0, ..Default::default() }, false);
    assert!(m.locked());
    run(&mut m, &mut cam, 200);
    assert!(!m.locked());
    m.fly(&mut cam, Camera { yaw: 0.0, ..Default::default() }, false);
    assert!(!m.locked());
}

#[test]
fn halting_drops_an_easing_orbit_where_the_view_is() {
    let mut cam = Camera::default();
    let mut m = Motion::default();
    m.orbit_about(&cam, Vec3::ZERO, glam::Vec2::new(300.0, 0.0), 600.0);
    m.step(&mut cam, Instant::now(), false);
    assert!(m.orbiting() && m.moving());
    let at = cam.clone();
    m.halt_orbit(&cam);
    assert!(!m.orbiting() && !m.moving());
    assert!(!m.step(&mut cam, Instant::now(), false));
    assert_eq!(cam, at);
}

#[test]
fn a_view_step_drops_a_flight_and_an_orbit_but_a_wheel_zoom_eases_on() {
    let mut cam = Camera { distance: 50.0, ..Default::default() };
    let mut m = Motion::default();
    m.zoom(&cam, glam::Vec3::ZERO, 0.4, |_| false);
    m.orbit_about(&cam, glam::Vec3::new(3.0, 0.0, 0.0), glam::Vec2::new(80.0, 0.0), 700.0);
    let to = Camera { yaw: cam.yaw + 0.3, ..cam.clone() };
    m.turned(&cam, &to, None);
    cam = to;
    assert!(!m.orbiting() && m.heading().is_none());
    assert!(m.moving(), "the zoom goes on");
    let (before, yaw) = (cam.distance, cam.yaw);
    let t0 = Instant::now();
    let mut frames = 0;
    while m.step(&mut cam, t0 + Duration::from_micros(16_667 * frames), false) {
        frames += 1;
        assert!(frames < 600);
    }
    assert!(cam.distance < before, "{} vs {before}", cam.distance);
    assert!((cam.yaw - yaw).abs() < 1e-6, "the step's turn stays");
}

#[test]
fn a_two_finger_scroll_pan_keeps_its_grabbed_point_under_the_fingers_whatever_its_depth() {
    let mut cam = Camera { distance: 50.0, ..Default::default() };
    let size = glam::Vec2::new(800.0, 600.0);
    let fwd = (cam.target - cam.eye()).normalize();
    let grab = cam.target + fwd * 30.0 + glam::Vec3::new(2.0, 0.0, 1.0);
    let at = cam.pixel(grab, size).unwrap();
    let mut m = Motion::default();
    assert!(!m.scroll_held(&cam));
    m.scroll_pan(&cam, at, glam::Vec2::new(40.0, -10.0), size, Some(grab));
    assert!(m.scroll_held(&cam));
    m.scroll_pan(&cam, at + glam::Vec2::new(500.0, 0.0), glam::Vec2::new(25.0, 30.0), size, None);
    m.step(&mut cam, Instant::now(), true);
    let now = cam.pixel(grab, size).unwrap();
    assert!(now.abs_diff_eq(at + glam::Vec2::new(65.0, 20.0), 0.05), "{now} vs {}", at + glam::Vec2::new(65.0, 20.0));
    assert!(!m.scroll_held(&cam), "the swipe settled, the next grabs afresh");
}

#[test]
fn a_scroll_after_a_drag_pan_grabs_afresh() {
    let cam = Camera { distance: 50.0, ..Default::default() };
    let size = glam::Vec2::new(800.0, 600.0);
    let mut m = Motion::default();
    m.pan_to(&cam, glam::Vec3::ZERO, glam::Vec2::new(410.0, 300.0), size);
    assert!(!m.scroll_held(&cam));
}

#[test]
fn a_flight_keeps_to_the_content_limits_on_every_frame() {
    let _b =
        crate::viewport::clip::tests::Boxes::set(vec![(Vec3::new(30.0, -70.0, 12.0), Vec3::new(130.0, 30.0, 112.0))]);
    crate::viewport::clip::set_view_height(1000.0);
    let (lo, hi) = (crate::viewport::clip::min_distance(), crate::viewport::clip::max_distance());
    let start = Camera { target: Vec3::new(84.0, -22.0, 60.0), yaw: 0.7, pitch: 0.4, distance: 300.0 };
    for (goal, lands) in [(1e5, hi), (lo * 0.25, lo), (420.0, 420.0)] {
        let mut cam = start.clone();
        let mut to = start.clone();
        to.yaw += 1.3;
        to.distance = goal;
        let mut m = Motion::default();
        m.fly(&mut cam, to, false);
        let t0 = Instant::now();
        let mut i = 0;
        while m.step(&mut cam, t0 + Duration::from_micros(16_667 * i), false) {
            assert!((lo..=hi).contains(&cam.distance), "{goal}: frame {i} at {}", cam.distance);
            i += 1;
        }
        assert!(i > 3, "{goal}: it flew over {i} frames");
        assert_eq!(cam.distance, lands, "{goal}");
    }
}
