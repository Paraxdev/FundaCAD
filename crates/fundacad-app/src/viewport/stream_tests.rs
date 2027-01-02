use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use gpui::AppContext as _;

use super::renderer::{upload_more, UPLOAD_BUDGET};
use super::scene::tests::block;
use super::scene::{Body, Scene, SceneBody};
use super::stream::{fresh, on_mesh, OnMesh};
use super::wire::Segment;

fn slanted(i: usize, id: &str) -> Arc<Body> {
    let at = Vec3::new(-41.5 + i as f32 * 3.25, 17.75 - i as f32 * 1.5, 6.125 + i as f32 * 0.75);
    let mut b = block(at, at + Vec3::new(2.5, 1.25 + i as f32 * 0.2, 3.75), &format!("Import{i}"));
    b.id = id.into();
    Arc::new(b)
}

fn of_triangles(n: usize) -> Arc<Body> {
    Arc::new(Body { id: format!("t{n}"), indices: vec![0; n * 3], ..Default::default() })
}

fn ids(scene: &Scene) -> Vec<String> {
    scene.bodies.iter().map(|b| b.source.id.clone()).collect()
}

#[test]
fn a_mesh_builds_off_the_ui_thread_from_the_parallel_size_and_applies_below_it() {
    let small = of_triangles(199_999);
    let large = of_triangles(200_000);
    assert_eq!(on_mesh(None, 7, vec![small.clone()]), OnMesh::Apply);
    assert_eq!(on_mesh(None, 7, vec![large.clone()]), OnMesh::Build(vec![large.clone()]));
    assert_eq!(on_mesh(None, 7, vec![]), OnMesh::Apply);
    let many: Vec<_> = (0..3).map(|_| of_triangles(66_667)).collect();
    assert_eq!(on_mesh(None, 7, many.clone()), OnMesh::Build(many));
}

#[test]
fn the_full_mesh_of_a_draft_keeps_what_was_said_since_and_any_other_mesh_clears_it() {
    let mut app = gpui::TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| crate::viewport::Viewport::new()));
    let mesh = |revision, draft: bool| {
        let result = if draft { serde_json::json!({"draft": true}) } else { serde_json::json!({}) };
        Arc::new(fundacad_client::Mesh {
            revision,
            bodies: vec![],
            fresh: 0,
            computed_all: false,
            result: result.as_object().unwrap().clone(),
            timing: Default::default(),
        })
    };
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let mut said_after = |m| {
                v.message = Some("a hint".into());
                v.apply_mesh(m, cx);
                v.message.is_some()
            };
            assert!(!said_after(mesh(7, true)));
            assert!(said_after(mesh(7, false)));
            assert!(!said_after(mesh(7, false)));
            assert!(!said_after(mesh(8, true)));
            assert!(!said_after(mesh(9, false)));
        })
    });
}

#[test]
fn a_mesh_waits_for_its_own_stream_and_builds_what_the_stream_has_not() {
    let small = of_triangles(36);
    assert_eq!(on_mesh(Some((7, 2)), 7, vec![]), OnMesh::Wait);
    assert_eq!(on_mesh(Some((7, 1)), 7, vec![small.clone()]), OnMesh::Build(vec![small.clone()]));
    assert_eq!(on_mesh(Some((7, 0)), 7, vec![]), OnMesh::Apply);
    assert_eq!(on_mesh(Some((6, 3)), 7, vec![small.clone()]), OnMesh::Apply);
    assert_eq!(on_mesh(Some((6, 3)), 7, vec![]), OnMesh::Apply);
}

#[test]
fn fresh_skips_bodies_shown_or_building() {
    let bodies: Vec<_> = (0..4).map(|i| slanted(i, &format!("b{i}"))).collect();
    let mut scene = Scene::default();
    assert_eq!(fresh(&scene, &[], &[]), Vec::<Arc<Body>>::new());
    scene.set(&bodies[..1]);
    assert_eq!(fresh(&scene, &bodies[1..2], &bodies), bodies[2..].to_vec());
    assert_eq!(fresh(&scene, &bodies[1..], &bodies), Vec::<Arc<Body>>::new());
}

#[test]
fn streamed_bodies_join_after_the_shown_ones_and_a_replacement_waits_for_the_set() {
    let old: Vec<_> = (0..2).map(|i| slanted(i, &format!("b{i}"))).collect();
    let mut scene = Scene::default();
    scene.set(&old);
    let revision = scene.revision;
    let edited = slanted(5, "b1");
    let added: Vec<_> = (2..5).map(|i| slanted(i, &format!("b{i}"))).collect();
    let built: Vec<SceneBody> =
        std::iter::once(edited.clone()).chain(added.iter().cloned()).map(SceneBody::new).collect();
    built[0].tree();
    scene.append_or_stash(built);
    assert_eq!(ids(&scene), ["b0", "b1", "b2", "b3", "b4"]);
    assert_eq!(scene.revision, revision + 1);
    assert!(Arc::ptr_eq(&scene.bodies[1].source, &old[1]));
    assert_eq!(scene.body_index("b3"), Some(3));
    assert!(scene.holds(&edited));

    let next: Vec<_> = [old[0].clone(), edited.clone()].into_iter().chain(added.iter().cloned()).collect();
    scene.set(&next);
    assert_eq!(ids(&scene), ["b0", "b1", "b2", "b3", "b4"]);
    assert!(Arc::ptr_eq(&scene.bodies[1].source, &edited));
    assert!(scene.bodies[1].tree_built(), "the stashed build is reused, not built again");
}

#[test]
fn nothing_streamed_for_one_document_leaks_into_the_next() {
    let mut scene = Scene::default();
    scene.set(&[slanted(0, "a0")]);
    let stashed = slanted(1, "a0");
    scene.append_or_stash(vec![SceneBody::new(stashed.clone())]);
    scene.append_or_stash(vec![]);
    assert!(scene.holds(&stashed));
    scene.set(&[slanted(2, "c0"), slanted(3, "c1")]);
    assert!(!scene.holds(&stashed));
    assert_eq!(ids(&scene), ["c0", "c1"]);
    scene.append_or_stash(vec![SceneBody::new(slanted(4, "c1"))]);
    scene.unstash();
    assert_eq!(fresh(&scene, &[], &[stashed.clone()]), vec![stashed]);
}

#[test]
fn a_frame_uploads_at_least_one_body_and_stops_at_the_budget() {
    assert!(upload_more(0, Duration::from_millis(2_726), UPLOAD_BUDGET));
    assert!(upload_more(1, Duration::ZERO, UPLOAD_BUDGET));
    assert!(upload_more(37, Duration::from_micros(7_999), UPLOAD_BUDGET));
    assert!(!upload_more(37, Duration::from_millis(8), UPLOAD_BUDGET));
    assert!(!upload_more(2, Duration::from_millis(31), UPLOAD_BUDGET));
}

#[test]
fn a_built_body_carries_its_edges_and_closedness_so_the_upload_does_not_work_them_out() {
    let mut whole = (*slanted(2, "whole")).clone();
    whole.edges.points =
        vec![-35.0, 14.5, 7.5, -33.5, 14.5, 7.5, -33.5, 15.75, 8.25, -35.0, 15.75, 11.25, -34.25, 16.0, 11.25];
    whole.edges.counts = vec![3, 2];
    whole.edges.smooth = vec![1];
    let whole = Arc::new(whole);
    let mut open = (*slanted(5, "open")).clone();
    open.indices.truncate(open.indices.len() - 6);
    open.face_ids.truncate(open.indices.len() / 3);
    let open = Arc::new(open);
    let built = super::scene::build_all(vec![whole.clone(), open.clone()]);
    assert_eq!(
        built.iter().map(|b| (b.closed, b.segments.clone())).collect::<Vec<_>>(),
        vec![
            (
                true,
                vec![
                    Segment { a: [-35.0, 14.5, 7.5], b: [-33.5, 14.5, 7.5], faint: 0.0 },
                    Segment { a: [-33.5, 14.5, 7.5], b: [-33.5, 15.75, 8.25], faint: 0.0 },
                    Segment { a: [-35.0, 15.75, 11.25], b: [-34.25, 16.0, 11.25], faint: 1.0 },
                ]
            ),
            (false, vec![])
        ]
    );
}

#[test]
fn the_full_mesh_of_a_draft_keeps_picks_and_check_results_and_an_edit_drops_them() {
    use super::inspecting::{Asked, Card};
    let mut app = gpui::TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| crate::viewport::Viewport::new()));
    let mesh = |revision: u64, draft: bool| {
        let result = if draft { serde_json::json!({"draft": true}) } else { serde_json::json!({}) };
        Arc::new(fundacad_client::Mesh {
            revision,
            bodies: vec![],
            fresh: 0,
            computed_all: false,
            result: result.as_object().unwrap().clone(),
            timing: Default::default(),
        })
    };
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.apply_mesh(mesh(7, true), cx);
            let answered = Some((Card::Printability, Asked::Done(serde_json::Map::new())));
            v.inspect.asked = answered.clone();
            v.inspect.probe_faces.push(Some(("b1".into(), 3)));
            v.apply_mesh(mesh(7, false), cx);
            assert_eq!(v.inspect.asked, answered);
            assert_eq!(v.inspect.probe_faces.len(), 1);
            v.apply_mesh(mesh(8, true), cx);
            assert_eq!(v.inspect.asked, None);
            assert!(v.inspect.probe_faces.is_empty());
        })
    });
}

#[test]
fn an_older_mesh_keeps_the_failure_of_a_newer_build() {
    let mut app = gpui::TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| crate::viewport::Viewport::new()));
    let mesh = |revision| {
        Arc::new(fundacad_client::Mesh {
            revision,
            bodies: vec![],
            fresh: 0,
            computed_all: false,
            result: Default::default(),
            timing: Default::default(),
        })
    };
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.build_seen.failed = Some((8, "no".into()));
            v.message = Some("no".into());
            v.apply_mesh(mesh(7), cx);
            assert_eq!(v.message.as_deref(), Some("no"));
            v.apply_mesh(mesh(9), cx);
            assert_eq!(v.message, None);
        })
    });
}

#[test]
fn stopping_a_newer_edit_takes_the_bodies_an_older_build_streamed_with_it() {
    let mut app = gpui::TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| crate::viewport::Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.stream_partial(7, vec![slanted(0, "b0")], cx);
            v.stream_drop(Some(6));
            assert!(v.stream.is_some(), "what stopped came before it");
            v.scene.append_or_stash(vec![SceneBody::new(slanted(1, "b1"))]);
            v.stream_drop(Some(8));
            assert!(v.stream.is_none());
            assert_eq!(ids(&v.scene), Vec::<String>::new());

            v.stream_partial(9, vec![slanted(0, "b0")], cx);
            let done = fundacad_client::Mesh {
                revision: 9,
                bodies: vec![slanted(0, "b0")],
                fresh: 1,
                computed_all: true,
                result: Default::default(),
                timing: Default::default(),
            };
            assert!(v.stream_hold(&Arc::new(done), cx));
            v.stream_drop(Some(10));
            assert!(v.stream.is_some(), "a finished build still shows");
        })
    });
}
