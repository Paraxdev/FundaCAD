use glam::{EulerRot, Quat};

use super::super::scene::tests::block;
use super::*;

fn turned(mut body: Body, by: Quat) -> Body {
    for p in body.positions.chunks_exact_mut(3) {
        (by * Vec3::from_slice(p) + Vec3::new(400.0, -90.0, 30.0)).write_to_slice(p);
    }
    body
}

fn boxes(parts: &[(Vec3, Vec3)]) -> Body {
    let mut all = Body::default();
    for (min, max) in parts {
        let b = block(*min, *max, "f");
        let base = all.positions.len() as u32 / 3;
        all.positions.extend(b.positions);
        all.indices.extend(b.indices.iter().map(|i| i + base));
    }
    all
}

/// A tube along Z, a disc when it is short and has no hole.
fn round(outer: f32, inner: f32, height: f32) -> Body {
    const N: u32 = 48;
    let mut b = Body::default();
    for k in 0..N {
        let (s, c) = (k as f32 / N as f32 * std::f32::consts::TAU).sin_cos();
        for (r, z) in [(outer, 0.0), (outer, height), (inner, height), (inner, 0.0)] {
            b.positions.extend([r * c, r * s, z]);
        }
        let next = (k + 1) % N;
        for side in 0..4 {
            let (p, q) = (side, (side + 1) % 4);
            let [p0, q0, p1, q1] = [4 * k + p, 4 * k + q, 4 * next + p, 4 * next + q];
            b.indices.extend([p0, p1, q1, p0, q1, q0]);
        }
    }
    b
}

fn off(body: &Body, want: Vec3) -> f32 {
    let f = frame(body).expect("a longest side");
    assert!((f.determinant() - 1.0).abs() < 1e-3);
    f.x_axis.dot(want).abs().min(1.0).acos().to_degrees()
}

#[test]
fn the_longest_side_is_found_however_the_body_is_turned() {
    let way = Quat::from_euler(EulerRot::ZYX, 0.7, -0.4, 0.3);
    let size = |x, y, z| block(Vec3::ZERO, Vec3::new(x, y, z), "f");
    let l = boxes(&[(Vec3::ZERO, Vec3::new(100.0, 20.0, 10.0)), (Vec3::ZERO, Vec3::new(20.0, 70.0, 10.0))]);
    for (name, body, long) in [
        ("bar", size(30.0, 120.0, 20.0), Vec3::Y),
        ("square bar", size(15.0, 15.0, 90.0), Vec3::Z),
        ("plate", size(200.0, 140.0, 1.0), Vec3::X),
        ("tube", round(10.0, 8.0, 80.0), Vec3::Z),
        ("L", l, Vec3::X),
    ] {
        let d = off(&turned(body.clone(), way), way * long);
        assert!(d < 1.0, "{name} turned: {d}");
        let d = off(&body, long);
        assert!(d < 0.01, "{name}: {d}");
    }
}

#[test]
fn a_body_as_long_two_ways_has_no_longest_side() {
    let way = Quat::from_euler(EulerRot::ZYX, 0.7, -0.4, 0.3);
    for body in [block(Vec3::ZERO, Vec3::splat(20.0), "f"), round(40.0, 0.0, 5.0)] {
        assert_eq!(frame(&body), None);
        assert_eq!(frame(&turned(body, way)), None);
    }
    assert_eq!(frame(&Body::default()), None);
}
