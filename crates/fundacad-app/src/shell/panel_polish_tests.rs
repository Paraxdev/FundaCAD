//! The History and Items cards' small promises, driven through a test window.

use std::time::Duration;

use gpui::{point, px, size, Modifiers, MouseButton, TestAppContext};
use serde_json::{json, Value};

use super::{built, features, rig, Rig};

fn sketch(n: usize) -> Value {
    json!({"id": format!("s{n}"), "type": "sketch", "plane": "XZ",
        "entities": [{"type": "rectangle", "id": "r1", "x": 12, "y": 4, "width": 10, "height": 6}]})
}

fn sketches(n: usize) -> Value {
    Value::Array((1..=n).map(sketch).collect())
}

impl Rig<'_> {
    fn drawn(&mut self, selector: &str) -> bool {
        let selector: &'static str = selector.to_owned().leak();
        self.cx.debug_bounds(selector).is_some()
    }
    /// Whether `inner` shows whole inside the list `outer`.
    fn within(&mut self, inner: &'static str, outer: &'static str) -> bool {
        let Some(i) = self.cx.debug_bounds(inner) else { return false };
        let o = self.cx.debug_bounds(outer).expect("the list is drawn");
        i.top() >= o.top() && i.bottom() <= o.bottom()
    }
    fn tip(&mut self, selector: &'static str) -> bool {
        self.cx.simulate_mouse_move(point(px(800.), px(500.)), None, Modifiers::none());
        self.redraw();
        let at = self.at(selector);
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.cx.executor().advance_clock(Duration::from_secs(1));
        self.redraw();
        self.drawn("tooltip-box")
    }
    fn add_step(&mut self, step: Value, at: Option<usize>) {
        self.cx.update(|_, cx| {
            self.v
                .update(cx, |v, cx| {
                    let add = move |d: &mut serde_json::Map<String, Value>| {
                        let list = d["features"].as_array_mut().unwrap();
                        let at = at.unwrap_or(list.len());
                        list.insert(at, step.clone());
                        Ok(())
                    };
                    v.edit_step(None, None, add, cx).map(|_| ())
                })
                .unwrap()
        });
        self.redraw();
        self.redraw();
    }
    fn settle(&mut self) {
        let v = self.v.clone();
        super::wait("the build", self.cx, |cx| !v.read(cx).building());
        self.redraw();
    }
    fn field_of(&mut self, name: &str) -> String {
        let end = format!(":{name}");
        self.cx.update(|_, cx| self.s.read(cx).fields.keys().find(|k| k.ends_with(&end)).cloned()).expect("a field")
    }
    fn set_text(&mut self, key: &str, text: &str) {
        self.enter(key);
        self.cx.update(|window, cx| {
            let input = self.s.read(cx).fields[key].input.clone();
            input.update(cx, |i, cx| i.set_value(text.to_owned(), window, cx));
        });
        self.keys("enter");
    }
    fn click_box(&mut self, name: &str) {
        let at = self.at(format!("param-box-{name}").leak());
        self.press(at, MouseButton::Left, Modifiers::none());
    }
    fn problem(&mut self, key: &str) -> Option<String> {
        self.cx.update(|_, cx| self.s.read(cx).inspector_problem(key))
    }
}

#[gpui::test]
fn history_edit_opens_a_sketch_and_shows_a_plain_steps_values(app: &mut TestAppContext) {
    let mut list = features();
    list.as_array_mut().unwrap().push(sketch(1));
    let Some(mut r) = rig(app, list) else { return };
    r.right_click("step-f2");
    r.click("history-menu:Edit");
    assert_eq!(r.rows(), ["f2"]);
    assert!(r.drawn("inspector-field:dx"), "its values show");
    r.keys("escape");
    assert_eq!(r.rows(), Vec::<String>::new(), "keys still work");

    r.right_click("step-s1");
    r.click("history-menu:Edit");
    let editing = |r: &mut Rig| r.cx.update(|_, cx| r.v.read(cx).editing_step().map(str::to_owned));
    assert_eq!(editing(&mut r).as_deref(), Some("s1"));
    r.keys("escape");
    assert_eq!(editing(&mut r), None);
}

#[gpui::test]
fn rename_from_the_body_menu_shows_items_and_scrolls_to_the_row(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.cx.simulate_resize(size(px(1600.), px(640.)));
    let params: serde_json::Map<String, Value> =
        (0..24).map(|i| (format!("p{i:02}"), json!({"expr": "2.5", "value": 2.5, "unit": "mm"}))).collect();
    let before = r.doc();
    r.cx.update(|_, cx| {
        r.v.update(cx, |v, cx| {
            let params = params.clone();
            let add = move |d: &mut serde_json::Map<String, Value>| {
                d.insert("paramDefs".into(), Value::Object(params.clone()));
                Ok(())
            };
            v.edit_step(None, None, add, cx).map(|_| ())
        })
        .unwrap()
    });
    r.wait_built();
    r.keys("ctrl-shift-1");
    assert!(!r.drawn("items-groups"));
    let at = r.spot(Some("body1"));
    r.press(at, MouseButton::Right, Modifiers::none());
    r.click("menu-Rename…");
    r.redraw();
    assert!(r.within("row-b:body1", "items-groups"), "the row is shown");
    assert!(r.renaming());
    r.keys("l i d enter");
    assert!(!r.renaming());
    assert!(r.doc().to_string().contains("\"lid\""));
    r.undo();
    r.undo();
    assert_eq!(r.doc(), before);
}

impl Rig<'_> {
    fn renaming(&mut self) -> bool {
        self.cx.update(|_, cx| self.s.read(cx).items.is_renaming())
    }
}

#[gpui::test]
fn history_scrolls_to_a_step_as_it_is_added(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, sketches(30)) else { return };
    r.cx.simulate_resize(size(px(1600.), px(640.)));
    r.redraw();
    assert!(!r.within("step-s30", "history-steps"), "too many to show");
    r.add_step(sketch(31), None);
    assert!(r.within("step-s31", "history-steps"));
    r.add_step(sketch(32), Some(2));
    assert!(r.within("step-s32", "history-steps"), "added at the marker, not at the end");
    r.open(sketches(33));
    r.redraw();
    assert!(!r.within("step-s33", "history-steps"), "another document's steps are not new ones");
}

#[gpui::test]
fn the_added_step_stays_in_view_as_the_busy_chip_shows(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, sketches(30)) else { return };
    r.cx.simulate_resize(size(px(1600.), px(640.)));
    r.settle();
    let chip = |r: &mut Rig, on: bool| {
        r.cx.update(|_, cx| {
            let opened = r.v.update(cx, |v, _| {
                v.set_building(on);
                v.build_seen().opened
            });
            r.s.update(cx, |s, _| {
                let long_ago = std::time::Instant::now().checked_sub(Duration::from_secs(5)).unwrap();
                s.timeline.build.observe(None, long_ago);
                s.timeline.build.observe(on.then_some(opened), long_ago);
            });
        });
        r.redraw();
        assert_eq!(r.drawn("history-build"), on);
    };
    r.add_step(sketch(31), None);
    r.settle();
    chip(&mut r, false);
    assert!(r.within("step-s31", "history-steps"));
    chip(&mut r, true);
    assert!(r.within("step-s31", "history-steps"));
    chip(&mut r, false);
    r.cx.update(|_, cx| r.s.read(cx).timeline.list.set_offset(point(px(0.), px(0.))));
    r.redraw();
    chip(&mut r, true);
    assert!(!r.within("step-s31", "history-steps"), "scrolled away, it is left so");
}

#[gpui::test]
fn a_click_or_the_keyboard_presses_cancel_on_the_busy_chip(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, sketches(2)) else { return };
    r.settle();
    r.cx.update(|_, cx| {
        let opened = r.v.update(cx, |v, _| {
            v.set_building(true);
            v.build_seen().opened
        });
        let long_ago = std::time::Instant::now().checked_sub(Duration::from_secs(5)).unwrap();
        r.s.update(cx, |s, _| s.timeline.build.observe(Some(opened), long_ago));
    });
    r.redraw();
    let stopping = |r: &mut Rig| r.cx.read(|cx| r.v.read(cx).build_stopping());
    assert!(!stopping(&mut r));
    r.cx.update(|window, cx| window.blur(cx));
    // The edges of the panels come last too.
    let reached = (0..12).any(|_| {
        r.keys("shift-tab");
        r.keys("enter");
        // A focused control is pressed on the key's release.
        r.cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() });
        r.redraw();
        stopping(&mut r)
    });
    assert!(reached, "Cancel is among the last Tab stops");
    r.cx.update(|_, cx| r.v.update(cx, |v, _| v.forget_stop()));
    r.redraw();
    let at = r.at("history-build-stop");
    r.cx.simulate_click(at, Modifiers::none());
    r.redraw();
    assert!(stopping(&mut r));
}

#[gpui::test]
fn a_parameter_box_evaluates_units_and_keeps_what_it_refuses(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, features()) else { return };
    let before = r.doc();
    let key = "param:wall";
    r.set_text(key, "10+2");
    assert_eq!((r.text(key).as_str(), r.problem(key)), ("12", None));
    r.undo();
    assert_eq!(r.doc(), before);
    r.set_text(key, "10+");
    assert_eq!(r.text(key), "10+");
    assert!(r.problem(key).is_some());
    assert!(r.drawn("param-problem"));
    assert_eq!(r.doc(), before);
    r.redraw();
    assert_eq!(r.text(key), "10+", "still there after the next draw");

    r.set_text(key, "1 in");
    assert_eq!(r.doc()["paramDefs"]["wall"]["value"], json!(25.4));
    assert_eq!((r.text(key).as_str(), r.problem(key)), ("25.4", None));
    r.undo();
    assert_eq!(r.doc(), before);

    r.set_text(key, "abc");
    r.enter(key);
    r.keys("escape");
    r.redraw();
    assert_eq!((r.text(key).as_str(), r.problem(key)), ("2.5", None));

    r.set_text(key, "abc");
    r.open(features());
    r.redraw();
    assert_eq!((r.text(key).as_str(), r.problem(key)), ("2.5", None), "another document");
    r.keys("escape");
}

#[gpui::test]
fn leaving_a_parameter_box_by_a_click_enters_what_was_typed(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    let before = r.doc();
    let (wall, gap) = ("param:wall", "param:gap");
    for to in ["history", "items", "box", "view"] {
        let leave = |r: &mut Rig| match to {
            "history" => r.click("step-f3"),
            "items" => r.click("row-b:body2"),
            "box" => r.click_box("gap"),
            _ => {
                let at = r.spot(None);
                r.press(at, MouseButton::Left, Modifiers::none());
            }
        };
        r.click_box("wall");
        r.keys("ctrl-a 1 0 +");
        leave(&mut r);
        assert_eq!(r.text(wall), "10+", "{to}");
        assert!(r.problem(wall).is_some() && r.drawn("param-problem"), "{to}");
        assert_eq!(r.doc()["paramDefs"], before["paramDefs"], "{to}");

        r.click_box("wall");
        r.keys("ctrl-a 9");
        leave(&mut r);
        assert_eq!(r.doc()["paramDefs"]["wall"]["value"], json!(9), "{to}");
        assert_eq!((r.text(wall).as_str(), r.problem(wall)), ("9", None), "{to}");
        r.open(features());
        r.wait_built();
    }

    r.click_box("wall");
    r.keys("ctrl-a 9");
    r.click("eye-b:body2");
    assert_eq!((r.text(wall).as_str(), r.typing(wall)), ("9", true), "an eye leaves the box being typed in");
    r.keys("escape");
    assert_eq!(r.doc()["paramDefs"], before["paramDefs"]);

    r.click_box("wall");
    r.keys("ctrl-a 1 0 + 2 escape");
    r.click_box("gap");
    assert_eq!((r.text(wall).as_str(), r.problem(wall)), ("2.5", None), "Escape gives the value back");
    assert_eq!(r.text(gap), "4");
}

#[gpui::test]
fn a_refused_parameter_stays_until_its_own_value_changes(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, features()) else { return };
    let (wall, gap) = ("param:wall", "param:gap");
    r.set_text(wall, "7");
    r.set_text(wall, "10+");
    r.set_text(gap, "9");
    assert_eq!(r.doc()["paramDefs"]["gap"]["value"], json!(9));
    assert_eq!(r.text(wall), "10+");
    assert!(r.problem(wall).is_some() && r.drawn("param-problem"));

    r.undo();
    assert_eq!((r.text(gap).as_str(), r.text(wall).as_str()), ("4", "10+"), "a box with the caret follows undo");
    r.undo();
    assert_eq!((r.text(wall).as_str(), r.problem(wall)), ("2.5", None), "undo changed the wall itself");
    let undone = r.doc();
    r.click("step-f3");
    assert_eq!(r.doc(), undone, "leaving the boxes enters nothing again");
}

#[gpui::test]
fn another_decimal_mark_rewrites_the_parameter_boxes(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, features()) else { return };
    let (wall, gap) = ("param:wall", "param:gap");
    r.set_text(gap, "10+");
    r.click("step-f3");
    r.cx.update(|window, cx| {
        r.s.update(cx, |s, cx| {
            s.inspector.mark = Some(',');
            let input = s.fields[wall].input.clone();
            input.update(cx, |i, cx| i.set_value("2,5", window, cx));
        })
    });
    r.redraw();
    assert_eq!((r.text(wall).as_str(), r.text(gap).as_str()), ("2.5", "10+"), "a refused text stays as typed");
}

#[gpui::test]
fn long_names_and_eyes_have_tooltips(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    assert!(r.tip("name-b:body1"));
    assert!(r.tip("eye-b:body1"));
    assert!(r.tip("param-name-wall"));
}

#[gpui::test]
fn a_rename_finished_by_clicking_a_field_leaves_focus_there(app: &mut TestAppContext) {
    let Some(mut r) = built(app) else { return };
    r.click("step-f1");
    let length = r.field_of("length");

    r.click("row-b:body1");
    r.keys("f2");
    r.keys("l i d");
    r.click("inspector-field:length");
    assert!(!r.renaming());
    assert!(r.doc().to_string().contains("\"lid\""), "committed");
    r.redraw();
    assert!(r.typing(&length), "the clicked field keeps focus");
    r.keys("escape");
    r.undo();

    r.click("step-f1");
    r.click("step-f1");
    if r.rows().is_empty() {
        r.click("step-f1");
    }
    r.cx.executor().advance_clock(Duration::from_secs(2));
    r.keys("f2");
    r.keys("p a d");
    r.click("inspector-field:length");
    r.redraw();
    assert!(r.typing(&length));
    assert_eq!(r.doc()["features"][0]["name"], json!("pad"));
    r.keys("escape");

    r.click("row-b:body1");
    r.keys("f2 enter");
    let has_keys = |r: &mut Rig| r.cx.update(|window, cx| r.s.read(cx).items.has_keys(window));
    assert!(has_keys(&mut r), "Enter gives the keys back to the panel");
}

#[gpui::test]
fn the_small_buttons_have_tooltips_and_disabled_ones_are_plain(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, features()) else { return };
    for name in ["skipStart", "stepBack"] {
        assert!(r.tip(format!("transport-{name}").leak()), "{name}");
    }
    for name in ["stepForward", "skipEnd"] {
        assert!(r.tip(format!("transport-{name}-off").leak()), "{name} at the end");
    }
    assert!(r.tip("items-more"));
    assert!(r.tip("params-setup"));
}

#[gpui::test]
fn an_empty_document_says_how_to_start(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, json!([])) else { return };
    r.settle();
    assert!(r.drawn("history-empty"));
    assert!(!r.drawn("history-marker"));
    r.add_step(sketch(1), None);
    r.settle();
    assert!(!r.drawn("history-empty"));
    assert!(r.drawn("history-marker"));
    r.undo();
    r.settle();
    assert!(r.drawn("history-empty"));
}

#[gpui::test]
fn plugin_tools_stand_in_the_rail_and_in_the_menus_of_what_they_take(app: &mut TestAppContext) {
    use crate::plugins::offers::offer_for_test;
    use crate::selection::{Pick, PickKind};
    use crate::viewport::{CanvasClick, CanvasTarget};
    let Some(mut r) = built(app) else { return };
    let face = Pick::Face { body: "body1".into(), face: 0, point: [0.; 3], normal: [0., 0., 1.] };
    let edge = Pick::Edge { body: "body1".into(), edge: 0, mid: [0.; 3], dir: None };
    for (pick, kind, target) in [
        (edge.clone(), PickKind::Edge, CanvasTarget::Edge(edge)),
        (face.clone(), PickKind::Face, CanvasTarget::Face(face)),
        (Pick::Body { body: "body1".into() }, PickKind::Body, CanvasTarget::Body("body1".into())),
    ] {
        r.cx.update(|_, cx| {
            offer_for_test(cx, &["A.Probe.go"], kind);
            r.v.update(cx, |v, cx| v.set_selection(vec![pick], cx));
        });
        r.redraw();
        assert!(r.drawn("rail:A.Probe.go"), "{kind:?}");
        let at = point(px(700.), px(300.));
        r.cx.update(|_, cx| r.v.update(cx, |_, cx| cx.emit(CanvasClick { at, target })));
        r.redraw();
        assert!(r.drawn("menu-A.Probe.go"), "{kind:?}");
        r.keys("escape");
    }
    r.right_click("row-b:body1");
    assert!(r.drawn("menu-A.Probe.go"), "the row of a body");
}
