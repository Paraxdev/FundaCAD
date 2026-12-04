use super::super::logic::tests::probe;
use super::super::logic::{Event, Logic, NoDocument, Setup};
use super::super::ui_tree::Strings;
use super::{may_start, set_param, OpenDocument, Running, Snapshot};
use crate::plugins::logic::Broker;
use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex};

fn running() -> Running {
    let setup = Setup {
        id: "Test.Probe".into(),
        grants: Default::default(),
        assets: None,
        settings: None,
        broker: Box::new(NoDocument),
    };
    let mut logic = Logic::load(probe(), setup).unwrap();
    logic.activate("en").unwrap();
    Running::new("Test.Probe".into(), logic, Strings::default(), Default::default())
}

fn renders(r: &Running) -> String {
    r.logic.borrow_mut().as_mut().unwrap().render("renders").unwrap()
}

#[test]
fn a_stopped_plugin_takes_no_events_and_frees_its_instance() {
    let r = running();
    assert!(r.event(&Event::Command("count".into())).is_some());
    assert!(!r.stopped());
    r.stop();
    assert!(r.stopped());
    assert!(r.logic.borrow().is_none(), "the instance is dropped");
    assert!(r.event(&Event::Command("count".into())).is_none());
    assert!(r.settings_tree().is_none());
}

#[test]
fn the_settings_tree_is_rendered_again_only_after_an_event_or_invalidate() {
    let r = running();
    assert!(r.settings_tree().is_some());
    assert!(r.settings_tree().is_some());
    assert_eq!(renders(&r), "1", "the second frame used the cached tree");
    r.event(&Event::Command("count".into())).unwrap().0.unwrap();
    assert!(r.settings_tree().is_some());
    assert_eq!(renders(&r), "2");
}

fn params(width: f64) -> Map<String, Value> {
    json!({ "parameters": { "width": width }, "features": [] }).as_object().unwrap().clone()
}

#[test]
fn the_broker_answers_from_the_document_as_the_call_began() {
    let snap = Arc::new(Mutex::new(Snapshot::default()));
    let mut b = OpenDocument(snap.clone());
    assert!(b.doc_read().is_err(), "no document is open");
    assert!(b.param_get("width").is_err());
    assert_eq!(b.selection_get().unwrap(), "[]");
    *snap.lock().unwrap() = Snapshot { doc: Some(params(20.)), selection: vec![json!("f1:face2")] };
    let doc: Value = serde_json::from_str(&b.doc_read().unwrap()).unwrap();
    assert_eq!(doc["parameters"]["width"], 20.);
    let def: Value = serde_json::from_str(&b.param_get("width").unwrap()).unwrap();
    assert_eq!(def["value"], 20.);
    assert!(b.param_get("height").is_err(), "a parameter the document lacks");
    assert_eq!(b.selection_get().unwrap(), r#"["f1:face2"]"#);
}

#[test]
fn param_set_writes_a_parameter_the_document_has_and_refuses_the_rest() {
    let mut doc = params(20.);
    set_param(&mut doc, "width", "30").unwrap();
    assert_eq!(fundacad_core::params::edit::table(&doc)["width"]["expr"], "30");
    assert!(set_param(&mut doc, "height", "5").is_err(), "no such parameter");
    let before = doc.clone();
    assert!(set_param(&mut doc, "width", "1 +").is_err(), "an expression that does not read");
    assert_eq!(doc, before, "a refused write leaves the document");
}

#[test]
fn a_plugin_starts_only_its_own_feature_types() {
    let own = vec!["texture".to_string()];
    assert!(may_start(&own, "texture"));
    assert!(!may_start(&own, "extrude"));
    assert!(!may_start(&[], "texture"));
}
