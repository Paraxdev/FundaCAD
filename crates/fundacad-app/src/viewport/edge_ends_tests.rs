use glam::{EulerRot, Quat, Vec3};

use super::circle;

fn arc(at: Vec3, turn: Quat, radius: f32, sweep: f32, n: usize) -> Vec<Vec3> {
    let point = |i: usize| {
        let a = sweep * i as f32 / n as f32;
        at + turn * Vec3::new(a.cos() * radius, a.sin() * radius, 0.0)
    };
    (0..=n).map(point).collect()
}

#[test]
fn a_slanted_circle_and_an_arc_are_read_back() {
    let (at, turn) = (Vec3::new(31.0, -12.5, 7.25), Quat::from_euler(EulerRot::XYZ, 0.4, -0.7, 1.1));
    for (sweep, closed) in [(std::f32::consts::TAU, true), (1.9, false), (4.4, false)] {
        let line = arc(at, turn, 6.5, sweep, 24);
        let c = circle(&line, 1e-3).expect("a circle");
        assert_eq!(c.closed, closed);
        assert!(c.center.distance(at) < 1e-3 && (c.radius - 6.5).abs() < 1e-3, "{c:?}");
        assert!(c.axis.dot(turn * Vec3::Z).abs() > 0.99999, "{c:?}");
    }
}

#[test]
fn a_bent_line_that_is_no_circle_is_none() {
    let at = Vec3::new(31.0, -12.5, 7.25);
    let mut line = arc(at, Quat::from_rotation_x(0.3), 6.5, 2.0, 24);
    line[7] += Vec3::new(0.0, 0.0, 0.05);
    assert_eq!(circle(&line, 1e-3), None);
    let oval: Vec<Vec3> = arc(Vec3::ZERO, Quat::IDENTITY, 6.5, 6.283_185_5, 24)
        .iter()
        .map(|p| at + *p * Vec3::new(1.0, 0.8, 1.0))
        .collect();
    assert_eq!(circle(&oval, 1e-3), None);
    assert_eq!(circle(&[at, at + Vec3::X, at + Vec3::Y], 1e-3), None, "three points say nothing");
}
