use std::sync::Arc;

use glam::Vec3;

use super::scene::tests::block;
use super::scene::{Body, Scene};

fn named(id: &str, at: f32) -> Arc<Body> {
    let b = block(Vec3::new(3.5 + at, -7.25, 1.5 * at), Vec3::new(9.0 + at, 4.0, 2.0 + 1.5 * at), "ex1");
    Arc::new(Body { id: id.into(), ..b })
}

fn indices(scene: &Scene, ids: &[&str]) -> Vec<Option<usize>> {
    ids.iter().map(|id| scene.body_index(id)).collect()
}

#[test]
fn an_empty_scene_finds_no_body() {
    let mut scene = Scene::default();
    assert_eq!(scene.body_index("b1"), None);
    scene.set(&[]);
    assert_eq!(scene.body_index("b1"), None);
}

#[test]
fn one_body_is_found_by_its_id() {
    let mut scene = Scene::default();
    scene.set(&[named("b7", 2.0)]);
    assert_eq!(indices(&scene, &["b7", "b1", ""]), vec![Some(0), None, None]);
}

#[test]
fn many_bodies_out_of_id_order_map_to_their_slots() {
    let mut scene = Scene::default();
    scene.set(&[named("b9", 0.0), named("b2", 4.0), named("b14", -3.0), named("b5", 11.0)]);
    assert_eq!(indices(&scene, &["b2", "b5", "b9", "b14", "b3"]), vec![Some(1), Some(3), Some(0), Some(2), None]);
}

#[test]
fn a_second_set_forgets_the_first_scenes_ids() {
    let mut scene = Scene::default();
    scene.set(&[named("b1", 0.0), named("b2", 4.0), named("b3", 8.0)]);
    scene.set(&[named("b4", 1.0), named("b2", 6.0)]);
    assert_eq!(indices(&scene, &["b1", "b2", "b3", "b4"]), vec![None, Some(1), None, Some(0)]);
    assert_eq!(scene.bodies.iter().map(|b| b.source.id.as_str()).collect::<Vec<_>>(), vec!["b4", "b2"]);
}

#[test]
fn a_repeated_id_finds_its_first_slot() {
    let mut scene = Scene::default();
    scene.set(&[named("b3", 0.0), named("b8", 2.0), named("b3", 5.0)]);
    assert_eq!(indices(&scene, &["b3", "b8"]), vec![Some(0), Some(1)]);
}
