use glam::{Quat, Vec3};
use serde_json::json;

use super::*;

const TOL: f32 = 0.01;

fn place(p: Vec3) -> Vec3 {
    Quat::from_axis_angle(Vec3::new(1., 2., 3.).normalize(), 0.7) * p + Vec3::new(40., -25., 13.)
}

fn quad(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> Vec<[Vec3; 3]> {
    vec![[place(a), place(b), place(c)], [place(a), place(c), place(d)]]
}

fn line(pts: &[Vec3]) -> Vec<Vec3> {
    pts.iter().map(|p| place(*p)).collect()
}

const H: Vec3 = Vec3::new(6., 4., 3.);

fn corner(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x * H.x, y * H.y, z * H.z)
}

fn top() -> Vec<[Vec3; 3]> {
    quad(corner(-1., -1., 1.), corner(1., -1., 1.), corner(1., 1., 1.), corner(-1., 1., 1.))
}

/// The box's 12 edges: bottom rim 0..4, vertical 4..8, top rim 8..12.
fn box_lines() -> Vec<Vec<Vec3>> {
    let ring = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)];
    let mut out = Vec::new();
    for z in [-1., 1.] {
        for i in 0..4 {
            let ((x0, y0), (x1, y1)) = (ring[i], ring[(i + 1) % 4]);
            out.push(line(&[corner(x0, y0, z), corner(x1, y1, z)]));
        }
        if z < 0. {
            for (x, y) in ring {
                out.push(line(&[corner(x, y, -1.), corner(x, y, 1.)]));
            }
        }
    }
    out
}

#[test]
fn a_box_top_takes_its_four_rim_edges_not_the_verticals_at_its_corners() {
    let mut got = face_border(&top(), &box_lines(), TOL);
    got.sort();
    assert_eq!(got, vec![8, 9, 10, 11]);
}

/// A square face of half size 5 at z = 2 with a hole of radius 2, as a strip from the hole's ring to the rim.
fn holed() -> (Vec<[Vec3; 3]>, Vec<Vec3>) {
    let n = 16;
    let dir = |k: usize| {
        let a = std::f32::consts::FRAC_PI_4 + k as f32 * std::f32::consts::TAU / n as f32;
        Vec3::new(a.cos(), a.sin(), 0.)
    };
    let inner = |k: usize| dir(k % n) * 2. + Vec3::Z * 2.;
    let outer = |k: usize| {
        let d = dir(k % n);
        d / d.x.abs().max(d.y.abs()) * 5. + Vec3::Z * 2.
    };
    let mut tris = Vec::new();
    for k in 0..n {
        tris.push([place(inner(k)), place(outer(k)), place(outer(k + 1))]);
        tris.push([place(inner(k)), place(outer(k + 1)), place(inner(k + 1))]);
    }
    let hole: Vec<Vec3> = (0..=n).map(|k| place(inner(k))).collect();
    (tris, hole)
}

#[test]
fn a_face_with_a_round_hole_takes_its_rim_and_the_hole() {
    let (tris, hole) = holed();
    let c = |x: f32, y: f32, z: f32| Vec3::new(x * 5., y * 5., z);
    let lines = vec![
        line(&[c(-1., -1., 2.), c(1., -1., 2.)]),
        line(&[c(-1., -1., 2.), c(-1., -1., -4.)]),
        line(&[c(1., -1., 2.), c(1., 1., 2.)]),
        hole,
        line(&[Vec3::new(2., 0., 2.), Vec3::new(2., 0., -4.)]),
        line(&[c(1., 1., 2.), c(-1., 1., 2.)]),
        line(&[c(-1., 1., 2.), c(-1., -1., 2.)]),
        line(&[c(-1., -1., -4.), c(1., -1., -4.)]),
    ];
    assert_eq!(face_border(&tris, &lines, TOL), vec![0, 2, 3, 5, 6]);
}

#[test]
fn a_face_of_another_body_takes_none() {
    let other: Vec<[Vec3; 3]> = top().iter().map(|t| t.map(|p| p + Vec3::new(30., 7., -11.))).collect();
    assert_eq!(face_border(&other, &box_lines(), TOL), Vec::<usize>::new());
}

#[test]
fn no_triangles_or_no_lines_take_none() {
    assert_eq!(face_border(&[], &box_lines(), TOL), Vec::<usize>::new());
    assert_eq!(face_border(&top(), &[], TOL), Vec::<usize>::new());
}

#[test]
fn an_edge_just_inside_the_tolerance_is_taken_and_just_outside_is_not() {
    let normal = (Quat::from_axis_angle(Vec3::new(1., 2., 3.).normalize(), 0.7) * Vec3::Z).normalize();
    let rim = line(&[corner(-1., 1., 1.), corner(-1., -1., 1.)]);
    let lifted = |d: f32| rim.iter().map(|p| *p + normal * d).collect::<Vec<_>>();
    let lines = vec![lifted(TOL * 0.9), lifted(TOL * 1.1), lifted(-TOL * 0.9)];
    assert_eq!(face_border(&top(), &lines, TOL), vec![0, 2]);
}

fn face() -> Pick {
    Pick::Face { body: "b2".into(), face: 3, point: [41., -22., 15.], normal: [0., 0., 1.] }
}

fn edge() -> Pick {
    Pick::Edge { body: "b2".into(), edge: 5, mid: [38., -24., 12.], dir: None }
}

#[test]
fn only_a_new_blend_with_no_edges_and_a_face_picked_seeds_from_faces() {
    let held = vec![json!({"kind": "edge", "by": "nearest", "point": [38., -24., 12.], "body": "b2"})];
    assert!(seeds_faces(true, &[], &[face()]));
    assert!(seeds_faces(true, &[], &[edge(), face(), face()]));
    assert!(!seeds_faces(false, &[], &[face()]));
    assert!(!seeds_faces(true, &held, &[face()]));
    assert!(!seeds_faces(true, &[], &[edge()]));
    assert!(!seeds_faces(true, &[], &[]));
}
