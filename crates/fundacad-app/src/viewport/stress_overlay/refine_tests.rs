use super::*;

fn engine<'a>(
    positions: &'a [f64],
    indices: &'a [u32],
    face_ids: &'a [u32],
    values: &'a [f64],
    displacement: &'a [f64],
) -> Engine<'a> {
    Engine { positions, indices, face_ids, values, displacement }
}

fn values_for(n: usize) -> Vec<f64> {
    (0..n).map(|i| 2. + ((i * 7) % 5) as f64 * 3.5).collect()
}

const TETRA_P: [f64; 12] = [0., 0., 0., 12., 1., 0., 2., 9., 0.5, 3., 2., 11.];
const TETRA_I: [u32; 12] = [0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3];

const BOX: [f64; 3] = [20., 12., 7.];

fn box_mesh() -> (Vec<f64>, Vec<u32>, Vec<u32>) {
    let [x, y, z] = BOX;
    let pts = [[0., 0., 0.], [x, 0., 0.], [x, y, 0.], [0., y, 0.], [0., 0., z], [x, 0., z], [x, y, z], [0., y, z]];
    let quads = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
    let indices = quads.iter().flat_map(|&[a, b, c, d]| [a, b, c, a, c, d]).collect();
    let faces = (0..6).flat_map(|i| [i, i]).collect();
    (pts.concat(), indices, faces)
}

/// Two triangles hinged on the edge 0-1, folded `deg` degrees out of plane.
fn hinge(deg: f64) -> Vec<f64> {
    let r = deg.to_radians();
    vec![0., 0., 0., 10., 0., 0., 4., 6., 0., 5., -6. * r.cos(), 6. * r.sin()]
}

/// Whether the hinge edge's new vertex, the first edge made, sits on the edge's midpoint.
fn hinge_creased(deg: f64, faces: &[u32]) -> bool {
    let p = hinge(deg);
    let d = refine_surface(&engine(&p, &[0, 1, 2, 1, 0, 3], faces, &values_for(4), &[]), 1);
    let e = &d.positions[12..15];
    (e[0] - 5.).abs() < 1e-5 && e[1].abs() < 1e-5 && e[2].abs() < 1e-5
}

#[test]
fn the_level_fits_the_budget() {
    assert_eq!(refine_level(0, DRAWN_BUDGET), 0);
    assert_eq!(refine_level(12_500, DRAWN_BUDGET), 2);
    assert_eq!(refine_level(12_501, DRAWN_BUDGET), 1);
    assert_eq!(refine_level(50_000, DRAWN_BUDGET), 1);
    assert_eq!(refine_level(50_001, DRAWN_BUDGET), 0);
}

#[test]
fn quadruples_the_triangles_each_level_and_adds_one_vertex_per_edge() {
    let v = values_for(4);
    let counts: Vec<[usize; 5]> = (0..3)
        .map(|l| {
            let d = refine_surface(&engine(&TETRA_P, &TETRA_I, &[], &v, &[]), l);
            [d.positions.len() / 3, d.indices.len() / 3, d.parent.len(), d.local.len(), d.values.len()]
        })
        .collect();
    assert_eq!(counts, vec![[4, 4, 4, 4, 4], [10, 16, 16, 16, 10], [34, 64, 64, 64, 34]]);
}

#[test]
fn level_zero_is_the_engine_surface_each_triangle_its_own_parent() {
    let v = values_for(4);
    let d = refine_surface(&engine(&TETRA_P, &TETRA_I, &[], &v, &[]), 0);
    assert_eq!(d.positions, TETRA_P.to_vec());
    assert_eq!(d.indices, TETRA_I.to_vec());
    assert_eq!(d.parent, vec![0, 1, 2, 3]);
    assert_eq!(d.local[0], [0., 0., 1., 0., 0., 1.]);
    assert_eq!(d.displacement, None);
}

#[test]
fn keeps_a_box_a_box() {
    let (p, i, f) = box_mesh();
    for level in [1, 2] {
        let d = refine_surface(&engine(&p, &i, &f, &values_for(8), &[]), level);
        for q in d.positions.chunks_exact(3) {
            let to_side = (0..3).map(|k| q[k].abs().min((q[k] - BOX[k]).abs())).fold(f64::INFINITY, f64::min);
            assert!(to_side < 1e-9, "{q:?}");
            assert!((0..3).all(|k| q[k] > -1e-9 && q[k] < BOX[k] + 1e-9), "{q:?}");
        }
        assert_eq!(&d.positions[..24], &p[..]);
    }
}

#[test]
fn pulls_a_raised_inner_vertex_toward_its_six_neighbours_by_loops_weights() {
    const N: usize = 7;
    let mut p = Vec::new();
    for j in 0..N {
        for i in 0..N {
            p.extend([i as f64 * 10. + j as f64 * 4.2, i as f64 * 0.7 + j as f64 * 8.9, 0.]);
        }
    }
    let centre = 3 * N + 3;
    p[centre * 3 + 2] = 1.2;
    let mut idx = Vec::new();
    for j in 0..N - 1 {
        for i in 0..N - 1 {
            let v = (j * N + i) as u32;
            idx.extend([v, v + 1, v + N as u32, v + 1, v + N as u32 + 1, v + N as u32]);
        }
    }
    let d = refine_surface(&engine(&p, &idx, &[], &values_for(N * N), &[]), 1);
    let h: Vec<f64> = [centre, centre + 1, centre - N, 0].iter().map(|&v| d.positions[v * 3 + 2]).collect();
    for (got, want) in h.iter().zip([0.75, 0.075, 0.075, 0.]) {
        assert!((got - want).abs() < 1e-9, "{h:?}");
    }
}

#[test]
fn keeps_a_held_face_held() {
    let (p, i, f) = box_mesh();
    let disp: Vec<f64> = (0..8)
        .flat_map(|v| if v < 4 { [0., 0., 0.] } else { [0.3 + v as f64 * 0.05, -0.2, -1.5 + v as f64 * 0.1] })
        .collect();
    let d = refine_surface(&engine(&p, &i, &f, &values_for(8), &disp), 2);
    let dd = d.displacement.unwrap();
    for v in 0..d.positions.len() / 3 {
        if d.positions[v * 3 + 2].abs() < 1e-9 {
            assert_eq!(&dd[v * 3..v * 3 + 3], &[0., 0., 0.]);
        }
    }
}

#[test]
fn refining_the_bent_shape_is_the_refined_shape_bent() {
    let disp = [0., 0., 0., 0.4, -0.1, -2., 0.2, 0.1, -1.1, 0.05, 0.3, -0.6];
    let scale = 2.5;
    let v = values_for(4);
    let bent: Vec<f64> = TETRA_P.iter().zip(disp).map(|(x, d)| x + scale * d).collect();
    let a = refine_surface(&engine(&TETRA_P, &TETRA_I, &[], &v, &disp), 2);
    let b = refine_surface(&engine(&bent, &TETRA_I, &[], &v, &[]), 2);
    let ad = a.displacement.unwrap();
    for (k, x) in b.positions.iter().enumerate() {
        assert!((x - (a.positions[k] + scale * ad[k])).abs() < 1e-9);
    }
}

#[test]
fn keeps_the_engine_values_at_its_vertices_and_every_value_in_range() {
    let (p, i, f) = box_mesh();
    let v = values_for(8);
    let d = refine_surface(&engine(&p, &i, &f, &v, &[]), 2);
    assert_eq!(&d.values[..8], &v[..]);
    let (lo, hi) = (2., 2. + 4. * 3.5);
    assert!(d.values.iter().all(|&x| x >= lo - 1e-9 && x <= hi + 1e-9));
    assert_eq!(d.values.iter().copied().fold(f64::MIN, f64::max), hi);
}

#[test]
fn creases_a_fold_between_two_faces_above_15_degrees() {
    assert_eq!([hinge_creased(14., &[3, 8]), hinge_creased(16., &[3, 8])], [false, true]);
}

#[test]
fn creases_a_fold_inside_one_face_or_with_no_faces_above_40_degrees() {
    assert_eq!(
        [hinge_creased(39., &[5, 5]), hinge_creased(41., &[5, 5]), hinge_creased(39., &[]), hinge_creased(41., &[])],
        [false, true, false, true]
    );
}

#[test]
fn the_children_tile_their_parent_whole() {
    let (p, i, f) = box_mesh();
    let d = refine_surface(&engine(&p, &i, &f, &values_for(8), &[]), 2);
    let mut area = [0.; 12];
    for (t, l) in d.local.iter().enumerate() {
        let twice = (l[2] - l[0]) * (l[5] - l[1]) - (l[4] - l[0]) * (l[3] - l[1]);
        area[d.parent[t] as usize] += twice.abs() / 2.;
    }
    assert!(area.iter().all(|a| (a - 0.5).abs() < 1e-12), "{area:?}");
}
