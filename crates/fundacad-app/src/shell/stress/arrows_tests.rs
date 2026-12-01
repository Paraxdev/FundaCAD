use serde_json::json;

use super::*;
use crate::shell::stress::model::{new_load, Axis, Direction, FaceSet, Load};

/// A 10 by 10 square at z = 0 as face 0 and a 4 by 4 one at z = 5 as face 1, both two triangles facing +Z.
fn body() -> Body {
    Body {
        id: "b".into(),
        positions: vec![
            0., 0., 0., 10., 0., 0., 10., 10., 0., 0., 10., 0., //
            0., 0., 5., 4., 0., 5., 4., 4., 5., 0., 4., 5.,
        ],
        indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
        face_ids: vec![0, 0, 1, 1],
        ..Default::default()
    }
}

/// A closed 2 by 2 by 2 cube from (1, 1, 1), its faces wound outward, all one face.
fn cube() -> Body {
    let mut positions = Vec::new();
    for k in 0..8 {
        positions.extend([1. + 2. * (k & 1) as f32, 1. + 2. * (k >> 1 & 1) as f32, 1. + 2. * (k >> 2 & 1) as f32]);
    }
    let quads: [[u32; 4]; 6] = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let indices = quads.iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).collect();
    Body { id: "b".into(), positions, indices, face_ids: vec![0; 12], ..Default::default() }
}

/// A half cylinder of radius 10 about the Z axis from z = 0 to 10, on the +X side, as face 0 in 8 strips, and a flat
/// 2 by 2 face 1 at x = 6.4, nearer the cylinder's off surface centroid than the cylinder is.
fn curved() -> Body {
    let mut positions = Vec::new();
    for k in 0..=8 {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * k as f32 / 8.;
        positions.extend([10. * a.cos(), 10. * a.sin(), 0., 10. * a.cos(), 10. * a.sin(), 10.]);
    }
    let mut indices = Vec::new();
    for k in 0..8u32 {
        let (a, b, c, d) = (2 * k, 2 * k + 2, 2 * k + 3, 2 * k + 1);
        indices.extend([a, b, c, a, c, d]);
    }
    let n = positions.len() as u32 / 3;
    positions.extend([6.4, -1., 4., 6.4, 1., 4., 6.4, 1., 6., 6.4, -1., 6.]);
    indices.extend([n, n + 1, n + 2, n, n + 2, n + 3]);
    let mut face_ids = vec![0; 16];
    face_ids.extend([1, 1]);
    Body { id: "b".into(), positions, indices, face_ids, ..Default::default() }
}

fn setup(load: Load) -> Setup {
    let mut s = Setup::new(Some("b".into()));
    s.loads = vec![load];
    s
}

fn on_faces(points: &[[f64; 3]]) -> FaceSet {
    let selectors = points.iter().map(|p| json!({"kind": "face", "by": "nearest", "point": p, "body": "b"})).collect();
    FaceSet { selectors, facings: vec![None; points.len()] }
}

fn faces(b: &Body, sel: Value) -> Vec<u32> {
    faces_of(b, &face_shapes(b), &sel)
}

#[test]
fn a_selector_finds_the_face_its_point_lies_on() {
    let b = body();
    assert_eq!(faces(&b, json!({"point": [3., 7., 0.]})), [0]);
    assert_eq!(faces(&b, json!({"point": [1., 1., 5.1]})), [1]);
    assert_eq!(faces(&b, json!({"by": "tracked", "center": [8., 8., 0.1]})), [0]);
    assert_eq!(faces(&b, json!({"fp": {"centroid": [2., 2., 4.9]}})), [1]);
    assert_eq!(faces(&b, json!({"by": "tracked"})), Vec::<u32>::new());
    assert_eq!(faces(&b, json!({"by": "all"})), [0, 1]);
    assert_eq!(faces(&b, json!({"by": "normal", "dir": [0., 0., 2.]})), [0, 1]);
    assert_eq!(faces(&b, json!({"by": "normal", "dir": [1., 0., 0.]})), Vec::<u32>::new());
}

#[test]
fn a_curved_faces_fingerprint_takes_that_face_not_the_one_nearest_its_centroid() {
    let b = curved();
    let c = face_shapes(&b)[&0].centre;
    // The arc's centroid sits near 2R/pi from the axis, well off the surface, with the flat face's triangles nearer.
    assert!((c.x - 6.28).abs() < 0.05 && c.y.abs() < 1e-5 && (c.z - 5.).abs() < 1e-5, "{c}");
    assert_eq!(nearest_face(&b, c), Some(1));
    let fp = json!({"by": "match", "fp": {"centroid": [6.366, 0., 5.], "normal": [1., 0., 0.], "area": 314.16}});
    assert_eq!(faces(&b, fp), [0]);
    let flat = json!({"by": "match", "fp": {"centroid": [6.4, 0., 5.], "normal": [1., 0., 0.], "area": 4.}});
    assert_eq!(faces(&b, flat), [1]);
}

#[test]
fn a_fingerprint_weighs_its_normal_and_area_by_the_body_size_not_its_distance_from_the_origin() {
    let mut b = body();
    for p in b.positions.chunks_exact_mut(3) {
        p[0] += 1000.;
    }
    // Face 1's centre, its area since grown to face 0's: the centre still names face 1 however far out the body is.
    let fp = json!({"by": "match", "fp": {"centroid": [1002., 2., 5.], "normal": [0., 0., 1.], "area": 100.}});
    assert_eq!(faces(&b, fp), [1]);
}

#[test]
fn the_area_centre_weighs_each_triangle_by_its_area() {
    let b = body();
    let tris = |f: &[u32]| triangles_of(&b, f);
    assert!(area_centre(&tris(&[0])).unwrap().distance(DVec3::new(5., 5., 0.)) < 1e-9);
    let both = area_centre(&tris(&[0, 1])).unwrap();
    let want = (DVec3::new(5., 5., 0.) * 100. + DVec3::new(2., 2., 5.) * 16.) / 116.;
    assert!(both.distance(want) < 1e-9, "{both}");
    assert_eq!(area_centre(&tris(&[7])), None);
}

#[test]
fn a_force_stands_on_its_faces_centre_before_its_spot() {
    let mut l = new_load(1);
    l.direction = Direction::Axis(Axis::NegZ);
    l.force = 1000.;
    l.faces = on_faces(&[[3., 7., 0.]]);
    l.spots = vec![json!({"at": [1., 2., 3.], "radius": 1.})];
    let a = load_arrows(&setup(l.clone()), Some(&body()));
    assert_eq!(a.len(), 1);
    assert!(DVec3::from_array(a[0].at).distance(DVec3::new(5., 5., 0.)) < 1e-9);
    assert_eq!((a[0].dir, a[0].px, a[0].tip_at_root, a[0].color), ([0., 0., -1.], 200., false, LOAD_COLOR));
    l.faces = FaceSet::default();
    assert_eq!(load_arrows(&setup(l), Some(&body()))[0].at, [1., 2., 3.]);
}

#[test]
fn a_negative_force_points_the_other_way_at_its_size() {
    let mut l = new_load(1);
    l.direction = Direction::Axis(Axis::PosX);
    l.force = -1000.;
    l.spots = vec![json!({"at": [1., 2., 3.], "radius": 1.})];
    let a = load_arrows(&setup(l), Some(&body()));
    assert_eq!((a[0].dir, a[0].px), ([-1., 0., 0.], 200.));
}

#[test]
fn pressure_sites_spread_over_the_triangles_into_each() {
    let b = body();
    let tris = triangles_of(&b, &[0, 1]);
    let all = pressure_sites(&tris, 12);
    assert_eq!(all.len(), 4);
    assert!(all.iter().all(|(_, d)| *d == DVec3::new(0., 0., -1.)));
    // stress.ts: a step of ceil(4 / 2) from half a step in, so the second and fourth.
    let two = pressure_sites(&tris, 2);
    assert_eq!(two.iter().map(|s| s.0).collect::<Vec<_>>(), [all[1].0, all[3].0]);
    assert!(pressure_sites(&[], 12).is_empty());
}

#[test]
fn a_pressure_pushes_into_its_faces_and_spots_and_a_negative_one_pulls_out() {
    let mut l = new_load(1);
    l.kind = LoadKind::Pressure;
    l.pressure = 2.;
    l.faces = on_faces(&[[1., 1., 5.]]);
    l.spots = vec![
        json!({"at": [1., 2., 0.], "radius": 1., "normal": [0., 0., 1.]}),
        json!({"at": [3., 3., 0.], "radius": 1.}),
    ];
    let a = load_arrows(&setup(l.clone()), Some(&body()));
    assert_eq!(a.len(), 3);
    assert!(a.iter().all(|a| a.dir == [0., 0., -1.] && a.tip_at_root && a.px == 24. && a.color == LOAD_COLOR));
    assert_eq!(a[2].at, [1., 2., 0.]);
    assert!((a[0].at[2] - 5.).abs() < 1e-9);
    l.pressure = -2.;
    let a = load_arrows(&setup(l), Some(&body()));
    assert!(a.iter().all(|a| a.dir == [0., 0., 1.] && !a.tip_at_root));
}

#[test]
fn own_weight_hangs_from_the_centre_of_mass() {
    let mut s = Setup::new(Some("b".into()));
    let at = centre_of_mass(&cube()).unwrap();
    assert!(at.distance(DVec3::splat(2.)) < 1e-9, "{at}");
    assert!(load_arrows(&s, Some(&cube())).is_empty());
    s.gravity.on = true;
    s.gravity.direction = Axis::NegY;
    let a = load_arrows(&s, Some(&cube()));
    assert_eq!(a.len(), 1);
    assert_eq!((a[0].dir, a[0].px, a[0].tip_at_root, a[0].color), ([0., -1., 0.], 64., false, GRAVITY_COLOR));
    assert!(DVec3::from_array(a[0].at).distance(DVec3::splat(2.)) < 1e-9);
    assert_eq!(centre_of_mass(&Body::default()), None);
}

#[test]
fn no_arrow_without_a_place_a_direction_or_a_shown_body() {
    let mut l = new_load(1);
    l.direction = Direction::Axis(Axis::PosX);
    assert!(load_arrows(&setup(l.clone()), Some(&body())).is_empty());
    l.spots = vec![json!({"at": [1., 2., 3.], "radius": 1.})];
    assert!(load_arrows(&setup(l.clone()), None).is_empty());
    l.direction = Direction::Custom;
    l.custom = [0., 0., 0.];
    assert!(load_arrows(&setup(l.clone()), Some(&body())).is_empty());
    l.kind = LoadKind::Pressure;
    assert!(load_arrows(&setup(l), Some(&body())).is_empty());
}

#[test]
fn own_weight_on_a_surface_without_volume_hangs_from_its_area_centre() {
    let flat = Body {
        id: "b".into(),
        positions: vec![0., 0., 0., 10., 0., 0., 10., 4., 0., 0., 4., 0.],
        indices: vec![0, 1, 2, 0, 2, 3],
        face_ids: vec![0, 0],
        ..Default::default()
    };
    assert_eq!(centre_of_mass(&flat), None);
    let mut s = Setup::new(Some("b".into()));
    s.gravity.on = true;
    let a = load_arrows(&s, Some(&flat));
    assert_eq!(a.len(), 1);
    assert!(DVec3::from_array(a[0].at).distance(DVec3::new(5., 2., 0.)) < 1e-9, "{:?}", a[0].at);
    assert!(load_arrows(&s, Some(&Body::default())).is_empty());
}

#[test]
fn a_negative_forces_arrow_snaps_first_to_the_way_it_points_then_into_the_face_then_the_other_axes() {
    let mut l = new_load(1);
    l.direction = Direction::Axis(Axis::PosX);
    l.force = -50.;
    l.faces = on_faces(&[[3., 7., 0.]]);
    l.faces.facings = vec![Some(([0., 0., 1.], 1.))];
    let g = force_grab(&l).unwrap();
    assert_eq!((g.load, g.force), (1, 50.));
    let words: Vec<_> = g.snaps.iter().map(|s| s.word).collect();
    assert_eq!(words, ["-X", "into", "-Z", "+Z", "+X", "+Y", "-Y"]);
    assert_eq!(g.snaps[0].dir, [-1., 0., 0.]);
    let a = load_arrows(&setup(l), Some(&body()));
    assert_eq!(a[0].grab, Some(g));
}

#[test]
fn a_force_with_no_direction_cannot_be_dragged_and_a_pressure_never_can() {
    let mut l = new_load(1);
    l.direction = Direction::Custom;
    l.custom = [0., 0., 0.];
    assert_eq!(force_grab(&l), None);
    l.kind = LoadKind::Pressure;
    l.spots = vec![json!({"at": [1., 2., 3.], "radius": 1., "normal": [0., 0., 1.]})];
    assert!(load_arrows(&setup(l), Some(&body())).iter().all(|a| a.grab.is_none()));
}

#[test]
fn a_negative_force_into_the_face_snaps_first_to_the_reversed_vector_as_custom() {
    let mut l = new_load(1);
    l.direction = Direction::Into;
    l.force = -5.;
    l.faces = on_faces(&[[3., 7., 0.]]);
    l.faces.facings = vec![Some(([0., 0., 1.], 1.))];
    let g = force_grab(&l).unwrap();
    assert_eq!((g.snaps[0].word, g.snaps[1].word), ("custom", "into"));
    let into = force_direction(&l).unwrap();
    assert_eq!(g.snaps[0].dir, into.map(|c| -c + 0.));
    assert_eq!(g.snaps[1].dir, into);
}
