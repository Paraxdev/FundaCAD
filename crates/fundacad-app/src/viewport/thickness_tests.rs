use std::sync::Arc;

use glam::Vec3;

use super::{flat_at, thickness_behind};
use crate::viewport::scene::tests::block;
use crate::viewport::scene::SceneBody;

fn slab(top: f32) -> SceneBody {
    SceneBody::new(Arc::new(block(Vec3::ZERO, Vec3::new(10.0, 10.0, top), "ex1")))
}

#[test]
fn reads_the_floor_under_a_top_face() {
    let t = thickness_behind(&slab(5.0), Vec3::new(3.0, 4.0, 5.0), Vec3::Z).unwrap();
    assert!((t - 5.0).abs() < 1e-4, "{t}");
    let t = thickness_behind(&slab(5.0), Vec3::new(10.0, 4.0, 2.0), Vec3::X).unwrap();
    assert!((t - 10.0).abs() < 1e-4, "{t}");
}

#[test]
fn passes_over_the_face_a_preview_moved_inward() {
    let t = thickness_behind(&slab(3.0), Vec3::new(3.0, 4.0, 5.0), Vec3::Z).unwrap();
    assert!((t - 5.0).abs() < 1e-4, "{t}");
}

#[test]
fn reads_nothing_off_the_body() {
    assert_eq!(thickness_behind(&slab(5.0), Vec3::new(30.0, 4.0, 5.0), Vec3::Z), None);
    assert_eq!(thickness_behind(&slab(5.0), Vec3::new(3.0, 4.0, 5.0), Vec3::ZERO), None);
}

#[test]
fn only_a_flat_face_counts() {
    let mut body = slab(5.0);
    assert!(flat_at(&body, Vec3::new(3.0, 4.0, 5.0), Vec3::Z, 0.01));
    assert!(flat_at(&body, Vec3::new(3.0, 4.0, 3.0), Vec3::Z, 2.01));
    for v in body.vertices.iter_mut().filter(|v| v.face == 5).take(1) {
        v.normal = Vec3::new(0.2, 0.0, 1.0).normalize().to_array();
    }
    assert!(!flat_at(&body, Vec3::new(3.0, 4.0, 5.0), Vec3::Z, 0.01));
    assert!(!flat_at(&body, Vec3::new(30.0, 4.0, 5.0), Vec3::Z, 0.01));
}
