use super::*;

#[test]
fn an_eased_orbit_holds_its_pivot_on_every_frame() {
    let size = glam::Vec2::new(1000.0, 700.0);
    let mut cam = Camera { target: glam::Vec3::new(5.0, -3.0, 2.0), distance: 80.0, ..Default::default() };
    let pivot = glam::Vec3::new(30.0, 12.0, -6.0);
    let at = cam.pixel(pivot, size).unwrap();
    let mut m = Motion::default();
    m.smooth = Some(SMOOTH_TIME);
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
    m.smooth = Some(SMOOTH_TIME);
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
    m.smooth = Some(SMOOTH_TIME);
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

const FRAME: Duration = Duration::from_micros(16_667);

fn steps(m: &mut Motion, cam: &mut Camera, look: Option<&snap::Look>, reduce: bool, most: usize) -> usize {
    let t0 = Instant::now();
    for i in 0..most {
        if !m.step_looking(cam, t0 + FRAME * i as u32, reduce, look) {
            return i;
        }
    }
    most
}

fn direct() -> Motion {
    Motion { smooth: Some(0.0), ..Default::default() }
}

fn view_look<'a>(depth: &'a dyn Fn(&Camera, glam::Vec2) -> Option<f32>) -> snap::Look<'a> {
    snap::Look {
        size: glam::Vec2::new(1200.0, 800.0),
        depth_under: depth,
        budget: snap::RAY_BUDGET,
        now: &Instant::now,
    }
}

#[test]
fn with_no_smoothing_orbit_and_pan_follow_the_hand_on_the_next_frame() {
    let size = glam::Vec2::new(1200.0, 800.0);
    let start = Camera { target: Vec3::new(2.0, 1.0, 0.0), distance: 50.0, ..Default::default() };
    let pivot = Vec3::new(10.0, 0.0, 3.0);
    let (mut cam, mut want) = (start.clone(), start.clone());
    let mut m = direct();
    m.orbit_about(&cam, pivot, glam::Vec2::new(90.0, 30.0), size.y);
    want.orbit_about(pivot, glam::Vec2::new(90.0, 30.0), size.y);
    assert!(m.step(&mut cam, Instant::now(), false));
    assert_eq!(cam, want);
    assert!(!m.moving());

    let grab = Vec3::new(1.0, 2.0, 3.0);
    let cursor = cam.pixel(grab, size).unwrap() + glam::Vec2::new(-140.0, 60.0);
    m.pan_to(&cam, grab, cursor, size);
    m.step(&mut cam, Instant::now(), false);
    assert!(cam.pixel(grab, size).unwrap().distance(cursor) < 0.01);
    assert!(!m.moving());
}

#[test]
fn a_flicked_orbit_glides_on_decaying_and_stops_under_half_a_pixel() {
    let height = 800.0;
    let mut cam = Camera::default();
    let yaw0 = cam.yaw;
    let mut m = direct();
    let speed = glam::Vec2::new(2000.0, 0.0);
    assert!(m.glide(&cam, Glide::Orbit { pivot: cam.target, height }, speed, false));
    assert!(m.orbiting());
    let (t0, mut last_step, mut frames) = (Instant::now(), f32::INFINITY, 0);
    loop {
        let before = cam.yaw;
        if !m.step(&mut cam, t0 + FRAME * frames, false) {
            break;
        }
        let turned = (cam.yaw - before).abs();
        assert!(turned <= last_step + 1e-7, "frame {frames} turned more than the one before");
        last_step = turned;
        frames += 1;
        assert!(frames < 200);
    }
    assert!(!m.gliding());
    // ln(2000 * 0.22 / 0.5) time constants of 0.22 s at 60 frames a second.
    assert!((80..100).contains(&frames), "{frames}");
    let px = (cam.yaw - yaw0).abs() * height / std::f32::consts::TAU;
    let whole = speed.x * GLIDE_S;
    assert!(px < whole && px > whole - 1.0, "{px} of {whole}");
}

#[test]
fn a_flicked_pan_glides_and_a_slow_release_stops_dead() {
    let size = glam::Vec2::new(1200.0, 800.0);
    let mut cam = Camera::default();
    let grab = cam.target;
    let at = cam.pixel(grab, size).unwrap();
    let mut m = direct();
    let slow = glam::Vec2::new(GLIDE_MIN_SPEED * 0.9, 0.0);
    assert!(!m.glide(&cam, Glide::Pan { grab, cursor: at, size }, slow, false));
    assert!(!m.moving());
    assert!(m.glide(&cam, Glide::Pan { grab, cursor: at, size }, glam::Vec2::new(0.0, 900.0), false));
    steps(&mut m, &mut cam, None, false, 200);
    let moved = cam.pixel(grab, size).unwrap() - at;
    assert!(moved.x.abs() < 0.01 && (moved.y - 900.0 * GLIDE_S).abs() < 1.0, "{moved}");
}

#[test]
fn a_press_or_reduced_motion_stops_a_glide() {
    let mut cam = Camera::default();
    let start = cam.clone();
    let mut m = direct();
    let kind = Glide::Orbit { pivot: cam.target, height: 800.0 };
    assert!(m.glide(&cam, kind, glam::Vec2::new(3000.0, 0.0), false));
    assert_eq!(steps(&mut m, &mut cam, None, true, 10), 0);
    assert_eq!(cam, start);
    assert!(!m.glide(&cam, kind, glam::Vec2::new(3000.0, 0.0), true));
    assert!(m.glide(&cam, kind, glam::Vec2::new(3000.0, 0.0), false));
    m.step(&mut cam, Instant::now(), false);
    m.halt_orbit(&cam);
    assert!(!m.moving());
}

#[test]
fn a_wheel_zoom_eases_briefly_when_the_hand_is_followed() {
    let depth = |_: &Camera, _: glam::Vec2| None;
    let look = view_look(&depth);
    let mut cam = Camera { distance: 100.0, ..Default::default() };
    let mut m = direct();
    m.zoom(&cam, cam.target, zoom_log(100.0), |_| true);
    let t0 = Instant::now();
    m.step_looking(&mut cam, t0, false, Some(&look));
    let goal = 100.0 * (-zoom_log(100.0)).exp();
    assert!(cam.distance > goal + 1.0, "the first frame does not jump: {}", cam.distance);
    let frames = 1 + steps(&mut m, &mut cam, Some(&look), false, 100);
    assert!((cam.distance - goal).abs() < 1e-3 * goal);
    // About 0.2 s at 60 frames a second, from a 17% notch to half a pixel.
    assert!((5..16).contains(&frames), "{frames}");
}

#[test]
fn classic_smoothing_settles_once_under_half_a_pixel_not_on_time() {
    let depth = |_: &Camera, _: glam::Vec2| None;
    let look = view_look(&depth);
    let orbit = |look: Option<&snap::Look>| {
        let mut cam = Camera { distance: 60.0, ..Default::default() };
        let mut m = Motion { smooth: Some(SMOOTH_TIME), ..Default::default() };
        m.orbit_about(&cam, cam.target, glam::Vec2::new(12.0, 0.0), 800.0);
        let frames = steps(&mut m, &mut cam, look, false, 400);
        (frames, cam)
    };
    let (by_time, _) = orbit(None);
    let (by_pixel, cam) = orbit(Some(&look));
    let mut want = Camera { distance: 60.0, ..Default::default() };
    want.orbit_about(want.target, glam::Vec2::new(12.0, 0.0), 800.0);
    assert_eq!(cam, want, "it lands on the goal");
    assert!(by_pixel * 4 < by_time * 3, "{by_pixel} frames by pixel, {by_time} by time");
    assert!(by_pixel < 34, "{by_pixel}");
}
