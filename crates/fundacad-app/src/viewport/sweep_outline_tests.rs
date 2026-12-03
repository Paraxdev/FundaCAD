use glam::{DVec2, DVec3, Vec3};

use super::*;

fn slanted() -> Plane {
    let (u, v) = (DVec3::new(0.6, 0.0, 0.8), DVec3::Y);
    Plane { origin: DVec3::new(5.0, -3.0, 2.0), u, v, n: u.cross(v) }
}

fn pts(v: &[(f64, f64)]) -> Vec<DVec2> {
    v.iter().map(|&(x, y)| DVec2::new(x, y)).collect()
}

fn near(a: &[Vec<DVec3>], b: &[Vec<DVec3>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(p, q)| p.len() == q.len() && p.iter().zip(q).all(|(x, y)| x.distance(*y) < 1e-9))
}

#[test]
fn no_stations_below_the_smallest_depth() {
    assert_eq!(extrude_stations(0.0, 5.0, false), Vec::<Station>::new());
    assert_eq!(extrude_stations(1e-6, 5.0, true), Vec::<Station>::new());
    assert_eq!(
        extrude_stations(2e-6, 0.0, false),
        vec![Station { along: 0.0, inset: 0.0 }, Station { along: 2e-6, inset: 0.0 }]
    );
}

#[test]
fn a_taper_under_the_threshold_keeps_straight_walls() {
    assert_eq!(
        extrude_stations(7.5, 0.049, false),
        vec![Station { along: 0.0, inset: 0.0 }, Station { along: 7.5, inset: 0.0 }]
    );
    let inset = 7.5 * 0.05f64.to_radians().tan();
    assert_eq!(
        extrude_stations(7.5, 0.05, false),
        vec![Station { along: 0.0, inset: 0.0 }, Station { along: 7.5, inset }]
    );
}

#[test]
fn a_symmetric_extrude_reaches_both_ways_with_the_taper_on_both_caps() {
    let inset = 4.0 * (-12.0f64).to_radians().tan();
    assert_eq!(
        extrude_stations(4.0, -12.0, true),
        vec![Station { along: -4.0, inset }, Station { along: 0.0, inset: 0.0 }, Station { along: 4.0, inset }]
    );
}

#[test]
fn area_rings_turn_the_outline_counter_clockwise_and_holes_clockwise() {
    let p = slanted();
    let ccw = pts(&[(1.0, 2.0), (9.0, 2.5), (4.0, 7.0)]);
    let cw: Vec<DVec2> = ccw.iter().rev().copied().collect();
    let hole_ccw = pts(&[(3.0, 3.0), (5.0, 3.2), (4.0, 4.5)]);
    let hole_cw: Vec<DVec2> = hole_ccw.iter().rev().copied().collect();
    let world = |l: &[DVec2]| l.iter().map(|q| p.to_3d(*q)).collect::<Vec<_>>();
    let want = vec![
        Ring { points: world(&ccw), joints: vec![] },
        Ring { points: world(&hole_cw), joints: vec![] },
        Ring { points: world(&hole_cw), joints: vec![] },
    ];
    assert_eq!(area_rings(&p, &ccw, &[hole_ccw.clone(), hole_cw.clone()]), want);
    assert_eq!(area_rings(&p, &cw, &[hole_ccw, hole_cw])[0], want[0]);
}

#[test]
fn a_straight_sweep_draws_both_caps_and_a_side_line_at_each_corner() {
    let p = slanted();
    // An L, six corners, plus a 10 degree kink on its long edge that is no corner.
    let l = pts(&[(2.0, 1.0), (8.0, 1.0), (14.0, 2.0583), (14.0, 4.0), (5.0, 4.0), (5.0, 9.0), (2.0, 9.0)]);
    let rings = area_rings(&p, &l, &[]);
    let axis = -p.n * 1.0;
    let got = sweep_polylines(&rings, p.n, axis, &extrude_stations(6.5, 0.0, false));
    let base: Vec<DVec3> = l.iter().map(|q| p.to_3d(*q)).collect();
    let top: Vec<DVec3> = base.iter().map(|q| *q + axis * 6.5).collect();
    let mut want = vec![closed(base.clone()), closed(top.clone())];
    for i in [0, 2, 3, 4, 5, 6] {
        want.push(vec![base[i], top[i]]);
    }
    assert!(near(&got, &want), "{got:?}");
}

#[test]
fn a_tapered_far_cap_insets_toward_the_material_and_a_hole_grows() {
    let p = Plane::named("XY").unwrap();
    let outer = pts(&[(3.0, -2.0), (13.0, -2.0), (13.0, 8.0), (3.0, 8.0)]);
    let hole = pts(&[(6.0, 1.0), (10.0, 1.0), (10.0, 5.0), (6.0, 5.0)]);
    let rings = area_rings(&p, &outer, &[hole]);
    let st = [Station { along: 0.0, inset: 0.0 }, Station { along: 3.0, inset: 1.5 }];
    let got = sweep_polylines(&rings, DVec3::Z, DVec3::Z, &st);
    let v = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    let want = vec![
        vec![v(3.0, -2.0, 0.0), v(13.0, -2.0, 0.0), v(13.0, 8.0, 0.0), v(3.0, 8.0, 0.0), v(3.0, -2.0, 0.0)],
        vec![v(4.5, -0.5, 3.0), v(11.5, -0.5, 3.0), v(11.5, 6.5, 3.0), v(4.5, 6.5, 3.0), v(4.5, -0.5, 3.0)],
        vec![v(3.0, -2.0, 0.0), v(4.5, -0.5, 3.0)],
        vec![v(13.0, -2.0, 0.0), v(11.5, -0.5, 3.0)],
        vec![v(13.0, 8.0, 0.0), v(11.5, 6.5, 3.0)],
        vec![v(3.0, 8.0, 0.0), v(4.5, 6.5, 3.0)],
        vec![v(6.0, 5.0, 0.0), v(10.0, 5.0, 0.0), v(10.0, 1.0, 0.0), v(6.0, 1.0, 0.0), v(6.0, 5.0, 0.0)],
        vec![v(4.5, 6.5, 3.0), v(11.5, 6.5, 3.0), v(11.5, -0.5, 3.0), v(4.5, -0.5, 3.0), v(4.5, 6.5, 3.0)],
        vec![v(6.0, 5.0, 0.0), v(4.5, 6.5, 3.0)],
        vec![v(10.0, 5.0, 0.0), v(11.5, 6.5, 3.0)],
        vec![v(10.0, 1.0, 0.0), v(11.5, -0.5, 3.0)],
        vec![v(6.0, 1.0, 0.0), v(4.5, -0.5, 3.0)],
    ];
    assert!(near(&got, &want), "{got:?}");
}

#[test]
fn an_inset_that_flips_an_edge_keeps_the_base_ring() {
    let sq =
        [DVec3::new(1.0, 2.0, 0.0), DVec3::new(5.0, 2.0, 0.0), DVec3::new(5.0, 6.0, 0.0), DVec3::new(1.0, 6.0, 0.0)];
    assert!(inset_ring(&sq, DVec3::Z, 1.99, false).is_some());
    assert_eq!(inset_ring(&sq, DVec3::Z, 2.0, false), None);
    assert_eq!(inset_ring(&sq[..2], DVec3::Z, 0.5, false), None);
    let ring = Ring { points: sq.to_vec(), joints: vec![] };
    let got = sweep_polylines(
        &[ring],
        DVec3::Z,
        DVec3::Z,
        &[Station { along: 0.0, inset: 0.0 }, Station { along: 2.0, inset: 3.0 }],
    );
    let lifted: Vec<DVec3> = sq.iter().map(|q| *q + DVec3::Z * 2.0).collect();
    assert_eq!(got[1], closed(lifted));
}

#[test]
fn corners_turn_past_twenty_degrees_and_joints_limit_them() {
    let turn = |deg: f64| {
        let d = DVec3::new(deg.to_radians().cos(), deg.to_radians().sin(), 0.0);
        let a = DVec3::new(2.0, 3.0, 1.0);
        let b = a + DVec3::X * 4.0;
        Ring { points: vec![a, b, b + d * 4.0, a + DVec3::new(-1.0, 6.0, 0.0)], joints: vec![] }
    };
    assert!(!corner_flags(&turn(20.0), CORNER_DEG)[1]);
    assert!(corner_flags(&turn(20.001), CORNER_DEG)[1]);
    assert!(!corner_flags(&turn(19.0), CORNER_DEG)[1]);
    let mut r = turn(45.0);
    assert_eq!(corner_flags(&r, CORNER_DEG), vec![true, true, true, true]);
    r.joints = vec![true, false, true, false];
    assert_eq!(corner_flags(&r, CORNER_DEG), vec![true, false, true, false]);
}

#[test]
fn nothing_to_sweep_draws_nothing() {
    let ring = Ring { points: vec![DVec3::new(1.0, 2.0, 3.0), DVec3::new(4.0, 2.0, 3.0)], joints: vec![] };
    let st = extrude_stations(3.0, 0.0, false);
    assert_eq!(sweep_polylines(&[ring.clone()], DVec3::Z, DVec3::Z, &st), Vec::<Vec<DVec3>>::new());
    let tri = Ring {
        points: vec![DVec3::new(1.0, 2.0, 3.0), DVec3::new(4.0, 2.0, 3.0), DVec3::new(2.0, 5.0, 3.0)],
        joints: vec![],
    };
    assert_eq!(sweep_polylines(&[tri.clone()], DVec3::Z, DVec3::Z, &[]), Vec::<Vec<DVec3>>::new());
    assert_eq!(sweep_polylines(&[tri, ring], DVec3::Z, DVec3::Z, &st).len(), 5);
}

fn on(p: &Plane, v: &[(f64, f64)]) -> Vec<DVec3> {
    v.iter().map(|&(x, y)| p.to_3d(DVec2::new(x, y))).collect()
}

/// A slanted face's edges, out of order and some reversed: an outline of four edges, one sampling a curve, a
/// triangular hole, and a dangling edge listed first that ends on the outline.
fn face_edges(p: &Plane) -> Vec<Vec<DVec3>> {
    let e = |v: &[(f64, f64)]| on(p, v);
    vec![
        vec![p.to_3d(DVec2::new(2.0, 1.0)) + p.n * 40.0, p.to_3d(DVec2::new(2.0, 1.0))],
        e(&[(2.0, 1.0), (9.0, 1.0)]),
        e(&[(5.0, 3.0), (7.0, 3.0)]),
        e(&[(11.0, 6.0), (9.0, 1.0)]),
        e(&[(11.0, 6.0), (6.5, 7.2), (3.0, 7.0)]),
        e(&[(7.0, 3.0), (6.0, 5.0)]),
        e(&[(2.0, 1.0), (3.0, 7.0)]),
        e(&[(5.0, 3.0), (6.0, 5.0)]),
        e(&[(4.0, 4.0)]),
    ]
}

fn face_rings_want(p: &Plane) -> Vec<Ring> {
    vec![
        Ring {
            points: on(p, &[(2.0, 1.0), (9.0, 1.0), (11.0, 6.0), (6.5, 7.2), (3.0, 7.0)]),
            joints: vec![true, true, true, false, true],
        },
        Ring { points: on(p, &[(5.0, 3.0), (7.0, 3.0), (6.0, 5.0)]), joints: vec![true; 3] },
    ]
}

#[test]
fn chain_loops_joins_edges_either_way_round_and_gives_back_an_open_chain() {
    let p = slanted();
    assert_eq!(chain_loops(&face_edges(&p), 0.01), face_rings_want(&p));
}

#[test]
fn chain_loops_joins_ends_within_the_tolerance_only() {
    let p = slanted();
    let tri = |gap: f64| {
        let mut c = on(&p, &[(4.0, 2.0), (9.0, 3.0), (6.0, 8.0)]);
        c.push(p.to_3d(DVec2::new(4.0 + gap, 2.0)));
        vec![c[..2].to_vec(), c[1..].to_vec()]
    };
    let ring = Ring { points: on(&p, &[(4.0, 2.0), (9.0, 3.0)]), joints: vec![true, true] };
    let mut want = ring.clone();
    want.points.push(p.to_3d(DVec2::new(6.0, 8.0)));
    want.joints.push(false);
    assert_eq!(chain_loops(&tri(0.009), 0.01), vec![want]);
    assert_eq!(chain_loops(&tri(0.011), 0.01), Vec::<Ring>::new());
    assert_eq!(chain_loops(&[], 0.01), Vec::<Ring>::new());
}

fn f32_face(p: &Plane) -> (Vec<[Vec3; 3]>, Vec<Vec<Vec3>>) {
    let c = on(p, &[(0.0, 0.0), (12.0, 0.0), (12.0, 8.0), (0.0, 8.0)]);
    let v = |i: usize| c[i].as_vec3();
    let lines = face_edges(p).iter().map(|l| l.iter().map(|q| q.as_vec3()).collect()).collect();
    (vec![[v(0), v(1), v(2)], [v(0), v(2), v(3)]], lines)
}

fn as_f32(rings: Vec<Ring>) -> Vec<Ring> {
    rings
        .into_iter()
        .map(|r| Ring { points: r.points.iter().map(|q| q.as_vec3().as_dvec3()).collect(), joints: r.joints })
        .collect()
}

#[test]
fn a_flat_face_facing_the_push_either_way_gives_its_rings() {
    let p = slanted();
    let (tris, lines) = f32_face(&p);
    let n = p.n.as_vec3();
    let normals = vec![n; 6];
    let want = Some(as_f32(face_rings_want(&p)));
    assert_eq!(flat_face_rings(&tris, &normals, &lines, n * 2.5, 1e-3), want);
    assert_eq!(flat_face_rings(&tris, &normals, &lines, -n, 1e-3), want);
    let tilt = |deg: f32| glam::Quat::from_axis_angle(Vec3::Y, deg.to_radians()) * n;
    assert_eq!(flat_face_rings(&tris, &normals, &lines, tilt(0.9), 1e-3), want);
    assert_eq!(flat_face_rings(&tris, &normals, &lines, tilt(1.1), 1e-3), None);
}

#[test]
fn a_curved_face_or_one_with_no_closed_ring_gives_none() {
    let p = slanted();
    let (tris, lines) = f32_face(&p);
    let n = p.n.as_vec3();
    let mut normals = vec![n; 6];
    normals[4] = glam::Quat::from_axis_angle(Vec3::Y, 3f32.to_radians()) * n;
    assert_eq!(flat_face_rings(&tris, &normals, &lines, n, 1e-3), None);
    assert_eq!(flat_face_rings(&tris, &[n; 6], &lines[..1], n, 1e-3), None);
    assert_eq!(flat_face_rings(&tris, &[], &lines, n, 1e-3), None);
}

fn rect_ring(p: &Plane) -> (Ring, Vec<DVec3>) {
    let base = on(p, &[(3.0, 2.0), (10.0, 2.0), (10.0, 6.0), (3.0, 6.0)]);
    (Ring { points: base.clone(), joints: vec![true; 4] }, base)
}

#[test]
fn a_push_sweeps_its_rings_along_the_normal_by_the_signed_distance() {
    let p = slanted();
    let (ring, base) = rect_ring(&p);
    let f = serde_json::json!({"type": "press-pull", "distance": -4.5, "mode": "auto"});
    let top: Vec<DVec3> = base.iter().map(|q| *q - p.n * 4.5).collect();
    let mut want = vec![closed(base.clone()), closed(top.clone())];
    want.extend((0..4).map(|i| vec![base[i], top[i]]));
    assert!(near(&push_polylines(&f, &[ring], p.n), &want));
}

#[test]
fn a_push_on_the_face_tapered_up_to_or_along_an_axis_draws_nothing() {
    let p = slanted();
    let (ring, _) = rect_ring(&p);
    let draws = |f: serde_json::Value| push_polylines(&f, std::slice::from_ref(&ring), p.n).len();
    let at = |extra: serde_json::Value| {
        let mut f = serde_json::json!({"type": "press-pull", "distance": 3.25});
        f.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        draws(f)
    };
    use serde_json::json;
    let got = [
        at(json!({})),
        at(json!({"distance": 0.0009})),
        at(json!({"distance": -0.001})),
        at(json!({"taper": 0.049})),
        at(json!({"taper": -0.05})),
        at(json!({"upTo": null})),
        at(json!({"upToPlane": {"origin": [1, 2, 3]}})),
        at(json!({"direction": "normal"})),
        at(json!({"direction": "axis"})),
    ];
    assert_eq!(got, [6, 0, 6, 6, 0, 6, 0, 6, 0]);
}

#[test]
fn a_chosen_operation_decides_the_cut_colour_else_the_sign() {
    use serde_json::json;
    let pp = |mode: &str, d: f64| json!({"type": "press-pull", "mode": mode, "distance": d});
    let ex = |op: &str, d: f64| json!({"type": "extrude", "operation": op, "distance": d});
    let got = [
        draws_as_cut(&pp("auto", -2.5), false),
        draws_as_cut(&pp("auto", 2.5), true),
        draws_as_cut(&pp("cut", 2.5), false),
        draws_as_cut(&pp("join", -2.5), false),
        draws_as_cut(&ex("join", -2.5), false),
        draws_as_cut(&ex("cut", 2.5), false),
        draws_as_cut(&ex("cut", 2.5), true),
        draws_as_cut(&ex("join", -2.5), true),
        draws_as_cut(&ex("new", 0.0), false),
    ];
    assert_eq!(got, [true, false, true, false, true, false, true, false, false]);
}
