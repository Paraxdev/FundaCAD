use super::fem_tetmesh::{audit, ball, cuboid, digest, join, rotate, slanted, sphere, surface_volume, torus, tube};
use fundacad_geom::fem::needs::{narrow_faces, size_for, thin_walls};
use fundacad_geom::fem::tetmesh::*;
use fundacad_geom::fem::{MeshOptions, MeshStats, Need, SurfaceMesh, TetMesh};

type V3 = [f64; 3];

fn graded(surface: &SurfaceMesh, size: f64, needs: &[Need]) -> Result<(TetMesh, MeshStats), MeshError> {
    tetrahedralize_graded(surface, &MeshOptions { size, max_tets: 0 }, needs, &mut || true)
}

fn walls(surface: &SurfaceMesh, size: f64) -> Vec<Need> {
    thin_walls(surface, size, &mut || true).unwrap().needs
}

fn random(mut seed: u64) -> impl FnMut() -> f64 {
    move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn shifted(off: V3) -> impl Fn(V3) -> V3 {
    move |p| [p[0] + off[0], p[1] + off[1], p[2] + off[2]]
}

/// A slab with a thin fin standing on the middle of its top, as one surface whose large triangles stay large.
fn finned_slab(fin: f64) -> SurfaceMesh {
    let (half, top, tip, depth) = (10.0, 6.0, 12.0, 12.0);
    let outline = [
        [-half, 0.0],
        [half, 0.0],
        [half, top],
        [0.5 * fin, top],
        [0.5 * fin, tip],
        [-0.5 * fin, tip],
        [-0.5 * fin, top],
        [-half, top],
    ];
    let n = outline.len() as u32;
    let mut m = SurfaceMesh::default();
    for y in [0.0, depth] {
        m.positions.extend(outline.iter().map(|p| slanted([p[0], y, p[1]])));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.triangles.extend([[i, j, j + n], [i, j + n, i + n]]);
        m.face_ids.extend([i, i]);
    }
    for t in [[0, 1, 2], [0, 2, 3], [0, 3, 6], [0, 6, 7], [3, 4, 5], [3, 5, 6]] {
        m.triangles.push([t[0], t[2], t[1]]);
        m.triangles.push(t.map(|i| i + n));
        m.face_ids.extend([n, n + 1]);
    }
    if surface_volume(&m) < 0.0 {
        m.triangles.iter_mut().for_each(|t| t.swap(1, 2));
    }
    m
}

#[test]
fn quality_over_random_shapes_and_needs() {
    let mut rnd = random(99);
    let count = if cfg!(debug_assertions) { 30 } else { 180 };
    for levels in 1..=2 {
        let (mut worst, mut flat, mut tets, mut refused) = ((180.0f64, 0.0f64), 0, 0, 0);
        for k in 0..count {
            let off = [rnd(), rnd(), rnd()];
            let s = match k % 3 {
                0 => sphere(off, 1.5 + 4.0 * rnd(), 64, 32),
                1 => torus(3.0 + 2.0 * rnd(), 1.0 + 1.0 * rnd(), 64, 24),
                _ => {
                    let (a, b, c) = (rnd() * 3.0, rnd() * 3.0, rnd() * 3.0);
                    let size = [2.0 + 5.0 * rnd(), 2.0 + 5.0 * rnd(), 1.5 + 5.0 * rnd()];
                    cuboid(size, &|p| shifted(off)(rotate(p, a, b, c)))
                }
            };
            let needs: Vec<Need> = (0..2)
                .map(|_| {
                    let at = s.positions[(rnd() * s.positions.len() as f64) as usize];
                    Need { at, reach: 0.2 + 1.2 * rnd(), size: 0.5 / (1 << levels) as f64 }
                })
                .collect();
            let name = format!("shape {k}, {levels} levels");
            let (m, stats) = match graded(&s, 0.5, &needs) {
                Ok(made) => made,
                // The warp can turn an element over, then the caller takes its even retry.
                Err(MeshError::TooThin { .. }) => {
                    refused += 1;
                    continue;
                }
                Err(e) => panic!("{name}: {e}"),
            };
            audit(&m, &stats, 1).unwrap_or_else(|e| panic!("{name}: {e}"));
            worst = (worst.0.min(stats.min_dihedral_deg), worst.1.max(stats.max_dihedral_deg));
            flat += usize::from(stats.min_dihedral_deg < 10.0);
            tets += m.tets.len();
        }
        eprintln!("{levels} levels: {tets} tets, {worst:?} deg, {flat} of {count} under 10 deg, {refused} refused");
        assert!(refused <= 1 + count / 50, "{refused} of {count} refused");
        assert!(worst.0 >= 5.0 && worst.1 <= 175.0, "{worst:?}");
    }
}

#[test]
fn a_graded_mesh_repeats_to_the_bit() {
    let s = ball([0.13, -0.42, 0.77], 5.0, 3);
    let needs = [Need { at: [4.2, 1.1, 2.9], reach: 1.4, size: 0.25 }];
    let digests = [0, 1].map(|_| digest(&graded(&s, 0.9, &needs).unwrap().0));
    assert_eq!(digests[0], digests[1]);
}

#[test]
fn a_fin_lost_by_the_lattice_comes_back_with_smaller_elements_at_it_alone() {
    let s = finned_slab(0.8);
    let even = |size| tetrahedralize(&s, &MeshOptions { size, max_tets: 0 }, &mut || true);
    assert!(matches!(even(1.6), Err(MeshError::TooThin { .. })));
    let needs = walls(&s, 1.6);
    assert!(!needs.is_empty());
    // The fin stands at x = 0 over z = 6 in its own frame.
    let (middle, across) = (slanted([0.0, 6.0, 9.0]), slanted([1.0, 6.0, 9.0]));
    let axis = [0, 1, 2].map(|a| across[a] - middle[a]);
    for n in &needs {
        let off: f64 = (0..3).map(|a| (n.at[a] - middle[a]) * axis[a]).sum();
        assert!(off.abs() < 0.05 && (n.size - 0.88).abs() < 1e-9, "{n:?}");
    }
    let (m, stats) = graded(&s, 1.6, &needs).unwrap();
    audit(&m, &stats, 1).unwrap();
    let whole = even(0.88).unwrap().0.tets.len();
    eprintln!("fin: {} graded, {whole} even", m.tets.len());
    assert!(m.tets.len() * 2 < whole);
    assert!((stats.volume / surface_volume(&s) - 1.0).abs() < 0.03);
}

#[test]
fn walls_that_fit_or_cannot_be_saved_and_gaps_ask_for_nothing() {
    let at = |z: f64| move |p: V3| slanted([p[0], p[1], p[2] + z]);
    let plate = |t: f64| cuboid([12.0, 9.0, t], &slanted);
    assert!(walls(&plate(1.6), 1.6).is_empty());
    assert!(walls(&plate(0.3), 1.6).is_empty());
    assert_eq!(walls(&plate(1.0), 1.6).iter().filter(|n| (n.size - 1.1).abs() > 1e-9).count(), 0);
    assert!(!walls(&plate(1.0), 1.6).is_empty());
    let apart = join(&cuboid([12.0, 9.0, 5.0], &at(0.0)), &cuboid([12.0, 9.0, 5.0], &at(6.0)));
    assert!(walls(&apart, 1.6).is_empty());
}

#[test]
fn a_grid_past_the_limit_stops_and_never_grows() {
    let s = tube(6.0, 4.9, 20.0, 64);
    let needs = walls(&s, 1.8);
    let stopped = tetrahedralize_graded(&s, &MeshOptions { size: 1.8, max_tets: 2000 }, &needs, &mut || true);
    assert_eq!(stopped.unwrap_err(), MeshError::TooManyElements { max_tets: 2000 });
    let cancelled = tetrahedralize_graded(&s, &MeshOptions { size: 1.8, max_tets: 0 }, &needs, &mut || false);
    assert_eq!(cancelled.unwrap_err(), MeshError::Cancelled);
}

#[test]
fn the_lattice_shrinks_a_little_when_half_cells_then_carry_the_wall() {
    // Halves of 2.0 mm are too large for a 0.9 mm wall by a hair, and quarters would take eight times the elements.
    let close = size_for(0.9, 2.0);
    assert!((1.8..2.0).contains(&close) && close / 2.0 <= 0.9 * 1.1, "{close}");
    for (wall, size) in [(1.2, 2.0), (0.6, 2.0), (0.1, 2.0)] {
        assert_eq!(size_for(wall, size), size);
    }
}

#[test]
fn the_elements_walls_take_are_told_before_the_grid_is_built() {
    let s = finned_slab(0.8);
    let told = thin_walls(&s, 1.6, &mut || true).unwrap();
    let built = graded(&s, 1.6, &told.needs).unwrap().0.tets.len() as f64;
    assert!(told.least > 0.1 * built && told.least < built, "{} against {built}", told.least);
}

#[test]
fn a_narrow_face_asks_for_two_rows_when_the_study_needs_it() {
    let s = finned_slab(1.2);
    let (tip, bottom) = (4, 0);
    assert_eq!(narrow_faces(&s, [tip], 1.6, &mut || false), Err(MeshError::Cancelled));
    let mut needs = narrow_faces(&s, [bottom, tip, tip], 1.6, &mut || true).unwrap();
    assert_eq!(needs, narrow_faces(&s, [tip], 1.6, &mut || true).unwrap());
    assert!(!needs.is_empty() && needs.iter().all(|n| n.size > 0.5 && n.size < 0.6), "{needs:?}");
    assert!(narrow_faces(&s, [bottom], 1.6, &mut || true).unwrap().is_empty());
    assert!(narrow_faces(&s, [tip], 0.5, &mut || true).unwrap().is_empty());
    needs.extend(walls(&s, 1.6));
    let (m, stats) = graded(&s, 1.6, &needs).unwrap();
    audit(&m, &stats, 1).unwrap();
    let held = m.node_faces.iter().filter(|n| n.1 == tip).map(|n| m.nodes[n.0 as usize]);
    let (middle, side) = (slanted([0.0, 0.0, 0.0]), slanted([1.0, 0.0, 0.0]));
    let across = held.map(|p| (0..3).map(|a| (p[a] - middle[a]) * (side[a] - middle[a])).sum::<f64>());
    let (lo, hi) = across.fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
    assert!(lo < -0.25 && hi > 0.25, "{lo} to {hi}");
}
