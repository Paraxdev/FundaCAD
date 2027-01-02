use super::super::logic::tests::probe;
use super::super::logic::{Event, Insert, Logic, NoDocument, Setup};
use super::super::ui_tree::Strings;
use super::{
    generate_request, insert_generated, logic_bytes, may_claim, may_start, next_panel, runs, set_doc_data, set_param,
    OpenDocument, Running, Snapshot,
};
use crate::plugins::logic::Broker;
use serde_json::{json, Map, Value};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

fn running() -> Running {
    running_with(&[], Default::default(), Box::new(NoDocument))
}

fn running_with(grants: &[&str], doc: Arc<Mutex<Snapshot>>, broker: Box<dyn Broker>) -> Running {
    let setup = Setup {
        id: "Test.Probe".into(),
        grants: grants.iter().map(|g| g.to_string()).collect(),
        assets: None,
        settings: None,
        broker,
        generators: Default::default(),
        hosts: Vec::new(),
        ledger: Default::default(),
    };
    let mut logic = Logic::load(probe(), setup).unwrap();
    logic.activate("en").unwrap();
    Running::new("Test.Probe".into(), logic, Default::default(), Strings::default(), doc, Default::default())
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
fn a_plugin_stopped_for_its_time_budget_says_so() {
    let mut app = gpui::TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    for (event, ms) in [(Event::Timer(1), 40), (Event::Command("count".into()), 400)] {
        let r = Rc::new(running());
        r.logic().as_mut().unwrap().pretend(std::time::Duration::from_millis(ms));
        let before = cx.update(|_, cx| crate::overlay::toasts(cx).len());
        let sent = (1..=100).find(|_| {
            cx.update(|_, cx| super::send(&r, event.clone(), cx));
            r.stopped()
        });
        assert!(sent.is_some(), "{event:?}");
        let said = cx.update(|_, cx| crate::overlay::toasts(cx));
        assert_eq!(said.len(), before + 1, "{said:?}");
        assert!(said.last().unwrap().contains("time budget"), "{said:?}");
    }
}

#[gpui::test]
fn a_call_that_traps_half_way_changes_nothing_and_says_so_once(app: &mut gpui::TestAppContext) {
    use crate::plugins::view_hook::{self, Views};
    use crate::viewport::plugin_view::{Pointer, ViewHook as _};
    const BOX: crate::tools::Tool = crate::tools::Tool {
        id: "box",
        label: "Box",
        start: |_, _| {
            let feature = json!({"type": "box", "length": 10, "width": 10, "height": 10});
            Ok(crate::tools::Start { feature, need: Vec::new() })
        },
    };
    let Some((_files, vp, cx)) = crate::shell::test_app::open(app, None) else { return };
    let started = || {
        let doc = Arc::new(Mutex::new(Snapshot::default()));
        let broker = Box::new(OpenDocument(doc.clone()));
        Rc::new(running_with(&["document.read", "document.write"], doc, broker))
    };
    let with_width = |d: &mut Map<String, Value>| {
        d.insert("parameters".into(), json!({"width": 20}));
        d.insert("paramDefs".into(), json!({"width": {"expr": "20", "value": 20.0, "unit": "mm"}}));
        Ok(())
    };
    cx.update(|_, cx| {
        cx.set_global(super::HostViewport(vp.downgrade()));
        vp.update(cx, |v, cx| v.edit(with_width, cx)).unwrap();
    });
    cx.run_until_parked();
    let state = |cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        cx.update(|_, cx| {
            let v = vp.read(cx);
            ((v.doc().unwrap().clone(), v.step_text(true)), crate::overlay::toasts(cx).len())
        })
    };

    let (before, toasts) = state(cx);
    let r = started();
    cx.update(|_, cx| super::send(&r, Event::Command("then-spin:param-set".into()), cx));
    assert!(r.stopped());
    assert_eq!(state(cx), (before.clone(), toasts + 1), "the parameter it set before it hung is not written");

    let r = started();
    cx.update(|_, cx| super::send(&r, Event::Command("param-set".into()), cx));
    assert_ne!(state(cx).0, before, "the same call, finished, writes it");

    cx.update(|_, cx| crate::shell::start_tool(&vp, &BOX, cx));
    view_hook::add(&r, "box", false);
    let built = |cx: &gpui::App| !vp.read(cx).doc().unwrap()["bodyIds"].as_object().unwrap().is_empty();
    crate::shell::test_app::wait("the built box, which adds its body id to the document", cx, built);
    let (before, toasts) = state(cx);
    cx.update(|_, cx| super::send(&r, Event::Command(r#"arm:tool-edit:{"length":77}"#.into()), cx));
    let down = Pointer::Down { shift: false, alt: false };
    let claimed = cx.update(|_, cx| vp.update(cx, |v, cx| Views.pointer(down, Default::default(), v, cx)));
    assert!(r.stopped() && !claimed);
    assert_eq!(state(cx), (before, toasts + 1), "its edit of the running step is not taken");
}

#[test]
fn a_sheet_without_a_page_covers_nothing_and_goes_with_its_plugin() {
    use crate::plugins::sheet::host::{is_open, OpenSheet};
    let app = gpui::TestAppContext::single();
    app.update(|cx| {
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        let r = Rc::new(running());
        cx.set_global(super::Packages(vec![r.clone()]));
        cx.set_global(OpenSheet(Some((r.id.clone(), "page".into()))));
        assert!(!is_open(cx), "the probe renders no page");
        super::applied(&r, Ok(()), Default::default(), cx);
        assert!(cx.global::<OpenSheet>().0.is_some(), "its next page may read");
        r.stop();
        super::applied(&r, Ok(()), Default::default(), cx);
        assert!(cx.global::<OpenSheet>().0.is_none());
    });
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
    *snap.lock().unwrap() =
        Snapshot { doc: Some(params(20.)), selection: vec![json!("f1:face2")], ..Default::default() };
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

#[test]
fn shipped_logic_runs_without_an_install_record_and_an_installed_one_needs_its_digests() {
    let dir = std::env::temp_dir().join(format!("funda-shipped-logic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("logic.wasm"), b" asm").unwrap();
    let manifest = crate::plugins::manifest::Manifest { logic: Some("logic.wasm".into()), ..Default::default() };
    let f = |shipped| crate::plugins::Found {
        manifest: manifest.clone(),
        dir: Some(dir.clone()),
        native: false,
        problem: None,
        shipped,
    };
    assert_eq!(logic_bytes(&f(true)).unwrap(), b" asm");
    let refused = logic_bytes(&f(false)).unwrap_err();
    assert_eq!(refused, crate::i18n::t("plugins.package.noDigests"), "the user's root keeps the check");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn each_surface_keeps_its_own_tree_until_an_event() {
    let r = running();
    let lib = r.tree("library").expect("the library tree reads");
    assert_eq!(lib.label.as_deref(), Some("probe.library"));
    assert!(r.settings_tree().is_some());
    assert_eq!(renders(&r), "1", "the library tree is not the default render");
    assert!(Rc::ptr_eq(&lib, &r.tree("library").unwrap()), "cached");
    r.event(&Event::Command("count".into()));
    assert!(!Rc::ptr_eq(&lib, &r.tree("library").unwrap()), "rendered again after an event");
    assert!(r.tree("last").is_none(), "a tree the host refuses draws nothing");
}

#[test]
fn a_plugin_opens_any_of_its_panels_and_closes_only_its_own() {
    let other = Some(("Other.Plugin".to_string(), "list".to_string()));
    let mine = Some(("Test.Probe".to_string(), "library".to_string()));
    let ask = |s: &str, opens: bool| (s.to_string(), opens);
    assert_eq!(next_panel(other.clone(), "Test.Probe", ask("library", true)), mine);
    assert_eq!(next_panel(other.clone(), "Test.Probe", ask("list", false)), other, "another plugin's panel stays");
    assert_eq!(next_panel(mine.clone(), "Test.Probe", ask("other", false)), mine, "another surface stays");
    assert_eq!(next_panel(mine, "test.probe", ask("library", false)), None);
    assert_eq!(next_panel(None, "Test.Probe", ask("library", false)), None);
}

fn insert(placement: Option<Value>) -> Insert {
    Insert {
        request: 1,
        generator: "fastener".into(),
        params: json!({"name": "M5x16"}),
        placement,
        label: "k".into(),
        replaces: None,
    }
}

#[test]
fn the_generate_request_stores_the_shape_and_carries_a_placement_only_when_given() {
    let at = json!({"origin": [1.0, 2.0, 3.0], "zAxis": [0.0, 0.0, 1.0]});
    let r = generate_request(&insert(Some(at.clone())));
    assert_eq!(
        (&r["generator"], &r["output"], &r["params"]),
        (&json!("fastener"), &json!("store"), &json!({"name": "M5x16"}))
    );
    assert_eq!(r["placement"], at);
    assert!(!generate_request(&insert(None)).contains_key("placement"));
}

#[test]
fn a_generated_shape_is_one_import_feature_naming_its_plugin_and_spec() {
    let mut doc = Map::new();
    doc.insert("features".into(), json!([{"id": "f1", "type": "extrude"}]));
    let at = json!({"origin": [0.0, 0.0, 5.0], "zAxis": [0.0, 0.0, 1.0]});
    let reply = json!({"geom": "h1", "solid": true}).as_object().unwrap().clone();
    let id = insert_generated(&mut doc, "Test.Probe", "M5x16", &insert(Some(at.clone())), &reply).unwrap();
    let f = doc["features"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(f["id"], json!(id));
    assert_ne!(id, "f1");
    assert_eq!(
        (&f["type"], &f["format"], &f["name"], &f["geom"]),
        (&json!("import"), &json!("brep"), &json!("M5x16"), &json!("h1"))
    );
    assert_eq!(
        f["generatedBy"],
        json!({"plugin": "Test.Probe", "generator": "fastener", "spec": {"name": "M5x16"}, "placement": at})
    );
    let empty = json!({"geom": null}).as_object().unwrap().clone();
    let before = doc.clone();
    assert!(insert_generated(&mut doc, "Test.Probe", "M5x16", &insert(None), &empty).is_err());
    assert_eq!(doc, before, "no geometry leaves the document as it was");
}

#[test]
fn a_package_command_never_takes_an_id_the_app_or_a_native_registered() {
    assert!(may_claim(false, None, "FundaCAD.Screws"), "a free id");
    assert!(!may_claim(true, None, "FundaCAD.Screws"), "the native's fasteners stays the native's");
    assert!(may_claim(true, Some("fundacad.screws"), "FundaCAD.Screws"), "started again, it keeps its own");
    assert!(!may_claim(true, Some("Acme.Bolts"), "FundaCAD.Screws"), "another package's");
}

#[test]
fn a_package_a_native_carries_lends_its_engine_part_and_never_runs() {
    let manifest = crate::plugins::manifest::Manifest {
        id: "FundaCAD.Screws".into(),
        logic: Some("logic.wasm".into()),
        ..Default::default()
    };
    let f =
        |native| crate::plugins::Found { manifest: manifest.clone(), dir: None, native, problem: None, shipped: true };
    let off = std::collections::BTreeSet::new();
    assert!(runs(&f(false), &off, false));
    assert!(!runs(&f(true), &off, false), "both would claim fasteners");
    assert!(!runs(&f(false), &off, true), "safe mode");
    for id in ["FundaCAD.Screws", "fundacad.screws"] {
        assert!(!runs(&f(false), &std::collections::BTreeSet::from([id.to_owned()]), false), "{id} is switched off");
    }
}

#[test]
fn a_step_is_described_by_the_package_the_engine_builds_it_with() {
    const TY: &str = "describedbyone";
    let root = std::env::temp_dir().join(format!("funda-described-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let found: Vec<_> = [("A.One", 9), ("B.Two", 9), ("C.First", 3)]
        .map(|(id, at)| {
            let dir = root.join(id);
            std::fs::create_dir_all(dir.join("ui")).unwrap();
            std::fs::write(dir.join("installed.json"), json!({"installedAt": at}).to_string()).unwrap();
            let row = json!({"type": "toggle", "id": "t", "field": id, "label": "t"});
            let form = json!({"type": "column", "id": "n", "label": "n", "children": [row]});
            std::fs::write(dir.join(format!("ui/{TY}.json")), form.to_string()).unwrap();
            let manifest = crate::plugins::manifest::Manifest {
                id: id.into(),
                feature_types: vec![TY.into()],
                ..Default::default()
            };
            crate::plugins::Found { manifest, dir: Some(dir), native: false, problem: None, shipped: false }
        })
        .into();
    let app = gpui::TestAppContext::single();
    let shown = |found: &[crate::plugins::Found], off: &[&str]| {
        let off = off.iter().map(|id| id.to_string()).collect();
        app.update(|cx| super::sync(&mut found.to_vec(), &off, cx));
        crate::plugins::forms::kind(TY).map(|k| k.toggles[0].field)
    };
    assert_eq!(shown(&found, &[]), Some("C.First"), "the one installed first");
    assert_eq!(shown(&found, &["C.First"]), Some("A.One"));
    assert_eq!(shown(&found[..2], &["B.Two"]), Some("A.One"));
    assert_eq!(shown(&found[..2], &["a.one"]), Some("B.Two"));
    assert_eq!(shown(&found[1..2], &["B.Two"]), Some("B.Two"), "a lone one keeps its words while it is off");
    assert_eq!(shown(&[], &[]), None);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_body_is_the_plugins_only_when_its_import_feature_names_the_plugin() {
    let doc = json!({"features": [
        {"id": "f1", "type": "extrude"},
        {"id": "f2", "type": "import", "generatedBy": {"plugin": "Other.One", "spec": {}}},
        {"id": "f3", "type": "import", "generatedBy": {"plugin": "test.probe", "spec": {}}},
        {"id": "f4", "type": "extrude", "generatedBy": {"plugin": "Test.Probe"}}
    ]});
    let doc = doc.as_object().unwrap();
    let owners = |o: &[&str]| o.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(super::generated_by(doc, &owners(&["f1", "f3"]), "Test.Probe"), Some("f3".into()));
    assert_eq!(super::generated_by(doc, &owners(&["f2"]), "Test.Probe"), None, "another plugin's");
    assert_eq!(super::generated_by(doc, &owners(&["f4"]), "Test.Probe"), None, "not an import");
    assert_eq!(super::generated_by(doc, &owners(&["f9"]), "Test.Probe"), None);
}

#[test]
fn a_replace_swaps_only_the_plugins_own_shape_and_keeps_where_it_stands() {
    let at = json!({"origin": [0.0, 5.0, 0.0], "zAxis": [0.0, 1.0, 0.0]});
    let mut doc = json!({"features": [
        {"id": "f2", "type": "import", "name": "M5x16", "geom": "h1",
         "generatedBy": {"plugin": "Test.Probe", "generator": "fastener", "spec": {"name": "M5x16"}}},
        {"id": "f3", "type": "import", "geom": "h2", "generatedBy": {"plugin": "Other.One"}},
        {"id": "f4", "type": "extrude", "generatedBy": {"plugin": "Test.Probe"}}
    ]})
    .as_object()
    .unwrap()
    .clone();
    let reply = json!({"geom": "h9", "solid": true}).as_object().unwrap().clone();
    let mut ins = insert(Some(at.clone()));
    ins.replaces = Some("f2".into());
    assert_eq!(super::replace_generated(&mut doc, "Test.Probe", "f2", &ins, &reply), Ok("f2".into()));
    let f = &doc["features"][0];
    assert_eq!((&f["geom"], &f["name"], &f["generatedBy"]["placement"]), (&json!("h9"), &json!("M5x16"), &at));
    assert_eq!(super::placed_at(&doc, "f2").map(|p| p.origin.y), Some(5.0));
    let before = doc.clone();
    for id in ["f3", "f4", "f9"] {
        assert!(super::replace_generated(&mut doc, "Test.Probe", id, &ins, &reply).is_err(), "{id}");
    }
    let empty = json!({"geom": null}).as_object().unwrap().clone();
    assert!(super::replace_generated(&mut doc, "Test.Probe", "f2", &ins, &empty).is_err());
    assert_eq!(doc, before, "a refused replace leaves the document as it was");
}

#[test]
fn a_package_holds_the_view_for_its_type_only_while_it_runs() {
    let r = Rc::new(running());
    assert!(!super::super::view_hook::handles("probetype"));
    super::super::view_hook::add(&r, "probetype", false);
    assert!(super::super::view_hook::handles("probetype"));
    assert!(!super::super::view_hook::handles("other"));
    r.stop();
    assert!(!super::super::view_hook::handles("probetype"), "a stopped package reopens nothing");
}

#[test]
fn a_plugin_reads_back_only_what_it_keeps_in_the_document() {
    let mut doc = params(5.);
    let before = doc.clone();
    set_doc_data(&mut doc, "A.One", Some(json!({"n": 1}))).unwrap();
    set_doc_data(&mut doc, "A.Two", Some(json!([2]))).unwrap();
    assert_eq!(doc["pluginData"], json!({"A.One": {"n": 1}, "A.Two": [2]}));
    let snapshot = Snapshot { doc: Some(doc.clone()), ..Default::default() };
    let mut broker = OpenDocument(Arc::new(Mutex::new(snapshot)));
    assert_eq!(broker.doc_data("A.One").unwrap().as_deref(), Some(r#"{"n":1}"#));
    assert_eq!(broker.doc_data("A.Three").unwrap(), None);
    set_doc_data(&mut doc, "A.One", None).unwrap();
    set_doc_data(&mut doc, "A.Two", None).unwrap();
    assert_eq!(doc, before, "nothing kept leaves no empty field behind");
    doc.insert("pluginData".into(), json!(3));
    assert!(set_doc_data(&mut doc, "A.One", None).is_err());
}

/// Runs the probe as a package named Test.Probe whose manifest asks for `keys`, and returns what stops it.
pub(crate) fn run_probe(keys: &[(&str, &str)], cx: &mut gpui::App) -> impl Fn(&mut gpui::App) {
    let mut r = running();
    let key = |(cmd, key): &(&str, &str)| (format!("Test.Probe.{cmd}"), super::Combo::parse(key).unwrap());
    r.keys = keys.iter().map(key).collect();
    let r = Rc::new(r);
    cx.set_global(super::Packages(vec![r.clone()]));
    super::apply(&r, r.take_outbox(), cx);
    |cx| super::stop("Test.Probe", cx)
}

#[test]
fn a_packages_command_runs_on_the_key_its_manifest_asks_for_until_it_stops() {
    let mut app = gpui::TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    cx.update(|_, cx| {
        crate::commands::bind(cx);
        let stop = run_probe(&[("probe.count", "Ctrl+Shift+J")], cx);
        let key = |cx: &gpui::App| crate::commands::hint(cx, "Test.Probe.probe.count").map(|k| k.to_string());
        assert_eq!(key(cx), Some(crate::commands::keys::shown("Ctrl+Shift+J")));
        stop(cx);
        assert_eq!(key(cx), None);
    });
}

#[test]
fn a_plugin_that_stops_on_a_failed_call_gives_up_its_key() {
    let mut app = gpui::TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    cx.update(|_, cx| {
        crate::commands::bind(cx);
        let _stop = run_probe(&[("probe.count", "Ctrl+Shift+J")], cx);
        let key = |cx: &gpui::App| crate::commands::hint(cx, "Test.Probe.probe.count");
        assert!(key(cx).is_some());
        let r = super::running(cx, "Test.Probe").unwrap();
        super::send(&r, Event::Command("then-spin:param-set".into()), cx);
        assert!(r.stopped());
        assert_eq!(key(cx), None);
    });
}
