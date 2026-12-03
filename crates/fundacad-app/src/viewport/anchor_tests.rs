use glam::{Vec2, Vec3};

use super::kit::{Sim, UNIT_BOX};
use super::{box_entry, ground, ring, Anchor, Kind};
use crate::viewport::camera::Camera;
use crate::viewport::clip::ortho_back;
use crate::viewport::display::set_sketch_flat;

#[test]
fn the_probe_rings_are_sixteen_inner_first() {
    let r: Vec<Vec2> = ring().collect();
    assert_eq!(r.len(), 16);
    assert!(r[..8].iter().all(|p| (p.length() - 0.08).abs() < 1e-6));
    assert!(r[8..].iter().all(|p| (p.length() - 0.2).abs() < 1e-6));
    let turned = r[8].y.atan2(r[8].x);
    assert!((turned - std::f32::consts::FRAC_PI_8).abs() < 1e-6);
}

#[test]
fn a_ray_enters_a_box_on_its_near_side() {
    let b = (Vec3::new(-3.0, 1.0, 2.0), Vec3::new(4.0, 6.0, 5.0));
    let o = Vec3::new(0.5, 3.0, 12.0);
    let d = Vec3::new(0.1, -0.05, -1.0).normalize();
    let t = box_entry(o, d, b).unwrap();
    assert!(((o + d * t).z - 5.0).abs() < 1e-5);
    assert_eq!(box_entry(Vec3::new(9.0, 3.0, 12.0), d, b), None);
    assert_eq!(box_entry(Vec3::new(0.5, 3.0, 3.0), d, b), None, "a ray starting inside does not enter");
    assert_eq!(box_entry(o, -d, b), None, "nor one pointing away");
}

fn slanted() -> Sim {
    let cam = Camera { target: Vec3::new(2.0, -1.0, 9.0), yaw: -1.2, pitch: 0.45, distance: 130.0 };
    Sim::new(vec![UNIT_BOX], cam, Vec2::new(800.0, 600.0))
}

#[test]
fn a_wheel_over_the_model_anchors_on_the_face_under_the_cursor() {
    let sim = slanted();
    let face = Vec3::new(5.0, -15.0, 10.0);
    let at = sim.pixel(face).unwrap();
    let a = sim.ctx(|c| c.zoom_anchor(at));
    assert_eq!(a.kind, Kind::Model);
    assert!(a.point.distance(face) < 1e-3, "{a:?}");
    assert!((a.depth - sim.cam.depth(face)).abs() < 1e-3);
}

#[test]
fn with_nothing_to_take_hold_of_the_anchor_is_the_target_depth_under_the_cursor() {
    let cam = Camera { target: Vec3::new(2.0, -1.0, 9.0), yaw: -1.2, pitch: 0.45, distance: 130.0 };
    let sim = Sim::new(vec![], cam, Vec2::new(800.0, 600.0));
    let at = Vec2::new(530.0, 170.0);
    let a = sim.ctx(|c| c.zoom_anchor(at));
    assert_eq!(a.kind, Kind::Target);
    assert!((a.depth - 130.0).abs() < 1e-3, "{a:?}");
    assert!(sim.pixel(a.point).unwrap().distance(at) < 0.05, "{a:?}");
}

/// zoom.test.ts:97: looking nearly level, the ground far off under the horizon is not what the zoom aims at.
#[test]
fn over_empty_ground_looking_level_the_anchor_stays_within_two_eye_distances() {
    let cam = Camera { target: Vec3::new(12.0, -7.0, 10.0), yaw: 0.3, pitch: 0.02, distance: 130.0 };
    let mut sim = Sim::new(vec![], cam, Vec2::new(800.0, 600.0));
    sim.plane = Some(ground(None));
    let got: Vec<(Kind, bool)> = [10.0, 305.0, 590.0]
        .iter()
        .map(|y| sim.ctx(|c| c.zoom_anchor(Vec2::new(400.0, *y))))
        .map(|a| (a.kind, a.depth <= 2.0 * 130.0 + 1e-3))
        .collect();
    assert_eq!(got, vec![(Kind::Target, true), (Kind::Target, true), (Kind::Plane, true)]);
}

/// The centre ray meets the ground at depth d + h / sin(pitch) for a target h above it, so h = d sin(pitch) is the
/// two eye distances edge.
#[test]
fn the_plane_counts_up_to_two_eye_distances_and_no_further() {
    let (d, pitch) = (130.0f32, 0.3f32);
    let edge = d * pitch.sin();
    let kind = |h: f32| {
        let cam = Camera { target: Vec3::new(-35.0, 18.0, h), yaw: 2.2, pitch, distance: d };
        let mut sim = Sim::new(vec![], cam, Vec2::new(800.0, 600.0));
        sim.plane = Some(ground(None));
        sim.ctx(|c| c.zoom_anchor(sim.size * 0.5))
    };
    let (inside, outside) = (kind(edge * 0.999), kind(edge * 1.001));
    assert_eq!((inside.kind, outside.kind), (Kind::Plane, Kind::Target));
    assert!((inside.depth - 2.0 * d).abs() < 0.2 && inside.point.z.abs() < 1e-3, "{inside:?}");
    assert!((outside.depth - d).abs() < 1e-3, "{outside:?}");
}

/// zoom.test.ts:109: one ray under the cursor and at most sixteen around it, those off screen skipped.
#[test]
fn an_anchor_casts_at_most_seventeen_rays() {
    let sim = slanted();
    let count = |at: Vec2| {
        sim.rays.set(0);
        sim.ctx(|c| c.zoom_anchor(at));
        sim.rays.get()
    };
    let over = sim.pixel(Vec3::new(5.0, -15.0, 10.0)).unwrap();
    assert_eq!([count(over), count(Vec2::new(5.0, 5.0)), count(Vec2::new(140.0, 140.0))], [1, 6, 17]);
}

/// Two parts 2 mm apart seen square on, the cursor over the gap: the ring around it finds both.
#[test]
fn over_a_gap_between_parts_the_anchor_is_the_nearest_surface_around_it() {
    let right = (Vec3::new(22.0, -15.0, 0.0), Vec3::new(60.0, 15.0, 20.0));
    let cam =
        Camera { target: Vec3::new(21.0, 4.0, 10.0), yaw: -std::f32::consts::FRAC_PI_2, pitch: 0.3, distance: 90.0 };
    let sim = Sim::new(vec![UNIT_BOX, right], cam, Vec2::new(800.0, 600.0));
    let at = sim.pixel(Vec3::new(21.0, -15.0, 9.0)).unwrap();
    let least = ring()
        .map(|o| sim.ctx(|c| c.ray(at + o * sim.size.y)))
        .filter_map(|(o, d)| sim.cast(o, d))
        .map(|hit| sim.cam.depth(hit))
        .fold(f32::INFINITY, f32::min);
    let a = sim.ctx(|c| c.zoom_anchor(at));
    assert_eq!(a.kind, Kind::Probe);
    assert!(least < sim.cam.distance && (a.depth - least).abs() < 1e-3, "{a:?}, least {least}");
    assert!(sim.pixel(a.point).unwrap().distance(at) < 0.05, "{a:?}");
}

#[test]
fn the_zoom_anchor_falls_back_from_model_to_probe_to_box_to_target() {
    let sim = slanted();
    let kinds: Vec<Kind> = [Vec3::new(-8.0, -15.0, 6.0), Vec3::new(-24.0, -15.0, 6.0)]
        .iter()
        .map(|p| sim.ctx(|c| c.zoom_anchor(sim.pixel(*p).unwrap())).kind)
        .chain([sim.ctx(|c| c.zoom_anchor(Vec2::new(4.0, 590.0))).kind])
        .collect();
    assert_eq!(kinds, vec![Kind::Model, Kind::Probe, Kind::Target]);
    let right = (Vec3::new(60.0, -15.0, 0.0), Vec3::new(100.0, 15.0, 20.0));
    let cam = Camera { target: Vec3::new(40.0, 0.0, 10.0), yaw: -1.2, pitch: 0.45, distance: 20.0 };
    let gap = Sim::new(vec![UNIT_BOX, right], cam, Vec2::new(800.0, 600.0));
    let a = gap.ctx(|c| c.zoom_anchor(Vec2::new(400.0, 300.0)));
    assert_eq!(a.kind, Kind::Box);
    assert!((a.point.y + 15.0).abs() < 1e-3 && a.point.x > 20.0 && a.point.x < 60.0, "{a:?}");
}

#[test]
fn the_orbit_pivot_is_the_hit_then_the_content_centre_then_the_target() {
    let sim = slanted();
    let face = Vec3::new(5.0, -15.0, 10.0);
    assert!(sim.ctx(|c| c.orbit_pivot(sim.pixel(face).unwrap())).distance(face) < 1e-3);
    assert_eq!(sim.ctx(|c| c.orbit_pivot(Vec2::new(4.0, 590.0))), Vec3::new(0.0, 0.0, 10.0));
    let cam = Camera { target: Vec3::new(300.0, 200.0, 50.0), yaw: -2.554, pitch: -0.1, distance: 50.0 };
    let away = Sim::new(vec![UNIT_BOX], cam, Vec2::new(800.0, 600.0));
    assert_eq!(away.ctx(|c| c.orbit_pivot(Vec2::new(400.0, 300.0))), away.cam.target);
}

fn forward(yaw: f32, pitch: f32) -> Vec3 {
    let c = Camera { target: Vec3::ZERO, yaw, pitch, distance: 1.0 };
    -c.eye()
}

fn close(a: Anchor, b: Anchor, tol: f32) -> bool {
    a.kind == b.kind && a.point.abs_diff_eq(b.point, tol) && (a.depth - b.depth).abs() < tol
}

#[test]
fn a_face_nearer_than_the_near_plane_is_what_the_zoom_takes_hold_of() {
    let (yaw, pitch) = (-1.2, 0.45);
    let fwd = forward(yaw, pitch);
    let face = Vec3::new(5.0, -15.0, 10.0);
    let eye = face - fwd * 0.08;
    let cam = Camera { target: eye + fwd * 50.0, yaw, pitch, distance: 50.0 };
    let sim = Sim::new(vec![UNIT_BOX], cam, Vec2::new(800.0, 600.0));
    assert!(sim.near() > 0.08, "the face is clipped: near {}", sim.near());
    let mid = sim.size * 0.5;
    let (o, _) = sim.ctx(|c| c.ray(mid));
    assert!(o.abs_diff_eq(sim.cam.eye(), 1e-4), "the ray starts at the eye: {o}");
    let want = Anchor { point: face, kind: Kind::Model, depth: 0.08 };
    let a = sim.ctx(|c| c.zoom_anchor(mid));
    assert!(close(a, want, 1e-4), "{a:?}");
    assert!(sim.ctx(|c| c.orbit_pivot(mid)).abs_diff_eq(face, 1e-4));
}

#[test]
fn from_inside_a_box_the_ray_takes_hold_of_the_far_wall() {
    let (yaw, pitch) = (0.7, -0.3);
    let fwd = forward(yaw, pitch);
    let eye = Vec3::new(3.0, -4.0, 7.0);
    let cam = Camera { target: eye + fwd * 9.0, yaw, pitch, distance: 9.0 };
    let sim = Sim::new(vec![UNIT_BOX], cam, Vec2::new(800.0, 600.0));
    let (lo, hi) = UNIT_BOX;
    let t = (0..3)
        .map(|k| if fwd[k] > 0.0 { (hi[k] - eye[k]) / fwd[k] } else { (lo[k] - eye[k]) / fwd[k] })
        .fold(f32::INFINITY, f32::min);
    let want = Anchor { point: eye + fwd * t, kind: Kind::Model, depth: t };
    let a = sim.ctx(|c| c.zoom_anchor(sim.size * 0.5));
    assert!(t > 1.0 && close(a, want, 1e-3), "{a:?} vs {want:?}");
}

#[test]
fn an_ortho_ray_starts_behind_the_eye_and_finds_a_part_there() {
    set_sketch_flat(true);
    let (yaw, pitch) = (-0.9, 0.35);
    let fwd = forward(yaw, pitch);
    let part = (Vec3::new(30.0, -10.0, 4.0), Vec3::new(50.0, 6.0, 16.0));
    let mid = (part.0 + part.1) * 0.5;
    let cam = Camera { target: mid + fwd * 40.0, yaw, pitch, distance: 10.0 };
    let sim = Sim::new(vec![part], cam, Vec2::new(800.0, 600.0));
    let (o, d) = sim.ctx(|c| c.ray(sim.size * 0.5));
    let back = ortho_back(&sim.cam);
    assert!(back > 30.0 && (sim.cam.depth(o) + back).abs() < 1e-3, "starts {} behind, wants {back}", -sim.cam.depth(o));
    assert!(d.abs_diff_eq(fwd, 1e-5));
    let a = sim.ctx(|c| c.zoom_anchor(sim.size * 0.5));
    set_sketch_flat(false);
    let t = box_entry(o, d, part).unwrap();
    let want = Anchor { point: o + d * t, kind: Kind::Model, depth: t - back };
    assert!(want.depth < -30.0 && close(a, want, 1e-3), "behind the eye: {a:?} vs {want:?}");
}

#[test]
fn the_ground_sits_on_the_model_floor() {
    assert_eq!(ground(None), (Vec3::ZERO, Vec3::Z));
    let low = (Vec3::new(10.0, 5.0, -12.5), Vec3::new(40.0, 25.0, 3.0));
    assert_eq!(ground(Some(low)), (Vec3::new(0.0, 0.0, -12.5), Vec3::Z));
    let at = Vec2::new(300.0, 380.0);
    let floor = |part: (Vec3, Vec3), grid: bool| {
        let z = part.0.z;
        let cam = Camera { target: Vec3::new(-40.0, -50.0, z), yaw: -1.2, pitch: 0.45, distance: 120.0 };
        let mut sim = Sim::new(vec![part], cam, Vec2::new(800.0, 600.0));
        if grid {
            sim.plane = Some(ground(sim.aabb()));
        }
        sim.ctx(|c| c.zoom_anchor(at))
    };
    let a = floor(low, true);
    assert_eq!(a.kind, Kind::Plane);
    assert!((a.point.z + 12.5).abs() < 1e-3, "{a:?}");
    assert_ne!(floor(low, false).kind, Kind::Plane);
    let high = (Vec3::new(-30.0, 10.0, 7.0), Vec3::new(5.0, 40.0, 19.0));
    let b = floor(high, true);
    assert_eq!(b.kind, Kind::Plane);
    assert!((b.point.z - 7.0).abs() < 1e-3, "the second scene's floor, not the first's: {b:?}");
}
