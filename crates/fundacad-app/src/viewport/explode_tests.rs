use std::sync::Arc;

use glam::Vec3;
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::*;
use crate::shell::test_app::open;
use crate::viewport::scene::tests::block;
use crate::viewport::scene::Body;
use crate::viewport::section_tool::tests::{act, click, mounted, on};

/// Three blocks in a row along X, `b` in the middle.
fn row() -> Vec<Arc<Body>> {
    [("a", -20.0), ("b", 0.0), ("c", 20.0)]
        .map(|(id, x)| {
            let half = Vec3::new(4.0, 6.0, 3.0);
            let at = Vec3::new(x, 0.0, 0.0);
            Arc::new(Body { id: id.into(), ..block(at - half, at + half, "ex1") })
        })
        .to_vec()
}

pub(crate) fn shown(app: &mut TestAppContext) -> (Entity<Viewport>, &mut VisualTestContext) {
    let (v, cx) = mounted(app);
    act(&v, cx, |v, cx| {
        v.built = row();
        v.show(&row());
        cx.notify();
    });
    (v, cx)
}

fn along_x(parts: Option<Vec<String>>, distance: f32) -> Option<Explode> {
    Some(Explode { parts, way: Way::Axis(0), distance })
}

/// The body under the pointer over a point of the model.
fn under(v: &Viewport, p: Vec3) -> Option<usize> {
    let (from, dir) = v.ray_at(v.to_screen(p).unwrap());
    v.pick_ray(from, dir).map(|h| h.body)
}

#[gpui::test]
fn parts_shown_apart_are_picked_where_they_are_drawn_and_only_as_a_whole(app: &mut TestAppContext) {
    let (v, cx) = shown(app);
    let top = |x: f32| Vec3::new(x, 0.0, 3.0);
    act(&v, cx, |v, cx| v.set_explode(along_x(None, 30.0), cx));
    on(&v, cx, |v| {
        v.tick(true);
        assert_eq!(*v.apart(), [Vec3::X * -30.0, Vec3::ZERO, Vec3::X * 30.0]);
        assert_eq!(v.overlay(0).apart, v.apart(), "the picture gets the same places");
        assert_eq!(
            [top(-50.0), top(0.0), top(50.0), top(20.0)].map(|p| under(v, p)),
            [Some(0), Some(1), Some(2), None]
        );
    });
    let at = on(&v, cx, |v| {
        v.win.camera = v.heading_camera();
        v.to_screen(top(50.0)).unwrap()
    });
    click(cx, at);
    assert_eq!(on(&v, cx, |v| v.selection().picks.clone()), [Pick::Body { body: "c".into() }]);

    act(&v, cx, |v, cx| v.set_explode(along_x(Some(vec!["a".into(), "b".into()]), 10.0), cx));
    on(&v, cx, |v| assert_eq!(*v.apart(), [Vec3::X * -10.0, Vec3::X * 10.0, Vec3::ZERO], "c stays"));
}

#[gpui::test]
fn select_other_and_the_step_to_a_face_follow_the_parts_apart(app: &mut TestAppContext) {
    let (v, cx) = shown(app);
    act(&v, cx, |v, cx| {
        v.set_explode(along_x(None, 30.0), cx);
        v.tick(true);
        let at = v.to_screen(Vec3::new(50.0, 0.0, 3.0)).unwrap();
        v.offer_other(at, cx);
        let rows: Vec<Pick> = v.pick_choice().expect("a part is there").rows.iter().map(|r| r.1.clone()).collect();
        assert_eq!(rows, [Pick::Body { body: "c".into() }]);
        let line = v.outline_of(&Pick::Face { body: "c".into(), face: 0, point: [0.0; 3], normal: [0.0; 3] });
        assert!(!line.is_empty() && line.iter().flatten().all(|p| p.x >= 46.0), "drawn round the part: {line:?}");
        v.picking.choice = None;
        let gone = v.to_screen(Vec3::new(20.0, 0.0, 3.0)).unwrap();
        v.offer_other(gone, cx);
        assert!(v.pick_choice().is_none(), "nothing is left where the part was");

        v.fly_to(Camera { target: Vec3::X * 500.0, ..v.heading_camera() }, cx);
        v.bring_into_view("c", 0, cx);
        assert!(v.face_in_sight("c", 0));
        assert!((v.heading_camera().target.x - 50.0).abs() < 10.0, "{:?}", v.heading_camera().target);
    });
}

#[gpui::test]
fn the_parts_come_back_together_with_the_view_and_the_model_never_moved(app: &mut TestAppContext) {
    let (v, cx) = shown(app);
    let before = on(&v, cx, |v| (v.win.changes, v.scene.aabb(), v.heading_camera()));
    act(&v, cx, |v, cx| {
        v.explode(cx);
        v.open_card(Some(Card::Explode), cx);
    });
    on(&v, cx, |v| {
        v.tick(true);
        assert!(v.shown_box().unwrap().1.x > before.1.unwrap().1.x);
        assert!(!same_view(&v.heading_camera(), &before.2), "the spread parts are framed");
        assert_eq!((v.win.changes, v.scene.aabb(), v.can_undo()), (before.0, before.1, false));
    });
    act(&v, cx, |v, cx| v.set_explode(None, cx));
    on(&v, cx, |v| {
        assert!(v.apart().is_empty() && v.inspecting().card.is_none());
        assert!(same_view(&v.heading_camera(), &before.2));
    });
}

#[gpui::test]
fn the_parts_stay_apart_when_a_gizmo_move_was_still_open(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let step = json!({"id": "move1", "type": "move", "bodies": ["a"], "dx": 3.0});
    cx.update(|window, cx| {
        v.update(cx, |v, cx| {
            let add = move |d: &mut crate::tools::Doc| crate::tools::insert(d, step.clone());
            v.begin_tool("Move".into(), "Add Move".into(), "move1".into(), Vec::new(), add, cx).unwrap();
            v.mark_ambient(true);
            v.built = row();
            v.show(&row());
        });
        crate::commands::run("explode", window, cx);
        v.update(cx, |v, _| {
            v.tick(true);
            assert!(v.tool.is_none() && v.exploded().is_some());
            assert_eq!(v.doc().unwrap()["features"][0]["id"], "move1");
        });
    });
}

#[gpui::test]
fn thousands_of_selected_parts_are_spread_without_a_wait(app: &mut TestAppContext) {
    let (v, cx) = shown(app);
    let many: Vec<Arc<Body>> = (0..4000)
        .map(|i| {
            let at = Vec3::X * i as f32;
            Arc::new(Body { id: format!("body{i}"), ..block(at, at + Vec3::ONE, "ex1") })
        })
        .collect();
    let ids: Vec<String> = many.iter().map(|b| b.id.clone()).collect();
    act(&v, cx, |v, cx| {
        v.show(&many);
        v.set_selection(ids.iter().map(|b| Pick::Body { body: b.clone() }).collect(), cx);
        v.set_explode(along_x(Some(ids), 10.0), cx);
        let start = std::time::Instant::now();
        assert_eq!(v.apart_of(0), Vec3::X * -10.0);
        assert!(v.selection_centre().is_some());
        let took = start.elapsed();
        assert!(took < std::time::Duration::from_millis(100), "{took:?}");
    });
}

#[gpui::test]
fn curvature_combs_go_with_their_part(app: &mut TestAppContext) {
    let (v, cx) = shown(app);
    act(&v, cx, |v, cx| {
        let points = vec![20.0, 0.0, 3.0, 22.0, 1.0, 3.0, 23.0, 3.0, 3.0];
        let edges = fundacad_client::Edges { points, counts: vec![3], ..Default::default() };
        let mut bodies = row();
        Arc::make_mut(&mut bodies[2]).edges = edges;
        v.show(&bodies);
        v.win.display.combs = true;
        let still = v.combs();
        assert_eq!(still.len(), 1);
        v.set_explode(along_x(None, 30.0), cx);
        assert_eq!(v.combs(), [still[0].map(|p| p + Vec3::X * 30.0)]);
    });
}

#[gpui::test]
fn measuring_works_on_the_true_places(app: &mut TestAppContext) {
    let (v, cx) = shown(app);
    act(&v, cx, |v, cx| v.explode(cx));
    act(&v, cx, |v, cx| v.open_card(Some(Card::Overhang), cx));
    on(&v, cx, |v| {
        v.tick(true);
        assert!(v.exploded().is_some(), "a face analysis reads no places");
    });
    act(&v, cx, |v, cx| v.open_card(Some(Card::Measure), cx));
    on(&v, cx, |v| {
        v.tick(true);
        assert!(v.exploded().is_none() && v.apart().is_empty());
        assert_eq!(v.inspecting().card, Some(Card::Measure));
    });
}
