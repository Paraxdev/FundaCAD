use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;

use super::scene::tests::block;
use super::scene::{Body, Scene};
use super::select::Picking;
use crate::selection::Pick;

fn scene(n: usize) -> Scene {
    let bodies: Vec<Arc<Body>> = (0..n)
        .map(|k| {
            let at = k as f32 * 2.5;
            let b = block(Vec3::new(-6.0 + at, 1.25, 0.5 * at), Vec3::new(-4.0 + at, 3.5, 1.0 + 0.5 * at), "ex1");
            Arc::new(Body { id: format!("b{k}"), ..b })
        })
        .collect();
    let mut s = Scene::default();
    s.set(&bodies);
    s
}

fn body(id: &str) -> Pick {
    Pick::Body { body: id.into() }
}

fn face(id: &str, face: u32) -> Pick {
    Pick::Face { body: id.into(), face, point: [2.5, -1.75, 4.0], normal: [0.6, 0.0, 0.8] }
}

fn tinted(picks: &[Pick], scene: &Scene) -> Vec<(usize, Option<Vec<u32>>)> {
    Picking::tinted(picks.iter(), scene)
}

#[test]
fn no_picks_tint_nothing() {
    assert_eq!(tinted(&[], &scene(4)), vec![]);
}

#[test]
fn one_body_tints_whole() {
    assert_eq!(tinted(&[body("b2")], &scene(4)), vec![(2, None)]);
}

#[test]
fn a_body_and_a_face_of_another_tint_side_by_side() {
    let s = scene(4);
    assert_eq!(tinted(&[body("b3"), face("b1", 4), face("b1", 2)], &s), vec![(3, None), (1, Some(vec![4, 2]))]);
}

#[test]
fn the_whole_body_wins_over_its_faces_either_way_round() {
    let s = scene(4);
    assert_eq!(tinted(&[face("b2", 5), body("b2"), face("b2", 1)], &s), vec![(2, None)]);
    assert_eq!(tinted(&[body("b0"), face("b0", 3)], &s), vec![(0, None)]);
}

#[test]
fn repeated_body_picks_tint_once_and_unknown_ids_are_skipped() {
    let s = scene(4);
    let picks = [body("b3"), body("gone"), body("b1"), body("b3"), face("b9", 2), body("b1")];
    assert_eq!(tinted(&picks, &s), vec![(3, None), (1, None)]);
}

#[test]
fn a_plane_or_sketch_pick_tints_nothing() {
    let s = scene(3);
    let picks = [Pick::Plane { id: "XY".into() }, Pick::Sketch { feature: "s1".into() }, face("b1", 0)];
    assert_eq!(tinted(&picks, &s), vec![(1, Some(vec![0]))]);
}

#[test]
fn two_thousand_picked_bodies_tint_fast_in_pick_order() {
    let s = scene(2000);
    let picks: Vec<Pick> = (0..2000).rev().map(|k| body(&format!("b{k}"))).collect();
    let start = Instant::now();
    let got = tinted(&picks, &s);
    let took = start.elapsed().as_millis();
    assert_eq!(got, (0..2000).rev().map(|k| (k, None)).collect::<Vec<_>>());
    assert!(took < 50, "took {took} ms");
}
