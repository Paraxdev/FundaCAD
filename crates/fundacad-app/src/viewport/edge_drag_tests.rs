use std::sync::Arc;

use fundacad_client::Body;
use glam::{Vec2, Vec3};
use gpui::{point, px, size, AppContext as _, Bounds, Pixels, Point, TestAppContext};

use super::may_start;
use crate::selection::Mods;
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
    v.scene.bodies[0].warm_sharpness();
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
    v.scene.bodies[0].warm_sharpness();
    assert!(!v.edge_drags(0, 3));
    assert!(v.edge_drags(0, 4));
}

#[test]
fn without_a_document_no_edge_starts_a_drag() {
    let mut v = Viewport::new();
    v.show(&[Arc::new(cube())]);
    v.scene.bodies[0].warm_sharpness();
    let centre = v.win.bounds.origin;
    assert!(v.drag_edge_at(centre).is_none());
}

#[test]
fn until_its_sharpness_is_built_no_edge_drags() {
    let mut v = Viewport::new();
    v.show(&[Arc::new(cube())]);
    assert!(!v.edge_drags(0, 0));
}

fn pixel(v: &Viewport, s: Vec2) -> Point<Pixels> {
    v.win.bounds.origin + point(px(s.x), px(s.y))
}

#[test]
fn a_press_just_off_the_silhouette_starts_no_edge_drag_but_one_just_inside_does() {
    let mut v = Viewport::new();
    v.win.bounds = Bounds::new(point(px(13.0), px(27.0)), size(px(900.0), px(640.0)));
    v.show(&[Arc::new(cube())]);
    v.scene.bodies[0].warm_sharpness();
    let lines = v.picking.lines()[0].clone();
    let project = v.screen();
    let centre = project(Vec3::ZERO).unwrap();
    let spots: Vec<(Vec2, Vec2)> = lines
        .iter()
        .map(|l| {
            let mid = project((l[0] + l[1]) * 0.5).unwrap();
            let inward = (centre - mid).normalize();
            (mid - inward * 4.0, mid + inward * 1.5)
        })
        .collect();
    drop(project);
    let mut silhouettes = 0;
    for (outside, inside) in spots {
        let (face, edge) = v.picks_at(pixel(&v, outside), super::EdgeReach::View);
        if face.is_some() || edge.is_none() {
            continue;
        }
        silhouettes += 1;
        assert!(v.edge_under(pixel(&v, outside)).is_none(), "off the model at {outside}");
        assert!(v.edge_under(pixel(&v, inside)).is_some(), "on the face at {inside}");
    }
    assert!(silhouettes > 0, "the edge reach takes some silhouette from off the model");
}

#[test]
fn a_press_on_a_knob_or_with_shift_or_ctrl_never_starts_an_edge_drag() {
    assert!(may_start(false, Mods::default()));
    assert!(!may_start(true, Mods::default()));
    assert!(!may_start(false, Mods { shift: true, ..Mods::default() }));
    assert!(!may_start(false, Mods { ctrl: true, ..Mods::default() }));
}

#[test]
fn letting_go_forgets_the_press() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.picking.edge_press = Some((point(px(5.0), px(5.0)), None));
            v.release(cx);
            assert!(v.picking.edge_press.is_none());
        })
    });
}
