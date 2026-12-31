use gpui::{point, px, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point};
use gpui::{TestAppContext, VisualTestContext};
use serde_json::{json, Value};
use std::prelude::v1::test;

use super::super::test_app::{open_shell, wait};
use super::{commands, key_of, rows, sources};
use crate::document::Target;
use crate::freeform::command::Command;
use crate::freeform::drawn::{self, From};
use crate::freeform::start::Form;
use crate::i18n;
use crate::inspector::Row;
use crate::selection::Pick;
use crate::viewport::finger_tests::Hand;
use crate::viewport::{FreeformView, Viewport};

struct Rig<'a> {
    v: Entity<Viewport>,
    cx: &'a mut VisualTestContext,
}

/// A window with a box off the origin, or with what `features` says.
fn rig(app: &mut TestAppContext, features: Value) -> Option<Rig<'_>> {
    let (_files, v, _, cx) = open_shell(app, None)?;
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), features);
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let mut r = Rig { v, cx };
    r.settle();
    Some(r)
}

fn slanted() -> Value {
    json!([{"id": "f1", "type": "box", "length": 30.0, "width": 24.0, "height": 20.0},
        {"id": "f2", "type": "move", "bodies": ["body1"], "dx": 87.0, "dy": -64.0, "dz": 3.0, "rz": 12.0, "rx": 4.0}])
}

/// The box above and a freeform ball off the origin.
fn with_ball() -> Value {
    let mut all = slanted();
    let cage = fundacad_freeform::sphere(20.0, 2);
    all.as_array_mut().unwrap().push(json!({"id": "ff1", "type": "freeform", "origin": [-20.0, 30.0, 10.0],
        "points": cage.points, "faces": cage.faces}));
    all
}

impl Rig<'_> {
    fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    fn settle(&mut self) {
        let v = self.v.clone();
        self.cx.run_until_parked();
        wait("the engine", self.cx, |cx| v.read(cx).shows_model() && !v.read(cx).building());
        self.redraw();
    }
    fn read<T>(&mut self, f: impl FnOnce(&Viewport) -> T) -> T {
        self.cx.update(|_, cx| f(self.v.read(cx)))
    }
    fn view(&mut self) -> FreeformView {
        self.read(|v| v.freeform_view()).expect("a body is being shaped")
    }
    fn steps(&mut self) -> Value {
        self.read(|v| v.doc().unwrap()["features"].clone())
    }
    fn made(&mut self) -> Value {
        self.steps().as_array().unwrap().last().unwrap().clone()
    }
    fn undo(&mut self) {
        self.cx.update(|_, cx| self.v.update(cx, |v, cx| v.undo(cx)));
        self.settle();
    }
    fn start(&mut self) {
        let tool = crate::tools::tool("freeform").unwrap();
        let v = self.v.clone();
        self.cx.update(|_, cx| super::super::tool_card::start(&v, tool, cx));
        self.settle();
    }
    fn click(&mut self, at: Point<Pixels>, held: Modifiers) {
        self.cx.simulate_mouse_move(at, None, held);
        self.cx.simulate_mouse_down(at, MouseButton::Left, held);
        self.cx.simulate_mouse_up(at, MouseButton::Left, held);
        self.redraw();
    }
    fn press(&mut self, selector: &'static str) {
        let at = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
        self.click(at, Modifiers::none());
        self.settle();
    }
    fn double(&mut self, selector: &'static str) {
        let at = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
        self.click(at, Modifiers::none());
        let (button, modifiers) = (MouseButton::Left, Modifiers::none());
        self.cx.simulate_event(MouseDownEvent { position: at, button, modifiers, click_count: 2, first_mouse: false });
        self.cx.simulate_event(MouseUpEvent { position: at, button, modifiers, click_count: 2 });
        self.settle();
    }
    fn typed(&mut self, selector: &'static str, value: &str) {
        self.press(selector);
        let keys: Vec<String> = value.chars().map(String::from).collect();
        self.cx.simulate_keystrokes(&format!("ctrl-a {} enter", keys.join(" ")));
        self.settle();
    }
    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.settle();
    }
    fn spot(&mut self, part: &str) -> Point<Pixels> {
        let at = self.cx.update(|_, cx| self.v.update(cx, |v, _| v.freeform_aim(part)));
        self.redraw();
        at
    }
    fn pick(&mut self, part: &str, held: Modifiers) {
        let at = self.spot(part);
        self.click(at, held);
    }
    fn drag(&mut self, from: Point<Pixels>, by: Point<Pixels>) {
        let held = Modifiers::none();
        self.cx.simulate_mouse_move(from, None, held);
        self.cx.simulate_mouse_down(from, MouseButton::Left, held);
        for i in 1..=6 {
            self.cx.simulate_mouse_move(from + by * (i as f32 / 6.), Some(MouseButton::Left), held);
        }
        self.redraw();
        self.cx.simulate_mouse_up(from + by, MouseButton::Left, held);
        self.settle();
    }
    fn card(&mut self) -> bool {
        self.cx.debug_bounds("freeform-card").is_some()
    }
}

fn away(a: Point<Pixels>, b: Point<Pixels>) -> f32 {
    (a.x - b.x).as_f32().hypot((a.y - b.y).as_f32())
}

fn shift() -> Modifiers {
    Modifiers { shift: true, ..Modifiers::none() }
}

/// How many points of the cage differ between two steps.
fn moved(a: &Value, b: &Value) -> usize {
    let (a, b) = (a["points"].as_array().unwrap(), b["points"].as_array().unwrap());
    assert_eq!(a.len(), b.len());
    let far = |a: &Value, b: &Value| (0..3).any(|k| (a[k].as_f64().unwrap() - b[k].as_f64().unwrap()).abs() > 1e-3);
    a.iter().zip(b).filter(|(a, b)| far(a, b)).count()
}

#[gpui::test]
fn a_new_body_is_shaped_kept_and_undone(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, slanted()) else { return };
    r.start();
    assert!(r.card() && r.view().start.is_some());
    let block = r.made();
    assert_eq!((block["type"].as_str(), block["points"].as_array().unwrap().len()), (Some("freeform"), 26));

    r.typed("inspector-field:freeform.size0", "60");
    assert_eq!(r.view().start.unwrap().sizes[0], 60.0);
    let wide = r.made();
    assert_eq!(moved(&block, &wide), 18, "both ends moved, the middle stands");

    let at = r.spot("p0");
    r.drag(at, point(px(-60.), px(-30.)));
    let pulled = r.made();
    assert_eq!(moved(&wide, &pulled), 1);
    assert_eq!((r.view().points, r.view().start), (1, None), "what is pulled is picked, the start sizes are gone");
    let on = r.read(|v| v.freeform_shown_at(0));
    assert!(away(on, at + point(px(-60.), px(-30.))) < 3.0, "the point follows the pointer: {on:?} from {at:?}");

    r.undo();
    assert!(r.card() && r.made() == wide, "an undo takes back the pull and shaping goes on");
    r.press("freeform-done");
    assert!(!r.card());
    assert_eq!(r.read(|v| (v.bodies().len(), v.feature_issues().len())), (2, 0));
    r.undo();
    assert_eq!(r.steps(), slanted(), "the body and its sizes are one step");
}

#[gpui::test]
fn cancel_and_escape_take_a_new_body_back(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, slanted()) else { return };
    r.start();
    r.press("freeform-cancel");
    assert_eq!((r.card(), r.steps(), r.read(|v| v.can_undo())), (false, slanted(), false));
    r.start();
    r.keys("escape");
    assert_eq!((r.card(), r.steps(), r.read(|v| v.can_undo())), (false, slanted(), false));
    r.start();
    let at = r.spot("p0");
    r.drag(at, point(px(40.), px(-40.)));
    r.press("freeform-cancel");
    assert_eq!((r.card(), r.steps(), r.read(|v| v.can_undo())), (false, slanted(), false));
}

#[gpui::test]
fn a_body_opens_again_from_history_and_cancel_restores_it(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, with_ball()) else { return };
    let ball = r.made();
    r.double("step-ff1");
    assert!(r.card() && r.view().start.is_none());
    r.pick("f3", Modifiers::none());
    assert_eq!((r.view().faces, r.view().points), (1, 0));
    r.press("freeform-extrude");
    assert_eq!(r.made()["faces"].as_array().unwrap().len(), 28, "four sides more");
    assert_eq!(r.view().faces, 1, "the moved face stays picked");
    r.press("freeform-cancel");
    assert_eq!((r.made(), r.read(|v| v.can_undo())), (ball, false));
}

#[gpui::test]
fn parts_add_up_with_shift_and_escape_lets_go_first(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, with_ball()) else { return };
    r.double("step-ff1");
    r.pick("p0", Modifiers::none());
    r.pick("e5", shift());
    assert_eq!((r.view().points, r.view().edges), (1, 1));
    r.pick("p0", shift());
    assert_eq!((r.view().points, r.view().edges), (0, 1), "a second time lets go of it");
    r.press("freeform-crease");
    assert!(r.view().creased);
    assert_eq!(r.made()["creases"].as_array().unwrap().len(), 1);
    r.keys("escape");
    assert!(r.card() && r.view().edges == 0);
    r.keys("escape");
    assert!(!r.card());
    assert!(r.made().get("creases").is_some(), "leaving keeps the shape");
}

#[gpui::test]
fn a_typed_place_and_a_gizmo_arrow_move_what_is_picked(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, with_ball()) else { return };
    r.double("step-ff1");
    r.pick("p0", Modifiers::none());
    let ball = r.made();
    r.typed("inspector-field:freeform.z", "55");
    let at = r.view().middle.unwrap();
    assert!((at[2] - 55.0).abs() < 1e-6, "{at:?}");
    assert_eq!(moved(&ball, &r.made()), 1);

    let grip = r.read(|v| v.freeform_arrow(0));
    r.drag(grip, point(px(50.), px(20.)));
    let now = r.view().middle.unwrap();
    assert!((now[0] - at[0]).abs() > 0.5, "{at:?} to {now:?}");
    assert!((now[1] - at[1]).abs() < 1e-6 && (now[2] - at[2]).abs() < 1e-6, "{at:?} to {now:?}");
}

#[gpui::test]
fn symmetry_moves_the_other_side_too(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, with_ball()) else { return };
    r.double("step-ff1");
    r.press("freeform-mirror-0");
    assert_eq!((r.view().axes, r.made()["symmetry"].clone()), (vec![0], json!(["x"])));
    let before = r.made();
    let at = r.spot("p0");
    r.drag(at, point(px(-40.), px(-25.)));
    assert_eq!(moved(&before, &r.made()), 2);
    let pulled = r.made();
    r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.freeform_pick_all(cx)));
    r.redraw();
    let at = r.view().middle.unwrap();
    r.typed("inspector-field:freeform.x", "5");
    assert!((r.view().middle.unwrap()[0] - 5.0).abs() < 1e-6);
    assert_eq!((moved(&pulled, &r.made()), r.view().axes), (0, vec![0]), "the whole body goes with its plane");
    assert!((r.made()["origin"][0].as_f64().unwrap() + 20.0 - (5.0 - at[0])).abs() < 1e-5);
    let grip = r.read(|v| v.freeform_arrow(2));
    r.drag(grip, point(px(0.), px(-50.)));
    assert_eq!(moved(&pulled, &r.made()), 0);
    assert!(r.made()["origin"][2].as_f64().unwrap() > 10.5 && r.view().middle.unwrap()[2] > at[2] + 0.5);
    r.undo();
    assert!((r.view().middle.unwrap()[2] - at[2]).abs() < 1e-6);
}

#[gpui::test]
fn a_body_a_later_step_changed_shows_as_built_while_its_shape_is_edited(app: &mut TestAppContext) {
    let mut all = with_ball();
    all.as_array_mut().unwrap().push(json!({"id": "f3", "type": "box", "length": 10.0, "width": 10.0, "height": 60.0}));
    all.as_array_mut().unwrap().push(json!({"id": "f4", "type": "move", "bodies": ["body3"], "dx": -20.0, "dy": 30.0}));
    all.as_array_mut()
        .unwrap()
        .push(json!({"id": "f5", "type": "boolean", "operation": "union", "target": "body2", "tools": ["body3"]}));
    let Some(mut r) = rig(app, all) else { return };
    let built = r.read(|v| v.bodies().iter().map(|b| (b.id.clone(), b.etag.clone())).collect::<Vec<_>>());
    assert_eq!(
        built.len(),
        2,
        "{:?}",
        r.read(|v| v.feature_issues().iter().map(|i| i.message.clone()).collect::<Vec<_>>())
    );
    r.double("step-ff1");
    assert!(r.card());
    assert_eq!(r.read(|v| v.bodies().iter().map(|b| (b.id.clone(), b.etag.clone())).collect::<Vec<_>>()), built);
}

#[gpui::test]
fn a_finger_adds_with_each_tap_and_lets_go_on_nothing(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, with_ball()) else { return };
    r.double("step-ff1");
    let mut hand = Hand::new();
    gpui::note_pointer(gpui::PointerKind::Touch);
    for (part, points) in [("p0", 1), ("p3", 2), ("p0", 1)] {
        let at = r.spot(part);
        hand.tap(r.cx, at);
        r.redraw();
        assert_eq!(r.view().points, points, "{part}");
    }
    hand.tap(r.cx, point(px(1250.), px(900.)));
    r.redraw();
    gpui::note_pointer(gpui::PointerKind::Mouse);
    assert_eq!(r.view().points, 0);
}

#[gpui::test]
fn a_phones_card_keeps_clear_of_the_body_or_of_what_is_picked(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, with_ball()) else { return };
    r.double("step-ff1");
    let focus = |r: &mut Rig| r.read(|v| v.tool_focus());
    let whole = focus(&mut r);
    assert_eq!(whole.len(), 1, "the middle of the body");
    r.pick("p3", Modifiers::none());
    let at = r.read(|v| v.freeform_shown_at(3));
    let picked = focus(&mut r);
    assert!(picked.len() == 1 && picked[0].contains(&at), "{picked:?} {at:?}");
}

#[gpui::test]
fn a_body_of_too_many_faces_is_not_opened(app: &mut TestAppContext) {
    let mut all = with_ball();
    let cage = fundacad_freeform::cuboid([40.0; 3], [27; 3]);
    (all[2]["points"], all[2]["faces"]) = (json!(cage.points), json!(cage.faces));
    let Some(mut r) = rig(app, all) else { return };
    r.double("step-ff1");
    assert!(!r.card());
}

#[gpui::test]
fn a_finger_turns_the_view_and_pulls_only_what_is_picked(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, with_ball()) else { return };
    r.double("step-ff1");
    let ball = r.made();
    let at = r.spot("p0");
    let (mut hand, seen) = (Hand::new(), r.read(|v| v.freeform_camera()));
    hand.drag(r.cx, at, point(px(60.), px(20.)));
    r.settle();
    assert_ne!(r.read(|v| v.freeform_camera()), seen);
    assert_eq!((r.made(), r.view().points), (ball.clone(), 0));

    let at = r.spot("p0");
    hand.rest(r.cx, at);
    r.redraw();
    let seen = r.read(|v| v.freeform_camera());
    if r.view().points == 0 {
        hand.tap(r.cx, at);
        r.redraw();
    }
    assert_eq!(r.view().points, 1);
    let at = r.read(|v| v.freeform_shown_at(0));
    hand.drag(r.cx, at, point(px(-50.), px(-40.)));
    r.settle();
    assert_eq!((moved(&ball, &r.made()), r.read(|v| v.freeform_camera())), (1, seen));
}

#[gpui::test]
fn a_cut_shows_its_result_and_the_shape_stays_in_reach(app: &mut TestAppContext) {
    let mut all = with_ball();
    all[2]["origin"] = json!([87.0, -64.0, 15.0]);
    let Some(mut r) = rig(app, all) else { return };
    r.double("step-ff1");
    r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.freeform_set_operation("cut", cx)));
    r.settle();
    assert_eq!(r.view().operation, "cut");
    let said = r.read(|v| v.feature_issues().iter().map(|i| i.message.clone()).collect::<Vec<_>>());
    assert_eq!((r.read(|v| v.bodies().len()), said), (1, Vec::new()));
    r.pick("p0", Modifiers::none());
    assert_eq!(r.view().points, 1);
    r.press("freeform-done");
    assert_eq!(r.read(|v| v.bodies().len()), 1);
}

#[gpui::test]
fn another_tool_waits_while_a_body_is_shaped(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, with_ball()) else { return };
    r.double("step-ff1");
    let steps = r.steps();
    let tool = crate::tools::tool("primitive").unwrap();
    let v = r.v.clone();
    r.cx.update(|_, cx| super::super::tool_card::start(&v, tool, cx));
    r.settle();
    assert_eq!((r.steps(), r.card()), (steps, true));
}

/// A plate with a hole at 20 to 50 along X and a disc beside it, a bent line on another plane and a box.
fn drawings() -> Value {
    json!([
        {"id": "f1", "type": "sketch", "plane": "XY", "entities": [
            {"type": "rectangle", "id": "r1", "x": 35, "y": 20, "width": 30, "height": 20},
            {"type": "circle", "id": "c1", "x": 35, "y": 20, "radius": 5},
            {"type": "circle", "id": "c2", "x": -30, "y": 0, "radius": 4}]},
        {"id": "f2", "type": "sketch", "plane": "XZ", "entities": [
            {"type": "line", "id": "a", "x1": 0, "y1": 0, "x2": 40, "y2": 0},
            {"type": "line", "id": "b", "x1": 40, "y1": 0, "x2": 40, "y2": 30}]},
        {"id": "f3", "type": "box", "length": 8.0, "width": 8.0, "height": 8.0}
    ])
}

/// The low and high corner of the cage points along `axis`, where the step stands.
fn reach(step: &Value, axis: usize) -> (f64, f64) {
    let at = step["origin"][axis].as_f64().unwrap();
    let all = step["points"].as_array().unwrap().iter().map(|p| p[axis].as_f64().unwrap() + at);
    all.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)))
}

impl Rig<'_> {
    fn select(&mut self, picks: Vec<Pick>) {
        self.cx.update(|_, cx| self.v.update(cx, |v, cx| v.set_selection(picks, cx)));
        self.redraw();
    }
    fn change(&mut self, f: impl FnOnce(&mut Viewport, &mut gpui::Context<Viewport>)) {
        self.cx.update(|_, cx| self.v.update(cx, f));
        self.settle();
    }
}

#[gpui::test]
fn a_selected_area_rises_into_a_body_and_its_sketch_stays(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, drawings()) else { return };
    let areas = r.read(|v| drawn::all(v.doc().unwrap())[0].areas.iter().map(|a| a.point).collect::<Vec<_>>());
    assert_eq!(areas.len(), 2);
    r.select(vec![Pick::Area { sketch: "f1".into(), point: areas[0] }]);
    r.start();
    let v = r.view();
    assert_eq!(v.start.map(|s| (s.form, s.from.sketch, s.from.piece)), Some((Form::Extrusion, 0, 0)));
    assert_eq!(v.offer.pieces, 2);
    r.typed("inspector-field:freeform.size0", "-12");
    let (low, high) = reach(&r.made(), 2);
    assert!((low + 12.0).abs() < 1e-6 && high.abs() < 1e-6, "{low} {high}");
    r.typed("inspector-field:freeform.size0", "0");
    assert_eq!(reach(&r.made(), 2), (low, high), "a body without height is refused");

    let before = r.made();
    let at = r.spot("p0");
    r.drag(at, point(px(-40.), px(-30.)));
    assert_eq!((moved(&before, &r.made()), r.view().start), (1, None));
    r.press("freeform-done");
    assert_eq!(r.read(|v| (v.bodies().len(), v.feature_issues().len())), (2, 0));
    assert_eq!(r.steps()[0], drawings()[0]);
    r.undo();
    assert_eq!(r.made(), before, "the pull");
    r.undo();
    assert_eq!(r.steps(), drawings(), "the body with its sizes");
}

#[gpui::test]
fn a_body_starts_over_from_another_sketch_area_or_axis(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, drawings()) else { return };
    r.start();
    assert_eq!(r.view().start.map(|s| s.form), Some(Form::Block));
    r.change(|v, cx| v.freeform_start_form(Form::Revolution, cx));
    let v = r.view();
    assert_eq!((v.offer.sketches.len(), v.offer.axes[0].0), (1, "y"), "the bent line holds no area");
    assert_eq!(
        sources(&v).iter().map(|s| s.0).collect::<Vec<_>>(),
        ["freeform-sketch", "freeform-piece", "freeform-axis"]
    );
    assert!(r.cx.update(|_, cx| r.v.update(cx, |v, _| v.freeform_all_shown())), "a wide body is brought into view");
    let round_y = r.made();
    let from = v.start.unwrap().from;
    r.change(|v, cx| v.freeform_start_from(From { axis: 1, ..from }, cx));
    assert!(r.view().issue.is_none() && r.made() != round_y);
    r.typed("inspector-field:freeform.size0", "90");
    assert_eq!(r.view().start.unwrap().sizes[0], 90.0);

    r.change(|v, cx| v.freeform_start_form(Form::Pipe, cx));
    let v = r.view();
    assert_eq!((v.start.unwrap().form, v.offer.sketches.len()), (Form::Pipe, 2));
    r.change(|v, cx| v.freeform_start_from(From { sketch: 1, ..From::default() }, cx));
    let (low, high) = reach(&r.made(), 2);
    assert!(low < -1.0 && high > 29.0, "{low} {high}");
    r.change(|v, cx| v.freeform_start_form(Form::Ball, cx));
    assert_eq!(sources(&r.view()).len(), 0);
    assert_eq!(r.made()["origin"], json!([0, 0, 0]));
    r.press("freeform-done");
    assert_eq!(r.read(|v| (v.bodies().len(), v.feature_issues().len())), (2, 0));
}

#[gpui::test]
fn a_line_sketch_starts_a_pipe_and_without_a_sketch_the_card_says_what_is_missing(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, drawings()) else { return };
    r.select(vec![Pick::Sketch { feature: "f2".into() }]);
    r.start();
    assert_eq!(r.view().start.map(|s| (s.form, s.from.sketch)), Some((Form::Pipe, 1)));
    r.press("freeform-cancel");
    assert_eq!(r.steps(), drawings());
    r.change(|v, cx| {
        let mut doc = crate::files::new_document();
        doc.insert("features".into(), slanted());
        v.open_doc(doc, cx).unwrap()
    });
    r.start();
    let block = r.made();
    for (form, why) in [
        (Form::Extrusion, "freeform.refused.noArea"),
        (Form::Revolution, "freeform.refused.noArea"),
        (Form::Pipe, "freeform.refused.noLine"),
    ] {
        r.change(|v, cx| v.freeform_start_form(form, cx));
        let said = r.read(|v| format!("{:?}", v.news()));
        assert!(said.contains(&i18n::t(why)), "{said}");
        assert_eq!(r.view().start.map(|s| s.form), Some(Form::Block));
        assert_eq!(r.made(), block);
    }
}

#[gpui::test]
fn an_area_that_cannot_be_used_leaves_a_block_and_says_why(app: &mut TestAppContext) {
    let mut all = drawings();
    let mut sieve = vec![json!({"type": "rectangle", "id": "r", "x": 50, "y": 50, "width": 120, "height": 120})];
    sieve.extend((0..324).map(|i| {
        let (x, y) = (i % 18 * 6, i / 18 * 6);
        json!({"type": "circle", "id": format!("c{i}"), "x": x, "y": y, "radius": 2})
    }));
    all[0]["entities"] = Value::Array(sieve);
    let Some(mut r) = rig(app, all) else { return };
    let point = r.read(|v| drawn::all(v.doc().unwrap())[0].areas[0].point);
    r.select(vec![Pick::Area { sketch: "f1".into(), point }]);
    r.start();
    assert_eq!(r.view().start.map(|s| s.form), Some(Form::Block));
    let said = r.read(|v| format!("{:?}", v.news()));
    assert!(said.contains(&i18n::t("freeform.refused.tooLarge")), "{said}");
    r.press("freeform-done");
    assert_eq!(r.read(|v| (v.bodies().len(), v.feature_issues().len())), (2, 0));
}

fn seen(points: usize, edges: usize, faces: usize) -> FreeformView {
    FreeformView {
        id: "ff1".into(),
        start: None,
        filter: crate::freeform::Filter::All,
        on_cage: false,
        points,
        edges,
        faces,
        middle: (points + edges + faces > 0).then_some([1.0, 2.0, 3.0]),
        commands: Command::ALL.map(|c| (c, true)).to_vec(),
        creased: false,
        axes: Vec::new(),
        closed: true,
        surface: false,
        operation: "new".into(),
        distance: 5.0,
        issue: None,
        offer: Default::default(),
    }
}

#[test]
fn the_card_offers_what_fits_the_picked_kinds() {
    let of = |p, e, f| commands(&seen(p, e, f)).into_iter().map(|(c, _)| c.id()).collect::<Vec<_>>();
    assert_eq!(of(0, 0, 0), ["refine"]);
    assert_eq!(of(2, 0, 0), ["join", "weld", "delete"]);
    assert_eq!(of(0, 0, 1), ["points", "extrude", "inset", "bridge", "delete"]);
    assert_eq!(of(1, 1, 1), ["delete"]);
    assert_eq!(commands(&FreeformView { closed: false, ..seen(0, 0, 0) }).len(), 2);
}

#[test]
fn every_number_on_the_card_is_one_the_card_sets() {
    let as_form = |form| FreeformView { start: Some(crate::freeform::start::Start::new(form)), ..seen(1, 0, 0) };
    for v in std::iter::once(seen(0, 0, 1)).chain(Form::ALL.map(as_form)) {
        let all = rows(&v);
        assert!(all.len() >= 4);
        for r in all {
            let Row::Number(n) = r else { panic!("a number") };
            assert_eq!(key_of(n.target.as_ref().unwrap()), Some(n.field.as_str()));
        }
    }
    let other = Target::Field { feature: "ff1".into(), key: "length".into() };
    assert_eq!(key_of(&other), None);
    assert_eq!(super::picked(&seen(0, 0, 0)), i18n::t("freeform.picked.none"));
}
