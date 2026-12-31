use std::sync::Arc;

use glam::Vec3;

use super::scene::tests::block;
use super::scene::{span, Body, Scene, Vertex};

fn slanted(i: usize) -> Arc<Body> {
    let at = Vec3::new(-41.25 + i as f32 * 3.5, 17.5 - i as f32 * 1.75, 6.125 + i as f32 * 0.625);
    let mut b = block(at, at + Vec3::new(2.5 + i as f32 * 0.25, 0.75, 1.5), &format!("Import{i}"));
    b.id = format!("body{i}");
    let tilt = 0.3 + i as f32 * 0.01;
    for p in b.positions.chunks_exact_mut(3) {
        p[1] += p[0] * tilt;
    }
    Arc::new(b)
}

fn brute(scene: &Scene) -> Option<(Vec3, Vec3)> {
    span(scene.bodies.iter().flat_map(|b| b.vertices.iter().map(Vertex::position)))
}

#[test]
fn the_scene_box_and_sphere_match_every_vertex_for_none_one_and_many_bodies() {
    for count in [0, 1, 57] {
        let mut scene = Scene::default();
        scene.set(&(0..count).map(slanted).collect::<Vec<_>>());
        let want = brute(&scene);
        assert_eq!(want.is_some(), count > 0);
        assert_eq!(scene.aabb(), want);
        let sphere = want.map(|(lo, hi)| ((lo + hi) * 0.5, (hi - (lo + hi) * 0.5).length()));
        assert_eq!(scene.bounds(), sphere);
    }
}

#[test]
fn the_scene_box_follows_a_set_that_drops_and_adds_bodies() {
    let bodies: Vec<Arc<Body>> = (0..9).map(slanted).collect();
    let mut scene = Scene::default();
    scene.set(&bodies);
    let all = scene.aabb();
    scene.set(&bodies[2..5]);
    assert_eq!(scene.aabb(), brute(&scene));
    assert_ne!(scene.aabb(), all);
    scene.set(&bodies);
    assert_eq!(scene.aabb(), all);
}

// Paint and every orbit or hover event read the scene box, on a 7.1M triangle import a vertex walk took 5 ms a call.
#[test]
fn reading_the_scene_box_does_not_walk_the_vertices() {
    let mut scene = Scene::default();
    scene.set(&(0..3).map(slanted).collect::<Vec<_>>());
    let built = scene.aabb();
    let stray =
        Vertex { position: [9000.5, -7000.25, 3000.75], normal: [0.0, 0.0, 1.0], face: 0, lift: 0.0, uv: [1e30; 2] };
    scene.bodies[1].vertices.push(stray);
    assert_eq!(scene.aabb(), built);
}
