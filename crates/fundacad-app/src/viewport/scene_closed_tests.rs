use glam::{Quat, Vec3};

use super::scene::tests::block;
use super::scene::{closed, Body};

fn slanted(min: Vec3, max: Vec3) -> Body {
    let turn = Quat::from_euler(glam::EulerRot::XYZ, 0.31, -0.57, 0.83);
    let mut b = block(min, max, "ex1");
    for p in b.positions.chunks_exact_mut(3) {
        let q = turn * Vec3::from_slice(p) + Vec3::new(37.5, -12.25, 8.0);
        p.copy_from_slice(&q.to_array());
    }
    b
}

fn without_face(mut b: Body, face: u32) -> Body {
    let keep: Vec<usize> = (0..b.face_ids.len()).filter(|&t| b.face_ids[t] != face).collect();
    b.indices = keep.iter().flat_map(|&t| b.indices[t * 3..t * 3 + 3].to_vec()).collect();
    b.face_ids = keep.iter().map(|&t| b.face_ids[t]).collect();
    b
}

fn joined(a: Body, b: Body) -> Body {
    let base = a.positions.len() as u32 / 3;
    let mut out = a;
    out.positions.extend(&b.positions);
    out.indices.extend(b.indices.iter().map(|i| i + base));
    out.face_ids.extend(b.face_ids.iter().map(|f| f + 6));
    out
}

fn moved_face(mut b: Body, face: u32, by: Vec3) -> Body {
    let verts: Vec<u32> = (0..b.face_ids.len())
        .filter(|&t| b.face_ids[t] == face)
        .flat_map(|t| b.indices[t * 3..t * 3 + 3].to_vec())
        .collect();
    let mut seen = std::collections::HashSet::new();
    for v in verts.into_iter().filter(|v| seen.insert(*v)) {
        let i = v as usize * 3;
        let p = Vec3::from_slice(&b.positions[i..i + 3]) + by;
        b.positions[i..i + 3].copy_from_slice(&p.to_array());
    }
    b
}

#[test]
fn a_box_split_per_face_is_closed_and_a_sheet_or_an_open_box_is_not() {
    let (lo, hi) = (Vec3::new(-3.0, 1.5, 2.0), Vec3::new(11.0, 4.0, 9.5));
    let sheet = without_face(without_face(without_face(without_face(without_face(slanted(lo, hi), 0), 1), 2), 3), 4);
    let empty = Body::default();
    let got = [
        closed(&empty),
        closed(&sheet),
        closed(&without_face(slanted(lo, hi), 3)),
        closed(&slanted(lo, hi)),
        closed(&joined(slanted(lo, hi), slanted(lo + 20.0, hi + 23.0))),
    ];
    assert_eq!(got, [false, false, false, true, true]);
}

#[test]
fn a_seam_inside_the_weld_tolerance_stays_closed_and_a_crack_past_it_opens() {
    let (lo, hi) = (Vec3::new(-3.0, 1.5, 2.0), Vec3::new(11.0, 4.0, 9.5));
    // The weld is 1e-5 of the box diagonal, about 1.6e-4 here.
    let seam = Vec3::new(4e-5, -3e-5, 2e-5);
    let crack = Vec3::new(4e-3, -3e-3, 2e-3);
    let got = [closed(&moved_face(slanted(lo, hi), 5, seam)), closed(&moved_face(slanted(lo, hi), 5, crack))];
    assert_eq!(got, [true, false]);
}

#[test]
fn two_boxes_meeting_on_one_edge_are_not_a_closed_manifold() {
    let a = slanted(Vec3::new(-3.0, 1.5, 2.0), Vec3::new(1.0, 4.0, 9.5));
    let b = slanted(Vec3::new(1.0, 4.0, 2.0), Vec3::new(5.0, 7.5, 9.5));
    assert!(!closed(&joined(a, b)));
}

#[test]
fn the_glass_tint_pass_tints_a_closed_body_once() {
    let src = include_str!("studio.wgsl");
    let start = src.find("fn fs_studio_glass_tint").expect("tint pass");
    let tint = &src[start..start + src[start..].find("\n}").expect("end")];
    assert!(tint.contains("body.glow.z"), "the tint pass reads the closed flag:\n{tint}");
    assert!(
        tint.contains("dot(normalize(in.normal), to_eye(in.world)) < 0.0"),
        "the tint pass tells the back face apart:\n{tint}"
    );
}
