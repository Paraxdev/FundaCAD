//! From FundaCAD 1's tests/viewport/navigator/zoomSnap.test.ts.

use std::cell::Cell;
use std::time::{Duration, Instant};

use glam::{Vec2, Vec3};

use super::*;
use crate::viewport::anchor::kit::{Box3, Sim};
use crate::viewport::camera::{fov_y, Camera};

const SIZE: Vec2 = Vec2::new(800.0, 600.0);

fn slanted() -> Camera {
    Camera { target: Vec3::new(130.0, -40.0, 25.0), yaw: 0.6, pitch: 0.35, distance: 400.0 }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1e-6)
}

/// A point at `depth` along the view axis under the view's `ndc`.
fn under(cam: &Camera, ndc: Vec2, depth: f32) -> Vec3 {
    let (o, d) = cam.nav_ray(ndc, SIZE.x / SIZE.y);
    let fwd = (cam.target - cam.eye()).normalize();
    o + d * ((depth - cam.depth(o)) / d.dot(fwd))
}

#[test]
fn snap_log_is_the_threshold_over_the_frame_radius_shrunk_by_anchor_over_nearest_depth() {
    let cam = slanted();
    let a = cam.target;
    let got = [
        zoom_snap_log(&cam, SIZE, a, Some(400.0), false),
        zoom_snap_log(&cam, SIZE, a, Some(100.0), false),
        zoom_snap_log(&cam, SIZE, a, Some(1600.0), false),
        zoom_snap_log(&cam, SIZE, a, Some(1.0), true),
        zoom_snap_log(&cam, SIZE, a, None, false),
    ];
    let want = [2e-4, 5e-5, 2e-4, 2e-4, 2e-4];
    assert!(got.iter().zip(want).all(|(g, w)| close(*g, w)), "{got:?}");
}

#[test]
fn snap_log_measures_from_the_anchors_pixel_so_a_corner_has_further_to_reach() {
    let cam = slanted();
    let corner = under(&cam, Vec2::new(-1.0, 1.0), 300.0);
    let at = cam.pixel(corner, SIZE).unwrap();
    assert!(at.abs().max_element() < 0.05, "{at}");
    let got =
        [zoom_snap_log(&cam, SIZE, corner, Some(300.0), false), zoom_snap_log(&cam, SIZE, corner, Some(75.0), false)];
    assert!(close(got[0], 1e-4) && (got[1] - 2.5e-5).abs() < 1e-9, "{got:?}");
}

#[test]
fn nearest_bound_takes_the_rays_the_anchor_the_outside_boxes_and_a_trusted_share_inside() {
    let nan = f32::NAN;
    let got = [
        nearest_bound(Some(300.0), 300.0, false, 1000.0),
        nearest_bound(Some(300.0), 900.0, false, 1000.0),
        nearest_bound(Some(4000.0), 4000.0, false, 1000.0),
        nearest_bound(None, 1000.0, false, 1000.0),
        nearest_bound(Some(800.0), 200.0, false, 1000.0),
        nearest_bound(Some(800.0), 50.0, false, 1000.0),
        nearest_bound(Some(800.0), nan, true, 1000.0),
        nearest_bound(None, nan, true, 1000.0),
        nearest_bound(Some(800.0), 50.0, true, 1000.0),
        nearest_bound(Some(800.0), 300.0, true, 1000.0),
        nearest_bound(Some(800.0), nan, false, 1000.0),
        nearest_bound(None, nan, false, 1000.0),
    ];
    let want = [300.0, 300.0, 1000.0, 1000.0, 200.0, 50.0, 100.0, 125.0, 50.0, 100.0, 800.0];
    let mut expected: Vec<Option<f32>> = want.into_iter().map(Some).collect();
    expected.push(None);
    assert_eq!(got.to_vec(), expected);
}

#[test]
fn parts_floor_skips_the_box_holding_the_eye_and_bounds_by_the_others() {
    let cam = slanted();
    let eye = cam.eye();
    let around: Box3 = (eye - Vec3::new(30.0, 20.0, 10.0), eye + Vec3::new(10.0, 25.0, 15.0));
    let ahead = under(&cam, Vec2::new(0.2, -0.1), 250.0);
    let wall: Box3 = (ahead - Vec3::new(40.0, 35.0, 20.0), ahead + Vec3::new(45.0, 30.0, 25.0));
    let aspect = SIZE.x / SIZE.y;
    let seen = |parts: &[Box3]| clip::seen_near_depth(&cam, aspect, fov_y(), parts);
    let (none, one, many) = (
        parts_floor(&cam, aspect, &[]),
        parts_floor(&cam, aspect, &[wall]),
        parts_floor(&cam, aspect, &[around, wall]),
    );
    assert!(none.0.is_nan() && !none.1);
    assert_eq!(one, (seen(&[wall]), false));
    assert_eq!(many, (seen(&[wall]), true));
    assert!(one.0 > 150.0 && one.0 < 250.0, "{one:?}");
}

/// A look over `boxes` from `cam`, counting rays, on a clock that moves `cost` a ray.
struct Bench {
    boxes: Vec<Box3>,
    rays: Cell<usize>,
    clock: Cell<Instant>,
    cost: Duration,
}

impl Bench {
    fn new(boxes: Vec<Box3>, cost: Duration) -> Self {
        Self { boxes, rays: Cell::new(0), clock: Cell::new(Instant::now()), cost }
    }

    fn advance(&self, s: &mut NearestSweep, cam: &Camera, budget: Duration, left: usize) -> bool {
        let depth_under = |c: &Camera, at: Vec2| {
            self.rays.set(self.rays.get() + 1);
            self.clock.set(self.clock.get() + self.cost);
            let (o, d) = c.nav_ray(Vec2::new(at.x / SIZE.x * 2.0 - 1.0, 1.0 - at.y / SIZE.y * 2.0), SIZE.x / SIZE.y);
            let t =
                self.boxes.iter().filter_map(|b| crate::viewport::anchor::kit::ray_box(o, d, *b)).reduce(f32::min)?;
            Some(c.depth(o + d * t))
        };
        let now = || self.clock.get();
        s.advance(cam, &Look { size: SIZE, depth_under: &depth_under, budget, now: &now }, || left)
    }
}

const ALL: Duration = Duration::from_secs(3600);

#[test]
fn a_sweep_finds_the_surface_in_view_and_none_with_nothing_in_view() {
    let cam = slanted();
    let far = under(&cam, Vec2::new(0.1, -0.2), 900.0);
    let wall: Box3 = (far - Vec3::new(200.0, 180.0, 190.0), far + Vec3::new(210.0, 170.0, 200.0));
    let mut found = Vec::new();
    for boxes in [vec![], vec![wall]] {
        let b = Bench::new(boxes, Duration::ZERO);
        let mut s = NearestSweep::new(0.0, 0.0, true);
        assert!(b.advance(&mut s, &cam, ALL, 0));
        assert_eq!(b.rays.get(), 45);
        found.push(s.nearest());
    }
    assert_eq!(found[0], None);
    assert!(found[1].is_some_and(|d| d > 500.0 && d < 900.0), "{found:?}");
}

#[test]
fn a_sweep_sees_a_bar_50_px_wide_wherever_it_stands_either_way_up() {
    let cam = Camera {
        target: Vec3::new(37.0, 820.0, -12.0),
        yaw: -std::f32::consts::FRAC_PI_2,
        pitch: 0.0,
        distance: 1000.0,
    };
    let eye = cam.eye();
    let depth = 500.0;
    let per_px = 2.0 * depth * (fov_y() * 0.5).tan() / SIZE.y;
    let wall: Box3 = (Vec3::new(-5000.0, eye.y + 1000.0, -5000.0), Vec3::new(5000.0, eye.y + 1100.0, 5000.0));
    let mut missed = Vec::new();
    for across in [true, false] {
        let span = if across { SIZE.x } else { SIZE.y };
        let mut at = 0.0;
        while at + 50.0 <= span {
            let (lo, hi) = ((at - span / 2.0) * per_px, (at + 50.0 - span / 2.0) * per_px);
            let bar: Box3 = if across {
                (Vec3::new(eye.x + lo, eye.y + depth, -5000.0), Vec3::new(eye.x + hi, eye.y + depth + 1.0, 5000.0))
            } else {
                (Vec3::new(-5000.0, eye.y + depth, eye.z - hi), Vec3::new(5000.0, eye.y + depth + 1.0, eye.z - lo))
            };
            let b = Bench::new(vec![wall, bar], Duration::ZERO);
            let mut s = NearestSweep::new(0.0, 0.0, true);
            b.advance(&mut s, &cam, ALL, 0);
            if s.nearest().is_none_or(|d| (d - depth).abs() > 1e-3) {
                missed.push((across, at));
            }
            at += 10.0;
        }
    }
    assert_eq!(missed, vec![]);
}

#[test]
fn a_sweep_casts_at_least_one_ray_and_stops_when_its_budget_is_spent() {
    let cam = slanted();
    let b = Bench::new(vec![(Vec3::splat(-50.0), Vec3::splat(60.0))], Duration::from_micros(700));
    let mut s = NearestSweep::new(0.0, 0.0, true);
    let zero = b.advance(&mut s, &cam, Duration::ZERO, 1000);
    let after_zero = b.rays.get();
    let two_ms = b.advance(&mut s, &cam, Duration::from_millis(2), 1000);
    assert_eq!((zero, after_zero, two_ms, b.rays.get()), (false, 1, false, 4));
}

#[test]
fn a_sweep_casts_nothing_when_an_earlier_looks_pace_could_not_finish_in_time() {
    let cam = slanted();
    let b = Bench::new(vec![], Duration::ZERO);
    let (mut late, mut in_time) = (NearestSweep::new(0.0, 1.0, true), NearestSweep::new(0.0, 1.0, true));
    let answers = [b.advance(&mut late, &cam, Duration::ZERO, 44), b.advance(&mut late, &cam, Duration::ZERO, 1000)];
    let rays = b.rays.get();
    let third = b.advance(&mut in_time, &cam, Duration::ZERO, 45);
    assert_eq!((answers, rays, third, b.rays.get()), ([false, false], 0, false, 1));
}

#[test]
fn a_late_pace_from_an_earlier_model_costs_one_frame_and_gives_up_only_if_that_frame_is_late() {
    let cam = slanted();
    let b = Bench::new(vec![], Duration::ZERO);
    let mut slow_still = NearestSweep::new(0.0, 1.0, false);
    let mut quick_now = NearestSweep::new(0.0, 1.0, false);
    let z = Duration::ZERO;
    let mut answers = vec![b.advance(&mut slow_still, &cam, z, 43), b.advance(&mut slow_still, &cam, z, 43)];
    let rays = b.rays.get();
    answers.push(b.advance(&mut quick_now, &cam, z, 44));
    answers.push(b.advance(&mut quick_now, &cam, z, 44));
    assert_eq!((answers, rays, slow_still.pace(), b.rays.get() - rays), (vec![false; 4], 1, 1.0, 2));
}

/// A wheel notch on a slanted box, then frames until the view stops: the rays each frame casts.
fn notch(looks: bool, cost: Duration) -> (Sim, Vec<usize>) {
    let bx: Box3 = (Vec3::new(130.0, -40.0, 25.0), Vec3::new(190.0, -5.0, 45.0));
    let cam = Camera { target: Vec3::new(160.0, -22.5, 35.0), yaw: 0.6, pitch: 0.35, distance: 150.0 };
    let mut sim = Sim::new(vec![bx], cam, SIZE);
    (sim.looks, sim.ray_cost) = (looks, cost);
    let rays = wheel(&mut sim, 120.0);
    (sim, rays)
}

fn wheel(sim: &mut Sim, px: f32) -> Vec<usize> {
    sim.wheel(Vec2::new(430.0, 280.0), px).unwrap();
    sim.rays.set(0);
    let mut rays = Vec::new();
    while sim.frame() {
        rays.push(sim.rays.replace(0));
        assert!(rays.len() < 2000);
    }
    rays
}

#[test]
fn a_notch_lands_well_before_the_springs_own_rest_on_the_same_pose() {
    let (snapped, rays) = notch(true, Duration::ZERO);
    let (spring, none) = notch(false, Duration::ZERO);
    let (a, b) = (&snapped.cam, &spring.cam);
    assert!(rays.len() + 5 < none.len(), "{} {}", rays.len(), none.len());
    assert_eq!((rays.iter().sum::<usize>(), rays.iter().max(), none.iter().sum::<usize>()), (45, Some(&45), 0));
    assert!((a.distance / b.distance - 1.0).abs() < 1e-5, "{a:?} {b:?}");
    assert!((a.target - b.target).length() < 1e-4 * a.distance, "{a:?} {b:?}");
    assert_eq!((a.yaw, a.pitch), (b.yaw, b.pitch));
}

#[test]
fn a_sweep_spreads_costly_rays_over_frames_within_its_budget_and_still_lands_early() {
    let (_, rays) = notch(true, Duration::from_micros(900));
    let (_, none) = notch(false, Duration::ZERO);
    let cast: Vec<usize> = rays.iter().copied().filter(|r| *r > 0).collect();
    // The half pixel settle can land the zoom before the sweep has cast all 45.
    assert!(cast.iter().sum::<usize>() <= 45);
    assert!(cast.len() >= 5 && cast.iter().all(|r| *r <= 3), "{cast:?}");
    assert!(rays.len() < none.len(), "{} {}", rays.len(), none.len());
}

#[test]
fn a_sweep_gives_up_on_a_slow_model_casts_none_later_and_one_frame_once_the_model_changes() {
    let (mut sim, first) = notch(true, Duration::from_millis(20));
    let (_, none) = notch(false, Duration::ZERO);
    let cast = first.iter().sum::<usize>();
    assert!(cast > 1 && cast < 45 && first.iter().all(|r| *r <= 1), "{first:?}");
    assert!(first.len() < none.len(), "the half pixel settle lands it all the same");
    let later = wheel(&mut sim, -120.0).iter().sum::<usize>();
    sim.motion.new_content();
    let changed = wheel(&mut sim, 120.0).iter().sum::<usize>();
    assert_eq!((later, changed), (0, 1));
}
#[test]
fn a_zoom_casts_nothing_while_an_orbit_moves_the_view() {
    let (mut sim, _) = notch(false, Duration::ZERO);
    sim.looks = true;
    sim.wheel(Vec2::new(430.0, 280.0), 120.0).unwrap();
    sim.rays.set(0);
    let pivot = sim.cam.target;
    for _ in 0..40 {
        sim.motion.orbit_about(&sim.cam.clone(), pivot, Vec2::new(3.0, 1.0), SIZE.y);
        sim.frame();
    }
    assert_eq!(sim.rays.get(), 0);
}
