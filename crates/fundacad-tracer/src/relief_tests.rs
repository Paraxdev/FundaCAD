use super::*;

const ON: fn() -> bool = || false;

/// A box from the origin, each face its own two triangles and corners.
fn block(size: Vec3) -> (Vec<Vec3>, Vec<Vec3>, Vec<u32>) {
    let (mut p, mut n, mut i) = (vec![], vec![], vec![]);
    for axis in 0..3 {
        for side in [0.0, 1.0] {
            let mut normal = Vec3::ZERO;
            normal[axis] = side * 2.0 - 1.0;
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let first = p.len() as u32;
            for (a, b) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                let mut c = Vec3::ZERO;
                c[axis] = side;
                c[u] = a;
                c[v] = b;
                p.push(c * size);
                n.push(normal);
            }
            let t = if side > 0.5 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
            i.extend(t.map(|k| first + k));
        }
    }
    (p, n, i)
}

/// A tube's wall of `n` strips along z with a cap at each end.
fn cylinder(r: f32, h: f32, n: u32) -> (Vec<Vec3>, Vec<Vec3>, Vec<u32>) {
    let (mut p, mut nn, mut i) = (vec![], vec![], vec![]);
    let turn = |k: u32| {
        let a = std::f32::consts::TAU * (k % n) as f32 / n as f32;
        Vec3::new(a.cos(), a.sin(), 0.0)
    };
    for k in 0..n {
        for z in [0.0, h] {
            p.push(turn(k) * r + Vec3::Z * z);
            nn.push(turn(k));
        }
    }
    for k in 0..n {
        let (a, b) = (2 * k, 2 * ((k + 1) % n));
        i.extend([a, b, b + 1, a, b + 1, a + 1]);
    }
    for (z, up) in [(0.0, -1.0), (h, 1.0)] {
        let first = p.len() as u32;
        for k in 0..n {
            p.push(turn(k) * r + Vec3::Z * z);
            nn.push(Vec3::Z * up);
        }
        for k in 1..n - 1 {
            i.extend(if up > 0.0 { [first, first + k, first + k + 1] } else { [first, first + k + 1, first + k] });
        }
    }
    (p, nn, i)
}

/// Every edge between places is shared by two triangles that run it in opposite ways.
fn assert_closed(f: &Fine) {
    let mut runs: HashMap<(u32, u32), i32> = HashMap::new();
    for t in f.indices.chunks_exact(3) {
        for k in 0..3 {
            let (a, b) = (f.weld[t[k] as usize], f.weld[t[(k + 1) % 3] as usize]);
            assert_ne!(a, b, "a flat triangle");
            *runs.entry((a, b)).or_default() += 1;
        }
    }
    assert!(runs.values().all(|n| *n == 1));
    assert!(runs.keys().all(|(a, b)| runs.contains_key(&(*b, *a))), "a gap between two triangles");
}

fn longest(f: &Fine) -> f32 {
    f.indices
        .chunks_exact(3)
        .flat_map(|t| [0, 1, 2].map(|k| (t[k], t[(k + 1) % 3])))
        .map(|(a, b)| f.positions[a as usize].distance(f.positions[b as usize]))
        .fold(0.0, f32::max)
}

#[test]
fn a_box_splits_without_gaps_and_keeps_its_faces_flat() {
    let (p, n, i) = block(Vec3::new(40.0, 25.0, 3.0));
    let f = refine(&p, &n, &i, &[true; 12], 2.0, 1 << 20, &ON).unwrap();
    assert_closed(&f);
    assert!(longest(&f) <= 2.0 * 1.45, "{}", longest(&f));
    assert_eq!(f.from.len() * 3, f.indices.len());
    for (t, from) in f.indices.chunks_exact(3).zip(&f.from) {
        let face = n[i[*from as usize * 3] as usize];
        let [a, b, c] = [0, 1, 2].map(|k| f.positions[t[k] as usize]);
        assert!((b - a).cross(c - a).normalize().dot(face) > 0.9999);
    }
}

#[test]
fn only_the_raised_triangles_split_and_the_rest_follow_along_shared_edges() {
    let (p, n, i) = block(Vec3::splat(20.0));
    let raised: Vec<bool> = (0..12).map(|t| t < 2).collect();
    let f = refine(&p, &n, &i, &raised, 1.0, 1 << 20, &ON).unwrap();
    assert_closed(&f);
    let on = f.from.iter().filter(|t| **t < 2).count();
    // The face across from the raised one shares none of its edges.
    assert_eq!(f.from.iter().filter(|t| (2..4).contains(*t)).count(), 2);
    assert!(on > 3 * (f.from.len() - on), "{on} of {}", f.from.len());
}

#[test]
fn a_coarse_cylinder_rounds_as_it_splits() {
    let (p, n, i) = cylinder(10.0, 30.0, 16);
    let f = refine(&p, &n, &i, &vec![true; i.len() / 3], 1.0, 1 << 20, &ON).unwrap();
    assert_closed(&f);
    // The flat strips lie 0.19 mm inside at their middle.
    for (q, m) in f.positions.iter().zip(&f.normals).filter(|(_, m)| m.z.abs() < 0.5) {
        assert!((q.truncate().length() - 10.0).abs() < 0.02, "{q}");
        assert!(m.dot(q.with_z(0.0).normalize()) > 0.999);
    }
    let rim = f.positions.iter().zip(&f.normals).filter(|(q, m)| m.z > 0.5 && q.truncate().length() > 9.7);
    assert!(rim.into_iter().all(|(q, _)| q.z == 30.0));
}

#[test]
fn faces_that_meet_move_together_and_keep_their_distance() {
    let (p, n, i) = block(Vec3::splat(10.0));
    let f = refine(&p, &n, &i, &[true; 12], 2.0, 1 << 20, &ON).unwrap();
    let (moved, lifts) = f.raise(&f.ways(), &vec![0.5; f.places]);
    for ((q, m), l) in moved.iter().zip(&f.normals).zip(&lifts) {
        assert!((l - 0.5).abs() < 1e-4);
        let out = (*q - Vec3::splat(5.0)).dot(*m);
        assert!((out - 5.5).abs() < 1e-4, "{q} is {out} out");
    }
    let mut at: HashMap<u32, Vec3> = HashMap::new();
    for (w, q) in f.weld.iter().zip(&moved) {
        assert!(at.entry(*w).or_insert(*q).distance(*q) < 1e-6, "a seam opened");
    }
}

#[test]
fn the_edge_length_keeps_the_triangles_within_the_budget() {
    for (p, n, i) in [block(Vec3::new(300.0, 200.0, 4.0)), cylinder(20.0, 200.0, 90)] {
        let raised = vec![true; i.len() / 3];
        let e = edge_within(&p, &i, &raised, 0.05, 50_000);
        assert!(e > 0.05);
        let f = refine(&p, &n, &i, &raised, e, 1 << 24, &ON).unwrap();
        assert!((10_000..75_000).contains(&f.from.len()), "{} at {e}", f.from.len());
        assert!(longest(&f) <= e * 1.45);
        assert_closed(&f);
        assert_eq!(edge_within(&p, &i, &raised, 30.0, 50_000), 30.0);
    }
}

#[test]
fn the_edge_length_follows_the_smallest_pattern() {
    let noise = |scale: f32| vec![[1.0, 0.0, 0.0, 0.0], [2.0, 0.0, 0.0, 0.0], [scale, 2.0, 0.5, 0.0]];
    assert_eq!(edge_wanted(&noise(4.0), 100.0), 0.4);
    assert_eq!(edge_wanted(&noise(0.01), 100.0), 100.0 * FINE);
    assert_eq!(edge_wanted(&[], 120.0), 2.0);
}

#[test]
fn a_stopped_split_gives_nothing() {
    let (p, n, i) = block(Vec3::ONE);
    assert_eq!(refine(&p, &n, &i, &[true; 12], 0.1, 1 << 20, &|| true), None);
}

#[test]
fn split_triangles_carry_the_texture_coordinates_on() {
    let (p, n, i) = block(Vec3::new(9.0, 4.0, 6.0));
    let own: Vec<[f32; 2]> = p.iter().zip(&n).map(|(p, n)| [p.x * 0.3 - p.y * 0.1 + n.z, p.z * 0.25 + p.y]).collect();
    let f = refine(&p, &n, &i, &[true; 12], 1.0, 1 << 20, &ON).unwrap();
    let got = f.carried(&own);
    assert!(got.len() == f.positions.len() && got.len() > 300, "{}", got.len());
    for ((uv, p), n) in got.iter().zip(&f.positions).zip(&f.normals) {
        let want = [p.x * 0.3 - p.y * 0.1 + n.z, p.z * 0.25 + p.y];
        assert!((0..2).all(|k| (uv[k] - want[k]).abs() < 1e-4), "{uv:?} {want:?}");
    }
}
