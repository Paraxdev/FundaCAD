//! The built logic driven through the host's calls: what it writes, shows and saves.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::plugins::forms;
use crate::plugins::logic::{Broker, Event, Logic, Outbox, Setup, UiEvent};
use crate::plugins::ui_tree::{self, Kind, Node, Strings};

fn package() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.Gears")
}

/// Builds plugins/FundaCAD.Gears/logic-rs for wasm32-wasip2 once per test run.
fn gears_logic() -> &'static [u8] {
    static WASM: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    WASM.get_or_init(|| {
        let dir = package().join("logic-rs");
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join("target"))
            .join("gears-logic");
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let status = std::process::Command::new(cargo)
            .args(["build", "--locked", "--release", "--target", "wasm32-wasip2", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", &target)
            .status()
            .expect("cargo runs");
        assert!(status.success(), "the gears logic builds (needs rustup target add wasm32-wasip2)");
        std::fs::read(target.join("wasm32-wasip2").join("release").join("gears_logic.wasm")).unwrap()
    })
}

/// A document holding `steps`, a gear's tool running on it.
struct Steps(Vec<&'static str>);

impl Broker for Steps {
    fn doc_read(&mut self) -> Result<String, String> {
        let steps: Vec<Value> = self.0.iter().map(|id| json!({"id": id, "type": "gear"})).collect();
        Ok(json!({ "features": steps }).to_string())
    }
    fn param_get(&mut self, _: &str) -> Result<String, String> {
        Err("none".into())
    }
    fn selection_get(&mut self) -> Result<String, String> {
        Ok("[]".into())
    }
    fn tool(&mut self) -> Option<Option<String>> {
        Some(Some("gear".into()))
    }
}

fn load(steps: &[&'static str], lang: &str) -> (Logic, Outbox) {
    let setup = Setup {
        id: "FundaCAD.Gears".into(),
        grants: ["document.read", "document.write"].map(str::to_owned).into(),
        assets: None,
        settings: None,
        broker: Box::new(Steps(steps.to_vec())),
        generators: Default::default(),
    };
    let mut l = Logic::load(gears_logic(), setup).unwrap();
    l.activate(lang).unwrap();
    let out = l.take_outbox();
    (l, out)
}

fn ui(l: &mut Logic, surface: &str, node: &str, action: &str, value: Value) -> Outbox {
    let e = UiEvent { surface: surface.into(), node: node.into(), action: action.into(), value: value.to_string() };
    l.on_event(&Event::Ui(e)).unwrap();
    l.take_outbox()
}

fn view(l: &mut Logic, action: &str, id: &str, values: &Value, params: Value) -> Outbox {
    ui(l, "view", "", action, json!({"feature": {"id": id, "values": values}, "params": params}))
}

/// The host's `start`: `first` for each run of the tool, `new` when it made the step.
fn start(l: &mut Logic, id: &str, first: bool, new: bool) -> Outbox {
    let feature = json!({"id": id, "values": values(json!({"teeth": 17}))});
    ui(l, "view", "", "start", json!({"feature": feature, "params": {}, "first": first, "new": new}))
}

fn command(l: &mut Logic) -> Outbox {
    l.on_event(&Event::Command("gear".into())).unwrap();
    l.take_outbox()
}

/// Each summary row as its label key and value, sections in the way they stand, a help line as its key.
pub(super) fn shown(n: &Node) -> Vec<(String, String)> {
    let mut out = Vec::new();
    match &n.kind {
        Kind::Summary { rows } => out.extend(rows.iter().map(|r| (r.label.clone(), r.value.clone()))),
        Kind::Help { text, .. } => out.push(("help".into(), text.clone())),
        Kind::Section { children, .. } | Kind::Column(children) => out.extend(children.iter().flat_map(shown)),
        _ => {}
    }
    out
}

fn panel(l: &mut Logic) -> Vec<(String, String)> {
    shown(&ui_tree::parse(&l.render("gear").unwrap()).unwrap())
}

fn rows(of: &[(&str, &str)]) -> Vec<(String, String)> {
    of.iter().map(|(a, b)| (format!("panel.{a}"), b.to_string())).collect()
}

fn values(more: Value) -> Value {
    let mut v = json!({"type": "gear", "module": 2, "teeth": 20, "backlash": 0.2, "boreClearance": 0.2, "lift": -3.5});
    v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    v
}

#[test]
fn it_offers_the_gear_tool_and_takes_its_view_without_hover() {
    let (mut l, out) = load(&[], "en");
    assert_eq!(out.commands, [("gear".to_owned(), "tool.gear".to_owned())]);
    assert_eq!(out.views, [("gear".to_owned(), false)]);
    assert_eq!(command(&mut l).tools, ["gear"]);
}

#[test]
fn the_panel_reads_the_pair_out_in_the_language_s_numbers() {
    let (mut l, _) = load(&[], "en");
    let mated = values(json!({"mate": true, "mateTeeth": "z2"}));
    let out = view(&mut l, "start", "g1", &mated, json!({"z2": 20.0}));
    assert_eq!(out.panel, Some(("gear".to_owned(), true)));
    assert_eq!(out.tool_edit, None);
    let wheel = |pitch: &str, tip: &str| rows(&[("pitch", pitch), ("outside", tip), ("shift", "0.00")]);
    let pair = |d: &str, a: Vec<_>, b: Vec<_>| [rows(&[("distance", d)]), a, b].concat();
    let small = || wheel("40.00 mm", "44.00 mm");
    assert_eq!(panel(&mut l), pair("40.00 mm", small(), small()));

    let out = view(&mut l, "values", "g1", &mated, json!({"z2": 30.0}));
    assert_eq!(out.invalidated.into_iter().collect::<Vec<_>>(), ["gear"]);
    assert_eq!(panel(&mut l), pair("50.00 mm", small(), wheel("60.00 mm", "64.00 mm")));

    l.on_event(&Event::LocaleChanged("fr".into())).unwrap();
    assert_eq!(panel(&mut l)[0], ("panel.distance".to_owned(), "50,00 mm".to_owned()));
}

#[test]
fn a_ring_reads_out_its_inside_and_its_rim_and_an_undercut_gear_its_shift() {
    let (mut l, _) = load(&[], "de");
    view(&mut l, "start", "g1", &values(json!({"gear": "ring", "teeth": 50, "rim": 4.25})), json!({}));
    assert_eq!(
        panel(&mut l),
        rows(&[("pitch", "100,00 mm"), ("inside", "96,00 mm"), ("outside", "113,50 mm"), ("shift", "0,00")])
    );
    view(&mut l, "values", "g1", &values(json!({"teeth": 10})), json!({}));
    let got = panel(&mut l);
    assert_eq!(got[0], ("panel.pitch".to_owned(), "20,00 mm".to_owned()));
    assert!(got[2].0 == "panel.shift" && got[2].1 != "0,00", "{got:?}");
}

#[test]
fn sizes_that_cannot_be_built_are_said_and_come_back() {
    let (mut l, _) = load(&[], "en");
    let help = [("help".to_owned(), "panel.unbuilt".to_owned())];
    view(&mut l, "start", "g1", &values(json!({"module": -2})), json!({}));
    assert_eq!(panel(&mut l), help);
    view(&mut l, "values", "g1", &values(json!({"module": "gone"})), json!({}));
    assert_eq!(panel(&mut l), help);
    view(&mut l, "values", "g1", &values(json!({})), json!({}));
    assert_eq!(panel(&mut l).len(), 3);
}

#[test]
fn saved_clearances_go_into_a_new_step_once_and_never_into_a_reopened_one() {
    let (mut l, _) = load(&[], "en");
    ui(&mut l, "settings", "backlash", "change", json!(0.3));
    command(&mut l);
    assert_eq!(start(&mut l, "old", true, false).tool_edit, None, "reopened after a command that was refused");
    let mut want: Map<String, Value> = values(json!({"teeth": 17})).as_object().unwrap().clone();
    want.insert("backlash".into(), json!(0.3));
    assert_eq!(start(&mut l, "new", true, true).tool_edit, Some(want), "every other value kept");
    assert_eq!(view(&mut l, "end", "new", &json!({}), json!({})).panel, Some(("gear".to_owned(), false)));
    assert_eq!(start(&mut l, "new", false, true).tool_edit, None, "started again after a pick");
}

#[test]
fn a_closed_panel_stays_closed_until_its_tool_runs_again() {
    let (mut l, _) = load(&[], "en");
    let opens = |l: &mut Logic, first: bool| start(l, "g1", first, false).panel.is_some();
    assert!(opens(&mut l, true));
    assert!(opens(&mut l, false));
    ui(&mut l, "gear", "", "close", Value::Null);
    assert!(!opens(&mut l, false));
    assert!(opens(&mut l, true), "the same step reopened");
    assert!(opens(&mut l, false));
}

#[test]
fn the_settings_hold_what_was_saved_and_refuse_a_negative_play() {
    let (mut l, _) = load(&[], "en");
    let held = |l: &mut Logic| -> Vec<Option<Value>> {
        let tree = ui_tree::parse(&l.render("settings").unwrap()).unwrap();
        let Kind::Column(children) = &tree.kind else { panic!("a column") };
        children.iter().filter(|c| c.field().is_some()).map(|c| c.default.clone()).collect()
    };
    assert_eq!(held(&mut l), [Some(json!(0.2)), Some(json!(0.2))]);
    ui(&mut l, "settings", "boreClearance", "change", json!(0.35));
    ui(&mut l, "settings", "backlash", "change", json!(-0.1));
    assert_eq!(held(&mut l), [Some(json!(0.2)), Some(json!(0.35))]);
}

#[test]
fn the_form_starts_with_what_the_geometry_takes_for_a_missing_field() {
    let json = std::fs::read_to_string(package().join("ui/gear.json")).unwrap();
    let (tree, meta) = forms::parse(&json).unwrap();
    let kind = forms::build("gear", tree, meta, Strings::read(&package(), "en")).unwrap();
    let start = kind.form.unwrap().start(&crate::selection::Selection::default());
    assert!(start.need.is_empty() && !kind.form.unwrap().needs_body() && kind.form.unwrap().reopens);
    let doc = std::fs::read_to_string(package().join("shared/gear.rs")).unwrap();
    for (field, v) in start.feature.as_object().unwrap() {
        let Some(n) = v.as_f64() else { continue };
        let read = doc.split(&format!("f.num(\"{field}\", ")).nth(1);
        if let Some(read) = read {
            assert_eq!(read.split(')').next().unwrap().parse::<f64>().unwrap(), n, "{field}");
        }
    }
    assert_eq!(start.feature["module"], json!(2));
}

#[test]
fn every_language_has_every_text_the_form_and_panel_use() {
    let read = |l: &str| -> Map<String, Value> {
        serde_json::from_str(&std::fs::read_to_string(package().join(format!("locales/{l}.json"))).unwrap()).unwrap()
    };
    let en = read("en");
    for l in ["de", "es", "fr", "ja", "zh-CN"] {
        assert_eq!(read(l).keys().collect::<Vec<_>>(), en.keys().collect::<Vec<_>>(), "{l}");
    }
    let sources =
        ["ui/gear.json", "logic-rs/src/panel.rs"].map(|p| std::fs::read_to_string(package().join(p)).unwrap());
    for key in sources.iter().flat_map(|s| s.split('"')) {
        if ["field.", "panel.", "tool."].iter().any(|p| key.starts_with(p)) {
            assert!(en.contains_key(key), "{key}");
        }
    }
}
