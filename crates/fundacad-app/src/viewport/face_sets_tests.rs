use std::sync::Arc;

use glam::Vec3;

use serde_json::{json, Value};

use super::{coplanar, facets, run_faces, PARALLEL};
use crate::viewport::scene::tests::block;
use crate::viewport::scene::Body;
use crate::viewport::scene::{Scene, SceneBody};

fn body(b: Body, id: &str) -> SceneBody {
    SceneBody::new(Arc::new(Body { id: id.into(), ..b }))
}

fn boxed(min: [f32; 3], max: [f32; 3], id: &str) -> SceneBody {
    body(block(Vec3::from(min), Vec3::from(max), "f1"), id)
}

/// One face of two triangles, `p` counter clockwise seen from where it faces.
fn quad(p: [Vec3; 4], id: &str) -> SceneBody {
    let positions = p.iter().flat_map(|v| v.to_array()).collect();
    body(Body { positions, indices: vec![0, 1, 2, 0, 2, 3], face_ids: vec![0, 0], ..Default::default() }, id)
}

fn slanted(at: Vec3, n: Vec3, id: &str) -> SceneBody {
    let u = n.cross(Vec3::Z).normalize();
    let v = n.cross(u);
    quad([at, at + u * 3.0, at + u * 3.0 + v * 2.0, at + v * 2.0], id)
}

#[test]
fn the_tops_of_two_blocks_of_one_height_are_coplanar_and_a_lower_top_stands_alone() {
    let bodies = [
        boxed([1.0, 2.0, -3.0], [4.0, 5.0, 8.0], "a"),
        boxed([10.0, -2.0, 0.5], [14.0, 4.0, 8.0], "b"),
        boxed([20.0, 0.0, 1.0], [24.0, 4.0, 5.0], "c"),
    ];
    assert_eq!(coplanar(&bodies, 1, 5), vec![(0, 5), (1, 5)]);
    assert_eq!(coplanar(&bodies, 2, 5), vec![(2, 5)]);
    assert_eq!(coplanar(&bodies, 0, 1), vec![(0, 1)]);
    assert_eq!(coplanar(&bodies, 0, 9), vec![]);
    assert_eq!(coplanar(&bodies, 7, 5), vec![]);
}

#[test]
fn a_slanted_face_takes_its_plane_but_not_a_parallel_one_or_one_facing_away() {
    let n = Vec3::new(1.0, 2.0, 3.0).normalize();
    let t = n.cross(Vec3::Z).normalize();
    let on = Vec3::new(3.0, -1.0, 2.0);
    let flipped = {
        let s = slanted(on + t * 9.0, n, "d");
        let p: Vec<Vec3> = s.indices.iter().take(3).map(|&i| s.vertices[i as usize].position()).collect();
        let fourth = s.vertices[s.indices[5] as usize].position();
        quad([p[0], fourth, p[2], p[1]], "d")
    };
    let bodies = [
        slanted(on, n, "a"),
        slanted(on + t * 5.0 + n.cross(t) * 4.0, n, "b"),
        slanted(on + n * 0.5 - t * 6.0, n, "c"),
        flipped,
    ];
    assert_eq!(coplanar(&bodies, 0, 0), vec![(0, 0), (1, 0)]);
}

#[test]
fn a_face_a_hair_off_the_plane_is_within_the_model_tolerance() {
    // The wide block fixes the model box: diagonal |(30, 15, 37)| = 49.94, so the tolerance is 0.05004.
    let tops = |dz: f32| {
        let bodies = [
            boxed([0.5, 1.0, 0.0], [4.0, 4.0, 8.0], "a"),
            boxed([10.0, 0.0, 2.0], [14.0, 4.0, 8.0 + dz], "b"),
            boxed([-5.0, -6.0, -7.0], [25.0, 9.0, 30.0], "w"),
        ];
        coplanar(&bodies, 0, 5)
    };
    assert_eq!(tops(0.03), vec![(0, 5), (1, 5)]);
    assert_eq!(tops(0.0499), vec![(0, 5), (1, 5)]);
    assert_eq!(tops(0.0502), vec![(0, 5)]);
    assert_eq!(tops(-0.2), vec![(0, 5)]);
}

#[test]
fn a_bent_face_whose_mean_normal_matches_is_not_coplanar_and_alone_when_clicked() {
    // A large level triangle at z 8 and a small one tilted 7 degrees: the area weighted normal is 0.99994 along
    // +Z and its first point is on z 8, so only the flatness check keeps it out.
    let tilt = 5f32.to_radians();
    let positions = [
        [2.0, 1.0, 8.0],
        [12.0, 1.0, 8.0],
        [2.0, 11.0, 8.0],
        [2.0, 11.0, 8.0],
        [12.0, 1.0, 8.0],
        [12.0, 2.0, 8.0 + tilt.tan()],
    ];
    let bent = body(
        Body {
            positions: positions.iter().flatten().copied().collect(),
            indices: (0..6).collect(),
            face_ids: vec![3, 3],
            ..Default::default()
        },
        "bent",
    );
    let level = boxed([20.0, -3.0, 1.0], [23.0, 2.0, 8.0], "a");
    let bodies = [level, bent];
    assert!(facets(&bodies[1])[&3].normal.dot(Vec3::Z) >= PARALLEL);
    assert_eq!(coplanar(&bodies, 0, 5), vec![(0, 5)]);
    assert_eq!(coplanar(&bodies, 1, 3), vec![(1, 3)]);
}

fn scene() -> Scene {
    let mut s = Scene::default();
    s.set(&[Arc::new(Body { id: "a".into(), ..block(Vec3::new(1.0, 2.0, 3.0), Vec3::new(6.0, 7.5, 9.0), "f1") })]);
    s
}

#[test]
fn a_tangent_run_maps_each_point_to_its_face_once_the_clicked_face_first() {
    let reply =
        json!({"resize": {"tangent": {"run": [[3.0, 4.0, 9.0], [2.5, 3.0, 3.0], [6.0, 5.0, 4.0], [5.0, 6.0, 9.0]]}}});
    assert_eq!(run_faces(&reply, &scene(), "a", 5), vec![5, 4, 1]);
    assert_eq!(run_faces(&reply, &scene(), "a", 1), vec![1, 5, 4]);
    let one = json!({"resize": {"tangent": {"run": [[3.0, 4.0, 9.0]]}}});
    assert_eq!(run_faces(&one, &scene(), "a", 5), vec![5]);
}

#[test]
fn a_reply_without_a_run_or_for_another_body_gives_only_the_clicked_face() {
    let run = json!({"resize": {"tangent": {"run": [[2.5, 3.0, 3.0]]}}});
    assert_eq!(run_faces(&json!({"reason": "not round"}), &scene(), "a", 2), vec![2]);
    assert_eq!(run_faces(&Value::Null, &scene(), "a", 2), vec![2]);
    assert_eq!(run_faces(&run, &scene(), "gone", 2), vec![2]);
}
