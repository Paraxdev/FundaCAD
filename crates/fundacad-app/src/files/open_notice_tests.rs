use serde_json::{json, Value};

use super::text;
use crate::plugins::manifest::Manifest;
use crate::plugins::Found;

fn plugin(name: &str, ty: &str) -> Found {
    let manifest = json!({"id": format!("A.{name}"), "name": name, "version": "1.0.0", "kind": "compute",
        "grants": ["geometry.build"], "featureTypes": [ty], "geometryWasm": "geometry.wasm"});
    let manifest = Manifest::parse(&manifest.to_string()).unwrap();
    Found { manifest, dir: None, native: false, problem: None, shipped: false }
}

fn said(features: Value, off: Option<bool>) -> Option<String> {
    let doc = json!({ "features": features }).as_object().unwrap().clone();
    text(&doc, &[plugin("Knurls", "knurl"), plugin("Screws", "screw")], &|_| off)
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
