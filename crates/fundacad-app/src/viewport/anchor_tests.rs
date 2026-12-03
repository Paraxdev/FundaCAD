use glam::{Vec2, Vec3};

use super::kit::{Sim, UNIT_BOX};
use super::{box_entry, ring, Kind};
use crate::viewport::camera::Camera;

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
    let a = sim.ctx(|c| c.wheel_anchor(at));
    assert_eq!(a.kind, Kind::Model);
    assert!(a.point.distance(face) < 1e-3, "{a:?}");
    assert!((a.depth - sim.cam.depth(face)).abs() < 1e-3);
}

#[test]
fn a_wheel_beside_the_model_anchors_at_the_target_depth() {
    let sim = slanted();
    let a = sim.ctx(|c| c.wheel_anchor(Vec2::new(30.0, 40.0)));
    assert_eq!(a.kind, Kind::Target);
    assert!((a.depth - sim.cam.distance).abs() < 1e-3, "{a:?}");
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
