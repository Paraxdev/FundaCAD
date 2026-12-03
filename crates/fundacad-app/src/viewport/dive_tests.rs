//! The dive into a box as FundaCAD 1's default navigator makes it (scratchpad trace fc1_dive.py, zoom.test.ts): the
//! wheel stops minDistance short of the face under the cursor, then a right drag about that face turns the eye in.

use glam::{Vec2, Vec3};

use super::kit::{contains, Box3, Sim, UNIT_BOX};
use super::Kind;
use crate::viewport::camera::Camera;
use crate::viewport::clip;

const BIG: Box3 = (Vec3::ZERO, Vec3::splat(100.0));
const FAR: Box3 = (Vec3::new(130.0, -40.0, 25.0), Vec3::new(190.0, -5.0, 45.0));
const SIZE: Vec2 = Vec2::new(1500.0, 1000.0);

struct Dive {
    sim: Sim,
    at: Vec2,
    /// The worst any notch's anchor strayed from the cursor pixel over the frame after it.
    drift: f32,
}

/// 300 notches at `face`, one a frame, checking every frame that the eye stays out and never backs off.
fn dive(bx: Box3, cam: Camera, face: Vec3, outward: Vec3) -> Dive {
    let mut sim = Sim::new(vec![bx], cam, SIZE);
    let at = sim.pixel(face).unwrap();
    let (mut drift, mut last) = (0f32, f32::INFINITY);
    for i in 0..300 {
        let a = sim.wheel(at, 100.0);
        sim.frame();
        let eye = sim.cam.eye();
        let gap = (eye - face).dot(outward);
        assert!(!contains(bx, eye) && gap > 0.0, "notch {i}: eye {eye} passed the face");
        assert!(gap <= last, "notch {i}: the gap grew from {last} to {gap}");
        last = gap;
        drift = drift.max((sim.pixel(a.point).unwrap() - at).length());
    }
    sim.settle();
    Dive { sim, at, drift }
}

fn square_on() -> Dive {
    let cam =
        Camera { target: Vec3::new(50.0, 50.0, 50.0), yaw: -std::f32::consts::FRAC_PI_2, pitch: 0.0, distance: 220.0 };
    dive(BIG, cam, Vec3::new(60.0, 0.0, 40.0), -Vec3::Y)
}

fn slanted_far() -> Dive {
    let cam = Camera { target: Vec3::new(160.0, -22.5, 35.0), yaw: 0.6, pitch: 0.35, distance: 150.0 };
    dive(FAR, cam, Vec3::new(190.0, -29.5, 37.0), Vec3::X)
}

fn slanted_unit() -> Dive {
    let cam = Camera { target: Vec3::new(2.0, -1.0, 9.0), yaw: -1.2, pitch: 0.45, distance: 130.0 };
    dive(UNIT_BOX, cam, Vec3::new(5.0, -15.0, 10.0), -Vec3::Y)
}

fn wall_gap((lo, hi): Box3, p: Vec3) -> f32 {
    (p - lo).min(hi - p).min_element()
}

#[test]
fn three_hundred_notches_never_pass_the_surface() {
    let cases: [(fn() -> Dive, Vec3, Vec3); 2] =
        [(slanted_unit, Vec3::new(5.0, -15.0, 10.0), -Vec3::Y), (slanted_far, Vec3::new(190.0, -29.5, 37.0), Vec3::X)];
    for (make, face, outward) in cases {
        let d = make();
        let gap = (d.sim.cam.eye() - face).dot(outward);
        let least = clip::min_distance();
        assert!(gap >= least * 0.5 && gap < least * 4.0, "gap {gap}, least {least}");
        // One f32 step of a 20 mm coordinate is 0.05 px at the floor, so the anchor holds within a few of them.
        assert!(d.drift < 0.25, "the anchor strayed {} px off its pixel", d.drift);
    }
}

#[test]
fn the_dive_stops_at_fundacad_1s_least_distance_and_a_wheel_there_does_not_crawl() {
    let mut d = square_on();
    // fc1_dive.py: ten f32 steps of 100 mm a pixel at 1000 px and 45 degrees.
    assert!((clip::min_distance() - 0.071_95).abs() < 1e-5, "{}", clip::min_distance());
    let rest = d.sim.cam.eye();
    assert!((-rest.y - 0.071_95).abs() < 0.03, "eye {rest}");
    for _ in 0..20 {
        d.sim.wheel(d.at, 100.0);
        d.sim.frame();
    }
    d.sim.settle();
    assert!(d.sim.cam.eye().distance(rest) < 1e-5, "crawled from {rest} to {}", d.sim.cam.eye());
}

#[test]
fn a_right_drag_about_the_face_turns_the_eye_into_the_box() {
    let inside: Vec<bool> = [0.0, 125.0, 240.0, 260.0, 300.0]
        .iter()
        .map(|px| {
            let mut d = square_on();
            d.sim.drag(d.at, Vec2::new(*px, 0.0));
            contains(BIG, d.sim.cam.eye())
        })
        .collect();
    assert_eq!(inside, vec![false, false, false, true, true]);

    let mut d = square_on();
    d.sim.drag(d.at, Vec2::new(260.0, 0.0));
    let eye = d.sim.cam.eye();
    assert!(d.sim.near() < wall_gap(BIG, eye), "near {} cuts the wall {} away", d.sim.near(), wall_gap(BIG, eye));
}

#[test]
fn a_slanted_face_takes_the_drag_its_angle_needs() {
    let d = slanted_far();
    let off = d.sim.cam.eye() - Vec3::new(190.0, -29.5, 37.0);
    // The eye's side of x = 190 flips once a yaw of 2 pi per view height turns its bearing past -90 degrees.
    let needed = (off.y.atan2(off.x) + std::f32::consts::FRAC_PI_2) / std::f32::consts::TAU * SIZE.y;
    let inside: Vec<bool> = [needed - 15.0, needed + 15.0]
        .iter()
        .map(|px| {
            let mut d = slanted_far();
            d.sim.drag(d.at, Vec2::new(*px, 0.0));
            contains(FAR, d.sim.cam.eye())
        })
        .collect();
    assert_eq!(inside, vec![false, true], "needed {needed} px");
}

fn inside() -> Sim {
    let mut d = square_on();
    d.sim.drag(d.at, Vec2::new(300.0, 0.0));
    assert!(contains(BIG, d.sim.cam.eye()));
    d.sim
}

/// Left of the view, past the face just crossed, a ray from inside meets the wall at x = 100.
const TO_FAR_WALL: Vec2 = Vec2::new(100.0, 500.0);

#[test]
fn a_wheel_from_inside_anchors_on_the_far_wall_and_stops_short_of_it() {
    let mut sim = inside();
    let anchor = sim.wheel(TO_FAR_WALL, 100.0);
    assert_eq!(anchor.kind, Kind::Model);
    assert!((anchor.point.x - 100.0).abs() < 1e-3 && anchor.depth > 30.0, "{anchor:?}");
    for _ in 0..300 {
        sim.wheel(TO_FAR_WALL, 100.0);
        sim.frame();
        assert!(contains(BIG, sim.cam.eye()), "left the box at {}", sim.cam.eye());
    }
    sim.settle();
    let gap = 100.0 - sim.cam.eye().x;
    assert!(gap >= clip::min_distance() * 0.5 && gap < 1.0, "gap {gap}");
}

#[test]
fn a_wheel_out_from_inside_leaves_the_box() {
    let mut sim = inside();
    for _ in 0..40 {
        sim.wheel(TO_FAR_WALL, -100.0);
        sim.frame();
    }
    sim.settle();
    assert!(!contains(BIG, sim.cam.eye()), "still in at {}", sim.cam.eye());
}

fn on_unit_face(p: Vec3) -> bool {
    (p.y + 15.0).abs() < 1e-3 || (p.z - 20.0).abs() < 1e-3 || (p.x - 20.0).abs() < 1e-3
}

/// zoom.test.ts "re-seats the target at the anchor's depth".
#[test]
fn a_wheel_that_comes_to_rest_seats_the_target_on_the_surface_at_the_centre() {
    let cam = Camera { target: Vec3::new(2.0, -1.0, 9.0), yaw: -1.2, pitch: 0.45, distance: 130.0 };
    let mut sim = Sim::new(vec![UNIT_BOX], cam, SIZE);
    let at = sim.pixel(Vec3::new(-5.0, -15.0, 5.0)).unwrap();
    sim.wheel(at, 100.0);
    while sim.frame() {}
    assert!(sim.motion.rest_due());
    assert!(!on_unit_face(sim.cam.target), "the wheel alone leaves the target off the surface: {}", sim.cam.target);
    let before = sim.cam.clone();
    assert!(sim.rest());
    assert!(on_unit_face(sim.cam.target), "{}", sim.cam.target);
    assert!(sim.cam.eye().abs_diff_eq(before.eye(), 1e-3), "the image moved");
    assert_eq!((sim.cam.yaw, sim.cam.pitch), (before.yaw, before.pitch));
    assert!(!sim.motion.rest_due() && !sim.rest(), "a second rest moves nothing");
}

/// DESIGN.md 1.5: an orbit about a far pivot that ends 0.08 mm from a face leaves near fitted to 50 mm, clipping the
/// face, until the rest reseat brings the target onto it.
#[test]
fn an_orbit_that_rests_close_to_a_face_stops_clipping_it() {
    let cam =
        Camera { target: Vec3::new(3.0, 34.92, 9.0), yaw: -std::f32::consts::FRAC_PI_2, pitch: 0.0, distance: 50.0 };
    let mut sim = Sim::new(vec![UNIT_BOX], cam, SIZE);
    let pivot = sim.cam.target;
    for d in [6.0, -6.0] {
        sim.motion.orbit_about(&sim.cam, pivot, Vec2::new(d, 0.0), SIZE.y);
        while sim.frame() {}
    }
    let gap = -15.0 - sim.cam.eye().y;
    assert!((gap - 0.08).abs() < 1e-3, "the eye is back 0.08 mm before the face: {}", sim.cam.eye());
    assert!(sim.near() > gap, "near {} clips the face {gap} away", sim.near());
    assert!(sim.rest());
    assert!((sim.cam.target.y + 15.0).abs() < 1e-3 && (sim.cam.distance - gap).abs() < 1e-3, "{:?}", sim.cam);
    assert!(sim.near() < gap, "near {} still clips the face {gap} away", sim.near());
}
