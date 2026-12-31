use gpui::{px, size, Modifiers, TestAppContext};
use serde_json::{json, Value};

use super::missing;
use crate::overlay;
use crate::plugins::manifest::Manifest;
use crate::plugins::Found;
use crate::shell::test_app::open;

fn plugin(name: &str, ty: &str) -> Found {
    let manifest = json!({"id": format!("A.{name}"), "name": name, "version": "1.0.0", "kind": "compute",
        "grants": ["geometry.build"], "featureTypes": [ty], "geometryWasm": "geometry.wasm"});
    let manifest = Manifest::parse(&manifest.to_string()).unwrap();
    Found { manifest, dir: None, native: false, problem: None, shipped: false }
}

fn said(features: Value, off: Option<bool>) -> Option<String> {
    let doc = json!({ "features": features }).as_object().unwrap().clone();
    missing(&doc, &[plugin("Knurls", "knurl"), plugin("Screws", "screw")], &|_| off).map(|(_, text)| text)
}

#[test]
fn a_document_that_builds_here_opens_without_a_word() {
    let steps = json!([{"id": "a", "type": "box"}, {"id": "b", "type": "extrude"}, {"id": "c", "type": "knurl"}]);
    assert_eq!(said(steps, None), None);
}

#[test]
fn one_plugin_that_is_off_is_named_with_the_way_to_turn_it_on() {
    let steps = json!([{"id": "a", "type": "knurl"}, {"id": "b", "type": "knurl"}, {"id": "c", "type": "box"}]);
    let turn_on = "2 features need \"Knurls\", which is not running. Turn \"Knurls\" on in Plugins to build them, their settings are kept.";
    assert_eq!(said(steps.clone(), Some(true)).as_deref(), Some(turn_on));
    let broken = "2 features need a plugin that is not running: Knurls. They are kept, bodies after them may differ.";
    assert_eq!(said(steps, Some(false)).as_deref(), Some(broken));
}

#[test]
fn everything_missing_shares_one_notice_that_stays_short() {
    let steps = json!([
        {"id": "a", "type": "knurl"}, {"id": "b", "type": "screw"}, {"id": "c", "type": "futureWidget"},
        {"id": "d", "type": "futureWidget", "name": "Lattice core"}, {"id": "e", "type": "futureWidget"},
    ]);
    let all = "5 features need a plugin that is not running: Knurls, Screws, futureWidget and 1 more. They are kept, bodies after them may differ.";
    assert_eq!(said(steps, Some(true)).as_deref(), Some(all));
}

#[gpui::test]
fn the_title_bar_says_it_again_until_the_steps_are_gone(app: &mut TestAppContext) {
    let path = std::env::temp_dir().join(format!("fundacad-app-test-{}-not-built.funda", std::process::id()));
    let steps = json!([{"id": "a", "type": "futureWidget"}, {"id": "b", "type": "futureWidget", "name": "Lattice"}]);
    std::fs::write(&path, json!({"version": 5, "parameters": {}, "features": steps}).to_string()).unwrap();
    let Some((_, viewport, cx)) = open(app, Some(path.clone())) else { return };
    let said = cx.update(|_, cx| overlay::toasts(cx)).pop().expect("said on opening");
    let chip = cx.debug_bounds("not-built-chip").expect("a chip");
    cx.simulate_click(chip.center(), Modifiers::default());
    cx.run_until_parked();
    let (whole, choices) = cx.update(|_, cx| overlay::asking(cx)).expect("the whole sentence");
    assert_eq!(whole, said);
    assert_eq!(choices, ["Plugins", "Close"]);
    cx.update(|window, cx| overlay::press(window, cx, "escape"));
    cx.run_until_parked();

    cx.simulate_resize(size(px(412.), px(891.)));
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let chip = cx.debug_bounds("not-built-chip").expect("a phone's bar has it too");
    let undo = cx.debug_bounds("bar-undo").expect("the phone's bar");
    assert!(chip.right() <= px(412.) && chip.left() > undo.right() && chip.top() < undo.bottom());
    cx.simulate_resize(size(px(1600.), px(900.)));

    let cleared = |d: &mut fundacad_client::Doc| {
        d.insert("features".into(), json!([]));
        Ok(())
    };
    cx.update(|_, cx| viewport.update(cx, |v, cx| v.edit(cleared, cx))).unwrap();
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("not-built-chip").is_none());
    let _ = std::fs::remove_file(&path);
}
