use super::*;

/// A mesh of quads, each its own face with the normals given per corner.
fn quads(list: &[[(Vec3, Vec3); 4]], faces: &[u32]) -> Mesh {
    let mut m = Mesh::default();
    for (q, f) in list.iter().zip(faces) {
        let base = m.positions.len() as u32;
        m.positions.extend(q.iter().map(|c| c.0.to_array()));
        m.normals.extend(q.iter().map(|c| c.1.to_array()));
        m.indices.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
        m.faces.extend([*f; 2]);
    }
    m
}

fn turn() -> glam::Affine3A {
    glam::Affine3A::from_rotation_translation(
        glam::Quat::from_euler(glam::EulerRot::XYZ, 0.4, -0.7, 1.1),
        Vec3::new(31.0, -17.0, 8.5),
    )
}

/// An L section 40 long: outer corners at its five outer turns and one inner corner, slanted and off the origin.
fn bracket() -> Mesh {
    let xf = turn();
    let p = [(0.0, 0.0), (30.0, 0.0), (30.0, 6.0), (6.0, 6.0), (6.0, 25.0), (0.0, 25.0)];
    let mut list = vec![];
    for i in 0..6 {
        let ((ax, ay), (bx, by)) = (p[i], p[(i + 1) % 6]);
        let n = xf.transform_vector3(Vec3::new(by - ay, ax - bx, 0.0).normalize());
        list.push(
            [(ax, ay, 0.0), (bx, by, 0.0), (bx, by, 40.0), (ax, ay, 40.0)]
                .map(|(x, y, z)| (xf.transform_point3(Vec3::new(x, y, z)), n)),
        );
    }
    quads(&list, &[0, 1, 2, 3, 4, 5])
}

/// A quarter round of radius `r` between two flats, 50 long, `steps` strips, outer or inner.
pub(super) fn rounded(r: f32, steps: usize, outer: bool) -> Mesh {
    let xf = turn();
    let s = if outer { 1.0 } else { -1.0 };
    let mut list = vec![];
    let mut faces = vec![];
    let mut strip = |a: (f32, f32), an: (f32, f32), b: (f32, f32), bn: (f32, f32), f: u32| {
        let c = |(x, y): (f32, f32), n: (f32, f32), z: f32| {
            (xf.transform_point3(Vec3::new(x, y, z)), xf.transform_vector3(Vec3::new(n.0, n.1, 0.0) * s))
        };
        list.push([c(a, an, 0.0), c(b, bn, 0.0), c(b, bn, 50.0), c(a, an, 50.0)]);
        faces.push(f);
    };
    strip((r, -20.0), (1.0, 0.0), (r, 0.0), (1.0, 0.0), 0);
    for i in 0..steps {
        let n = |k: usize| (k as f32 / steps as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
        let ((s0, c0), (s1, c1)) = (n(i), n(i + 1));
        strip((r * c0, r * s0), (c0, s0), (r * c1, r * s1), (c1, s1), 1);
    }
    strip((0.0, r), (0.0, 1.0), (-20.0, r), (0.0, 1.0), 2);
    quads(&list, &faces)
}

#[test]
fn a_bracket_has_five_outer_edges_and_one_inner() {
    let [outer, inner] = stretches(&bracket());
    assert_eq!((outer.len(), inner.len()), (5, 1));
    let xf = turn();
    let ends = [Vec3::new(6.0, 6.0, 0.0), Vec3::new(6.0, 6.0, 40.0)].map(|p| xf.transform_point3(p));
    let (a, b) = (inner[0].a, inner[0].b);
    assert!(ends.iter().all(|e| e.distance(a).min(e.distance(b)) < 1e-3), "{inner:?}");
}

#[test]
fn a_small_round_is_its_center_line_and_radius() {
    for (outer, r) in [(true, 1.5), (false, 2.5)] {
        let s = stretches(&rounded(r, 5, outer));
        assert!(s[usize::from(outer)].is_empty(), "nothing on the other side");
        let [one] = &s[usize::from(!outer)][..] else { panic!("one line, got {s:?}") };
        assert!((one.radius - r).abs() < 1e-3, "{one:?}");
        let xf = turn();
        let ends = [Vec3::ZERO, Vec3::Z * 50.0].map(|p| xf.transform_point3(p));
        assert!(ends.iter().all(|e| e.distance(one.a).min(e.distance(one.b)) < 1e-2), "{one:?}");
    }
}

#[test]
fn a_smooth_ball_and_an_empty_mesh_have_no_edges() {
    assert_eq!(stretches(&crate::selfcheck::sphere(7.0, 32, 16)), [vec![], vec![]]);
    assert_eq!(field(&Mesh::default()), vec![[3.0; 4], [0.0; 4], [0.0; 4]]);
}

/// graph.wgsl's walk.
fn walk(f: &[[f32; 4]], p: Vec3, reach: f32) -> Option<f32> {
    let v = |i: usize| Vec3::new(f[i][0], f[i][1], f[i][2]);
    let (mut i, end) = (f[0][0] as usize, f[0][1] as usize);
    let (mut best, mut hit) = (reach, None);
    while i < end {
        let (a, b, r) = (v(i), v(i + 1), f[i + 1][3]);
        if f[i][3] > 0.5 {
            let gap = (a - p).max(p - b).max(Vec3::ZERO);
            i = if gap.length_squared() > best * best + r * r { f[i][3] as usize } else { i + 2 };
            continue;
        }
        let d = gap(p, &Stretch { a, b, radius: r });
        if d < best {
            (best, hit) = (d, Some(d));
        }
        i += 2;
    }
    hit
}

fn gap(p: Vec3, s: &Stretch) -> f32 {
    let ab = s.b - s.a;
    let t = ((p - s.a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
    (p.distance_squared(s.a + ab * t) - s.radius * s.radius).max(0.0).sqrt()
}

#[test]
fn the_tree_finds_the_nearest_of_many_edges() {
    let rnd = |i: u32, k: u32| {
        let h = (i * 7 + k + 1).wrapping_mul(0x9E37_79B1);
        ((h ^ (h >> 15)).wrapping_mul(0x85EB_CA77) >> 8) as f32 / 16_777_216.0
    };
    let mut list: Vec<Stretch> = (0..700)
        .map(|i| {
            let a = Vec3::new(rnd(i, 0), rnd(i, 1), rnd(i, 2)) * 80.0 - 20.0;
            let d = Vec3::new(rnd(i, 3), rnd(i, 4), rnd(i, 5)) * 6.0 - 3.0;
            Stretch { a, b: a + d, radius: if i % 5 == 0 { rnd(i, 6) } else { 0.0 } }
        })
        .collect();
    let all = list.clone();
    let mut f = vec![[1.0, 0.0, 0.0, 0.0]];
    tree(&mut f, &mut list);
    f[0][1] = f.len() as f32;
    let (mut hits, mut misses) = (0, 0);
    for i in 1000..1300 {
        let p = Vec3::new(rnd(i, 0), rnd(i, 1), rnd(i, 2)) * 100.0 - 30.0;
        let want = all.iter().map(|s| gap(p, s)).fold(f32::MAX, f32::min);
        match walk(&f, p, 5.0) {
            Some(d) => {
                assert!((d - want).abs() < 1e-4, "{d} for {want}");
                hits += 1;
            }
            None => {
                assert!(want >= 5.0 - 1e-4, "missed {want}");
                misses += 1;
            }
        }
    }
    assert!(hits > 50 && misses > 10, "{hits} hits, {misses} misses");
}

#[test]
fn the_reach_is_the_widest_of_each_side() {
    let op = |code: f32, k: [f32; 4]| [[code, 0.0, 0.0, 0.0], k];
    let mut p = vec![[4.0, 0.0, 0.0, 0.0]];
    p.extend(op(OP_EDGE, [2.0, 0.5, 0.0, 1.0]));
    p.extend(op(OP_EDGE, [3.0, 0.5, 0.0, 1.0]));
    p.extend(op(OP_OCCLUSION, [7.0, 0.0, 0.0, 0.0]));
    p.extend(op(2.0, [90.0, 0.0, 0.0, 0.0]));
    assert_eq!(reach(&p), [3.0, 7.0]);
    p[0][0] = 1.0;
    assert_eq!(reach(&p), [2.0, 0.0]);
    assert_eq!(reach(&[]), [0.0; 2]);
}
