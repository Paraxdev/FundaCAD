use super::*;
use crate::vec3::*;

fn fitted(cage: &Cage, tolerance: f64) -> Patches {
    patches(cage, tolerance, &|| false).unwrap().unwrap()
}

/// Both ways round every shared side, each patch must run through the same places with the same normal.
fn seams(cage: &Cage) -> (f64, f64) {
    let made = fitted(cage, 1e-9);
    let mut sides = Vec::new();
    for p in &made.faces {
        for s in 0..4 {
            let run: Vec<(P3, P3)> = (0..=16)
                .map(|i| {
                    let t = i as f64 / 16.0;
                    let (u, v) = [(t, 0.0), (1.0, t), (1.0 - t, 1.0), (0.0, 1.0 - t)][s];
                    (p.at(u, v), p.normal(u, v))
                })
                .collect();
            sides.push(run);
        }
    }
    let (mut gap, mut turn): (f64, f64) = (0.0, 0.0);
    let mut shared = 0;
    for (i, a) in sides.iter().enumerate() {
        for b in &sides[i + 1..] {
            if distance(a[0].0, b[16].0) > 1e-9 || distance(a[16].0, b[0].0) > 1e-9 || distance(a[8].0, b[8].0) > 0.1 {
                continue;
            }
            shared += 1;
            for (j, (p, n)) in a.iter().enumerate() {
                gap = gap.max(distance(*p, b[16 - j].0));
                if j > 0 && j < 16 {
                    turn = turn.max(dot(*n, b[16 - j].1).clamp(-1.0, 1.0).acos().to_degrees());
                }
            }
        }
    }
    assert!(shared > 0);
    (gap, turn)
}

#[test]
fn neighbors_meet_without_a_gap_or_a_kink() {
    for (name, cage, kink) in [
        ("cube", cube(), 0.6),
        ("box", cuboid([10.0, 20.0, 30.0], [2, 3, 2]), 0.6),
        ("ball", sphere(10.0, 2), 0.3),
        ("ring", torus(20.0, 5.0, 8, 6), 1e-3),
        ("can", cylinder(5.0, 20.0, 8, 3), 0.6),
    ] {
        let (gap, turn) = seams(&cage);
        println!("{name}: gap {gap:e}, kink {turn}");
        assert!(gap < 1e-9, "{name}: {gap}");
        assert!(turn < kink, "{name}: {turn}");
    }
}

#[test]
fn only_the_uneven_corners_of_a_large_cage_are_made_finer() {
    let cage = cuboid([40.0; 3], [24; 3]);
    let made = fitted(&cage, 1e-9);
    assert_eq!(made.faces.iter().filter(|p| p.spans > 1).count(), 24);
    let calls = std::cell::Cell::new(0);
    let stop = || calls.replace(calls.get() + 1) == 2;
    assert!(patches(&cage, 1e-9, &stop).unwrap().is_none());
}

#[test]
fn a_ring_is_made_of_single_exact_pieces() {
    let made = fitted(&torus(20.0, 5.0, 8, 8), 0.0);
    assert!(made.faces.iter().all(|p| p.spans == 1));
    assert_eq!(made.deviation, 0.0);
}

#[test]
fn the_single_piece_is_where_endless_subdivision_ends() {
    let mut cage = torus(20.0, 5.0, 8, 8);
    cage.points[3] = [30.0, 4.0, 9.0];
    let made = fitted(&cage, 0.0);
    let smooth = Smooth::new(&cage, 2).unwrap();
    let shape = smooth.shape(&cage.points);
    for p in shape.spots {
        let near = made
            .faces
            .iter()
            .flat_map(|f| (0..25).map(move |i| f.at((i % 5) as f64 / 4.0, (i / 5) as f64 / 4.0)))
            .map(|q| distance(p, q))
            .fold(f64::MAX, f64::min);
        assert!(near < 1e-9, "{near}");
    }
}

#[test]
fn uneven_corners_stay_within_the_asked_tolerance() {
    let made = fitted(&cuboid([40.0; 3], [2; 3]), 0.01);
    println!("{} spans, {}", made.faces[0].spans, made.deviation);
    assert!(made.deviation <= 0.01);
}

#[test]
fn a_fully_sharp_cube_stays_a_cube() {
    let mut cage = cube();
    cage.creases = cage.edges();
    let made = fitted(&cage, 1e-6);
    assert!(made.faces.iter().all(|p| p.spans == 1));
    for p in &made.faces {
        let c = p.at(0.3, 0.7);
        assert!(c.iter().any(|x| (x.abs() - 5.0).abs() < 1e-9), "{c:?}");
    }
    close(cage.spots().unwrap()[0], [-5.0; 3], 1e-12);
}

#[test]
fn a_sharp_rim_leaves_a_flat_lid() {
    let mut cage = cube();
    cage.creases = vec![[4, 5], [5, 7], [7, 6], [6, 4]];
    let (gap, _) = seams(&cage);
    assert!(gap < 1e-9);
    let made = fitted(&cage, 1e-3);
    let lid = made.faces.iter().find(|p| p.face == 1).unwrap();
    for i in 0..25 {
        let z = lid.at((i % 5) as f64 / 4.0, (i / 5) as f64 / 4.0)[2];
        assert!((z - 5.0).abs() < 1e-9, "{z}");
    }
}

#[test]
fn a_sheet_keeps_its_corners() {
    let cage = plane([20.0, 10.0], [3, 2]);
    let spots = cage.spots().unwrap();
    close(spots[0], [-10.0, -5.0, 0.0], 1e-12);
    let made = fitted(&cage, 0.0);
    assert!(made.faces.iter().all(|p| p.spans == 1));
    assert!(seams(&cage).0 < 1e-9);
}

#[test]
fn faces_with_any_number_of_sides_work() {
    let mut cage = cube();
    cage.delete(&[], &[[4, 5]], &[], &Mirror::default()).unwrap();
    assert!(cage.faces.iter().any(|f| f.len() != 4));
    let (gap, turn) = seams(&cage);
    println!("kink {turn}");
    assert!(gap < 1e-9);
    let top = sweep(
        &[0.0, 5.0].map(|z| {
            (0..5)
                .map(|i| {
                    let a = i as f64 * 1.2566;
                    [a.cos() * 4.0, a.sin() * 4.0, z]
                })
                .collect()
        }),
        false,
        true,
    );
    assert!(top.volume() > 0.0);
    assert!(seams(&top).0 < 1e-9);
}

#[test]
fn the_skin_looks_out_and_names_its_faces() {
    let cage = sphere(10.0, 2);
    let smooth = Smooth::new(&cage, 3).unwrap();
    let skin = smooth.skin(&smooth.shape(&cage.points));
    assert_eq!(skin.triangles.len(), skin.faces.len());
    for (p, n) in skin.positions.iter().zip(&skin.normals) {
        assert!((length(*p) - 10.0).abs() < 0.15, "{}", length(*p));
        assert!(dot(unit(*p), *n) > 0.99);
    }
    assert_eq!(skin.faces.iter().max(), Some(&(cage.faces.len() as u32 - 1)));
}

#[test]
fn light_breaks_at_a_sharp_edge_only() {
    let mut cage = cube();
    let count = |cage: &Cage| {
        let smooth = Smooth::new(cage, 1).unwrap();
        smooth.skin(&smooth.shape(&cage.points)).positions.len()
    };
    let soft = count(&cage);
    cage.creases = vec![[4, 5], [5, 7], [7, 6], [6, 4]];
    assert_eq!(count(&cage), soft + 8);
}

#[test]
fn curves_run_from_one_point_of_their_edge_to_the_other() {
    let cage = cylinder(5.0, 20.0, 6, 2);
    let smooth = Smooth::new(&cage, 2).unwrap();
    let shape = smooth.shape(&cage.points);
    let spots = cage.spots().unwrap();
    for ([a, b], curve) in cage.edges().into_iter().zip(smooth.curves(&shape)) {
        assert!(curve.len() == 5 || curve.len() == 9);
        close(curve[0], spots[a as usize], 1e-9);
        close(curve[curve.len() - 1], spots[b as usize], 1e-9);
    }
}
