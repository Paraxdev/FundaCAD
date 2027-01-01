use super::*;
use crate::viewport::panorama;

const BALL: Subject = Subject { key: "studio-ball", turn: 0.0, height: 10.0 };

fn luma(p: &Pano, d: Vec3) -> f32 {
    panorama::sample(p, panorama::uv(d.normalize(), 0.0)).iter().sum()
}

#[test]
fn a_ray_lands_on_the_sweep_the_path_tracer_has() {
    let mesh = ball::sweep();
    let near = |p: Vec3| {
        mesh.indices.chunks_exact(3).any(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(mesh.positions[t[k] as usize]));
            let n = (b - a).cross(c - a).normalize();
            let within = [(a, b), (b, c), (c, a)].iter().all(|(s, e)| n.dot((*e - *s).cross(p - *s)) > -1.0);
            n.dot(p - a).abs() < 0.1 && within
        })
    };
    let eye = Vec3::Z * 10.0;
    let mut hits = 0;
    for i in 0..400 {
        let (a, z) = (i as f32 * 2.399, 1.0 - (i as f32 + 0.5) / 200.0);
        let r = (1.0 - z * z).sqrt();
        if let Some(h) = sweep(eye, Vec3::new(r * a.cos(), r * a.sin(), z)) {
            assert!(near(h.at), "{}", h.at);
            assert!((h.normal.length() - 1.0).abs() < 1e-3 && h.normal.dot(eye - h.at) > 0.0, "{}", h.normal);
            hits += 1;
        }
    }
    assert!(hits > 200, "{hits}");
}

#[test]
fn the_floor_is_dark_under_the_ball_and_lit_beside_it() {
    let p = around(BALL);
    let under = luma(&p, -Vec3::Z);
    let beside = luma(&p, Vec3::new(-0.3, -1.0, -0.4));
    assert!(beside > 4.0 * under, "{beside} {under}");
}

#[test]
fn a_turned_subject_sees_the_same_studio_from_its_own_side() {
    let (plain, turned) = (around(BALL), around(Subject { turn: 0.6, ..BALL }));
    let (s, c) = 0.6f32.sin_cos();
    for d in [Vec3::new(0.2, 1.0, 0.1), Vec3::new(1.0, 0.3, 0.6), Vec3::new(-1.0, 0.2, -0.05)] {
        let own = Vec3::new(d.x * c + d.y * s, d.y * c - d.x * s, d.z);
        let (a, b) = (luma(&plain, d), luma(&turned, own));
        assert!((a - b).abs() < 0.15 * a.max(b).max(1e-3), "{d}: {a} {b}");
    }
}

#[test]
fn only_the_lamp_that_stands_through_the_wall_is_cut() {
    let (whole, cut) = (ball::lamps(), lamps());
    assert_eq!(whole[..2], cut[..2]);
    let (was, is) = (&whole[2], &cut[2]);
    assert!(is.position[1] < ball::BEND_Y + ball::BEND_RADIUS && was.position[1] > is.position[1]);
    let share = is.power / was.power;
    assert!((0.03..0.08).contains(&share), "{share}");
    assert!(is.size[0] < was.size[0] && is.size[1] < was.size[1], "{:?}", is.size);
}
