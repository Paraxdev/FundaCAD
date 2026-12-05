use std::sync::Arc;

use fundacad_client::Body;
use glam::Vec3;

use crate::viewport::Viewport;

/// A 10 mm cube as the engine sends it: four vertices per face with its normal, and its twelve edges.
fn cube() -> Body {
    let mut b = Body { id: "body1".into(), ..Default::default() };
    let (mut positions, mut normals, mut indices, mut face_ids) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (f, axis) in [Vec3::X, Vec3::Y, Vec3::Z, -Vec3::X, -Vec3::Y, -Vec3::Z].into_iter().enumerate() {
        let (u, w) = (axis.any_orthonormal_vector(), axis.cross(axis.any_orthonormal_vector()));
        let base = (positions.len() / 3) as u32;
        for (su, sw) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = (axis + u * su + w * sw) * 5.0;
            positions.extend(p.to_array());
            normals.extend(axis.to_array());
        }
        let quad = if u.cross(w).dot(axis) > 0.0 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
        indices.extend(quad.map(|i| base + i));
        face_ids.extend([f as u32; 2]);
    }
    let c = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) * 5.0;
    let mut lines = Vec::new();
    for s in [-1.0, 1.0] {
        for t in [-1.0, 1.0] {
            lines.push(vec![c(-1.0, s, t), c(1.0, s, t)]);
            lines.push(vec![c(s, -1.0, t), c(s, 1.0, t)]);
            lines.push(vec![c(s, t, -1.0), c(s, t, 1.0)]);
        }
    }
    b.positions = positions;
    b.normals = Some(normals);
    b.indices = indices;
    b.face_ids = face_ids;
    b.face_owners = vec![Some("box1".into()); 6];
    b.edges.points = lines.iter().flatten().flat_map(|p| p.to_array()).collect();
    b.edges.counts = lines.iter().map(|l| l.len() as u32).collect();
    b
}

#[test]
fn every_edge_of_a_cube_drags_into_a_fillet() {
    let mut v = Viewport::new();
    v.show(&[Arc::new(cube())]);
    for ei in 0..12 {
        assert!(v.edge_drags(0, ei), "edge {ei}");
    }
}

#[test]
fn a_cube_edge_the_engine_marks_smooth_does_not() {
    let mut body = cube();
    body.edges.smooth = vec![3];
    let mut v = Viewport::new();
    v.show(&[Arc::new(body)]);
    assert!(!v.edge_drags(0, 3));
    assert!(v.edge_drags(0, 4));
}

#[test]
fn without_a_document_no_edge_starts_a_drag() {
    let mut v = Viewport::new();
    v.show(&[Arc::new(cube())]);
    let centre = v.bounds.origin;
    assert!(v.drag_edge_at(centre).is_none());
}
