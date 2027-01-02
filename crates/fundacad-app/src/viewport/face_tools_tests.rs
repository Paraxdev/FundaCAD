use std::sync::Arc;

use glam::Vec3;
use gpui::{point, px, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::Viewport;
use crate::selection::Pick;
use crate::shell::test_app::{open, wait};

const FACE_TOOLS: [(&str, &str); 4] =
    [("shell", "shell"), ("draft", "draft"), ("offset-face", "offsetFace"), ("thicken", "thicken")];

fn click(cx: &mut VisualTestContext, at: Point<Pixels>, held: Modifiers) {
    cx.simulate_mouse_move(at, None, held);
    cx.simulate_mouse_down(at, MouseButton::Left, held);
    cx.simulate_mouse_up(at, MouseButton::Left, held);
    cx.run_until_parked();
}

/// Two boxes turned off every axis, "body1" and "body2".
fn boxes(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    let mut doc = crate::files::new_document();
    doc.insert(
        "features".into(),
        json!([{"id": "f1", "type": "box", "length": 30.0, "width": 24.0, "height": 20.0},
            {"id": "f2", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0, "rz": 12.0, "rx": 4.0},
            {"id": "f3", "type": "box", "length": 26.0, "width": 22.0, "height": 18.0},
            {"id": "f4", "type": "move", "bodies": ["body2"], "dx": 52.0, "dy": 31.0, "dz": -2.0, "rz": -9.0}]),
    );
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    settled("the boxes", v, cx);
}

/// Waits until the engine has answered the last edit.
fn settled(what: &str, v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    wait(what, cx, |cx| {
        let v = v.read(cx);
        v.shows_model() && !v.building()
    });
}

/// Whether `at` is clear of the running tool's value popup, which would take the click.
fn clear(v: &Viewport, at: Point<Pixels>) -> bool {
    let doc = v.doc().unwrap();
    let f = v.running().and_then(|r| crate::tools::feature(doc, &r.feature));
    let Some((root, _)) = f.and_then(|f| super::popup_spot::model_point(f, &v.built)) else { return true };
    let d = at - v.to_screen(root).unwrap();
    d.x < px(-30.) || d.y < px(-30.) || d.x > px(260.) || d.y > px(90.)
}

/// A spot well inside the outer face of `body` that looks along `n`, and its pick.
fn spot(v: &Entity<Viewport>, cx: &mut VisualTestContext, body: &str, n: Vec3) -> (Point<Pixels>, Pick) {
    spot_by(v, cx, body, n, 1.0)
}

/// Of the faces of `body` looking along `n`, the one furthest that way for `side` 1, the deepest for -1.
fn spot_by(v: &Entity<Viewport>, cx: &mut VisualTestContext, body: &str, n: Vec3, side: f32) -> (Point<Pixels>, Pick) {
    let card = cx.debug_bounds("tool-settings").unwrap_or_default();
    cx.update(|_, cx| {
        let v = v.read(cx);
        let b = v.win.bounds;
        let face = |at: Point<Pixels>| match v.picks_ranked(at, v.edge_reach()) {
            (Some(Pick::Face { body: on, face, point, normal }), None) if on == body => Some((
                face,
                (Vec3::from(normal).dot(n) > 0.9).then(|| Vec3::from(point).dot(n) * side),
                Pick::Face { body: on, face, point, normal },
            )),
            _ => None,
        };
        (0..120)
            .flat_map(|j| (0..120).map(move |i| (i, j)))
            .map(|(i, j)| b.origin + point(b.size.width * (i as f32 / 120.), b.size.height * (j as f32 / 120.)))
            .filter(|at| clear(v, *at) && !card.contains(at))
            .filter_map(|at| face(at).and_then(|(f, m, p)| Some((at, f, m?, p))))
            .filter(|(at, f, ..)| {
                [(-9., 0.), (9., 0.), (0., -9.), (0., 9.)]
                    .iter()
                    .all(|(x, y)| face(*at + point(px(*x), px(*y))).is_some_and(|(g, ..)| g == *f))
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(at, _, _, p)| (at, p))
            .unwrap_or_else(|| panic!("no spot on {body} along {n}, {side}, {:?}", v.running().map(|r| &r.title)))
    })
}

fn step(v: &Entity<Viewport>, cx: &mut VisualTestContext, ty: &str) -> Option<Value> {
    cx.update(|_, cx| {
        v.read(cx).doc().unwrap()["features"].as_array().unwrap().iter().find(|f| f["type"] == json!(ty)).cloned()
    })
}

fn faces(v: &Entity<Viewport>, cx: &mut VisualTestContext, ty: &str) -> Vec<Value> {
    step(v, cx, ty).unwrap()["faces"].as_array().unwrap().clone()
}

fn running(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| v.read(cx).running().is_some())
}

fn start(v: &Entity<Viewport>, cx: &mut VisualTestContext, tool: &str) {
    cx.update(|_, cx| crate::shell::start_tool(v, crate::tools::tool(tool).unwrap(), cx));
    cx.run_until_parked();
}

fn mesh(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Vec<Vec<f32>> {
    cx.update(|_, cx| v.read(cx).built.iter().map(|b| b.positions.clone()).collect())
}

fn off_model(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Point<Pixels> {
    let card = cx.debug_bounds("tool-settings").unwrap_or_default();
    cx.update(|_, cx| {
        let v = v.read(cx);
        let b = v.win.bounds;
        (50..150)
            .flat_map(|j| (50..150).map(move |i| (i, j)))
            .map(|(i, j)| b.origin + point(b.size.width * (i as f32 / 200.), b.size.height * (j as f32 / 200.)))
            .find(|at| clear(v, *at) && !card.contains(at) && v.picks_ranked(*at, v.edge_reach()) == (None, None))
            .unwrap()
    })
}

const TOP: Vec3 = Vec3::Z;
const FRONT: Vec3 = Vec3::NEG_Y;

#[gpui::test]
fn the_first_face_shows_the_preview_and_a_ctrl_click_toggles_more(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    boxes(&v, cx);
    let plain = mesh(&v, cx);
    let ctrl = Modifiers::control();
    for (tool, ty) in FACE_TOOLS {
        let sent = cx.update(|_, cx| v.read(cx).session.as_ref().unwrap().sent);
        start(&v, cx, tool);
        settled("the rolled back model", &v, cx);
        if ty == "thicken" {
            let session = cx.update(|_, cx| {
                let v = v.read(cx);
                let session = v.session.as_ref().unwrap();
                (session.sent, session.doc["bodyIds"].clone())
            });
            assert_eq!(session, (sent + 1, json!({"f1:0":"body1", "f3:0":"body2"})));
        }
        let (at, first) = spot(&v, cx, "body1", FRONT);
        click(cx, at, Modifiers::none());
        assert_eq!(faces(&v, cx, ty), vec![first.selector().unwrap()], "{ty}");
        assert!(cx.update(|_, cx| v.read(cx).running().unwrap().arm.is_none()), "{ty} ends its pick");
        assert!(cx.update(|_, cx| v.update(cx, |v, _| v.gizmo_target().is_some())), "{ty} has its arrow");
        settled(ty, &v, cx);
        assert_ne!(mesh(&v, cx), plain, "{ty} previews");
        assert_eq!(cx.update(|_, cx| v.read(cx).message.clone()), None, "{ty}");

        let (at, second) = spot(&v, cx, "body1", TOP);
        click(cx, at, ctrl);
        assert!(running(&v, cx), "{ty} still runs");
        assert_eq!(faces(&v, cx, ty).len(), 2, "{ty} takes {second:?}");
        settled(ty, &v, cx);

        // The other body: a shell opens it too, the rest stay on one body and say so.
        let (at, _) = spot(&v, cx, "body2", TOP);
        click(cx, at, ctrl);
        assert!(running(&v, cx));
        let said = cx.update(|_, cx| v.read(cx).said.clone());
        if ty == "shell" {
            assert_eq!(faces(&v, cx, ty).len(), 3);
        } else {
            assert_eq!(faces(&v, cx, ty).len(), 2);
            assert_eq!(said.as_deref(), Some("That face is on another body, this step takes faces of one body"));
        }
        settled(ty, &v, cx);

        if ty != "shell" {
            let two = faces(&v, cx, ty);
            let (at, _) = spot(&v, cx, "body1", TOP);
            click(cx, at, ctrl);
            assert_eq!(faces(&v, cx, ty), two[..1], "{ty} drops the face at its moved place");
            settled(ty, &v, cx);
            let (at, _) = spot(&v, cx, "body1", FRONT);
            click(cx, at, ctrl);
            assert_eq!(faces(&v, cx, ty), two[..1], "{ty} keeps the last face");
        }
        let beside = off_model(&v, cx);
        click(cx, beside, ctrl);
        assert!(running(&v, cx), "a Ctrl-click never commits {ty}");

        click(cx, beside, Modifiers::none());
        assert!(!running(&v, cx), "{ty} commits");
        assert!(step(&v, cx, ty).is_some());
        settled(ty, &v, cx);
        cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
        assert_eq!(step(&v, cx, ty), None, "one undo step takes {ty} back");
        settled("the undo", &v, cx);
        assert_eq!(mesh(&v, cx), plain);
    }
}

#[gpui::test]
fn a_shell_refuses_its_inner_walls_and_drops_an_opened_face_by_its_rim(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    boxes(&v, cx);
    let (_, top) = spot(&v, cx, "body1", TOP);
    let (_, front) = spot(&v, cx, "body1", FRONT);
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(vec![top.clone()], cx)));
    start(&v, cx, "shell");
    settled("the shell", &v, cx);
    // The far wall of the hollow looks at the eye as the front does.
    let (at, wall) = spot_by(&v, cx, "body1", FRONT, -1.0);
    let y = |p: &Pick| p.selector().unwrap()["point"][1].as_f64().unwrap();
    assert!(y(&wall) > y(&front) + 10.0, "{wall:?}");
    click(cx, at, Modifiers::control());
    assert_eq!(faces(&v, cx, "shell"), vec![top.selector().unwrap()]);
    let said = cx.update(|_, cx| v.read(cx).said.clone());
    assert_eq!(said.as_deref(), Some("That's inside the opening, not a face to add · Esc"));

    let before: Vec<Arc<_>> = cx.update(|_, cx| v.read(cx).before_model.clone()).unwrap();
    let f = json!({"type": "shell", "thickness": 2, "faces": [top.selector(), front.selector()]});
    let Pick::Face { point, normal, .. } = &top else { unreachable!() };
    let rim = Pick::Face { body: "body1".into(), face: 40, point: *point, normal: *normal };
    let left = super::push_faces::tap_face(&f, &before, Some(&rim), &Default::default());
    let mut one = f.clone();
    one["faces"] = json!([front.selector()]);
    assert_eq!(left, Some(super::push_faces::Tap::Set(one)));

    cx.simulate_keystrokes("escape");
    assert!(!running(&v, cx));
    assert_eq!(step(&v, cx, "shell"), None);
}

#[gpui::test]
fn a_push_takes_every_selected_face_of_the_first_body(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    boxes(&v, cx);
    let plain = mesh(&v, cx);
    let (_, top) = spot(&v, cx, "body1", TOP);
    let (_, front) = spot(&v, cx, "body1", FRONT);
    let (_, other) = spot(&v, cx, "body2", TOP);
    let three = vec![top.clone(), other, front.clone()];
    for tool in ["presspull", "extrude"] {
        cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(three.clone(), cx)));
        start(&v, cx, tool);
        let f = step(&v, cx, "press-pull").unwrap();
        assert_eq!((&f["face"], &f["body"]), (&json!([top.selector(), front.selector()]), &json!("body1")));
        let said = cx.update(|_, cx| v.read(cx).said.clone());
        assert_eq!(said.as_deref(), Some("Faces on other bodies were left out, one push moves faces of one body"));
        cx.simulate_keystrokes("escape");
        assert_eq!(step(&v, cx, "press-pull"), None);
        settled("the cancel", &v, cx);
        assert_eq!(mesh(&v, cx), plain);
    }
}

fn picked(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Vec<Pick> {
    cx.update(|_, cx| v.read(cx).selection().picks.clone())
}

#[gpui::test]
fn a_cancel_gives_the_selection_back_and_a_commit_does_not(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    boxes(&v, cx);
    let two = vec![spot(&v, cx, "body1", TOP).1, spot(&v, cx, "body1", FRONT).1];
    let same = |got: Vec<Pick>| got.len() == 2 && got.iter().zip(&two).all(|(a, b)| a.same(b));
    for (tool, ty) in FACE_TOOLS {
        cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(two.clone(), cx)));
        start(&v, cx, tool);
        assert_eq!(picked(&v, cx), vec![], "{ty}");
        settled(ty, &v, cx);
        cx.simulate_keystrokes("escape");
        settled("the cancel", &v, cx);
        assert!(same(picked(&v, cx)), "{ty} gives back {:?}", picked(&v, cx));
        // Undo cancels a running tool as Esc does.
        start(&v, cx, tool);
        settled(ty, &v, cx);
        cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
        settled("the undo", &v, cx);
        assert!(same(picked(&v, cx)), "{ty} gives back {:?}", picked(&v, cx));
    }
    start(&v, cx, "offset-face");
    settled("the offset", &v, cx);
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(true, cx)));
    settled("the commit", &v, cx);
    assert_eq!(picked(&v, cx), vec![]);

    // Another step opening next, and another document, leave nothing selected.
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    settled("the undo", &v, cx);
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(two.clone(), cx)));
    start(&v, cx, "offset-face");
    boxes(&v, cx);
    assert!(!running(&v, cx));
    assert_eq!(picked(&v, cx), vec![]);
    assert!(cx.update(|_, cx| v.read(cx).before_model.is_none()));
}

#[gpui::test]
fn a_carry_or_another_step_opening_leaves_the_selection_empty(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    boxes(&v, cx);
    let (_, top) = spot(&v, cx, "body1", TOP);
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(vec![top.clone()], cx)));
    start(&v, cx, "presspull");
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish_for_carry(cx)));
    assert!(!running(&v, cx));
    assert_eq!(picked(&v, cx), vec![]);

    // A tool still waiting for a target is dropped by the step that opens.
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(vec![Pick::Body { body: "body1".into() }], cx)));
    start(&v, cx, "shell");
    assert!(running(&v, cx));
    assert!(cx.update(|_, cx| v.update(cx, |v, cx| v.end_editing(cx))));
    assert_eq!(picked(&v, cx), vec![]);
}
