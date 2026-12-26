use super::*;
use crate::wear::field;

fn turned(p: Vec3) -> Vec3 {
    glam::Quat::from_euler(glam::EulerRot::XYZ, 0.4, -0.7, 1.1) * p
}

/// Flat faces pulled up from an outline, slanted and off the origin, its lid a fan from `eye`.
fn pulled(points: &[[f32; 2]], eye: [f32; 2], high: f32) -> Mesh {
    let mut m = Mesh::default();
    let mut tri = |c: [Vec3; 3], n: Vec3, face: u32| {
        let base = m.positions.len() as u32;
        m.positions.extend(c.map(|p| (turned(p) + Vec3::new(31.0, -17.0, 8.5)).to_array()));
        m.normals.extend([turned(n).to_array(); 3]);
        m.indices.extend([base, base + 1, base + 2]);
        m.faces.push(face);
    };
    let last = points.len() as u32;
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        let at = |q: [f32; 2], z: f32| Vec3::new(q[0], q[1], z);
        let n = Vec3::new(b[1] - a[1], a[0] - b[0], 0.0).normalize();
        tri([at(*a, 0.0), at(b, 0.0), at(b, high)], n, i as u32);
        tri([at(*a, 0.0), at(b, high), at(*a, high)], n, i as u32);
        tri([at(eye, high), at(*a, high), at(b, high)], Vec3::Z, last);
        tri([at(eye, 0.0), at(b, 0.0), at(*a, 0.0)], -Vec3::Z, last + 1);
    }
    m
}

fn gear(teeth: usize) -> Mesh {
    let points: Vec<_> = (0..teeth * 4)
        .map(|i| {
            let r = if i % 4 < 2 { 24.0 } else { 30.0 };
            let (s, c) = ((i as f32 + 0.3) / (teeth * 4) as f32 * std::f32::consts::TAU).sin_cos();
            [5.0 + r * c, -4.0 + r * s]
        })
        .collect();
    pulled(&points, [5.0, -4.0], 14.0)
}

fn gap(p: Vec3, n: Vec3, s: &Stretch, inner: bool) -> f32 {
    let ab = s.b - s.a;
    if inner && n.dot(ab).abs() > 0.7 * ab.length() {
        return f32::INFINITY;
    }
    let to = s.a + ab * ((p - s.a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0) - p;
    let r = s.radius;
    (to.length_squared() - r * r).max(0.0).sqrt() + 2.0 * (n.dot(to).abs() - r).abs()
}

/// graph.wgsl's graph_wear_cell: the stretches of the cell at `p`, None where the tree is walked.
fn cell(rows: &[[f32; 4]], p: Vec3) -> Option<[Vec<Stretch>; 2]> {
    let mut q = (p - Vec3::new(rows[1][1], rows[1][2], rows[1][3])) / rows[2][0];
    let mut held = rows[1][0];
    while held > 0.0 {
        q *= 4.0;
        let c = q.as_uvec3().min(glam::UVec3::splat(3));
        q -= c.as_vec3();
        held = rows[held as usize + (c.y + 4 * c.z) as usize][c.x as usize];
    }
    let i = (held < 0.0).then_some(-held as usize)?;
    let [a, b] = [rows[i][0] as usize, rows[i][1] as usize];
    let at = |k: usize| {
        let (a, b) = (rows[i + 1 + 2 * k], rows[i + 2 + 2 * k]);
        Stretch { a: Vec3::new(a[0], a[1], a[2]), b: Vec3::new(b[0], b[1], b[2]), radius: b[3] }
    };
    Some([(0..a).map(at).collect(), (a..a + b).map(at).collect()])
}

/// Points all over the mesh with the normal there.
fn spots(m: &Mesh, each: usize) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
    m.indices.chunks_exact(3).enumerate().flat_map(move |(t, tri)| {
        (0..each).map(move |k| {
            let h = |s: u32| (((t * each + k) as u32 + 1).wrapping_mul(s) >> 8) as f32 / 16_777_216.0;
            let (u, v) = (h(0x9E37_79B1).sqrt(), h(0x85EB_CA77));
            let w = [1.0 - u, u * (1.0 - v), u * v];
            let mix = |a: &[[f32; 3]]| (0..3).map(|i| Vec3::from(a[tri[i] as usize]) * w[i]).sum::<Vec3>();
            (mix(&m.positions), mix(&m.normals).normalize())
        })
    })
}

/// How many spots found a cell and how many stretches those hold on average.
fn agrees(name: &str, m: &Mesh, want: [f32; 2], each: usize) -> (f32, f32) {
    let mut rows = field(m);
    let tree = rows.len();
    let began = std::time::Instant::now();
    add(&mut rows, m, want, &AtomicBool::new(false));
    let took = began.elapsed().as_secs_f32() * 1e3;
    let lists = crate::wear::stretches(m);
    let (mut all, mut held, mut tested) = (0, 0, 0);
    for (p, n) in spots(m, each) {
        all += 1;
        let Some(got) = cell(&rows, p) else { continue };
        held += 1;
        tested += got[0].len() + got[1].len();
        for side in 0..2 {
            for share in [0.03, 0.2, 0.55, 1.0] {
                let far = want[side] * share;
                let least = |l: &[Stretch]| {
                    let near = l.iter().filter(|s| s.radius < ROUND * far).map(|s| gap(p, n, s, side == 1));
                    near.fold(far, f32::min)
                };
                let (a, b) = (least(&got[side]), least(&lists[side]));
                assert!(
                    (a - b).abs() < 1e-3 * want[side].max(1.0),
                    "{name}: {a} for {b} at {p}, side {side}, reach {far}"
                );
            }
        }
    }
    let out = (held as f32 / all as f32, tested as f32 / held.max(1) as f32);
    println!(
        "{name}: {tree} rows and {} for cells in {took:.0} ms, {:.3} held, {:.1} each",
        rows.len() - tree,
        out.0,
        out.1
    );
    out
}

#[test]
fn a_cell_holds_the_nearest_stretch_for_every_reach() {
    let l = [[-20.0, -15.0], [40.0, -15.0], [40.0, -3.0], [-8.0, -3.0], [-8.0, 35.0], [-20.0, 35.0]];
    let soft = crate::wear::tests::rounded(1.5, 5, true);
    let hollow = crate::wear::tests::rounded(2.5, 6, false);
    let thin = pulled(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]], [11.0, 7.0], 0.6);
    let cases = [
        ("bracket", pulled(&l, [-8.0, -3.0], 30.0), [2.0, 4.0]),
        ("gear", gear(14), [2.0, 4.0]),
        ("fine gear", gear(104), [2.0, 4.0]),
        ("small fine gear", gear(416), [2.0, 4.0]),
        ("round", soft, [4.0, 0.0]),
        ("hollow", hollow, [0.0, 4.0]),
        ("sheet", thin, [2.0, 2.0]),
    ];
    for (name, m, want) in cases {
        let (held, each) = agrees(name, &m, want, 25);
        assert!(held > 0.8 && each < 14.0, "{name}: {held} held, {each} each");
    }
}

#[test]
fn a_mesh_without_edges_or_triangles_gets_by() {
    let mut rows = field(&Mesh::default());
    add(&mut rows, &Mesh::default(), [2.0, 2.0], &AtomicBool::new(false));
    assert_eq!(rows, field(&Mesh::default()));
    let ball = crate::selfcheck::sphere(7.0, 32, 16);
    let mut rows = field(&ball);
    add(&mut rows, &ball, [2.0, 2.0], &AtomicBool::new(false));
    assert!(spots(&ball, 3).all(|(p, _)| cell(&rows, p).is_none_or(|l| l == [vec![], vec![]])));
    assert!(rows.iter().flatten().all(|v| v.is_finite()));
}

#[test]
fn stopped_cells_leave_the_tree_alone() {
    let m = gear(14);
    let (mut rows, tree) = (field(&m), field(&m));
    add(&mut rows, &m, [2.0, 4.0], &AtomicBool::new(true));
    assert_eq!(rows, tree);
}

#[test]
fn the_reaches_step_by_doubling() {
    assert_eq!(wanted([1.5, 0.0]), [2.0, 0.0]);
    assert_eq!(wanted([2.0, 2.1]), [2.0, 4.0]);
}

#[test]
fn many_threads_give_the_same_cells_as_one() {
    let m = gear(40);
    let tree = field(&m);
    let cells = |threads: usize| {
        let mut rows = tree.clone();
        add_on(&mut rows, &m, [4.0, 2.0], &Limit::new(threads), &AtomicBool::new(false));
        rows
    };
    let one = cells(1);
    assert!(one.len() > tree.len());
    assert!([2, 7].into_iter().all(|n| cells(n) == one));
}

fn until_waiting(limit: &Limit) {
    while limit.state.lock().unwrap().2.is_empty() {
        std::thread::yield_now();
    }
}

#[test]
fn all_bodies_share_one_limit_of_threads() {
    let (limit, go) = (Limit::new(3), AtomicBool::new(false));
    let first = limit.take(2, &go).unwrap();
    let second = limit.take(12, &go).unwrap();
    assert_eq!((first.threads, second.threads), (2, 1));
    std::thread::scope(|s| {
        let third = s.spawn(|| limit.take(12, &go).map(|t| t.threads));
        until_waiting(&limit);
        assert!(!third.is_finished());
        drop(first);
        assert_eq!(third.join().unwrap(), Some(2));
    });
    drop(second);
    assert_eq!(limit.state.lock().unwrap().0, 0);
}

#[test]
fn cells_waiting_for_a_thread_stop_without_one() {
    let m = gear(14);
    let (tree, limit) = (field(&m), Limit::new(2));
    let (go, stop) = (AtomicBool::new(false), AtomicBool::new(false));
    let taken = limit.take(2, &go).unwrap();
    std::thread::scope(|s| {
        let cells = s.spawn(|| {
            let mut rows = tree.clone();
            add_on(&mut rows, &m, [2.0, 4.0], &limit, &stop);
            rows
        });
        until_waiting(&limit);
        stop.store(true, Ordering::Relaxed);
        assert_eq!(cells.join().unwrap(), tree);
    });
    assert!(limit.state.lock().unwrap().2.is_empty());
    drop(taken);
}

#[test]
#[ignore = "timing, minutes long"]
fn where_the_time_of_a_large_body_goes() {
    for teeth in [2_000, 10_000, 20_000] {
        let m = gear(teeth);
        let began = std::time::Instant::now();
        let tree = field(&m);
        let read = began.elapsed();
        for want in [[1.0, 0.0], [4.0, 0.0], [4.0, 4.0]] {
            let (mut rows, began) = (tree.clone(), std::time::Instant::now());
            add(&mut rows, &m, want, &AtomicBool::new(false));
            let (count, took, more) = (m.indices.len() / 3, began.elapsed(), rows.len() - tree.len());
            println!("{count} triangles, tree {read:?}, cells for {want:?} {took:?}, {more} rows");
        }
    }
}
