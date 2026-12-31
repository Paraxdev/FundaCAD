use gpui::{point, px, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::super::test_app::{open, wait};
use crate::selection::Pick;
use crate::viewport::Viewport;

struct Rig<'a> {
    v: Entity<Viewport>,
    cx: &'a mut VisualTestContext,
}

fn features() -> Value {
    json!([
        {"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0},
        {"id": "f2", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0,
         "rx": 10.0, "ry": 20.0, "rz": 35.0},
        {"id": "f3", "type": "cylinder", "radius": 6.0, "height": 9.0},
        {"id": "f4", "type": "move", "bodies": ["body2"], "dx": -41.0, "dy": 22.0, "dz": 5.0,
         "rx": 15.0, "ry": -25.0, "rz": 0.0}
    ])
}

fn rig(app: &mut TestAppContext) -> Option<Rig<'_>> {
    let (_files, v, cx) = open(app, None)?;
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), features());
    doc.insert("bodyIds".into(), json!({"f1:0": "body1", "f3:0": "body2"}));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let mut r = Rig { v, cx };
    r.wait_bodies(2);
    Some(r)
}

impl Rig<'_> {
    fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    fn wait_bodies(&mut self, n: usize) {
        let v = self.v.clone();
        wait("the bodies", self.cx, |cx| {
            let v = v.read(cx);
            // An empty model is not "shown".
            (n == 0 || v.shows_model()) && v.bodies().len() == n
        });
        self.redraw();
    }
    fn press(&mut self, at: Point<Pixels>, button: MouseButton) {
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.cx.simulate_mouse_down(at, button, Modifiers::none());
        self.cx.simulate_mouse_up(at, button, Modifiers::none());
        self.redraw();
    }
    fn click(&mut self, selector: &'static str) {
        let at = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
        self.press(at, MouseButton::Left);
    }
    fn right_click(&mut self, selector: &'static str) {
        let at = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
        self.press(at, MouseButton::Right);
    }
    /// A spot on `body` clear of the panels.
    fn spot(&mut self, body: &str) -> Point<Pixels> {
        self.cx.update(|_, cx| {
            let v = self.v.read(cx);
            let on = |at: Point<Pixels>| v.surface_hit(at).map(|(_, _, body)| body);
            (40..190)
                .rev()
                .flat_map(|j| (90..230).map(move |i| point(px(i as f32 * 5.), px(j as f32 * 5.))))
                .find(|at| {
                    let around = [(-8., 0.), (8., 0.), (0., -8.), (0., 8.), (0., 0.)];
                    around.iter().all(|(x, y)| on(*at + point(px(*x), px(*y))).as_deref() == Some(body))
                })
                .expect("a spot")
        })
    }
    fn select(&mut self, picks: &[&str]) {
        let picks = picks.iter().map(|b| Pick::Body { body: b.to_string() }).collect();
        self.cx.update(|_, cx| self.v.update(cx, |v, cx| v.set_selection(picks, cx)));
        self.redraw();
    }
    fn picks(&mut self) -> Vec<Pick> {
        self.cx.update(|_, cx| self.v.read(cx).selection().picks.clone())
    }
    fn features(&mut self) -> Value {
        self.cx.update(|_, cx| self.v.read(cx).doc().unwrap()["features"].clone())
    }
    fn undo(&mut self) {
        self.cx.update(|_, cx| self.v.update(cx, |v, cx| v.undo(cx)));
        self.redraw();
    }
    /// The features are the four made plus one Remove Body of `bodies`, which one undo takes back.
    fn removed(&mut self, bodies: &[&str], what: &str) {
        let mut with = features();
        with.as_array_mut().unwrap().push(json!({"id": "f5", "type": "removeBody", "bodies": bodies}));
        assert_eq!(self.features(), with, "{what}");
        assert_eq!(self.picks(), [], "{what}");
        self.wait_bodies(2 - bodies.len());
        self.undo();
        assert_eq!(self.features(), features(), "one undo step, {what}");
        self.wait_bodies(2);
    }
}

#[gpui::test]
fn the_view_menu_deletes_the_body_right_clicked(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let at = r.spot("body1");
    r.press(at, MouseButton::Right);
    r.click("menu-Delete body");
    r.removed(&["body1"], "the body menu");
}

#[gpui::test]
fn the_menu_over_a_face_of_picked_bodies_deletes_them_all_at_once(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let at = r.spot("body1");
    r.select(&["body1", "body2"]);
    r.press(at, MouseButton::Right);
    assert!(r.cx.debug_bounds("menu-Delete face (heal)").is_some(), "a picked body gives the face's menu");
    r.click("menu-Delete 2 bodies");
    r.removed(&["body1", "body2"], "the face menu");
}

#[gpui::test]
fn select_other_in_the_menu_and_on_its_key_reaches_the_far_side(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let at = r.spot("body1");
    r.press(at, MouseButton::Right);
    r.click("menu-Select Other");
    let body = r.cx.debug_bounds("menu-Body · Box").expect("the list is open").center();
    let far = r.cx.debug_bounds("menu-card").unwrap();
    assert!(far.bottom() - body.y > px(20.), "a face behind the body's row");
    r.cx.simulate_keystrokes("up enter");
    r.redraw();
    let [Pick::Face { body, normal, .. }] = &r.picks()[..] else { panic!("{:?}", r.picks()) };
    let look = r.cx.update(|_, cx| r.v.read(cx).camera().target - r.v.read(cx).camera().eye());
    let away = look.dot(glam::Vec3::from_array(*normal));
    assert!(body == "body1" && away > 0.0, "the last row is a face turned away, {away}");

    r.cx.simulate_mouse_move(at, None, Modifiers::none());
    r.cx.simulate_keystrokes("g");
    r.redraw();
    r.cx.simulate_keystrokes("down down enter");
    r.redraw();
    assert_eq!(r.picks(), [Pick::Body { body: "body1".into() }], "the second row is the body");
}

#[gpui::test]
fn the_items_menu_names_the_bodies_it_deletes(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.right_click("row-b:body2");
    r.click("menu-Delete body");
    r.removed(&["body2"], "one row");

    r.select(&["body1", "body2"]);
    r.right_click("row-b:body1");
    r.click("menu-Delete 2 bodies");
    r.removed(&["body1", "body2"], "two rows");
}

#[gpui::test]
fn the_delete_key_on_a_picked_row_writes_what_the_menu_writes(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.click("row-b:body1");
    r.cx.simulate_keystrokes("delete");
    r.redraw();
    r.removed(&["body1"], "the key");
}

#[gpui::test]
fn the_items_menu_ends_an_open_fillet_or_sketch_before_it_removes_the_body(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let v = r.v.clone();
    let fillet = json!({"id": "f5", "type": "fillet", "radius": 1.5,
        "edges": [{"kind": "edge", "by": "nearest", "point": [15.0, 9.0, 0.0], "body": "body1"}]});
    let sketch = json!({"id": "f5", "type": "sketch", "plane": "XY",
        "entities": [{"type": "rectangle", "id": "r1", "x": 41.0, "y": -23.0, "width": 10.0, "height": 6.0}]});
    for step in [fillet, sketch] {
        let mut made = features();
        made.as_array_mut().unwrap().push(step.clone());
        let mut doc = crate::files::new_document();
        doc.insert("features".into(), made.clone());
        doc.insert("bodyIds".into(), json!({"f1:0": "body1", "f3:0": "body2"}));
        r.cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
        r.wait_bodies(2);
        r.cx.update(|window, cx| v.update(cx, |v, cx| assert!(v.open_step("f5", window, cx))));
        r.redraw();
        r.right_click("row-b:body2");
        r.click("menu-Delete body");
        assert_eq!(r.cx.update(|_, cx| v.read(cx).editing_step().map(str::to_owned)), None, "{}", step["type"]);
        made.as_array_mut().unwrap().push(json!({"id": "f6", "type": "removeBody", "bodies": ["body2"]}));
        assert_eq!(r.features(), made, "{}", step["type"]);
    }
}
