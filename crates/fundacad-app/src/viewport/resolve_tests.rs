use std::sync::Arc;

use glam::Vec3;
use serde_json::json;

use super::*;
use crate::viewport::scene::tests::block;

fn scene() -> Scene {
    let mut s = Scene::default();
    s.set(&[Arc::new(block(Vec3::new(2.0, -1.0, 3.0), Vec3::new(7.0, 4.0, 5.0), "f1"))]);
    s
}

fn lines() -> Vec<crate::viewport::edges::Lines> {
    vec![Arc::new(vec![
        vec![Vec3::new(2.0, -1.0, 5.0), Vec3::new(7.0, -1.0, 5.0)],
        vec![Vec3::new(7.0, -1.0, 5.0), Vec3::new(7.0, 4.0, 5.0)],
        vec![Vec3::new(2.0, 4.0, 3.0), Vec3::new(2.0, 4.0, 4.0), Vec3::new(2.0, 4.0, 5.0)],
    ])]
}

#[test]
fn a_face_selector_finds_the_face_its_point_lies_on() {
    let at = json!({"kind": "face", "by": "nearest", "point": [6.5, 1.25, 5.0], "body": "body1"});
    assert_eq!(
        resolve(&scene(), &lines(), &at),
        Some(Pick::Face { body: "body1".into(), face: 5, point: [6.5, 1.25, 5.0], normal: [0.0, 0.0, 1.0] })
    );
    let side = json!({"kind": "face", "by": "nearest", "point": [2.0, 0.5, 3.75], "body": "body1"});
    assert!(matches!(resolve(&scene(), &lines(), &side), Some(Pick::Face { face: 0, .. })));
}

#[test]
fn an_edge_selector_finds_the_nearest_edge_and_its_midpoint() {
    let at = json!({"kind": "edge", "by": "nearest", "point": [7.0, 2.5, 5.0], "body": "body1"});
    assert_eq!(
        resolve(&scene(), &lines(), &at),
        Some(Pick::Edge { body: "body1".into(), edge: 1, mid: [7.0, 1.5, 5.0], dir: Some([0.0, 1.0, 0.0]) })
    );
    let bent = json!({"kind": "edge", "by": "nearest", "point": [2.1, 4.0, 3.25], "body": "body1"});
    assert!(matches!(resolve(&scene(), &lines(), &bent), Some(Pick::Edge { edge: 2, .. })));
    assert_eq!(resolve(&scene(), &[Arc::new(vec![])], &at), None);
}

#[test]
fn a_body_id_resolves_while_the_build_has_it() {
    assert_eq!(resolve(&scene(), &lines(), &json!("body1")), Some(Pick::Body { body: "body1".into() }));
    assert_eq!(resolve(&scene(), &lines(), &json!("body9")), None);
    let gone = json!({"kind": "face", "by": "nearest", "point": [6.5, 1.25, 5.0], "body": "body9"});
    assert_eq!(resolve(&scene(), &lines(), &gone), None);
    assert_eq!(resolve(&scene(), &lines(), &json!({"kind": "face", "body": "body1"})), None);
}

#[test]
fn closest_points_land_inside_on_an_edge_or_on_a_corner() {
    let (a, b, c) = (Vec3::new(1.0, 1.0, 2.0), Vec3::new(5.0, 1.0, 2.0), Vec3::new(1.0, 4.0, 2.0));
    assert_eq!(closest_on_triangle(Vec3::new(2.0, 2.0, 7.0), a, b, c), Vec3::new(2.0, 2.0, 2.0));
    assert_eq!(closest_on_triangle(Vec3::new(3.0, -2.0, 2.0), a, b, c), Vec3::new(3.0, 1.0, 2.0));
    assert_eq!(closest_on_triangle(Vec3::new(-1.0, -1.0, 2.0), a, b, c), a);
}

/// A square plate of `n` by `n` faces, each split into `cut` by `cut` pieces.
fn plate(n: usize, cut: usize) -> fundacad_client::Body {
    let mut b = fundacad_client::Body { id: "body1".into(), ..Default::default() };
    let step = 1.0 / cut as f32;
    for f in 0..n * n {
        for c in 0..cut * cut {
            let (x, y) = ((f % n) as f32 + (c % cut) as f32 * step, (f / n) as f32 + (c / cut) as f32 * step);
            let first = (b.positions.len() / 3) as u32;
            for (dx, dy) in [(0.0, 0.0), (step, 0.0), (step, step), (0.0, step)] {
                b.positions.extend([x + dx, y + dy, 0.2 * (x + dx)]);
            }
            b.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
            b.face_ids.extend([f as u32; 2]);
        }
    }
    b
}

#[test]
fn a_large_selection_is_found_again_without_a_scan_of_the_body_for_each_face() {
    let mut scene = Scene::default();
    let mut picking = crate::viewport::select::Picking::default();
    scene.set(&[Arc::new(plate(24, 18))]);
    picking.rescan(&scene);
    let middle = |f: u32| [(f % 24) as f32 + 0.5, (f / 24) as f32 + 0.5, 0.2 * ((f % 24) as f32 + 0.5)];
    picking.selection.picks = (0..24 * 24)
        .map(|f| Pick::Face { body: "body1".into(), face: f, point: middle(f), normal: [0.0, 0.0, 1.0] })
        .collect();
    scene.set(&[Arc::new(plate(24, 18))]);
    let began = std::time::Instant::now();
    picking.rescan(&scene);
    let took = began.elapsed();
    let found: Vec<u32> = picking
        .selection
        .picks
        .iter()
        .map(|p| match p {
            Pick::Face { face, .. } => *face,
            _ => panic!("a face stays a face"),
        })
        .collect();
    assert_eq!(found, (0..24 * 24).collect::<Vec<_>>());
    assert!(took < std::time::Duration::from_millis(700), "{took:?}");
}
