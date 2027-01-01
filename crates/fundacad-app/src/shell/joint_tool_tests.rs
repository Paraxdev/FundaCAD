use std::time::Duration;

use glam::Vec3;
use gpui::{
    point, px, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, TestAppContext,
    VisualTestContext,
};
use serde_json::{json, Value};

use super::super::test_app::{open_shell, wait};
use super::super::Shell;
use crate::i18n;
use crate::viewport::Viewport;

struct Rig<'a> {
    v: Entity<Viewport>,
    s: Entity<Shell>,
    cx: &'a mut VisualTestContext,
}

/// A spot on a face and that face's plane.
#[derive(Clone, Debug)]
struct Face {
    at: Point<Pixels>,
    point: Vec3,
    normal: Vec3,
}

fn features() -> Value {
    json!([
        {"id": "f1", "type": "box", "length": 30.0, "width": 22.0, "height": 12.0},
        {"id": "f2", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0,
         "rx": 10.0, "ry": 20.0, "rz": 35.0},
        {"id": "f3", "type": "box", "length": 16.0, "width": 14.0, "height": 9.0},
        {"id": "f4", "type": "move", "bodies": ["body2"], "dx": -34.0, "dy": 25.0, "dz": 5.0,
         "rx": 15.0, "ry": -25.0, "rz": 12.0}
    ])
}

/// The two boxes with `f5` joining body2 to a slanted face of body1.
fn joined(values: Value) -> Value {
    let mut f = features();
    let mut j = json!({"id": "f5", "type": "joint", "mode": "rigid", "moving": "body2",
        "mate": {"body": "body2", "face": {"kind": "face", "by": "nearest", "body": "body2", "point": [-34.0, 25.0, 10.0]}},
        "to": {"body": "body1", "face": {"kind": "face", "by": "nearest", "body": "body1", "point": [7.0, -4.0, 9.0]}}});
    j.as_object_mut().unwrap().extend(values.as_object().unwrap().clone());
    f.as_array_mut().unwrap().push(j);
    f
}

fn rig(app: &mut TestAppContext, features: Value, defs: Value) -> Option<Rig<'_>> {
    let (_files, v, s, cx) = open_shell(app, None)?;
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), features);
    doc.insert("bodyIds".into(), json!({"f1:0": "body1", "f3:0": "body2"}));
    doc.insert("paramDefs".into(), defs);
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let mut r = Rig { v, s, cx };
    r.built(|v| v.bodies().len() == 2);
    Some(r)
}

impl Rig<'_> {
    fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    fn built(&mut self, mut done: impl FnMut(&Viewport) -> bool) {
        let v = self.v.clone();
        wait("the build", self.cx, |cx| v.read(cx).shows_model() && done(v.read(cx)));
        self.redraw();
    }
    fn click(&mut self, at: Point<Pixels>, count: usize) {
        let (button, modifiers) = (MouseButton::Left, Modifiers::none());
        self.cx.simulate_mouse_move(at, None, modifiers);
        self.cx.simulate_event(MouseDownEvent {
            position: at,
            button,
            modifiers,
            click_count: count,
            first_mouse: false,
        });
        self.cx.simulate_event(MouseUpEvent { position: at, button, modifiers, click_count: count });
        self.redraw();
    }
    fn row(&mut self, selector: &'static str, count: usize) {
        let at = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
        self.click(at, count);
    }
    fn double(&mut self, selector: &'static str) {
        self.row(selector, 1);
        self.row(selector, 2);
    }
    fn drag(&mut self, from: Point<Pixels>, through: &[Point<Pixels>], held: Modifiers) {
        self.cx.simulate_mouse_move(from, None, held);
        self.cx.simulate_mouse_down(from, MouseButton::Left, held);
        for at in through {
            self.cx.simulate_mouse_move(*at, Some(MouseButton::Left), held);
        }
        self.redraw();
    }
    fn drop_at(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        self.redraw();
    }
    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.redraw();
    }
    fn tool(&mut self, id: &str) {
        let tool = crate::tools::tool(id).unwrap();
        let v = self.v.clone();
        self.cx.update(|_, cx| super::super::tool_card::start(&v, tool, cx));
        self.redraw();
    }
    fn undo(&mut self) {
        self.cx.update(|_, cx| self.v.update(cx, |v, cx| v.undo(cx)));
        self.redraw();
    }
    fn steps(&mut self) -> Value {
        self.cx.update(|_, cx| self.v.read(cx).doc().unwrap()["features"].clone())
    }
    fn joint(&mut self) -> Value {
        self.steps()[4].clone()
    }
    fn running(&mut self) -> Option<(String, bool)> {
        self.cx.update(|_, cx| self.v.read(cx).running().map(|r| (r.feature.clone(), r.arm.is_some())))
    }
    fn said(&mut self) -> Option<String> {
        self.cx.update(|_, cx| self.v.read(cx).joint_said())
    }
    fn rows(&mut self) -> Vec<String> {
        self.cx.update(|_, cx| self.s.read(cx).timeline.rows.keys.clone())
    }
    fn items(&mut self) -> Vec<String> {
        self.cx.update(|_, cx| self.s.read(cx).items.selection.keys.clone())
    }
    fn points(&mut self, body: &str) -> Vec<Vec3> {
        self.cx.update(|_, cx| {
            let v = self.v.read(cx);
            let b = v.bodies().iter().find(|b| b.id == body).unwrap();
            b.positions.chunks_exact(3).map(Vec3::from_slice).collect()
        })
    }
    /// A spot on `body`'s face least square to the view, clear of the panels, so its handles read well.
    fn face(&mut self, body: &str) -> Face {
        self.cx.update(|_, cx| {
            let v = self.v.read(cx);
            let hit = |at: Point<Pixels>| v.surface_hit(at).filter(|h| h.2 == body);
            (40..190)
                .flat_map(|j| (90..230).map(move |i| point(px(i as f32 * 5.), px(j as f32 * 5.))))
                .find_map(|at| {
                    let (p, normal, _) = hit(at)?;
                    let same = |x: f32, y: f32| hit(at + point(px(x), px(y))).is_some_and(|h| h.1.dot(normal) > 0.999);
                    let clear = [(-9., 0.), (9., 0.), (0., -9.), (0., 9.)].iter().all(|(x, y)| same(*x, *y));
                    clear.then_some(Face { at, point: p, normal })
                })
                .expect("a face")
        })
    }
    fn nowhere(&mut self) -> Point<Pixels> {
        self.cx.update(|_, cx| {
            let v = self.v.read(cx);
            (90..230)
                .map(|i| point(px(i as f32 * 5.), px(800.)))
                .find(|at| v.surface_hit(*at).is_none())
                .expect("an empty spot")
        })
    }
    fn placed(&mut self) -> (glam::DVec3, glam::DVec3) {
        self.built(|v| v.joint_shown().is_some());
        self.cx.update(|_, cx| self.v.read(cx).joint_shown().unwrap())
    }
    /// How far along the joint's axis body2 reaches, near and far.
    fn span(&mut self, (at, dir): (glam::DVec3, glam::DVec3)) -> (f64, f64) {
        let along = self.points("body2").into_iter().map(|p| (p.as_dvec3() - at).dot(dir)).collect::<Vec<_>>();
        (along.iter().copied().fold(f64::MAX, f64::min), along.iter().copied().fold(f64::MIN, f64::max))
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

#[gpui::test]
fn two_slanted_faces_make_one_joint_and_the_body_moves_on(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, features(), json!({})) else { return };
    let (a, b, empty) = (r.face("body2"), r.face("body1"), r.nowhere());
    r.tool("joint");
    assert_eq!(r.running(), Some(("f5".into(), true)));
    r.click(empty, 1);
    assert_eq!((r.said(), r.running()), (Some(i18n::t("tool.joint.noBody")), Some(("f5".into(), true))));
    r.click(a.at, 1);
    r.click(a.at, 1);
    assert_eq!((r.said(), r.running()), (Some(i18n::t("tool.joint.sameBody")), Some(("f5".into(), true))));
    assert_eq!(r.joint().get("to"), None);
    r.click(b.at, 1);

    let j = r.joint();
    assert_eq!(
        (&j["id"], &j["type"], &j["mode"], &j["moving"]),
        (&json!("f5"), &json!("joint"), &json!("rigid"), &json!("body2"))
    );
    assert_eq!((&j["mate"]["body"], &j["to"]["body"]), (&json!("body2"), &json!("body1")));
    assert_eq!((&j["mate"]["face"]["body"], &j["to"]["face"]["body"]), (&json!("body2"), &json!("body1")));
    assert_eq!((j.get("offset"), j.get("angle"), r.steps().as_array().unwrap().len()), (None, None, 5));
    assert_eq!(r.running(), Some(("f5".into(), false)), "placing it follows");
    let axis = r.placed();
    assert!(axis.1.as_vec3().dot(b.normal).abs() > 0.9999, "{axis:?}");
    let off: Vec<f32> = r.points("body2").iter().map(|p| (*p - b.point).dot(b.normal)).collect();
    let low = off.iter().copied().fold(f32::MAX, f32::min);
    assert!(low.abs() < 2e-3, "body2 rests on the face, {low}");
    assert!(a.normal.dot(b.normal).abs() < 0.9999, "the faces were not already square");

    r.keys("enter");
    assert_eq!(r.running(), None);
    r.undo();
    assert_eq!(r.steps(), features(), "one undo step");
}

#[gpui::test]
fn esc_in_either_pick_writes_nothing(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, features(), json!({})) else { return };
    let a = r.face("body2");
    r.tool("joint");
    r.keys("escape");
    assert_eq!((r.running(), r.steps()), (None, features()));
    r.tool("joint");
    r.click(a.at, 1);
    r.keys("escape");
    assert_eq!((r.running(), r.steps()), (None, features()));
}

#[gpui::test]
fn the_arrow_and_the_dial_place_the_body_live_as_one_step(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, joined(json!({})), json!({})) else { return };
    r.double("step-f5");
    assert_eq!((r.running(), r.rows()), (Some(("f5".into(), false)), vec!["f5".to_string()]));
    let axis = r.placed();
    let flush = r.span(axis);
    let (from, to) = r.cx.update(|_, cx| r.v.read(cx).joint_slide(11.0));
    r.drag(from, &[to], Modifiers::none());
    let offset = r.joint()["offset"].as_f64().expect("live before the release");
    assert!((offset - 11.0).abs() <= 2.5 && offset > 0.0, "{offset}");
    let v = r.v.clone();
    r.built(|v| v.joint_shown().is_some());
    wait("the body to follow", r.cx, |cx| {
        let b = v.read(cx).bodies().iter().find(|b| b.id == "body2").unwrap();
        let low = b.positions.chunks_exact(3).map(|p| (Vec3::from_slice(p).as_dvec3() - axis.0).dot(axis.1));
        near(low.fold(f64::MAX, f64::min), flush.0 + offset)
    });
    r.drop_at(to);
    assert_eq!(r.joint()["offset"], json!(offset), "letting go keeps it");
    let (at, _) = r.placed();
    assert!((at - (axis.0 + axis.1 * offset)).length() < 1e-6, "the handles ride along");

    let was = r.points("body2");
    let (from, stops) = r.cx.update(|_, cx| r.v.read(cx).joint_turn(&[80.0, 160.0, 240.0, 320.0, 403.0]));
    r.drag(from, &stops, Modifiers::none());
    assert_eq!(r.joint()["angle"], json!(405.0), "whole turns count");
    r.drop_at(stops[4]);
    let turned = glam::DQuat::from_axis_angle(axis.1, 45f64.to_radians());
    let want: Vec<Vec3> = was.iter().map(|p| (at + turned * (p.as_dvec3() - at)).as_vec3()).collect();
    wait("the body to turn", r.cx, |cx| {
        let b = v.read(cx).bodies().iter().find(|b| b.id == "body2").unwrap();
        let got: Vec<Vec3> = b.positions.chunks_exact(3).map(Vec3::from_slice).collect();
        want.iter().all(|w| got.iter().any(|g| g.distance(*w) < 2e-3))
    });
    r.redraw();

    let (from, stops) = r.cx.update(|_, cx| r.v.read(cx).joint_turn(&[-7.3]));
    r.drag(from, &stops, Modifiers::shift());
    r.drop_at(stops[0]);
    let free = r.joint()["angle"].as_f64().unwrap();
    assert!((free - 397.7).abs() < 0.05, "{free}");

    r.keys("enter");
    assert_eq!((r.running(), r.joint()), (None, joined(json!({"offset": offset, "angle": free}))[4].clone()));
    r.undo();
    assert_eq!(r.steps(), joined(json!({})), "one step for both");
}

#[gpui::test]
fn an_edge_on_dial_leaves_the_press_to_the_orbit(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, joined(json!({})), json!({})) else { return };
    r.double("step-f5");
    r.placed();
    let (from, stops) = r.cx.update(|_, cx| r.v.read(cx).joint_turn(&[40.0]));
    r.drag(from, &[], Modifiers::none());
    assert!(r.cx.update(|_, cx| r.v.read(cx).joint_grabbed()), "a dial seen open is grabbed");
    r.drop_at(stops[0]);
    let before = r.steps();
    let at = r.cx.update(|_, cx| r.v.update(cx, |v, _| v.joint_edge_on()));
    r.redraw();
    r.drag(at, &[at + point(px(30.), px(12.))], Modifiers::none());
    assert!(!r.cx.update(|_, cx| r.v.read(cx).joint_grabbed()));
    r.drop_at(at + point(px(30.), px(12.)));
    assert_eq!(r.steps(), before);
}

#[gpui::test]
fn typed_values_place_it_and_esc_puts_them_back(app: &mut TestAppContext) {
    let start = joined(json!({"offset": 4.0, "angle": 30.0}));
    let Some(mut r) = rig(app, start.clone(), json!({})) else { return };
    r.double("step-f5");
    r.placed();
    r.keys("ctrl-a 7 tab");
    assert_eq!(r.joint()["offset"], json!(7));
    r.keys("ctrl-a 9 0 tab");
    assert_eq!(r.joint()["angle"], json!(90));
    r.keys("escape");
    assert_eq!((r.running(), r.steps()), (None, start.clone()));

    r.double("step-f5");
    r.placed();
    r.keys("ctrl-a 0 enter");
    assert_eq!((r.running(), r.steps()), (None, joined(json!({"angle": 30.0}))), "0 takes the field out");
    r.undo();
    assert_eq!(r.steps(), start);

    // A click off the handles enters what the box holds.
    r.double("step-f5");
    r.placed();
    let empty = r.nowhere();
    r.keys("ctrl-a 9");
    r.click(empty, 1);
    assert_eq!((r.running(), r.steps()), (None, joined(json!({"offset": 9, "angle": 30.0}))));
}

/// Double clicks in History and in Items both end on the value rows, with nothing running or renamed.
fn opens_its_values(app: &mut TestAppContext, features: Value, defs: Value) {
    let Some(mut r) = rig(app, features.clone(), defs) else { return };
    for row in ["step-f5", "row-j:f5"] {
        r.cx.update(|_, cx| r.s.update(cx, |s, _| s.timeline.rows.keys.clear()));
        r.redraw();
        r.double(row);
        assert_eq!((r.running(), r.rows()), (None, vec!["f5".to_string()]), "{row}");
        assert_eq!(r.said(), Some(i18n::t("edit.valuesInHistory")), "{row}");
        assert!(r.cx.update(|_, cx| r.s.read(cx).items.renaming.is_none()), "{row}");
    }
    assert_eq!(r.steps(), features);
}

#[gpui::test]
fn a_bound_offset_opens_the_value_rows(app: &mut TestAppContext) {
    let defs = json!({"gap": {"expr": "4", "value": 4.0, "unit": "mm",
        "target": {"kind": "feature", "feature": "f5", "field": "offset"}}});
    opens_its_values(app, joined(json!({"offset": 4.0})), defs);
}

#[gpui::test]
fn a_joint_the_build_gave_no_axis_opens_the_value_rows(app: &mut TestAppContext) {
    let mut lost = joined(json!({}));
    lost[4]["to"]["body"] = json!("body9");
    lost[4]["to"]["face"]["body"] = json!("body9");
    opens_its_values(app, lost, json!({}));
}

#[gpui::test]
fn its_items_row_opens_it_by_a_click_or_a_double_click(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, joined(json!({"offset": 4.0})), json!({})) else { return };
    r.row("row-j:f5", 1);
    assert_eq!((r.running(), r.items()), (Some(("f5".into(), false)), vec!["j:f5".to_string()]));
    r.row("row-j:f5", 1);
    assert_eq!(r.running(), Some(("f5".into(), false)), "a second click leaves it open");
    r.cx.executor().advance_clock(Duration::from_secs(6));
    r.keys("escape");
    assert_eq!(r.running(), None);
    r.double("row-j:f5");
    assert_eq!((r.running(), r.items()), (Some(("f5".into(), false)), vec!["j:f5".to_string()]));
    r.placed();
    r.row("row-b:body1", 1);
    assert_eq!((r.running(), r.items()), (None, vec!["b:body1".to_string()]), "another row ends it");
    assert_eq!(r.steps(), joined(json!({"offset": 4.0})));
}

#[gpui::test]
fn another_tool_undo_or_a_delete_ends_the_placing_cleanly(app: &mut TestAppContext) {
    let start = joined(json!({}));
    let Some(mut r) = rig(app, start.clone(), json!({})) else { return };
    let slide = |r: &mut Rig| {
        r.double("step-f5");
        r.placed();
        let (from, to) = r.cx.update(|_, cx| r.v.read(cx).joint_slide(8.0));
        r.drag(from, &[to], Modifiers::none());
        r.drop_at(to);
        let moved = joined(json!({"offset": r.joint()["offset"].clone()}));
        assert_ne!(r.joint().get("offset"), None);
        moved
    };
    slide(&mut r);
    r.undo();
    assert_eq!((r.running(), r.steps()), (None, start.clone()), "undo cancels it");

    let moved = slide(&mut r);
    r.tool("fillet");
    assert_eq!(r.running().map(|(id, _)| id), Some("f6".into()));
    r.keys("escape");
    assert_eq!((r.running(), r.steps()), (None, moved.clone()), "another tool keeps it");
    r.undo();
    assert_eq!(r.steps(), start);

    let moved = slide(&mut r);
    r.cx.update(|_, cx| r.s.update(cx, |s, cx| s.delete_rows(vec!["f5".into()], cx)));
    r.redraw();
    assert_eq!((r.running(), r.steps()), (None, features()));
    r.undo();
    assert_eq!(r.steps(), moved);
}

#[gpui::test]
fn a_slide_into_the_other_part_stops_at_its_face(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, joined(json!({"offset": 6.0})), json!({})) else { return };
    r.double("step-f5");
    r.placed();
    r.built(|v| v.stop_ends("offset").is_some());
    let (from, to) = r.cx.update(|_, cx| r.v.read(cx).joint_slide(-14.0));
    r.drag(from, &[to], Modifiers::none());
    assert_eq!(r.joint()["offset"].as_f64().unwrap_or(0.0), 0.0, "{:?}", r.said());
    assert!(r.said().is_some());
    r.drop_at(to);
}
