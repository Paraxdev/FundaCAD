use gpui::{point, px, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::super::test_app::{open_shell, wait};
use super::super::Shell;
use crate::selection::Pick;
use crate::viewport::Viewport;

struct Rig<'a> {
    v: Entity<Viewport>,
    s: Entity<Shell>,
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

fn rig<'a>(app: &'a mut TestAppContext, features: Value) -> Option<Rig<'a>> {
    let (_files, v, s, cx) = open_shell(app, None)?;
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut r = Rig { v, s, cx };
    r.open(features);
    Some(r)
}

/// With the bodies in, as their rows push the Items rows below them down.
fn built(app: &mut TestAppContext) -> Option<Rig<'_>> {
    let mut r = rig(app, features())?;
    r.wait_built();
    Some(r)
}

impl Rig<'_> {
    fn open(&mut self, features: Value) {
        let mut doc = crate::files::new_document();
        doc.insert("features".into(), features);
        doc.insert(
            crate::viewport::lights::LIGHTS_KEY.into(),
            json!([{"id": "l1", "name": "Key", "kind": "point", "position": [40.0, -35.0, 60.0], "power": 12.0},
                {"id": "l2", "name": "Rim", "kind": "point", "position": [-45.0, 30.0, 50.0], "power": 7.0}]),
        );
        doc.insert("bodyIds".into(), json!({"f1:0": "body1", "f3:0": "body2"}));
        doc.insert(
            "paramDefs".into(),
            json!({"wall": {"expr": "2.5", "value": 2.5, "unit": "mm"}, "gap": {"expr": "4", "value": 4.0, "unit": "mm"}}),
        );
        let v = self.v.clone();
        self.cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
        self.redraw();
    }
    /// Until the last edit is built: an undo leaves both bodies on screen while the build without one is still due, and
    /// that build moves the rows under the next click.
    fn wait_built(&mut self) {
        let v = self.v.clone();
        wait("the bodies", self.cx, |cx| {
            let v = v.read(cx);
            !v.building() && v.shows_model() && v.bodies().len() == 2 && v.resting()
        });
        self.redraw();
    }
    fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    fn press(&mut self, at: Point<Pixels>, button: MouseButton, held: Modifiers) {
        self.cx.simulate_mouse_move(at, None, held);
        self.cx.simulate_mouse_down(at, button, held);
        self.cx.simulate_mouse_up(at, button, held);
        self.redraw();
    }
    /// The engine's answers land between two clicks and move the rows, so it may take a frame more.
    fn at(&mut self, selector: &'static str) -> Point<Pixels> {
        for _ in 0..200 {
            if let Some(bounds) = self.cx.debug_bounds(selector) {
                return bounds.center();
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
            self.redraw();
        }
        panic!("{selector} drawn")
    }
    fn click(&mut self, selector: &'static str) {
        let at = self.at(selector);
        self.press(at, MouseButton::Left, Modifiers::none());
    }
    fn ctrl_click(&mut self, selector: &'static str) {
        let at = self.at(selector);
        self.press(at, MouseButton::Left, Modifiers::control());
    }
    fn right_click(&mut self, selector: &'static str) {
        let at = self.at(selector);
        self.press(at, MouseButton::Right, Modifiers::none());
    }
    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.redraw();
    }
    fn doc(&mut self) -> Value {
        self.cx.update(|_, cx| Value::Object(self.v.read(cx).doc().unwrap().clone()))
    }
    fn steps(&mut self) -> Vec<String> {
        let doc = self.doc();
        doc["features"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap().to_owned()).collect()
    }
    fn lights(&mut self) -> Vec<String> {
        self.doc()["renderLights"].as_array().unwrap().iter().map(|l| l["id"].as_str().unwrap().to_owned()).collect()
    }
    fn undo(&mut self) {
        self.cx.update(|_, cx| self.v.update(cx, |v, cx| v.undo(cx)));
        self.redraw();
    }
    fn rows(&mut self) -> Vec<String> {
        self.cx.update(|_, cx| self.s.read(cx).timeline.rows.keys.clone())
    }
    fn items(&mut self) -> Vec<String> {
        self.cx.update(|_, cx| self.s.read(cx).items.selection.keys.clone())
    }
    fn picks(&mut self) -> Vec<Pick> {
        self.cx.update(|_, cx| self.v.read(cx).selection().picks.clone())
    }
    /// A spot on `body`, or off every body, clear of the panels.
    fn spot(&mut self, body: Option<&str>) -> Point<Pixels> {
        self.cx.update(|_, cx| {
            let v = self.v.read(cx);
            let on = |at: Point<Pixels>| v.surface_hit(at).map(|(_, _, body)| body);
            // From the bottom, clear of the move arrows a picked body stands under.
            (40..190)
                .rev()
                .flat_map(|j| (90..230).map(move |i| point(px(i as f32 * 5.), px(j as f32 * 5.))))
                .find(|at| {
                    let around = [(-8., 0.), (8., 0.), (0., -8.), (0., 8.), (0., 0.)];
                    around.iter().all(|(x, y)| on(*at + point(px(*x), px(*y))).as_deref() == body)
                })
                .expect("a spot")
        })
    }
    /// Puts the caret in the field `key` with its text marked, as a click and Ctrl A do.
    fn enter(&mut self, key: &str) {
        self.cx.update(|window, cx| {
            let input = self.s.read(cx).fields.get(key).unwrap_or_else(|| panic!("{key} is a field")).input.clone();
            input.update(cx, |i, cx| {
                i.focus(window, cx);
                i.select_all(window, cx);
            });
        });
        self.redraw();
    }
    fn text(&mut self, key: &str) -> String {
        self.cx.update(|_, cx| self.s.read(cx).fields[key].input.read(cx).value().to_string())
    }
    fn typing(&mut self, key: &str) -> bool {
        use gpui::Focusable as _;
        self.cx.update(|window, cx| self.s.read(cx).fields[key].input.focus_handle(cx).is_focused(window))
    }
}

#[gpui::test]
fn delete_takes_the_picked_history_steps(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, features()) else { return };
    for key in ["delete", "backspace"] {
        r.click("step-f2");
        r.ctrl_click("step-f4");
        assert_eq!(r.rows(), ["f2", "f4"]);
        r.keys(key);
        assert_eq!(r.steps(), ["f1", "f3"], "{key}");
        r.undo();
        assert_eq!(r.steps(), ["f1", "f2", "f3", "f4"], "one undo step for {key}");
        r.keys("escape");
        assert_eq!(r.rows(), Vec::<String>::new());
    }
    r.keys("delete");
    assert_eq!(r.steps(), ["f1", "f2", "f3", "f4"], "nothing picked, nothing deleted");
}

#[gpui::test]
fn the_edit_menus_delete_takes_the_picked_history_step(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, features()) else { return };
    r.click("step-f4");
    r.cx.update(|window, cx| crate::commands::run("delete", window, cx));
    assert_eq!(r.steps(), ["f1", "f2", "f3"]);
}

#[gpui::test]
fn delete_in_a_field_leaves_the_picked_step(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, features()) else { return };
    r.click("step-f1");
    r.click("inspector-field:length");
    r.keys("backspace delete");
    assert_eq!(r.steps(), ["f1", "f2", "f3", "f4"]);
}

#[gpui::test]
fn delete_takes_the_face_picked_in_the_view_before_an_older_history_step(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("step-f4");
    let at = r.spot(Some("body1"));
    r.press(at, MouseButton::Left, Modifiers::none());
    r.cx.executor().advance_clock(std::time::Duration::from_secs(2));
    r.press(at, MouseButton::Left, Modifiers::none());
    let picks = r.picks();
    let [face @ Pick::Face { body, .. }] = &picks[..] else { panic!("a face is picked: {picks:?}") };
    assert_eq!((body.as_str(), r.rows()), ("body1", vec!["f4".to_string()]));
    r.keys("delete");
    let mut want = features();
    let made = json!({"id": "f5", "type": "deleteFace", "face": face.selector(), "body": "body1"});
    want.as_array_mut().unwrap().push(made);
    assert_eq!(r.doc()["features"], want);
    assert_eq!((r.picks(), r.rows()), (vec![], vec![]));
    r.keys("delete");
    assert_eq!(r.doc()["features"], want, "a second press finds nothing picked");
    r.undo();
    assert_eq!(r.doc()["features"], features(), "one undo step");
}

#[gpui::test]
fn delete_leaves_a_picked_step_while_history_is_hidden(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, features()) else { return };
    r.click("step-f4");
    r.keys("ctrl-shift-2");
    assert!(r.cx.debug_bounds("step-f4").is_none());
    r.keys("delete");
    assert_eq!(r.steps(), ["f1", "f2", "f3", "f4"]);
    r.keys("ctrl-shift-2 delete");
    assert_eq!(r.steps(), ["f1", "f2", "f3"], "shown again, it goes");
}

#[gpui::test]
fn delete_takes_lights_and_bodies_as_one_undo_step(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    let before = r.doc();
    r.click("row-l:l1");
    r.ctrl_click("row-b:body2");
    assert_eq!(r.items(), ["l:l1", "b:body2"]);
    r.keys("delete");
    assert_eq!(r.lights(), ["l2"]);
    assert_ne!(r.doc()["features"], before["features"], "the body went too");
    assert_eq!(r.items(), Vec::<String>::new());
    r.undo();
    assert_eq!(r.doc(), before);

    r.wait_built();
    r.click("row-o:XZ");
    r.keys("delete");
    assert_eq!((r.doc(), r.items()), (before.clone(), vec!["o:XZ".to_string()]), "an origin plane stays");

    r.click("row-l:l1");
    r.ctrl_click("row-l:l2");
    r.keys("delete");
    assert_eq!(r.doc().get("renderLights"), None);
    r.undo();
    assert_eq!(r.doc(), before);
}

#[gpui::test]
fn delete_waits_while_a_tool_runs(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("step-f4");
    let v = r.v.clone();
    r.cx.update(|_, cx| crate::shell::start_tool(&v, crate::tools::tool("fillet").unwrap(), cx));
    r.redraw();
    let before = r.steps();
    r.keys("delete");
    assert_eq!(r.steps(), before);
}

#[gpui::test]
fn delete_takes_the_items_rows_that_have_the_keys(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("step-f2");
    r.click("row-b:body2");
    assert_eq!((r.rows(), r.items()), (vec!["f2".to_string()], vec!["b:body2".to_string()]));
    r.keys("delete");
    let doc = r.doc();
    let now = r.steps();
    assert!(now.contains(&"f2".to_string()), "the step picked before stays: {now:?}");
    assert_ne!(doc["features"], features(), "the body went");
    r.undo();
    assert_eq!(r.doc()["features"], features());
}

#[gpui::test]
fn a_delete_agreed_to_leaves_no_older_step_to_the_next_press(app: &mut TestAppContext) {
    let mut all = features();
    let plane = json!({"id": "p1", "type": "datumPlane", "plane": "XY", "offset": 17.0});
    let on = json!({"id": "s1", "type": "sketch", "plane": "XY", "planeId": "p1", "entities": []});
    all.as_array_mut().unwrap().extend([plane, on]);
    let Some(mut r) = rig(app, all) else { return };
    r.wait_built();
    r.click("step-f2");
    r.click("row-p:p1");
    assert_eq!((r.rows(), r.items()), (vec!["f2".to_string()], vec!["p:p1".to_string()]));
    r.keys("delete");
    r.click("confirm-choice-0");
    assert_eq!(r.steps(), ["f1", "f2", "f3", "f4", "s1"]);
    r.keys("delete");
    assert_eq!(r.steps(), ["f1", "f2", "f3", "f4", "s1"], "the step picked before stays");
}

#[gpui::test]
fn delete_takes_the_light_picked_last_then_the_step(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("step-f4");
    r.click("row-l:l2");
    r.keys("backspace");
    assert_eq!((r.lights(), r.steps().len()), (vec!["l1".to_string()], 4));
    r.undo();
    assert_eq!(r.lights(), ["l1", "l2"]);
    r.click("row-l:l1");
    r.click("step-f2");
    r.keys("delete");
    assert_eq!((r.lights().len(), r.steps()), (2, vec!["f1".to_string(), "f3".into(), "f4".into()]));
}

#[gpui::test]
fn escape_in_a_number_puts_the_stored_value_back(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, features()) else { return };
    r.click("step-f1");
    let before = r.doc();
    r.click("inspector-field:length");
    let key = r.cx.update(|window, cx| {
        use gpui::Focusable as _;
        let s = r.s.read(cx);
        s.fields.iter().find(|(_, f)| f.input.focus_handle(cx).is_focused(window)).map(|(k, _)| k.clone())
    });
    let key = key.expect("the click entered the field");
    r.enter(&key);
    r.keys("7 7");
    assert_eq!(r.text(&key), "77");
    r.keys("escape");
    assert_eq!((r.text(&key).as_str(), r.typing(&key)), ("30", false));
    assert_eq!(r.doc(), before);
    assert_eq!(r.rows(), ["f1"], "the first Escape only leaves the field");

    r.enter(&key);
    r.keys("4 2 enter");
    assert_eq!(r.doc()["features"][0]["length"], json!(42), "Enter still writes");
    r.undo();
    assert_eq!(r.doc(), before);
    r.keys("escape escape");
    assert_eq!(r.rows(), Vec::<String>::new());
}

#[gpui::test]
fn escape_puts_back_text_rows_parameters_and_lights(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("row-l:l1");
    r.redraw();
    let light = r.cx.update(|_, cx| {
        let s = r.s.read(cx);
        s.fields.keys().find(|k| k.starts_with("li:l1:") && k.ends_with("power")).cloned()
    });
    let light = light.expect("the light's power is a field");
    escapes(&mut r, &light);
    escapes(&mut r, "param:wall");
    r.open(json!([{"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0},
        {"id": "f2", "type": "textOnFace", "text": "Hi", "height": 8.0}]));
    r.click("step-f2");
    escapes(&mut r, "text:f2:text");
}

#[gpui::test]
fn the_lights_card_takes_it_out_of_reflections_as_one_step(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("row-l:l1");
    let before = r.doc();
    r.click("light-reflections");
    let shown = |r: &mut Rig| r.doc()["renderLights"][0]["reflections"].clone();
    assert_eq!(shown(&mut r), json!(false));
    r.undo();
    assert_eq!(r.doc(), before);
}

fn escapes(r: &mut Rig, key: &str) {
    let (before, shown) = (r.doc(), r.text(key));
    r.enter(key);
    r.keys("9 1");
    assert_eq!(r.text(key), "91", "{key} takes the typing");
    r.keys("escape");
    assert_eq!((r.text(key), r.typing(key)), (shown, false), "{key}");
    assert_eq!(r.doc(), before, "{key}");
    r.enter(key);
    r.keys("9 1 enter");
    assert_ne!(r.doc(), before, "Enter still writes {key}");
    r.undo();
    assert_eq!(r.doc(), before, "{key}");
}

#[gpui::test]
fn items_rows_light_for_what_the_view_has_picked(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    let (box_, cylinder, off) = (r.spot(Some("body1")), r.spot(Some("body2")), r.spot(None));
    r.press(box_, MouseButton::Left, Modifiers::none());
    assert_eq!((r.picks(), r.items()), (vec![Pick::Body { body: "body1".into() }], vec!["b:body1".to_string()]));
    let filter = r.cx.update(|_, cx| r.s.read(cx).selection_seeds(cx).all());
    assert_eq!(filter, ["f1"], "History follows the body");
    r.press(cylinder, MouseButton::Left, Modifiers::control());
    assert_eq!(r.items(), ["b:body1", "b:body2"]);
    r.press(off, MouseButton::Left, Modifiers::none());
    assert_eq!((r.picks(), r.items()), (vec![], vec![]));

    r.click("row-b:body2");
    r.press(box_, MouseButton::Left, Modifiers::none());
    assert_eq!(r.items(), ["b:body1"], "the row picked before goes out");
    r.keys("escape");
    assert_eq!((r.picks(), r.items()), (vec![], vec![]));

    r.click("row-o:XZ");
    assert_eq!(r.items(), ["o:XZ"], "a row picked here stands");
    r.press(off, MouseButton::Left, Modifiers::none());
    assert_eq!(r.items(), Vec::<String>::new());
}

#[gpui::test]
fn a_hidden_body_keeps_its_items_row_lit_and_a_removed_one_does_not(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    let off = r.spot(None);
    r.click("row-b:body2");
    r.keys("h");
    assert_eq!((r.picks(), r.items()), (vec![], vec!["b:body2".to_string()]));
    r.press(off, MouseButton::Left, Modifiers::none());
    assert_eq!(r.items(), Vec::<String>::new(), "a click on nothing still clears it");

    r.click("row-b:body1");
    let v = r.v.clone();
    let cut = |d: &mut fundacad_client::Doc| {
        d["features"].as_array_mut().unwrap().push(json!({"id": "f5", "type": "removeBody", "bodies": ["body1"]}));
        Ok(())
    };
    r.cx.update(|_, cx| v.update(cx, |v, cx| v.edit(cut, cx)).unwrap());
    wait("the body to go", r.cx, |cx| v.read(cx).bodies().len() == 1);
    r.redraw();
    assert_eq!((r.picks(), r.items()), (vec![], vec![]));
}

#[gpui::test]
fn a_selected_light_lights_its_row_alone(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("row-b:body1");
    let v = r.v.clone();
    r.cx.update(|_, cx| v.update(cx, |v, cx| v.select_light(Some("l2".into()), cx)));
    r.redraw();
    assert_eq!(r.items(), ["l:l2"]);
    r.cx.update(|_, cx| v.update(cx, |v, cx| v.select_light(None, cx)));
    r.redraw();
    assert_eq!(r.items(), Vec::<String>::new());
    r.click("row-l:l1");
    r.ctrl_click("row-l:l2");
    assert_eq!(r.items(), ["l:l1", "l:l2"], "several lights picked here stand");
}

#[gpui::test]
fn another_document_starts_with_nothing_picked(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("step-f2");
    r.click("row-b:body1");
    assert_eq!((r.rows().len(), r.items().len()), (1, 1));
    r.right_click("step-f2");
    r.open(features());
    assert_eq!((r.rows(), r.items()), (vec![], vec![]));
    assert!(r.cx.update(|_, cx| r.s.read(cx).timeline.menu.is_none()));
    r.wait_built();
    r.keys("delete");
    assert_eq!(r.steps(), ["f1", "f2", "f3", "f4"]);
    r.click("row-b:body2");
    assert_eq!(r.items(), ["b:body2"]);
}

fn panels(r: &mut Rig) -> (bool, bool) {
    r.cx.update(|_, cx| {
        let stress = crate::shell::stress::view(cx).unwrap().downcast::<crate::shell::stress::StressPanel>().unwrap();
        (r.s.read(cx).params.read(cx).open, stress.read(cx).open)
    })
}

#[gpui::test]
fn escape_closes_the_history_menu_and_nothing_else(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.cx.dispatch_action(crate::shell::OpenParameters);
    r.cx.update(|window, cx| crate::commands::run("stress", window, cx));
    r.redraw();
    assert_eq!(panels(&mut r), (true, true));
    r.click("row-b:body1");
    r.click("step-f2");
    r.right_click("step-f2");
    let menu = |r: &mut Rig| r.cx.update(|_, cx| r.s.read(cx).timeline.menu.is_some());
    assert!(menu(&mut r));
    r.keys("escape");
    assert!(!menu(&mut r));
    assert_eq!(panels(&mut r), (true, true));
    assert_eq!((r.rows(), r.items()), (vec!["f2".to_string()], vec!["b:body1".to_string()]));
    r.keys("escape");
    assert_eq!(panels(&mut r), (false, false), "the next press reaches the panels");
}

#[gpui::test]
fn escape_closes_the_items_and_geometry_lists_first(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("row-b:body2");
    r.click("items-filter");
    r.keys("escape");
    assert_eq!(r.items(), ["b:body2"], "that press went to the list");
    r.keys("escape");
    assert_eq!((r.picks(), r.items()), (vec![], vec![]));

    r.click("row-b:body2");
    r.cx.update(|_, cx| {
        r.s.update(cx, |s, cx| {
            s.items_tab = 1;
            s.items.geo.menu = Some((crate::shell::geometry::GeoMenu::Type, point(px(200.), px(240.))));
            cx.notify();
        })
    });
    r.redraw();
    r.keys("escape");
    assert!(r.cx.update(|_, cx| r.s.read(cx).items.geo.menu.is_none()));
    assert_eq!(r.items(), ["b:body2"]);
}

#[gpui::test]
fn escape_closes_a_choice_list_first(app: &mut TestAppContext) {
    let steps = json!([{"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0},
        {"id": "f2", "type": "textOnFace", "text": "Hi", "height": 8.0}]);
    let Some(mut r) = rig(app, steps) else { return };
    let listed = |r: &mut Rig| r.cx.update(|_, cx| r.s.read(cx).inspector.open_choice.is_some());
    r.click("step-f2");
    r.click("choice:f2:operation");
    assert!(listed(&mut r));
    let before = r.doc();
    r.keys("escape");
    assert!(!listed(&mut r));
    assert_eq!((r.rows(), r.doc()), (vec!["f2".to_string()], before));
    r.keys("escape");
    assert_eq!(r.rows(), Vec::<String>::new());
}

#[gpui::test]
fn an_option_explains_itself_on_hover_and_in_the_list_for_a_finger(app: &mut TestAppContext) {
    let steps = json!([{"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0},
        {"id": "f2", "type": "textOnFace", "text": "Hi", "height": 8.0}]);
    let Some(mut r) = rig(app, steps) else { return };
    r.click("step-f2");
    r.click("choice:f2:operation");
    assert!(r.cx.debug_bounds("option-hint:f2:operation:1").is_none());
    let at = r.at("option:f2:operation:1");
    r.cx.simulate_mouse_move(at, None, Modifiers::none());
    r.cx.executor().advance_clock(std::time::Duration::from_secs(2));
    r.redraw();
    assert!(r.cx.debug_bounds("tooltip-box").is_some(), "a mouse reads it in a tooltip");

    gpui::note_pointer(gpui::PointerKind::Touch);
    r.redraw();
    let (row, words) = (r.cx.debug_bounds("option:f2:operation:1"), r.cx.debug_bounds("option-hint:f2:operation:1"));
    gpui::note_pointer(gpui::PointerKind::Mouse);
    let (row, words) = (row.expect("listed"), words.expect("spelled out"));
    assert!(row.contains(&words.origin) && words.right() <= row.right() && words.bottom() <= row.bottom());
    r.redraw();
    r.click("option:f2:operation:1");
    assert_eq!(r.doc()["features"][1]["operation"], "cut");
}

#[gpui::test]
fn keys_with_the_history_menu_open_act_on_its_step(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    let menu = |r: &mut Rig| r.cx.update(|_, cx| r.s.read(cx).timeline.menu.is_some());
    for key in ["delete", "backspace"] {
        r.click("step-f4");
        r.right_click("step-f2");
        r.keys(key);
        assert_eq!((r.steps(), menu(&mut r)), (vec!["f1".into(), "f3".into(), "f4".into()], false), "{key}");
        assert_eq!(r.rows(), ["f4"], "the picked step stays picked");
        r.undo();
        r.keys("escape");
    }
    r.click("row-b:body1");
    r.right_click("step-f2");
    r.keys("delete");
    assert_eq!(r.steps(), ["f1", "f3", "f4"], "the Items row picked before stays");
    r.undo();
    r.keys("escape");
    r.click("step-f2");
    r.ctrl_click("step-f4");
    r.right_click("step-f4");
    r.keys("delete");
    assert_eq!(r.steps(), ["f1", "f3"], "a menu on several takes them all");
    r.undo();

    r.click("step-f4");
    r.right_click("step-f2");
    r.keys("f2");
    let field = r.cx.update(|_, cx| r.s.read(cx).timeline.field.as_ref().map(|f| f.id.clone()));
    assert_eq!((field.as_deref(), menu(&mut r)), (Some("f2"), false));
    r.keys("escape");
    assert_eq!(r.doc()["features"], features());
}

#[gpui::test]
fn the_items_menu_takes_the_keys_while_it_is_open(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    let before = r.doc();
    let open = |r: &mut Rig| r.cx.read(crate::overlay::menu_open);
    r.click("row-b:body2");
    r.right_click("row-b:body1");
    r.keys("delete");
    assert_eq!((r.doc(), open(&mut r)), (before, true), "the menu names no key for Delete");
    r.keys("escape");
    assert_eq!((open(&mut r), r.items()), (false, vec!["b:body1".to_string()]), "Escape closes it alone");
    r.keys("delete");
    assert_eq!(r.doc()["features"].as_array().unwrap().len(), 5, "the tree has the keys again");
}

#[gpui::test]
fn steps_the_related_filter_hides_are_left_alone(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    let body1 = r.spot(Some("body1"));
    r.click("step-f4");
    r.press(body1, MouseButton::Left, Modifiers::none());
    assert!(r.cx.debug_bounds("step-f2").is_some() && r.cx.debug_bounds("step-f4").is_none());
    assert_eq!(r.rows(), ["f4"]);
    let before = r.doc();
    r.keys("delete f2");
    r.cx.update(|window, cx| crate::commands::run("suppress", window, cx));
    r.redraw();
    assert_eq!(r.doc(), before);
    assert!(r.cx.update(|_, cx| r.s.read(cx).timeline.field.is_none()));

    r.cx.update(|_, cx| r.s.update(cx, |s, _| s.timeline.rows.keys = vec!["f2".into(), "f4".into()]));
    r.redraw();
    r.right_click("step-f2");
    assert_eq!(r.cx.update(|_, cx| r.s.read(cx).timeline.menu.as_ref().unwrap().targets.clone()), ["f2"]);
    r.keys("escape");
    r.keys("delete");
    assert_eq!(r.steps(), ["f1", "f3", "f4"], "only the drawn one goes");
    r.undo();

    r.cx.update(|_, cx| {
        r.s.update(cx, |s, cx| {
            s.timeline.rows.keys = vec!["f4".into()];
            s.timeline.related_off = true;
            cx.notify();
        })
    });
    r.redraw();
    assert!(r.cx.debug_bounds("step-f4").is_some());
    r.keys("delete");
    assert_eq!(r.steps(), ["f1", "f2", "f3"], "drawn again, it goes");
}

#[gpui::test]
fn a_panel_hidden_with_the_caret_in_it_gives_the_keys_back(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    let held = |r: &mut Rig| r.cx.update(|window, cx| r.s.read(cx).focus.is_focused(window));
    r.click("param-box-wall");
    r.keys("ctrl-a");
    r.keys("9");
    r.keys("ctrl-shift-1");
    assert!(r.cx.debug_bounds("param-box-wall").is_none() && held(&mut r));
    assert_eq!(r.doc()["paramDefs"]["wall"]["value"].as_f64(), Some(9.0), "what was typed is entered as by any blur");
    r.keys("ctrl-shift-1");
    assert!(r.cx.debug_bounds("param-box-wall").is_some());

    r.click("row-b:body2");
    r.keys("ctrl-shift-1");
    assert!(r.cx.debug_bounds("row-b:body2").is_none() && held(&mut r));
    r.keys("delete");
    assert_eq!(r.steps(), ["f1", "f2", "f3", "f4"], "a hidden row is not deleted");
    r.keys("ctrl-shift-1");
    assert!(r.cx.debug_bounds("row-b:body2").is_some());

    r.keys("escape");
    r.click("step-f1");
    r.click("inspector-field:length");
    assert!(!held(&mut r));
    r.keys("ctrl-shift-2");
    assert!(r.cx.debug_bounds("step-f1").is_none() && held(&mut r));
    r.keys("ctrl-shift-2");
    assert!(r.cx.debug_bounds("step-f1").is_some());
}

#[gpui::test]
fn f2_waits_while_history_is_hidden(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("step-f2");
    r.keys("ctrl-shift-2");
    r.keys("f2");
    assert!(r.cx.update(|_, cx| r.s.read(cx).timeline.field.is_none()));
    r.keys("ctrl-shift-2");
    r.right_click("step-f3");
    assert!(r.cx.update(|_, cx| r.s.read(cx).timeline.menu.is_some()));
}

#[gpui::test]
fn a_repeated_delete_in_items_leaves_the_step_picked_earlier(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("step-f4");
    r.click("row-b:body1");
    r.keys("delete");
    let left = r.steps();
    assert!(left.contains(&"f4".to_string()));
    r.keys("delete delete");
    assert_eq!(r.steps(), left);
}

#[gpui::test]
fn a_repeated_delete_of_a_light_leaves_the_step_picked_earlier(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    let steps = r.steps();
    r.click("step-f4");
    r.click("row-l:l2");
    r.keys("delete delete delete");
    assert_eq!((r.lights(), r.steps()), (vec!["l1".to_string()], steps.clone()));

    r.click("step-f4");
    let v = r.v.clone();
    r.cx.update(|_, cx| v.update(cx, |v, cx| v.select_light(Some("l1".into()), cx)));
    r.redraw();
    r.keys("delete delete delete");
    assert_eq!((r.doc().get("renderLights").cloned(), r.steps()), (None, steps));
}

#[gpui::test]
fn f2_waits_while_the_sketch_palette_covers_history(app: &mut TestAppContext) {
    let sketch = json!([{"id": "s1", "type": "sketch", "plane": "XY", "entities": [
        {"type": "rectangle", "x": 3.5, "y": -2.0, "width": 7.0, "height": 4.0}]}]);
    let Some(mut r) = rig(app, sketch) else { return };
    r.click("step-s1");
    r.keys("f2");
    assert!(r.cx.update(|_, cx| r.s.read(cx).timeline.field.is_some()));
    r.keys("escape");
    let (v, s) = (r.v.clone(), r.s.clone());
    r.cx.update(|window, cx| {
        v.update(cx, |v, cx| v.edit_sketch("s1", cx));
        s.update(cx, |s, cx| {
            s.timeline.rows.keys = vec!["s1".into()];
            window.focus(&s.focus, cx);
        });
    });
    r.redraw();
    r.keys("f2");
    assert!(r.cx.update(|_, cx| r.s.read(cx).timeline.field.is_none()));
}

#[path = "panel_polish_tests.rs"]
mod polish;
