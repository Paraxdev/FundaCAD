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
        hosts: Vec::new(),
        ledger: Default::default(),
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
    let kids = t["children"].as_array()?;
    kids.iter().find_map(|n| if n["id"] == id { Some(n) } else { node(n, id) })
}

fn told(l: &mut Logic, node: &str, action: &str, value: Value) {
    let e = UiEvent { surface: "library".into(), node: node.into(), action: action.into(), value: value.to_string() };
    l.on_event(&Event::Ui(e)).unwrap();
}

fn pick(l: &mut Logic, node: &str, value: &str) {
    told(l, node, "change", json!(value));
}

fn select(l: &mut Logic, row: &str) {
    let (family, _) = row.split_once('|').unwrap();
    told(l, &format!("sizes:{family}"), "select", json!(row));
}

fn size_lists(t: &Value) -> Vec<&Value> {
    let kids = node(t, "list").unwrap()["children"].as_array().unwrap();
    kids.iter().filter(|n| n["type"] == "list").collect()
}

/// Every row the list offers, as `family|size`.
fn offered(t: &Value) -> Vec<String> {
    let items = size_lists(t).into_iter().flat_map(|n| n["items"].as_array().unwrap());
    items.map(|i| i["id"].as_str().unwrap().to_owned()).collect()
}

fn selected(t: &Value) -> Option<String> {
    size_lists(t).iter().find_map(|n| Some(n["selected"].as_str()?.to_owned()))
}

fn found(l: &mut Logic, typed: &str) -> Vec<String> {
    pick(l, "search", typed);
    offered(&tree(l))
}

fn named(l: &mut Logic) -> String {
    node(&tree(l), "name").unwrap()["text"].as_str().unwrap().to_owned()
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
    let ids: Vec<&str> = t["children"].as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap()).collect();
    assert_eq!(
        ids,
        ["preview", "name", "sizes", "cut", "thread", "insert", "search", "category", "list"],
        "the part and its button stay above the list that scrolls"
    );
    let insert = node(&t, "insert").unwrap();
    assert!(insert["enabled"] == true && insert["place"] == true);
    assert_eq!(node(&t, "list").unwrap()["scroll"], true);
}

#[test]
fn a_row_of_the_list_is_what_the_panel_shows_and_keeps_what_fits() {
    let mut l = load(&["document.read", "document.write"], None);
    select(&mut l, "iso4762|M8");
    pick(&mut l, "length", "40");
    assert_eq!(named(&mut l), "ISO 4762 M8x40");
    let t = tree(&mut l);
    assert_eq!(selected(&t).as_deref(), Some("iso4762|M8"));
    assert_eq!(size_lists(&t).iter().filter(|n| n.get("selected").is_some()).count(), 1);
    pick(&mut l, "category", "Bolts");
    let t = tree(&mut l);
    assert!(selected(&t).unwrap().ends_with("|M8"), "the size stays across kinds, {:?}", selected(&t));
    let before = named(&mut l);
    select(&mut l, "iso4762|M999");
    select(&mut l, "nope|M8");
    assert_eq!(named(&mut l), before, "an unknown row changes nothing");
}

#[test]
fn a_search_finds_sizes_standards_and_words_in_both_languages() {
    let mut l = load(&["document.read", "document.write"], None);
    let kind = node(&tree(&mut l), "category").unwrap()["value"].clone();
    let all = found(&mut l, "m4");
    assert!(all.len() > 5 && all.iter().all(|r| r.ends_with("|M4")), "{all:?}");
    assert_eq!(node(&tree(&mut l), "category").unwrap()["value"], "", "a search looks in every kind");
    for typed in ["iso 7380", "ISO7380", "7380"] {
        let rows = found(&mut l, typed);
        assert!(!rows.is_empty() && rows.iter().all(|r| r.starts_with("iso7380")), "{typed}: {rows:?}");
    }
    let long = found(&mut l, "M4x20");
    assert!(!long.is_empty() && long.len() < all.len(), "only what comes 20 long");
    let ten = found(&mut l, "#10");
    assert!(!ten.is_empty() && ten.iter().all(|r| r.ends_with("|#10")), "{ten:?}");
    assert!(found(&mut l, "socket m5").contains(&"iso4762|M5".to_owned()));
    assert!(found(&mut l, "nothing such").is_empty());
    assert_eq!(node(&tree(&mut l), "none").unwrap()["text"], "panel.noMatches");
    assert!(node(&tree(&mut l), "insert").is_some(), "the chosen part stays");
    pick(&mut l, "search", "");
    assert_eq!(node(&tree(&mut l), "category").unwrap()["value"], kind, "the kind from before is back");

    let mut l = load(&["document.read"], None);
    l.activate("de").unwrap();
    for typed in ["mutter m5", "nut m5"] {
        assert!(found(&mut l, typed).contains(&"iso4032|M5".to_owned()), "{typed}");
    }
}

#[test]
fn a_row_found_by_its_length_or_pitch_comes_in_it() {
    let mut l = load(&["document.read", "document.write"], None);
    pick(&mut l, "search", "iso4762 M4x20");
    select(&mut l, "iso4762|M4");
    assert_eq!(named(&mut l), "ISO 4762 M4x20");
    pick(&mut l, "search", "M8x1");
    let row = offered(&tree(&mut l)).into_iter().next().expect("a fine thread is offered");
    select(&mut l, &row);
    let shape = node(&tree(&mut l), "preview").unwrap().clone();
    assert_eq!(shape["params"]["thread"]["pitch"], 1.0, "{row}");
}

#[test]
fn the_preview_is_the_plain_part_with_its_thread_drawn_on() {
    let mut l = load(&["document.read", "document.write"], None);
    select(&mut l, "iso4762|M6");
    pick(&mut l, "length", "50");
    let plain = node(&tree(&mut l), "preview").unwrap().clone();
    let thread = &plain["threads"][0];
    assert_eq!((&thread["diameter"], &thread["pitch"], &thread["left"]), (&json!(6.0), &json!(1.0), &json!(false)));
    assert_eq!(thread["from"], -50.0);
    let to = thread["to"].as_f64().unwrap();
    assert!((-49.0..0.0).contains(&to), "the shank stays plain, {to}");
    assert!(node(&tree(&mut l), "hand").is_none());
    pick(&mut l, "thread", "modelled");
    pick(&mut l, "hand", "left");
    let modelled = node(&tree(&mut l), "preview").unwrap().clone();
    assert_eq!(modelled["params"]["thread"]["modelled"], false, "the still never waits for a cut helix");
    assert_eq!(modelled["threads"][0]["left"], true);
    let mut l = load(&["document.read", "document.write"], None);
    pick(&mut l, "category", "Washers");
    assert_eq!(node(&tree(&mut l), "preview").unwrap()["threads"], json!([]));
    assert!(node(&tree(&mut l), "thread").is_none());
}

#[test]
fn every_kind_at_once_still_fits_a_tree() {
    let mut l = load(&["document.read", "document.write"], None);
    pick(&mut l, "category", "");
    let rows = offered(&tree(&mut l));
    let want: usize = native::families().iter().map(|f| native::sizes(f).len()).sum();
    assert_eq!(rows.len(), want);
}

#[test]
fn insert_sends_the_spec_the_native_expands_and_waits_for_its_reply() {
    let cases: &[(&str, &[(&str, &str)])] = &[
        ("Socket screws", &[]),
        ("Bolts", &[("row", "M8"), ("pitch", "1")]),
        ("Nuts", &[("row", "M5")]),
        ("Machine screws", &[("thread", "modelled")]),
    ];
    for (category, picks) in cases {
        let mut l = load(&["document.read", "document.write"], None);
        pick(&mut l, "category", category);
        for (n, v) in *picks {
            if *n != "row" {
                pick(&mut l, n, v);
                continue;
            }
            let row = offered(&tree(&mut l)).into_iter().find(|r| r.ends_with(&format!("|{v}"))).unwrap();
            select(&mut l, &row);
        }
        let t = tree(&mut l);
        let row = selected(&t).unwrap();
        let (family, size) = row.split_once('|').unwrap();
        let choice = ItemChoice {
            family: family.into(),
            size: size.into(),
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
    l.take_outbox();
    let row = json!({"placement": at.clone(), "item": "iso4032|M10"});
    told(&mut l, "sizes:iso4032", "drop", row);
    let out = l.take_outbox();
    assert_eq!(out.inserts.len(), 1, "a row dragged from the list lands as itself");
    assert_eq!((out.inserts[0].label.as_str(), &out.inserts[0].placement), (named(&mut l).as_str(), &Some(at.clone())));
    assert_eq!(out.inserts[0].params["thread"]["designation"], "M10");
    l.on_event(&Event::Reply(Reply { request: out.inserts[0].request, ok: true, body: "f3".into() })).unwrap();
    pick(&mut l, "search", "iso4762 M4x20");
    select(&mut l, "iso4762|M4");
    pick(&mut l, "length", "30");
    l.take_outbox();
    told(&mut l, "sizes:iso4762", "drop", json!({"placement": at.clone(), "item": "iso4762|M4"}));
    assert_eq!(l.take_outbox().inserts[0].label, "ISO 4762 M4x30", "the length it was given stands over the search");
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
