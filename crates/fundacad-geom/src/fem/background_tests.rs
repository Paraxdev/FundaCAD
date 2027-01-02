use super::super::tetmesh::orient;
use super::super::SurfaceMesh;
use super::*;
use std::collections::BTreeMap;

fn slab(size: V3, at: V3) -> Surface {
    let positions = (0..8).map(|i| [0, 1, 2].map(|a| at[a] + if i >> a & 1 == 1 { size[a] } else { 0.0 })).collect();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for a in 0..3 {
        let (b, c) = (1 << ((a + 1) % 3), 1 << ((a + 2) % 3));
        triangles.extend([[0, c, b | c], [0, b | c, b]]);
        triangles.extend([[0, b, b | c], [0, b | c, c]].map(|t| t.map(|i| i | 1 << a)));
    }
    let face_ids = (0..12).map(|t| t / 2).collect();
    Surface::new(&SurfaceMesh { positions, triangles, face_ids }).unwrap()
}

fn graded(surf: &Surface, needs: &[Need]) -> Graded {
    Graded::new(surf, 1.0, needs, 1_000_000, &mut || true).unwrap()
}

/// Faces of the grid that only one tetrahedron has, after checking that two share every other from opposite sides.
fn open_faces(g: &Graded) -> Vec<[u32; 3]> {
    let pos: Vec<V3> = (0..g.count()).map(|v| g.position(v)).collect();
    let mut faces: BTreeMap<[u32; 3], Vec<f64>> = BTreeMap::new();
    for t in &g.tets {
        assert!(orient(&t.map(|v| pos[v as usize])).abs() > 1e-9, "{t:?} is flat");
        for k in 0..4 {
            let mut f = [t[(k + 1) % 4], t[(k + 2) % 4], t[(k + 3) % 4]];
            f.sort_unstable();
            let side = orient(&[f[0], f[1], f[2], t[k]].map(|v| pos[v as usize]));
            faces.entry(f).or_default().push(side);
        }
    }
    for (f, sides) in &faces {
        assert!(sides.len() == 1 || sides.len() == 2 && sides[0] * sides[1] < 0.0, "{f:?} {sides:?}");
    }
    faces.into_iter().filter(|f| f.1.len() == 1).map(|f| f.0).collect()
}

#[test]
fn the_grid_fills_space_around_the_part_whatever_the_needs() {
    let (size, at) = ([6.3, 5.1, 4.2], [0.37, -0.21, 11.9]);
    let surf = slab(size, at);
    let ball = |x: f64, y: f64, z: f64, reach: f64, size: f64| Need { at: [x, y, z], reach, size };
    let cases = [
        vec![],
        vec![ball(3.1, 2.2, 14.0, 0.8, 0.5)],
        vec![ball(3.1, 2.2, 14.0, 0.01, 0.25)],
        vec![ball(0.4, -0.2, 12.0, 1.1, 0.3), ball(6.5, 4.8, 16.0, 0.6, 0.6), ball(3.0, 1.0, 13.0, 0.3, 0.25)],
        // A ball that leaves the part altogether cannot carry the grid along.
        vec![ball(-3.0, 2.0, 14.0, 4.0, 0.25)],
    ];
    for (i, needs) in cases.iter().enumerate() {
        let g = graded(&surf, needs);
        let open = open_faces(&g);
        let pos: Vec<V3> = (0..g.count()).map(|v| g.position(v)).collect();
        let filled: f64 = g.tets.iter().map(|t| orient(&t.map(|v| pos[v as usize])).abs() / 6.0).sum();
        for f in &open {
            let p = f.map(|v| pos[v as usize]);
            let at_part = (0..3).all(|a| {
                let (lo, hi) = p.iter().fold((f64::MAX, f64::MIN), |(l, h), q| (l.min(q[a]), h.max(q[a])));
                hi >= at[a] && lo <= at[a] + size[a]
            });
            assert!(!at_part, "case {i}: an open face reaches the part at {p:?}");
        }
        let centers = g.points.iter().filter(|p| p.iter().all(|x| x % UNITS == UNITS / 2)).count();
        assert!((filled - centers as f64).abs() < 1e-6, "case {i}: {filled} of {centers} cubes");
        let finest = needs.iter().map(|n| n.size).fold(1.0, f64::min);
        for need in needs.iter().filter(|n| n.at[0] > 0.0) {
            let v = (0..g.count()).min_by(|&a, &b| norm(sub(pos[a], need.at)).total_cmp(&norm(sub(pos[b], need.at))));
            let mut beside = Vec::new();
            g.neighbors(v.unwrap(), &mut beside);
            assert!(beside.iter().all(|n| n.len <= need.size.max(finest) * 1.5), "case {i}: {need:?}");
        }
    }
}

#[test]
fn edges_change_by_one_halving_at_most_around_a_point() {
    let surf = slab([6.3, 5.1, 4.2], [0.37, -0.21, 11.9]);
    let g = graded(&surf, &[Need { at: [3.1, 2.2, 14.0], reach: 0.01, size: 0.25 }]);
    let mut beside = Vec::new();
    let mut sizes = [false; 3];
    for v in 0..g.count() {
        g.neighbors(v, &mut beside);
        let along = beside.iter().map(|n| n.len).fold((f64::MAX, 0.0f64), |(l, h), x| (l.min(x), h.max(x)));
        assert!(along.1 <= 4.0 * along.0, "{along:?}");
        if g.even[v] {
            assert_eq!(beside.len(), 14);
            sizes[(-along.1.log2()).round() as usize] = true;
        }
    }
    assert!(sizes[0], "the lattice stays away from the need");
}

#[test]
fn a_ball_extending_far_beyond_the_part_only_refines_the_lattice() {
    let surf = slab([2.0, 2.0, 2.0], [0.0; 3]);
    let grid = |reach| graded(&surf, &[Need { at: [1.0; 3], reach, size: 0.5 }]);
    let whole = grid(10.0);
    let far = grid(1e12);
    assert_eq!(far.points, whole.points);
    assert_eq!(far.tets, whole.tets);
}

#[test]
fn the_grid_stops_at_its_cap_and_when_cancelled() {
    let surf = slab([6.3, 5.1, 4.2], [0.0; 3]);
    let needs = [Need { at: [3.0, 2.0, 2.0], reach: 3.0, size: 0.25 }];
    let stopped = Graded::new(&surf, 1.0, &needs, 2000, &mut || true);
    assert!(matches!(stopped, Err(MeshError::TooManyElements { .. })));
    assert!(matches!(Graded::new(&surf, 1.0, &needs, 1_000_000, &mut || false), Err(MeshError::Cancelled)));
}
