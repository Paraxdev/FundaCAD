use glam::{Mat4, Vec3};

use super::*;
use crate::viewport::scene::tests::block;

fn length(lines: &[Segment]) -> f32 {
    lines.iter().map(|s| Vec3::from(s.a).distance(Vec3::from(s.b))).sum()
}

#[test]
fn a_block_is_outlined_once_around_wherever_it_is_cut() {
    let b = block(Vec3::ZERO, Vec3::new(4.0, 6.0, 10.0), "b1");
    for (z, side) in [(3.0, 1.0), (3.0, -1.0), (10.0, 1.0), (0.0, -1.0)] {
        let lines = cross(&b, [0.0, 0.0, side, z * side]);
        assert!(lines.iter().all(|s| (s.a[2] - z).abs() < 1e-5 && (s.b[2] - z).abs() < 1e-5 && s.faint == OUTLINE));
        assert!((length(&lines) - 20.0).abs() < 1e-4, "at {z}: {}", length(&lines));
    }
    assert!(cross(&b, [0.0, 0.0, 1.0, 10.5]).is_empty());
}

#[test]
fn a_carried_body_is_cut_where_it_stands() {
    let b = block(Vec3::ZERO, Vec3::new(4.0, 6.0, 10.0), "b1");
    let m = Mat4::from_translation(Vec3::new(0.0, 0.0, 50.0)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let lines = cross(&b, carried_back([0.0, 0.0, 1.0, 52.0], m));
    assert!((length(&lines) - 28.0).abs() < 1e-3, "{}", length(&lines));
    assert!(lines.iter().all(|s| (m.transform_point3(s.a.into()).z - 52.0).abs() < 1e-4));
}
