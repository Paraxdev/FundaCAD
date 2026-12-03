use std::sync::Arc;

use glam::Vec3;

use super::scene::tests::block;
use super::scene::{build_all, build_threads, Body, Scene, SceneBody};

#[test]
fn small_builds_stay_on_one_thread_and_large_ones_spread_up_to_eight() {
    assert_eq!(build_threads(0, 0, 16), 1);
    assert_eq!(build_threads(1, 12, 16), 1);
    assert_eq!(build_threads(655, 199_999, 16), 1);
    assert_eq!(build_threads(655, 200_000, 16), 8);
    assert_eq!(build_threads(655, 7_480_192, 6), 6);
    assert_eq!(build_threads(3, 7_480_192, 16), 3);
    assert_eq!(build_threads(1, 7_480_192, 16), 1);
}

/// A slanted box off the origin whose 12 triangles repeat `times` times.
fn heavy(i: usize, times: usize) -> Arc<Body> {
    let at = Vec3::new(13.5 + i as f32 * 2.25, -7.75 + i as f32 * 0.5, 3.125 * i as f32);
    let mut b = block(at, at + Vec3::new(1.5, 0.75, 2.5 + i as f32 * 0.1), &format!("Import{i}"));
    b.id = format!("body{i}");
    b.indices = b.indices.repeat(times);
    b.face_ids = b.face_ids.repeat(times);
    Arc::new(b)
}

fn flat(s: &SceneBody) -> (String, Vec<u8>, Vec<u32>) {
    (s.source.id.clone(), bytemuck::cast_slice(&s.vertices).to_vec(), s.indices.clone())
}

#[test]
fn a_build_on_many_threads_equals_one_body_at_a_time_in_order() {
    for count in [0, 1, 37] {
        let sources: Vec<Arc<Body>> = (0..count).map(|i| heavy(i, 600)).collect();
        let alone: Vec<_> = sources.iter().cloned().map(SceneBody::new).map(|s| flat(&s)).collect();
        let shared: Vec<_> = build_all(sources).iter().map(flat).collect();
        assert_eq!(shared, alone);
    }
}

#[test]
fn set_keeps_bodies_it_already_holds_and_builds_the_rest_in_place() {
    let first: Vec<Arc<Body>> = (0..5).map(|i| heavy(i, 9_000)).collect();
    let mut scene = Scene::default();
    scene.set(&first);
    let held = scene.bodies[3].vertices.as_ptr();
    let next = vec![heavy(7, 9_000), first[3].clone(), heavy(8, 9_000), first[0].clone()];
    scene.set(&next);
    let ids: Vec<&str> = scene.bodies.iter().map(|b| b.source.id.as_str()).collect();
    assert_eq!(ids, ["body7", "body3", "body8", "body0"]);
    assert_eq!(scene.bodies[1].vertices.as_ptr(), held);
    assert_eq!(flat(&scene.bodies[2]), flat(&SceneBody::new(next[2].clone())));
    assert_eq!(scene.revision, 2);
}
