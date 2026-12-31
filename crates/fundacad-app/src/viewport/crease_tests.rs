use glam::{Quat, Vec3};

use super::Crease;

fn close(a: Vec3, b: Vec3) -> bool {
    a.distance(b) < 1e-3
}

fn turn() -> Quat {
    Quat::from_rotation_x(0.4) * Quat::from_rotation_z(-0.7)
}

#[test]
fn a_round_reads_as_the_corner_it_was_made_on() {
    for angle in [60f32, 90.0, 130.0] {
        let half = angle.to_radians() / 2.0;
        // The corner's faces run off along these, the solid between them.
        let into = [1.0, -1.0].map(|s| turn() * Vec3::new(half.cos(), s * half.sin(), 0.0));
        let axis = turn() * Vec3::Z;
        let out = [axis.cross(into[0]), into[1].cross(axis)];
        let between = |t: f32| out[0].lerp(out[1], t).normalize();
        let normals: Vec<Vec3> = (0..=8).map(|i| between(i as f32 / 8.0)).collect();
        let c = Crease::of_round(&normals, axis, true).unwrap();
        assert!(close(c.middle(), turn() * Vec3::X), "{angle}: {c:?}");
        assert!((c.half() - f64::from(half)).abs() < 1e-3, "{angle}: {c:?}");
        let flipped: Vec<Vec3> = normals.iter().map(|n| -*n).collect();
        let hollow = Crease::of_round(&flipped, axis, false).unwrap();
        assert!(close(hollow.middle(), c.middle()), "a hollow round grows away from its edge too, {hollow:?}");
    }
}

#[test]
fn a_face_that_runs_on_is_no_corner() {
    assert_eq!(Crease::new(Vec3::X, -Vec3::X), None);
    assert!(Crease::new(Vec3::X, -Vec3::X + Vec3::Y * 0.3).is_some());
    assert_eq!(Crease::of_round(&[Vec3::X; 3], Vec3::Z, true), None, "no spread at all");
}
