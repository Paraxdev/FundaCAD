//! The gear tool in a window of the whole shell with a real engine behind it, driven by commands, keys and clicks.

use gpui::{
    point, px, Entity, Modifiers, Pixels, Point, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualTestContext,
};
use serde_json::{json, Map, Value};

use super::guest_tests::shown;
use crate::files::Files;
use crate::plugins::{self, running};
use crate::selection::{Pick, PickKind};
use crate::shell::test_app::{self, wait};
use crate::tools::Target;
use crate::viewport::Viewport;

pub(super) const ID: &str = "FundaCAD.Gears";

pub(super) fn open(app: &mut TestAppContext) -> Option<(Entity<Viewport>, &mut VisualTestContext)> {
    open_file(app, None).map(|(_, vp, cx)| (vp, cx))
}

pub(super) fn open_file(
    app: &mut TestAppContext,
    file: Option<std::path::PathBuf>,
) -> Option<(Entity<Files>, Entity<Viewport>, &mut VisualTestContext)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins").join(ID);
    if !["geometry.wasm", "logic.wasm"].iter().all(|f| dir.join(f).is_file()) {
        eprintln!("skipped: build {ID} with scripts/build-plugin-wasm.py");
        return None;
    }
    let (files, vp, cx) = test_app::open(app, file)?;
    // Tall, so every row of the card is drawn.
    cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(1400.)));
    Some((files, vp, cx))
}

pub(super) fn run(command: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::commands::run(command, window, cx));
    cx.run_until_parked();
}

pub(super) fn steps(vp: &Entity<Viewport>, cx: &VisualTestContext) -> Vec<Value> {
    cx.read(|cx| vp.read(cx).doc().unwrap()["features"].as_array().unwrap().clone())
}

pub(super) fn doc(vp: &Entity<Viewport>, cx: &VisualTestContext) -> Map<String, Value> {
    cx.read(|cx| vp.read(cx).doc().unwrap().clone())
}

/// Writes `more` into the last step, as its rows do.
pub(super) fn put(vp: &Entity<Viewport>, more: Value, cx: &mut VisualTestContext) {
    let write = move |d: &mut Map<String, Value>| {
        let f = d["features"].as_array_mut().unwrap().last_mut().unwrap();
        f.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        Ok(())
    };
    cx.update(|_, cx| vp.update(cx, |v, cx| v.edit(write, cx)).unwrap());
    cx.run_until_parked();
}

pub(super) fn panel(cx: &gpui::App) -> Vec<(String, String)> {
    running::open_panel(cx).map(|(_, tree)| shown(&tree)).unwrap_or_default()
}

fn distance(cx: &gpui::App) -> Option<String> {
    panel(cx).into_iter().find(|(k, _)| k == "panel.distance").map(|(_, v)| v)
}

pub(super) fn built(vp: &Entity<Viewport>, bodies: usize, cx: &mut VisualTestContext) {
    wait("the build", cx, |cx| {
        let v = vp.read(cx);
        !v.building() && v.body_count() == bodies
    });
}

pub(super) fn issue(vp: &Entity<Viewport>, cx: &gpui::App) -> Option<(String, bool)> {
    vp.read(cx).feature_issues().first().map(|i| (i.message.clone(), i.warning))
}

#[gpui::test]
fn a_gear_starts_in_an_empty_document_and_enter_keeps_one_body(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let empty = doc(&vp, cx);
    run("gear", cx);
    assert!(cx.read(|cx| vp.read(cx).running().is_some_and(|r| r.arm.is_none())), "it waits for no pick");
    built(&vp, 1, cx);
    assert!(cx.debug_bounds("inspector-field:module").is_some(), "its card is on screen");
    assert_eq!(cx.read(panel)[0], ("panel.pitch".to_owned(), "40.00 mm".to_owned()));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(cx.read(|cx| vp.read(cx).running().is_none()));
    wait("the panel to close", cx, |cx| running::open_panel(cx).is_none());
    built(&vp, 1, cx);
    let made = steps(&vp, cx);
    assert_eq!((made.len(), &made[0]["type"], &made[0]["teeth"]), (1, &json!("gear"), &json!(20)));
    assert_eq!(cx.read(|cx| issue(&vp, cx)), None);
    run("undo", cx);
    assert_eq!(doc(&vp, cx), empty, "one undo takes the step away");
}

#[gpui::test]
fn esc_leaves_the_document_as_it_was_with_saved_clearances_too(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let block = json!({"type": "box", "id": "f1", "length": 31, "width": 17, "height": 9});
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| v.edit(move |d| crate::tools::insert(d, block.clone()), cx)).unwrap();
        running::change_setting(ID, "backlash", json!(0.3), cx);
    });
    built(&vp, 1, cx);
    let before = doc(&vp, cx);
    run("gear", cx);
    wait("the saved backlash", cx, |cx| {
        let steps = vp.read(cx).doc().unwrap()["features"].as_array().unwrap();
        steps.len() == 2 && steps[1]["backlash"] == json!(0.3)
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(doc(&vp, cx), before);
    wait("the panel to close", cx, |cx| running::open_panel(cx).is_none());
}

#[gpui::test]
fn the_read_out_follows_a_mate_typed_in_the_card_and_a_parameter(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    run("gear", cx);
    put(&vp, json!({"mate": true, "mateTeeth": 20}), cx);
    wait("40", cx, |cx| distance(cx).as_deref() == Some("40.00 mm"));
    let at = row_at("mateTeeth", cx);
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-a 3 0 enter");
    wait("50", cx, |cx| distance(cx).as_deref() == Some("50.00 mm"));
    // The form's own number, which a step leaves out.
    assert!(steps(&vp, cx)[0].get("mateTeeth").is_none_or(|n| *n == json!(30)));
    built(&vp, 2, cx);
    assert!(cx.read(|cx| vp.read(cx).running().is_some()), "Enter in a row only takes its number");

    let set = |to: &'static str| move |d: &mut Map<String, Value>| running::set_param(d, "z2", to);
    let add = |d: &mut Map<String, Value>| {
        d.insert("parameters".into(), json!({"z2": 24}));
        d.insert("paramDefs".into(), json!({"z2": {"expr": "24", "value": 24, "unit": ""}}));
        Ok(())
    };
    cx.update(|_, cx| vp.update(cx, |v, cx| v.edit(add, cx)).unwrap());
    put(&vp, json!({"mateTeeth": "z2"}), cx);
    wait("44", cx, |cx| distance(cx).as_deref() == Some("44.00 mm"));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.edit(set("26"), cx)).unwrap());
    wait("46", cx, |cx| distance(cx).as_deref() == Some("46.00 mm"));
    let typed = steps(&vp, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(cx.read(|cx| vp.read(cx).running().is_none()), "the next Enter keeps the step");
    assert_eq!(steps(&vp, cx), typed);
}

#[gpui::test]
fn a_saved_backlash_goes_into_a_new_step_and_never_into_a_reopened_one(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    run("gear", cx);
    built(&vp, 1, cx);
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| running::change_setting(ID, "backlash", json!(0.3), cx));
    cx.run_until_parked();
    let first = steps(&vp, cx)[0].clone();
    assert_eq!(first["backlash"], json!(0.2));

    let id = first["id"].as_str().unwrap().to_owned();
    assert!(cx.update(|window, cx| vp.update(cx, |v, cx| v.open_step(&id, window, cx))));
    wait("the reopened step's panel", cx, |cx| !panel(cx).is_empty());
    assert_eq!(cx.read(|cx| vp.read(cx).running().unwrap().feature.clone()), id);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(steps(&vp, cx)[0], first);

    run("gear", cx);
    wait("the saved backlash", cx, |cx| {
        vp.read(cx).doc().unwrap()["features"].as_array().unwrap().get(1).is_some_and(|f| f["backlash"] == json!(0.3))
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let now = steps(&vp, cx);
    assert_eq!(now[0], first);
    let mut want = first.as_object().unwrap().clone();
    want.insert("backlash".into(), json!(0.3));
    want.insert("id".into(), now[1]["id"].clone());
    assert_eq!(now[1], Value::Object(want));
}

#[gpui::test]
fn a_gear_command_refused_by_a_running_tool_leaves_a_step_reopened_later_alone(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let set = |features: Value| {
        move |d: &mut Map<String, Value>| {
            d.insert("features".into(), features.clone());
            Ok(())
        }
    };
    let block = json!({"type": "box", "id": "f1", "length": 31, "width": 17, "height": 9});
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| v.edit(set(json!([block])), cx)).unwrap();
        running::change_setting(ID, "backlash", json!(0.3), cx);
    });
    built(&vp, 1, cx);
    run("shell", cx);
    let shell = cx.read(|cx| vp.read(cx).running().unwrap().feature.clone());
    run("gear", cx);
    assert_eq!(cx.read(|cx| vp.read(cx).running().unwrap().feature.clone()), shell, "the gear is refused");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    let gear = json!({"type": "gear", "id": "f3", "teeth": 17, "backlash": 0.05, "boreClearance": 0.4});
    cx.update(|_, cx| vp.update(cx, |v, cx| v.edit(set(json!([block, gear])), cx)).unwrap());
    cx.run_until_parked();
    assert!(cx.update(|window, cx| vp.update(cx, |v, cx| v.open_step("f3", window, cx))));
    wait("the reopened step's panel", cx, |cx| !panel(cx).is_empty());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(steps(&vp, cx), [block, gear]);
}

#[gpui::test]
fn a_closed_panel_and_a_typed_backlash_outlast_a_pick_and_the_panel_is_back_when_reopened(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    run("gear", cx);
    wait("the panel", cx, |cx| !panel(cx).is_empty());
    let id = steps(&vp, cx)[0]["id"].as_str().unwrap().to_owned();
    put(&vp, json!({"backlash": 0.07}), cx);
    cx.update(|_, cx| running::dismiss_panel(cx));
    let face = Target { field: "face", kind: PickKind::Face, many: false };
    for arm in [Some(face), None] {
        cx.update(|_, cx| vp.update(cx, |v, cx| v.set_arm(arm, cx)));
        built(&vp, arm.is_none() as usize, cx);
    }
    assert!(cx.read(panel).is_empty(), "the pick does not bring it back");
    assert_eq!(steps(&vp, cx)[0]["backlash"], json!(0.07));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();

    assert!(cx.update(|window, cx| vp.update(cx, |v, cx| v.open_step(&id, window, cx))));
    wait("the panel of the reopened step", cx, |cx| !panel(cx).is_empty());
    assert_eq!(steps(&vp, cx)[0]["backlash"], json!(0.07));
}

#[gpui::test]
fn a_size_the_geometry_refuses_is_said_in_the_card(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    run("gear", cx);
    built(&vp, 1, cx);
    put(&vp, json!({"gear": "ring", "teeth": 30, "mate": true, "mateTeeth": 25}), cx);
    wait("the refusal", cx, |cx| issue(&vp, cx).is_some());
    let (said, warning) = cx.read(|cx| issue(&vp, cx)).unwrap();
    assert!(!warning && said.contains("teeth"), "{said}");
    let id = steps(&vp, cx)[0]["id"].as_str().unwrap().to_owned();
    let card = cx.read(|cx| {
        let v = vp.read(cx);
        crate::inspector::rows(v.doc().unwrap(), &id, v.feature_issues())
    });
    let note = card.iter().find_map(|r| match r {
        crate::inspector::Row::Note { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(note, Some(said));
    assert_eq!(cx.read(panel), [("help".to_owned(), "panel.unbuilt".to_owned())]);
}

#[gpui::test]
fn a_face_already_picked_is_what_the_gear_stands_on(app: &mut TestAppContext) {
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
    run("gear", cx);
    assert_eq!(steps(&vp, cx)[2]["face"], want);
    built(&vp, 2, cx);
    assert_eq!(cx.read(|cx| issue(&vp, cx)), None);
}

/// The engine reads the switches from the config folder, so this runs in a process of its own with a fresh one.
#[test]
fn switched_off_its_tool_is_gone_and_its_step_names_the_plugin() {
    let dir = std::env::temp_dir().join(format!("funda-gears-off-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["plugins::gears::window_tests::switched_off_in_a_config_folder", "--exact", "--ignored", "--nocapture"])
        .env(crate::settings::DIR_ENV, &dir)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
}

#[gpui::test]
#[ignore = "run by switched_off_its_tool_is_gone_and_its_step_names_the_plugin"]
fn switched_off_in_a_config_folder(app: &mut TestAppContext) {
    if std::env::var_os(crate::settings::DIR_ENV).is_none() {
        return;
    }
    let Some((vp, cx)) = open(app) else { return };
    let offered = |cx: &gpui::App| {
        let all = crate::commands::available(cx);
        let has = |id: &str| all.iter().any(|c| c.id == id);
        assert!([has("belt-pulley"), has("printed-bearing")].iter().all(|o| *o == has("gear")));
        has("gear")
    };
    let switch = |on: bool, cx: &mut VisualTestContext| {
        cx.update(|_, cx| plugins::set_enabled(cx, ID, on));
        cx.run_until_parked();
    };
    let slab = json!({"type": "box", "id": "f1", "length": 31, "width": 17, "height": 9});
    cx.update(|_, cx| vp.update(cx, |v, cx| v.edit(move |d| crate::tools::insert(d, slab.clone()), cx)).unwrap());
    built(&vp, 1, cx);
    run("gear", cx);
    built(&vp, 2, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(cx.read(|cx| vp.read(cx).running().is_none()));
    assert!(cx.read(offered));
    let before = doc(&vp, cx);

    switch(false, cx);
    assert!(!cx.read(offered), "neither the rail nor the palette offers it");
    built(&vp, 1, cx);
    let want =
        "Not included: it needs the \"Gears\" plugin, which is not running here. It is kept and saved with the file.";
    assert_eq!(cx.read(|cx| issue(&vp, cx)), Some((want.to_owned(), true)));
    switch(true, cx);
    built(&vp, 2, cx);
    assert_eq!(cx.read(|cx| issue(&vp, cx)), None, "switched on again it is built");
    assert_eq!(doc(&vp, cx), before);

    cx.update(|_, cx| running::change_setting(ID, "backlash", json!(0.3), cx));
    run("gear", cx);
    wait("the panel", cx, |cx| !panel(cx).is_empty());
    put(&vp, json!({"backlash": 0.07}), cx);
    switch(false, cx);
    switch(true, cx);
    wait("the panel of the tool still running", cx, |cx| !panel(cx).is_empty());
    assert_eq!(steps(&vp, cx)[2]["backlash"], json!(0.07), "what was typed stays");
    switch(false, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(cx.read(|cx| vp.read(cx).running().is_none()));
    switch(true, cx);
    assert!(cx.read(panel).is_empty(), "no panel without its tool");

    cx.update(|_, _| crate::i18n::set_language("de"));
    run("gear", cx);
    wait("the panel", cx, |cx| !panel(cx).is_empty());
    assert_eq!(cx.read(panel)[0], ("panel.pitch".to_owned(), "40,00 mm".to_owned()), "the app's decimal mark");
}

/// The middle of `field`'s row. A row below the card's height limit has bounds too, so the card scrolls to it first.
fn row_at(field: &str, cx: &mut VisualTestContext) -> Point<Pixels> {
    let selector: &'static str = Box::leak(format!("inspector-field:{field}").into_boxed_str());
    for _ in 0..60 {
        let row = cx.debug_bounds(selector).unwrap_or_else(|| panic!("no row {field}"));
        let card = cx.debug_bounds("tool-card").expect("the card is on screen");
        let end = cx.debug_bounds("tool-card-ok").map_or(card.bottom(), |ok| ok.top());
        if row.bottom() <= end {
            return row.center();
        }
        let delta = ScrollDelta::Pixels(point(px(0.), px(-20.)));
        cx.simulate_event(ScrollWheelEvent { position: card.center(), delta, ..Default::default() });
        cx.run_until_parked();
    }
    panic!("{field} never came into sight")
}

/// Clicks `field`'s row and types `typed` without Enter.
pub(super) fn type_in(field: &str, typed: &str, cx: &mut VisualTestContext) {
    let at = row_at(field, cx);
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input(typed);
    cx.run_until_parked();
}

#[gpui::test]
fn esc_in_a_field_gives_the_keys_back_and_the_next_one_cancels_the_tool(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let empty = doc(&vp, cx);
    for (command, field, bodies) in [
        ("primitive-box", "height", 1),
        ("gear", "teeth", 1),
        ("belt-pulley", "teeth", 1),
        ("printed-bearing", "outer", 3),
    ] {
        run(command, cx);
        built(&vp, bodies, cx);
        let before = doc(&vp, cx);
        type_in(field, "33", cx);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.read(|cx| vp.read(cx).running().is_some()), "{command}: the first Esc only leaves the field");
        assert_eq!(doc(&vp, cx), before, "{command}: what was typed is dropped");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.read(|cx| vp.read(cx).running().is_none()), "{command}: the second one cancels");
        assert_eq!(doc(&vp, cx), empty, "{command}");
    }
}

#[gpui::test]
fn enter_on_home_leaves_a_running_step_alone(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    run("gear", cx);
    built(&vp, 1, cx);
    let running = |cx: &VisualTestContext| cx.read(|cx| vp.read(cx).running().is_some());
    run("home", cx);
    assert!(cx.read(crate::home::is_shown));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(running(cx), "Home is in front, so the form behind it hears nothing");
    run("home", cx);
    assert!(!cx.read(crate::home::is_shown));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!running(cx));
    assert_eq!(steps(&vp, cx).len(), 1);
}
