use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::catalogue::{self as native, ItemChoice};
use crate::plugins::logic::{Broker, Event, Logic, Reply, Setup, UiEvent};

#[path = "../../../../../plugins/FundaCAD.Screws/logic-rs/src/catalogue.rs"]
#[allow(dead_code)]
mod guest;

fn package() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.Screws")
}

fn guest_catalogue() -> guest::Catalogue {
    let read = |n: &str| std::fs::read(package().join("assets/catalogue").join(n)).unwrap();
    guest::Catalogue::read(&read("metric.json"), &read("inch.json"), &read("threads.json")).unwrap()
}

#[test]
fn the_guest_catalogue_expands_every_choice_as_the_native_does() {
    let g = guest_catalogue();
    let mut checked = 0;
    for f in native::families() {
        let id = native::family_id(f);
        let gf = g.family(id).unwrap();
        for size in native::sizes(f) {
            assert_eq!(native::lengths(f, size), guest::lengths(&g, gf, size), "{id} {size}");
            assert_eq!(native::pitches(f, size), guest::pitches(&g, gf, size), "{id} {size}");
            let mut lengths: Vec<Option<f64>> = native::lengths(f, size).into_iter().map(Some).collect();
            lengths.push(None);
            let mut pitches: Vec<Option<f64>> = native::pitches(f, size).into_iter().map(Some).collect();
            pitches.push(None);
            let mut drives: Vec<Option<String>> = native::drives(f).into_iter().map(Some).collect();
            drives.push(None);
            for length in &lengths {
                for pitch in &pitches {
                    for drive in &drives {
                        for (modelled, left) in [(false, false), (true, true)] {
                            let c = ItemChoice {
                                family: id.into(),
                                size: size.into(),
                                length: *length,
                                drive: drive.clone(),
                                pitch: *pitch,
                                modelled,
                                left,
                            };
                            let gc = guest::ItemChoice {
                                family: c.family.clone(),
                                size: c.size.clone(),
                                length: c.length,
                                drive: c.drive.clone(),
                                pitch: c.pitch,
                                modelled,
                                left,
                            };
                            assert_eq!(native::expand(&c), guest::expand(&g, &gc), "{c:?}");
                            checked += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 1000, "{checked} choices");
    assert!(guest::expand(&g, &guest::ItemChoice { family: "nope".into(), ..Default::default() }).is_err());
}

#[test]
fn standard_thread_starts_from_the_package_only_with_document_grants() {
    let command = crate::tools::thread::standard::COMMAND;
    assert_eq!(crate::plugins::command_id(super::ID, command), command);
    let mut guest = load(&["document.read", "document.write"], None);
    guest.on_event(&Event::Command("fasteners".into())).unwrap();
    guest.take_outbox();
    guest.on_event(&Event::Command(command.into())).unwrap();
    let out = guest.take_outbox();
    assert_eq!(out.tools, [command]);
    assert_eq!(out.panel, Some(("library".into(), false)));
    for grant in ["document.read", "document.write"] {
        let mut restricted = load(&[grant], None);
        restricted.on_event(&Event::Command(command.into())).unwrap();
        assert!(restricted.take_outbox().tools.is_empty());
    }
}

/// Builds plugins/FundaCAD.Screws/logic-rs for wasm32-wasip2 once per test run.
pub fn screws_logic() -> &'static [u8] {
    static WASM: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    WASM.get_or_init(|| {
        let dir = package().join("logic-rs");
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join("target"))
            .join("screws-logic");
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let status = std::process::Command::new(cargo)
            .args(["build", "--locked", "--release", "--target", "wasm32-wasip2", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", &target)
            .status()
            .expect("cargo runs");
        assert!(status.success(), "the screws logic builds (needs rustup target add wasm32-wasip2)");
        std::fs::read(target.join("wasm32-wasip2").join("release").join("screws_logic.wasm")).unwrap()
    })
}

struct Picked(Option<Value>, Value);

impl Broker for Picked {
    fn doc_read(&mut self) -> Result<String, String> {
        Ok(self.1.to_string())
    }
    fn param_get(&mut self, _: &str) -> Result<String, String> {
        Err("none".into())
    }
    fn selection_get(&mut self) -> Result<String, String> {
        Ok("[]".into())
    }
    fn selection_placement(&mut self) -> Result<Option<String>, String> {
        Ok(self.0.as_ref().map(Value::to_string))
    }
}

fn load(grants: &[&str], placement: Option<Value>) -> Logic {
    load_with(grants, placement, json!({}))
}

fn load_with(grants: &[&str], placement: Option<Value>, doc: Value) -> Logic {
    let setup = Setup {
        id: super::ID.into(),
        grants: grants.iter().map(|g| g.to_string()).collect(),
        assets: Some(package().join("assets")),
        settings: None,
        broker: Box::new(Picked(placement, doc)),
        generators: BTreeSet::from(["fastener".to_owned()]),
    };
    let mut l = Logic::load(screws_logic(), setup).unwrap();
    l.activate("en").unwrap();
    l
}

fn tree(l: &mut Logic) -> Value {
    let raw = l.render("library").unwrap();
    crate::plugins::ui_tree::parse(&raw).unwrap_or_else(|e| panic!("the library tree reads: {e}"));
    serde_json::from_str(&raw).unwrap()
}

fn node<'a>(t: &'a Value, id: &str) -> Option<&'a Value> {
    t["children"].as_array().unwrap().iter().find(|n| n["id"] == id)
}

fn pick(l: &mut Logic, node: &str, value: &str) {
    let e = UiEvent {
        surface: "library".into(),
        node: node.into(),
        action: "change".into(),
        value: json!(value).to_string(),
    };
    l.on_event(&Event::Ui(e)).unwrap();
}

fn press(l: &mut Logic) {
    let e = UiEvent { surface: "library".into(), node: "insert".into(), action: "press".into(), value: "null".into() };
    l.on_event(&Event::Ui(e)).unwrap();
}

#[test]
fn the_command_toggles_the_library_panel_and_its_tree_reads() {
    let mut l = load(&["document.read", "document.write"], None);
    assert_eq!(
        l.take_outbox().commands,
        [
            ("fasteners".to_owned(), "panel.title".to_owned()),
            ("standard-thread".to_owned(), "tool.standardThread".to_owned())
        ]
    );
    let id = crate::plugins::command_id(super::ID, "fasteners");
    assert_eq!(id, "fasteners", "the palette id stays the native one");
    l.on_event(&Event::Command("fasteners".into())).unwrap();
    assert_eq!(l.take_outbox().panel, Some(("library".to_owned(), true)));
    l.on_event(&Event::Command("fasteners".into())).unwrap();
    assert_eq!(l.take_outbox().panel, Some(("library".to_owned(), false)));
    let t = tree(&mut l);
    assert_eq!(t["label"], "panel.title");
    assert_eq!(node(&t, "category").unwrap()["value"], native::CATEGORY_ORDER[0]);
    assert!(node(&t, "spec").is_some() && node(&t, "insert").unwrap()["enabled"] == true);
    let captioned: Vec<&str> = t["children"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["type"] == "choice" && n["caption"] != false)
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    assert_eq!(captioned, ["length"], "as the native, only Length is captioned");
}

#[test]
fn insert_sends_the_spec_the_native_expands_and_waits_for_its_reply() {
    let cases: &[(&str, &[(&str, &str)])] = &[
        ("Socket screws", &[]),
        ("Bolts", &[("size", "M8"), ("pitch", "1")]),
        ("Nuts", &[("size", "M5")]),
        ("Machine screws", &[("thread", "modelled")]),
    ];
    for (category, picks) in cases {
        let mut l = load(&["document.read", "document.write"], None);
        pick(&mut l, "category", category);
        for (n, v) in *picks {
            pick(&mut l, n, v);
        }
        let t = tree(&mut l);
        let choice = ItemChoice {
            family: node(&t, "family").unwrap()["value"].as_str().unwrap().into(),
            size: node(&t, "size").unwrap()["value"].as_str().unwrap().into(),
            length: node(&t, "length").and_then(|n| n["value"].as_str()?.parse().ok()),
            drive: node(&t, "drive").and_then(|n| Some(n["value"].as_str()?.to_owned())),
            pitch: node(&t, "pitch").and_then(|n| n["value"].as_str()?.parse().ok()),
            modelled: node(&t, "thread").unwrap()["value"] == "modelled",
            left: false,
        };
        let want = native::expand(&choice).unwrap();
        assert_eq!(node(&t, "name").unwrap()["text"], want["name"]);
        l.take_outbox();
        press(&mut l);
        let out = l.take_outbox();
        assert_eq!(out.inserts.len(), 1, "{category}");
        let ins = &out.inserts[0];
        assert_eq!((ins.generator.as_str(), &ins.params), ("fastener", &want), "{category} {picks:?}");
        assert_eq!(ins.label, want["name"].as_str().unwrap(), "the feature and its step are named by the spec");
        assert_eq!(ins.placement, Some(json!({"origin": [0, 0, 0], "zAxis": [0, 0, 1]})));
        assert_eq!(node(&tree(&mut l), "insert").unwrap()["enabled"], false, "busy until the reply");
        press(&mut l);
        assert!(l.take_outbox().inserts.is_empty(), "a second press waits");
        l.on_event(&Event::Reply(Reply { request: ins.request, ok: true, body: "f9".into() })).unwrap();
        assert_eq!(node(&tree(&mut l), "insert").unwrap()["enabled"], true);
    }
}

#[test]
fn a_fastener_stands_on_the_picked_face_only_with_document_read() {
    let face = json!({"origin": [1.5, 2.0, 3.0], "zAxis": [0.0, 1.0, 0.0]});
    let mut l = load(&["document.read", "document.write"], Some(face.clone()));
    press(&mut l);
    assert_eq!(l.take_outbox().inserts[0].placement, Some(face.clone()));
    let mut l = load(&["document.write"], Some(face));
    press(&mut l);
    assert_eq!(l.take_outbox().inserts[0].placement, Some(json!({"origin": [0, 0, 0], "zAxis": [0, 0, 1]})));
}

#[test]
fn no_open_document_is_said_and_frees_the_button() {
    let mut l = load(&["document.read", "document.write"], None);
    press(&mut l);
    let request = l.take_outbox().inserts[0].request;
    l.on_event(&Event::Reply(Reply { request, ok: false, body: "no document is open".into() })).unwrap();
    let notes = l.take_outbox().notes;
    assert_eq!(notes.len(), 1);
    assert!(notes[0].key == "insert.openDocumentFirst" && notes[0].error);
    assert_eq!(node(&tree(&mut l), "insert").unwrap()["enabled"], true);
}

#[test]
fn the_reply_is_said_in_the_native_wording_and_a_cancel_is_not() {
    let strings = crate::plugins::ui_tree::Strings::read(&package(), "en");
    let mut l = load(&["document.read", "document.write"], None);
    let name = node(&tree(&mut l), "name").unwrap()["text"].as_str().unwrap().to_owned();
    for (ok, body, want) in [
        (true, "f9", Some((format!("Inserted {name}"), false))),
        (false, "the thread is too coarse", Some((format!("Could not insert {name}: the thread is too coarse"), true))),
        (false, "cancelled", None),
    ] {
        l.take_outbox();
        press(&mut l);
        let request = l.take_outbox().inserts[0].request;
        l.on_event(&Event::Reply(Reply { request, ok, body: body.into() })).unwrap();
        let said: Vec<(String, bool)> =
            l.take_outbox().notes.iter().map(|n| (strings.fill(&n.key, &n.args), n.error)).collect();
        assert_eq!(said, want.into_iter().collect::<Vec<_>>(), "{body}");
    }
}

fn drop_at(l: &mut Logic, value: Value) {
    let e =
        UiEvent { surface: "library".into(), node: "insert".into(), action: "drop".into(), value: value.to_string() };
    l.on_event(&Event::Ui(e)).unwrap();
}

#[test]
fn a_fastener_dragged_onto_the_view_stands_where_it_landed_and_off_a_face_says_so() {
    let mut l = load(&["document.read", "document.write"], None);
    let t = tree(&mut l);
    let insert = node(&t, "insert").unwrap();
    assert_eq!((&insert["drag"], &insert["dragLabel"]), (&json!(true), &node(&t, "name").unwrap()["text"]));
    l.take_outbox();
    let at = json!({"origin": [4.0, 0.0, 2.5], "zAxis": [1.0, 0.0, 0.0]});
    drop_at(&mut l, json!({"placement": at.clone()}));
    let out = l.take_outbox();
    assert_eq!(out.inserts.len(), 1);
    assert_eq!(out.inserts[0].placement, Some(at.clone()));
    l.on_event(&Event::Reply(Reply { request: out.inserts[0].request, ok: true, body: "f2".into() })).unwrap();
    l.take_outbox();
    drop_at(&mut l, json!({"placement": null}));
    let out = l.take_outbox();
    assert!(out.inserts.is_empty());
    assert_eq!(out.notes.len(), 1);
    assert!(out.notes[0].key == "place.dropHint" && !out.notes[0].error);
    let mut l = load(&["document.read"], None);
    drop_at(&mut l, json!({"placement": at}));
    let notes = l.take_outbox().notes;
    assert!(notes.iter().any(|n| n.key == "insert.couldNotWhy" && n.error), "without document.write: {notes:?}");
}

fn menu(l: &mut Logic, feature: &str) {
    let e =
        UiEvent { surface: "".into(), node: "specs".into(), action: "menu".into(), value: json!(feature).to_string() };
    l.on_event(&Event::Ui(e)).unwrap();
}

#[test]
fn the_fastener_specs_row_opens_the_panel_on_the_spec_the_body_was_made_from() {
    let spec = native::expand(&ItemChoice {
        family: "iso4762".into(),
        size: "M6".into(),
        length: Some(20.0),
        ..Default::default()
    })
    .unwrap();
    let doc = json!({"features": [{"id": "f4", "type": "import", "generatedBy": {"plugin": super::ID, "spec": spec}}]});
    let mut l = load_with(&["document.read", "document.write"], None, doc.clone());
    assert_eq!(l.take_outbox().menus, [("specs".to_owned(), "context.fastenerSpecs".to_owned())]);
    menu(&mut l, "f4");
    assert_eq!(l.take_outbox().panel, Some(("library".to_owned(), true)));
    let t = tree(&mut l);
    assert_eq!(node(&t, "name").unwrap()["text"], spec["name"]);
    assert!(node(&t, "insert").is_none() && node(&t, "spec").is_some());
    let e =
        UiEvent { surface: "library".into(), node: "catalogue".into(), action: "press".into(), value: "null".into() };
    l.on_event(&Event::Ui(e)).unwrap();
    assert!(node(&tree(&mut l), "insert").is_some(), "back to the catalogue");
    menu(&mut l, "f9");
    assert_eq!(l.take_outbox().panel, None, "a feature no longer there opens nothing");
    let mut l = load_with(&["document.write"], None, doc);
    assert!(l.take_outbox().menus.is_empty(), "without document.read there is no row");
    menu(&mut l, "f4");
    assert_eq!(l.take_outbox().panel, None);
}

fn move_to(l: &mut Logic, feature: &str, at: Value) {
    let value = json!({"feature": feature, "placement": at}).to_string();
    l.on_event(&Event::Ui(UiEvent { surface: "".into(), node: "".into(), action: "move".into(), value })).unwrap();
}

#[test]
fn a_placed_fastener_dragged_elsewhere_is_made_again_there_as_one_move() {
    let strings = crate::plugins::ui_tree::Strings::read(&package(), "en");
    let spec = native::expand(&ItemChoice {
        family: "iso4762".into(),
        size: "M6".into(),
        length: Some(20.0),
        ..Default::default()
    })
    .unwrap();
    let doc = json!({"features": [{"id": "f4", "type": "import", "name": spec["name"], "generatedBy": {"plugin": super::ID, "spec": spec}}]});
    let mut l = load_with(&["document.read", "document.write"], None, doc.clone());
    assert!(l.take_outbox().mover);
    let at = json!({"origin": [0.0, 0.0, 9.0], "zAxis": [0.0, 0.0, 1.0]});
    move_to(&mut l, "f4", at.clone());
    let out = l.take_outbox();
    assert_eq!(out.inserts.len(), 1);
    let ins = &out.inserts[0];
    assert_eq!((ins.replaces.as_deref(), &ins.params, &ins.placement), (Some("f4"), &spec, &Some(at.clone())));
    assert_eq!(strings.fill(&ins.label, &[("name".into(), "M6x20".into())]), "Move M6x20");
    l.on_event(&Event::Reply(Reply { request: ins.request, ok: true, body: "f4".into() })).unwrap();
    let said: Vec<String> = l.take_outbox().notes.iter().map(|n| strings.fill(&n.key, &n.args)).collect();
    assert_eq!(said, [format!("Moved {}", spec["name"].as_str().unwrap())]);
    move_to(&mut l, "f4", Value::Null);
    let out = l.take_outbox();
    assert!(out.inserts.is_empty() && out.notes[0].key == "place.dropHint");
    let mut l = load_with(&["document.read"], None, doc);
    assert!(!l.take_outbox().mover, "without document.write nothing moves");
    move_to(&mut l, "f4", at);
    let notes = l.take_outbox().notes;
    assert!(notes.iter().any(|n| n.key == "place.couldNotWhy" && n.error), "{notes:?}");
}
