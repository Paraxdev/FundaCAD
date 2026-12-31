use gpui::{point, px, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::json;

use super::{Viewport, STATUS_HOLD};
use crate::selection::Pick;
use crate::shell::test_app::{open, wait};

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn slanted_box(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    let mut doc = crate::files::new_document();
    doc.insert(
        "features".into(),
        json!([{"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0},
            {"id": "f2", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0,
             "rx": 10.0, "ry": 20.0, "rz": 35.0}]),
    );
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    wait("the box", cx, |cx| v.read(cx).shows_model() && v.read(cx).message.is_none());
}

type Want<'a> = dyn Fn(Point<Pixels>, &Option<Pick>, bool) -> bool + 'a;

/// A spot on the view for each of an edge and a flat face well inside it, and one off the model.
fn spots(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> [Point<Pixels>; 3] {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let b = v.win.bounds;
        let grid = |i: usize, j: usize| {
            point(b.origin.x + b.size.width * (i as f32 / 200.), b.origin.y + b.size.height * (j as f32 / 200.))
        };
        let inside = |at: Point<Pixels>| {
            [(-40., 0.), (40., 0.), (0., -40.), (0., 40.)]
                .iter()
                .all(|(x, y)| v.surface_hit(at + point(px(*x), px(*y))).is_some())
        };
        let at = |want: &Want| {
            (50..150)
                .flat_map(|j| (50..150).map(move |i| (i, j)))
                .map(|(i, j)| grid(i, j))
                .find(|at| {
                    let (face, edge) = v.picks_ranked(*at, v.edge_reach());
                    want(*at, &face, edge.is_some())
                })
                .unwrap()
        };
        [
            at(&|_, f, e| f.is_some() && e),
            at(&|p, f, e| f.is_some() && !e && inside(p)),
            at(&|_, f, e| f.is_none() && !e),
        ]
    })
}

fn edges(v: &Entity<Viewport>, cx: &mut VisualTestContext, ty: &str) -> Vec<usize> {
    cx.update(|_, cx| {
        let list = v.read(cx).doc().unwrap()["features"].as_array().unwrap().clone();
        list.iter().filter(|f| f["type"] == json!(ty)).map(|f| f["edges"].as_array().unwrap().len()).collect()
    })
}

fn confirms(app: &mut TestAppContext, ty: &'static str) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    slanted_box(&v, cx);
    let [edge, face, off] = spots(&v, cx);
    cx.update(|_, cx| crate::shell::start_tool(&v, crate::tools::tool(ty).unwrap(), cx));
    cx.run_until_parked();

    click(cx, off);
    assert!(cx.update(|_, cx| v.read(cx).running().is_some()), "nothing picked yet, so nothing to confirm");
    click(cx, edge);
    click(cx, face);
    assert!(cx.update(|_, cx| v.read(cx).running().is_some()), "a click on the part is a miss, not a yes");
    assert_eq!(edges(&v, cx, ty), [1]);
    let kept = cx.update(|_, cx| v.read(cx).said.clone());
    assert!(kept.as_ref().is_some_and(|s| s.contains("1 edge kept")), "{kept:?}");
    cx.executor().advance_clock(STATUS_HOLD * 2);
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| v.read(cx).said.clone()), kept, "it holds while the tool runs");

    // The preview brings up floating controls that may cover the original empty spot.
    if let Some(grip) = cx.debug_bounds("tool-popup-grip") {
        click(cx, grip.center());
        assert!(cx.update(|_, cx| v.read(cx).running().is_some()));
    }
    let panels = ["tool-settings", "value-popup", "number-pad"]
        .into_iter()
        .filter_map(|id| cx.debug_bounds(id))
        .collect::<Vec<_>>();
    let blank = cx.update(|_, cx| {
        let v = v.read(cx);
        let b = v.win.bounds;
        (40..160)
            .flat_map(|j| (40..160).map(move |i| (i, j)))
            .map(|(i, j)| b.origin + point(b.size.width * (i as f32 / 200.), b.size.height * (j as f32 / 200.)))
            .find(|at| {
                !panels.iter().any(|b| b.dilate(px(8.)).contains(at))
                    && v.picks_ranked(*at, v.edge_reach()) == (None, None)
            })
            .expect("an exposed point off the model")
    });
    click(cx, blank);
    assert!(cx.update(|_, cx| v.read(cx).running().is_none()), "{ty} did not confirm at {blank:?}");
    assert_eq!(edges(&v, cx, ty), [1]);
    assert_eq!(cx.update(|_, cx| v.read(cx).said.clone()), None);
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(edges(&v, cx, ty), Vec::<usize>::new(), "one undo step");
}

#[gpui::test]
fn a_click_beside_the_model_confirms_a_fillet(app: &mut TestAppContext) {
    confirms(app, "fillet");
}

#[gpui::test]
fn a_click_beside_the_model_confirms_a_chamfer(app: &mut TestAppContext) {
    confirms(app, "chamfer");
}

#[gpui::test]
fn the_add_edge_hint_holds_until_the_tool_ends(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    slanted_box(&v, cx);
    cx.update(|_, cx| crate::shell::start_tool(&v, crate::tools::tool("fillet").unwrap(), cx));
    cx.run_until_parked();
    cx.update(|_, cx| v.update(cx, |v, cx| v.add_blend_edge(cx)));
    cx.executor().advance_clock(STATUS_HOLD * 2);
    cx.run_until_parked();
    let said = cx.update(|_, cx| v.read(cx).said.clone());
    assert_eq!(said.as_deref(), Some("Click an edge in the view to add it to the fillet"));
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(false, cx)));
    assert_eq!(cx.update(|_, cx| v.read(cx).said.clone()), None);
}

fn selected_face_arrow(
    v: &Entity<Viewport>,
    cx: &mut VisualTestContext,
) -> (Point<Pixels>, Point<Pixels>, serde_json::Value) {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let [pick @ Pick::Face { normal, .. }] = v.selection().picks.as_slice() else {
            panic!("expected one selected face, got {:?}", v.selection().picks);
        };
        assert!(v.running().is_none());
        let (_, axis) = v.area_handle().expect("the selected face's arrow");
        assert!(axis.dot(glam::Vec3::from(*normal)) > 0.99);
        let (root, tip, _) = v.area_arrow().unwrap();
        let along = (tip - root).normalize();
        let at = v.win.bounds.origin + point(px(tip.x), px(tip.y));
        assert!(v.area_on_knob(at));
        assert!(!v.area_on_knob(v.win.bounds.origin + point(px(root.x), px(root.y))));
        (at, point(px(along.x * 36.), px(along.y * 36.)), pick.selector().unwrap())
    })
}

fn check_face_pull(v: &Entity<Viewport>, cx: &mut VisualTestContext, face: &serde_json::Value) -> f64 {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let tool = v.running().expect("Press/Pull is open");
        let f = crate::tools::feature(v.doc().unwrap(), &tool.feature).unwrap();
        assert_eq!((&f["type"], &f["face"], &f["body"]), (&json!("press-pull"), face, &face["body"]));
        f["distance"].as_f64().unwrap()
    })
}

#[gpui::test]
fn a_mouse_click_opens_the_selected_face_arrow_and_a_drag_pulls_the_face(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    slanted_box(&v, cx);
    let features = |cx: &mut VisualTestContext| cx.update(|_, cx| v.read(cx).doc().unwrap()["features"].clone());
    let before = features(cx);
    let [_, face_at, _] = spots(&v, cx);
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_filter(crate::selection::Filter::Faces, cx)));
    click(cx, face_at);
    let (at, _, face) = selected_face_arrow(&v, cx);
    click(cx, at);
    assert_eq!(check_face_pull(&v, cx, &face), 0.);
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(false, cx)));
    assert_eq!(features(cx), before);

    slanted_box(&v, cx);
    let [_, face_at, _] = spots(&v, cx);
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_filter(crate::selection::Filter::Faces, cx)));
    click(cx, face_at);
    let (at, by, face) = selected_face_arrow(&v, cx);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    for i in 1..=4 {
        cx.simulate_mouse_move(at + by * (i as f32 / 4.), Some(MouseButton::Left), Modifiers::none());
    }
    assert!(cx.update(|_, cx| v.read(cx).gizmo_dragging()));
    cx.simulate_mouse_up(at + by, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(check_face_pull(&v, cx, &face) > 0.);
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(true, cx)));
    let after = features(cx);
    let steps = after.as_array().unwrap();
    assert_eq!(&steps[..steps.len() - 1], before.as_array().unwrap().as_slice());
    assert_eq!(steps.last().unwrap()["face"], face);
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(features(cx), before);
}

#[gpui::test]
fn a_finger_drags_the_selected_face_arrow_to_pull_the_face(app: &mut TestAppContext) {
    let Some((v, cx)) = super::sketching::finger_tests::phone(app) else { return };
    let mut hand = super::finger_tests::Hand::new();
    slanted_box(&v, cx);
    let before = cx.update(|_, cx| v.read(cx).doc().unwrap()["features"].clone());
    let [_, face_at, _] = spots(&v, cx);
    // Auto selection drills down from the whole body to its face.
    hand.tap(cx, face_at);
    if cx.update(|_, cx| matches!(v.read(cx).selection().picks.as_slice(), [Pick::Body { .. }])) {
        hand.tap(cx, face_at);
    }
    let (_, by, face) = selected_face_arrow(&v, cx);
    // An immediate grab 18 px along the shaft is inside Android's multi-tap radius.
    let at = face_at + by * 0.5;
    hand.down(cx, 1, at);
    hand.moved(cx, &[(1, at + by)]);
    assert!(cx.update(|_, cx| v.read(cx).gizmo_dragging()));
    assert!(check_face_pull(&v, cx, &face) > 0.);
    // Reverse direction without lifting the finger to push instead of pull.
    hand.moved(cx, &[(1, at - by)]);
    assert!(check_face_pull(&v, cx, &face) < 0.);
    hand.up(cx, 1, at - by);
    assert!(!cx.update(|_, cx| v.read(cx).gizmo_dragging()));
    assert!(check_face_pull(&v, cx, &face) < 0.);
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(false, cx)));
    assert_eq!(cx.update(|_, cx| v.read(cx).doc().unwrap()["features"].clone()), before);
}
