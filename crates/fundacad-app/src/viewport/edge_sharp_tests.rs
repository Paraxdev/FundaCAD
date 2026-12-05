use glam::{Vec2, Vec3};

use super::{intent, surface, Intent, Sharpness, Surface, Tri, DRAG_PX};

/// A quad split in two, `n` the face's outward normal at each corner.
fn quad(face: u32, p: [Vec3; 4], n: [Vec3; 4]) -> Vec<(u32, Tri)> {
    let c = |i: usize| (p[i], n[i]);
    vec![(face, [c(0), c(1), c(2)]), (face, [c(0), c(2), c(3)])]
}

fn flat(face: u32, p: [Vec3; 4], n: Vec3) -> Vec<(u32, Tri)> {
    quad(face, p, [n; 4])
}

/// A fan over a convex polygon, for an end cap.
fn fan(face: u32, ring: &[Vec3], n: Vec3) -> Vec<(u32, Tri)> {
    (1..ring.len() - 1).map(|i| (face, [(ring[0], n), (ring[i], n), (ring[i + 1], n)])).collect()
}

/// Two faces on the edge from the origin up z: face 0 runs along +x with its normal up +y, face 1 turns `material`
/// degrees of solid away from it, 90 for a box edge and 270 for an inside corner.
fn hinge(material: f32) -> Sharpness {
    let a = material.to_radians();
    let (da, db) = (Vec3::X, Vec3::new(a.cos(), -a.sin(), 0.0));
    let (na, nb) = (Vec3::Y, Vec3::new(-a.sin(), -a.cos(), 0.0));
    let z = Vec3::Z;
    let mut tris = flat(0, [Vec3::ZERO, da, da + z, z], na);
    tris.extend(flat(1, [Vec3::ZERO, z, db + z, db], nb));
    Sharpness::build(&tris, &[vec![Vec3::ZERO, z]], &[])
}

fn owned_by_none(_: u32) -> bool {
    false
}

#[test]
fn a_square_edge_drags_and_so_does_one_near_it() {
    for deg in [61.0, 75.0, 90.0, 105.0, 119.0] {
        let s = hinge(deg);
        let m = s.meets[0].expect("two faces meet");
        assert!((m.angle - deg).abs() < 0.1, "{deg}: {}", m.angle);
        assert!(s.drags(0, false, owned_by_none), "{deg}");
    }
}

#[test]
fn a_slanted_tangent_or_inside_edge_does_not_drag() {
    for deg in [45.0, 135.0, 150.0, 180.0, 240.0, 270.0] {
        assert!(!hinge(deg).drags(0, false, owned_by_none), "{deg}");
    }
    assert!(hinge(270.0).meets[0].unwrap().angle > 260.0, "an inside corner reads as concave");
}

#[test]
fn an_edge_the_engine_marks_smooth_does_not_drag() {
    assert!(!hinge(90.0).drags(0, true, owned_by_none));
}

const Z: Vec3 = Vec3::Z;

fn up(p: [f32; 2]) -> Vec3 {
    Vec3::new(p[0], p[1], 0.0)
}

/// A prism over `profile` from z 0 to 1: face 0 the bottom cap, then one face per profile side, each side's corner
/// normals given.
fn prism(profile: &[[f32; 2]], normals: &[[Vec3; 2]], faces: &[u32]) -> Vec<(u32, Tri)> {
    let ring: Vec<Vec3> = profile.iter().map(|p| up(*p)).collect();
    let mut tris = fan(0, &ring, -Z);
    for i in 0..ring.len() {
        let j = (i + 1) % ring.len();
        let [na, nb] = normals[i];
        tris.extend(quad(faces[i], [ring[i], ring[j], ring[j] + Z, ring[i] + Z], [na, nb, nb, na]));
    }
    tris
}

/// A 2 by 2 block whose (2, 2) corner a 0.5 chamfer cut: faces 1 front, 2 right, 3 the chamfer, 4 back, 5 left.
fn chamfered() -> (Sharpness, Vec<Vec<Vec3>>) {
    let profile = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.5], [1.5, 2.0], [0.0, 2.0]];
    let c = Vec3::new(1.0, 1.0, 0.0).normalize();
    let sides = [-Vec3::Y, Vec3::X, c, Vec3::Y, -Vec3::X].map(|n| [n, n]);
    let tris = prism(&profile, &sides, &[1, 2, 3, 4, 5]);
    let p = |i: usize| up(profile[i]);
    let lines = vec![vec![p(2), p(3)], vec![p(1), p(2)], vec![p(2), p(2) + Z], vec![p(3), p(3) + Z]];
    (Sharpness::build(&tris, &lines, &[]), lines)
}

#[test]
fn a_chamfer_face_edge_does_not_drag_but_a_face_it_trimmed_still_does() {
    let (s, _) = chamfered();
    let chamfer_owns = |f: u32| (2..=4).contains(&f);
    assert_eq!(s.meets[0].map(|m| m.faces), Some((0, 3)));
    assert!((s.meets[0].unwrap().angle - 90.0).abs() < 0.1);
    assert!(!s.drags(0, false, chamfer_owns), "the chamfer's end edge");
    assert!(s.drags(1, false, chamfer_owns), "the trimmed right face's bottom edge");
    assert!(!s.drags(2, false, chamfer_owns), "the chamfer's side at 135 degrees");
    assert!(!s.drags(3, false, chamfer_owns));
}

/// The block with its (2, 2) corner rounded by a 0.5 fillet instead, `arc` points along the round face 3.
fn filleted() -> (Sharpness, Vec<Vec3>) {
    let k = 6;
    let centre = [1.5f32, 1.5];
    let arc: Vec<[f32; 2]> = (0..=k)
        .map(|i| {
            let a = (i as f32 / k as f32) * std::f32::consts::FRAC_PI_2;
            [centre[0] + 0.5 * a.cos(), centre[1] + 0.5 * a.sin()]
        })
        .collect();
    let mut profile = vec![[0.0, 0.0], [2.0, 0.0]];
    profile.extend(arc.iter().copied());
    profile.push([0.0, 2.0]);
    let radial = |p: [f32; 2]| Vec3::new(p[0] - centre[0], p[1] - centre[1], 0.0).normalize();
    let mut normals = vec![[-Vec3::Y; 2], [Vec3::X; 2]];
    let mut faces = vec![1, 2];
    for w in arc.windows(2) {
        normals.push([radial(w[0]), radial(w[1])]);
        faces.push(3);
    }
    normals.push([Vec3::Y; 2]);
    faces.push(4);
    normals.push([-Vec3::X; 2]);
    faces.push(5);
    let tris = prism(&profile, &normals, &faces);
    let bottom: Vec<Vec3> = arc.iter().map(|p| up(*p)).collect();
    let s = Sharpness::build(&tris, &[bottom.clone(), vec![up(arc[0]), up(arc[0]) + Z]], &[]);
    (s, bottom)
}

#[test]
fn a_fillet_face_edge_does_not_drag_whoever_owns_it() {
    let (s, _) = filleted();
    assert_eq!(s.surfaces[3], Surface::Cylinder);
    let m = s.meets[0].expect("the round face meets the cap");
    assert_eq!(m.faces, (0, 3));
    assert!((m.angle - 90.0).abs() < 0.5, "{}", m.angle);
    assert!(!s.drags(0, false, |f| f == 3), "owned by the fillet");
    assert!(!s.drags(0, false, owned_by_none), "tangent to its neighbours");
    assert!(!s.drags(1, false, owned_by_none), "the tangent seam itself");
}

#[test]
fn a_round_boss_edge_drags() {
    let k = 8;
    let arc: Vec<[f32; 2]> = (0..=k)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + (i as f32 / k as f32) * std::f32::consts::PI;
            [a.cos(), a.sin()]
        })
        .collect();
    let radial = |p: [f32; 2]| Vec3::new(p[0], p[1], 0.0);
    let mut normals: Vec<[Vec3; 2]> = arc.windows(2).map(|w| [radial(w[0]), radial(w[1])]).collect();
    let mut faces = vec![1; arc.len() - 1];
    normals.push([-Vec3::X; 2]);
    faces.push(2);
    let tris = prism(&arc, &normals, &faces);
    let bottom: Vec<Vec3> = arc.iter().map(|p| up(*p)).collect();
    let s = Sharpness::build(&tris, &[bottom], &[]);
    assert_eq!(s.surfaces[1], Surface::Cylinder);
    assert!(s.drags(0, false, owned_by_none));
    assert!(!s.drags(0, false, |f| f == 1), "a round a blend made");
}

#[test]
fn a_press_becomes_a_fillet_only_past_the_threshold_and_across_the_edge() {
    let along = Some(Vec2::Y * 40.0);
    assert_eq!(intent(Vec2::new(3.0, 0.0), along), Intent::Wait, "a click's jitter");
    assert_eq!(intent(Vec2::new(DRAG_PX - 0.5, 0.0), along), Intent::Wait);
    assert_eq!(intent(Vec2::new(DRAG_PX + 0.5, 0.0), along), Intent::Blend);
    assert_eq!(intent(Vec2::new(-12.0, 3.0), along), Intent::Blend);
    assert_eq!(intent(Vec2::new(0.0, 12.0), along), Intent::Pass, "along the edge");
    assert_eq!(intent(Vec2::new(3.0, 9.0), along), Intent::Pass);
    assert_eq!(intent(Vec2::new(1.0, 1.5), along), Intent::Wait, "too short to read a direction");
    assert_eq!(intent(Vec2::new(12.0, 0.0), None), Intent::Pass, "an edge seen end on");
}

#[test]
fn an_edge_seen_end_on_never_blends() {
    let across = Vec2::new(0.0, 30.0);
    assert_eq!(intent(across, Some(Vec2::new(2.0, 0.0))), Intent::Pass);
    assert_eq!(intent(across, Some(Vec2::new(40.0, 0.0))), Intent::Blend);
}

#[test]
fn a_cone_sliver_is_not_a_cylinder() {
    let ring = |r: f32, z: f32, a: f32| Vec3::new(r * a.cos(), r * a.sin(), z);
    let cone = |a: f32| Vec3::new(a.cos(), a.sin(), 0.2).normalize();
    let (a0, a1) = (0.0f32, 0.3f32);
    let corners = [
        (ring(10.0, 0.0, a0), cone(a0)),
        (ring(10.0, 0.0, a1), cone(a1)),
        (ring(9.8, 1.0, a1), cone(a1)),
        (ring(9.8, 1.0, a0), cone(a0)),
    ];
    assert_eq!(surface(&corners), Surface::Other);
    let straight = |a: f32| Vec3::new(a.cos(), a.sin(), 0.0);
    let cylinder = [
        (ring(10.0, 0.0, a0), straight(a0)),
        (ring(10.0, 0.0, a1), straight(a1)),
        (ring(10.0, 1.0, a1), straight(a1)),
        (ring(10.0, 1.0, a0), straight(a0)),
    ];
    assert_eq!(surface(&cylinder), Surface::Cylinder);
}
