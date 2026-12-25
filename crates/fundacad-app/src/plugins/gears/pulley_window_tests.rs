//! The belt pulley tool in a window of the whole shell with a real engine behind it.

use gpui::{Modifiers, TestAppContext};
use serde_json::{json, Map, Value};

use super::window_tests::{built, doc, issue, open, panel, put, run, steps, ID};
use crate::plugins::running;
use crate::selection::Pick;
use crate::shell::test_app::wait;

fn value(cx: &gpui::App, key: &str) -> Option<String> {
    panel(cx).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

#[gpui::test]
fn a_pulley_starts_in_an_empty_document_enter_keeps_it_and_one_undo_takes_it_away(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let empty = doc(&vp, cx);
    run("belt-pulley", cx);
    assert!(cx.read(|cx| vp.read(cx).running().is_some_and(|r| r.arm.is_none())), "it waits for no pick");
    built(&vp, 1, cx);
    assert!(cx.debug_bounds("inspector-field:beltWidth").is_some(), "its card is on screen");
    assert!(cx.debug_bounds("inspector-field:hubDiameter").is_none(), "no hub, no hub diameter");
    assert_eq!(cx.read(|cx| value(cx, "panel.outside")).as_deref(), Some("12.22 mm"));

    let at = cx.debug_bounds("inspector-field:teeth").expect("its row shows").center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-a 3 0 enter");
    wait("30 teeth", cx, |cx| value(cx, "panel.pitch").as_deref() == Some("19.10 mm"));
    put(&vp, json!({"hubHeight": 6}), cx);
    wait("the hub", cx, |cx| value(cx, "panel.height").as_deref() == Some("16.00 mm"));
    assert!(cx.debug_bounds("inspector-field:hubDiameter").is_some(), "a hub has its diameter");
    built(&vp, 1, cx);
    assert_eq!(cx.read(|cx| issue(&vp, cx)), None);

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(cx.read(|cx| vp.read(cx).running().is_none()));
    wait("the panel to close", cx, |cx| running::open_panel(cx).is_none());
    let made = steps(&vp, cx);
    let kept = (made.len(), &made[0]["type"], &made[0]["teeth"], &made[0]["hubHeight"]);
    assert_eq!(kept, (1, &json!("beltPulley"), &json!(30), &json!(6)));
    run("undo", cx);
    assert_eq!(doc(&vp, cx), empty, "one undo takes the step away");
}

#[gpui::test]
fn esc_leaves_the_document_as_it_was(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let block = json!({"type": "box", "id": "f1", "length": 31, "width": 17, "height": 9});
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| v.edit(move |d| crate::tools::insert(d, block.clone()), cx)).unwrap();
        running::change_setting(ID, "beltClearance", json!(0.15), cx);
    });
    built(&vp, 1, cx);
    let before = doc(&vp, cx);
    run("belt-pulley", cx);
    wait("the saved clearance", cx, |cx| {
        let steps = vp.read(cx).doc().unwrap()["features"].as_array().unwrap();
        steps.len() == 2 && steps[1]["clearance"] == json!(0.15)
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(doc(&vp, cx), before);
    wait("the panel to close", cx, |cx| running::open_panel(cx).is_none());
}

#[gpui::test]
fn a_saved_clearance_goes_into_a_new_pulley_and_never_into_a_reopened_one(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    run("belt-pulley", cx);
    built(&vp, 1, cx);
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| running::change_setting(ID, "beltClearance", json!(0.15), cx));
    cx.run_until_parked();
    let first = steps(&vp, cx)[0].clone();
    assert_eq!(first["clearance"], json!(0.1));

    let id = first["id"].as_str().unwrap().to_owned();
    assert!(cx.update(|window, cx| vp.update(cx, |v, cx| v.open_step(&id, window, cx))));
    wait("the reopened step's panel", cx, |cx| !panel(cx).is_empty());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(steps(&vp, cx), std::slice::from_ref(&first));

    run("belt-pulley", cx);
    wait("the saved clearance", cx, |cx| {
        let steps = vp.read(cx).doc().unwrap()["features"].as_array().unwrap();
        steps.get(1).is_some_and(|f| f["clearance"] == json!(0.15))
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let now = steps(&vp, cx);
    let mut want = first.as_object().unwrap().clone();
    want.insert("clearance".into(), json!(0.15));
    want.insert("id".into(), now[1]["id"].clone());
    assert_eq!(now, [first, Value::Object(want)]);
}

#[gpui::test]
fn a_pulley_stands_on_the_face_already_picked_and_says_why_it_cannot_build(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let block = json!([{"type": "box", "id": "f1", "length": 60, "width": 54, "height": 9},
        {"type": "move", "id": "f2", "bodies": ["body1"], "dx": 7, "dy": -4, "dz": 3, "rx": 0, "ry": 0, "rz": 35}]);
    let set = move |d: &mut Map<String, Value>| {
        d.insert("features".into(), block.clone());
        Ok(())
    };
    cx.update(|_, cx| vp.update(cx, |v, cx| v.edit(set, cx)).unwrap());
    built(&vp, 1, cx);
    let face = Pick::Face { body: "body1".into(), face: 5, point: [7., -4., 7.5], normal: [0., 0., 1.] };
    let want = face.selector().unwrap();
    cx.update(|_, cx| vp.update(cx, |v, cx| v.set_selection(vec![face], cx)));
    run("belt-pulley", cx);
    assert_eq!(steps(&vp, cx)[2]["face"], want);
    built(&vp, 2, cx);
    assert_eq!(cx.read(|cx| issue(&vp, cx)), None);

    put(&vp, json!({"belt": "HTD3M", "teeth": 10}), cx);
    wait("the refusal", cx, |cx| issue(&vp, cx).is_some());
    let (said, warning) = cx.read(|cx| issue(&vp, cx)).unwrap();
    assert!(!warning && said.contains("the grooves meet, set the clearance to 0.05 or less"), "{said}");
    assert_eq!(cx.read(panel), [("help".to_owned(), "panel.unbuiltPulley".to_owned())]);
}
