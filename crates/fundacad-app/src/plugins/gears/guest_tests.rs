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

/// A tool of the plugin's runs.
struct Running(&'static str);

impl Broker for Running {
    fn doc_read(&mut self) -> Result<String, String> {
        Err("none".into())
    }
    fn param_get(&mut self, _: &str) -> Result<String, String> {
        Err("none".into())
    }
    fn selection_get(&mut self) -> Result<String, String> {
        Ok("[]".into())
    }
    fn tool(&mut self) -> Option<Option<String>> {
        Some(Some(self.0.into()))
    }
}

fn load() -> (Logic, Outbox) {
    load_running("gear")
}

fn load_running(tool: &'static str) -> (Logic, Outbox) {
    load_with(tool, None)
}

fn load_with(tool: &'static str, settings: Option<PathBuf>) -> (Logic, Outbox) {
    let setup = Setup {
        id: "FundaCAD.Gears".into(),
        grants: ["document.read", "document.write"].map(str::to_owned).into(),
        assets: None,
        settings,
        broker: Box::new(Running(tool)),
        generators: Default::default(),
        hosts: Vec::new(),
        ledger: Default::default(),
    };
    let mut l = Logic::load(gears_logic(), setup).unwrap();
    l.activate("en").unwrap();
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
    panel_of(l, "gear")
}

fn panel_of(l: &mut Logic, surface: &str) -> Vec<(String, String)> {
    shown(&ui_tree::parse(&l.render(surface).unwrap()).unwrap())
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
fn it_offers_its_tools_and_takes_their_views_without_hover() {
    let (mut l, out) = load();
    let commands = [("gear", "tool.gear"), ("belt-pulley", "tool.pulley"), ("printed-bearing", "tool.bearing")];
    assert_eq!(out.commands, commands.map(|(a, b)| (a.to_owned(), b.to_owned())));
    assert_eq!(out.views, ["gear", "beltPulley", "printedBearing"].map(|t| (t.to_owned(), false)));
    assert_eq!(command(&mut l).tools, ["gear"]);
    for (command, ty) in [("belt-pulley", "beltPulley"), ("printed-bearing", "printedBearing")] {
        l.on_event(&Event::Command(command.into())).unwrap();
        assert_eq!(l.take_outbox().tools, [ty]);
    }
}

#[test]
fn the_panel_reads_the_pair_out_with_the_app_s_decimal_mark() {
    let (mut l, _) = load();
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

    for (mark, distance) in [(",", "50,00 mm"), (".", "50.00 mm")] {
        let event = json!({"feature": {"id": "g1", "values": mated}, "params": {"z2": 30.0}, "decimalMark": mark});
        ui(&mut l, "view", "", "values", event);
        assert_eq!(panel(&mut l)[0], ("panel.distance".to_owned(), distance.to_owned()));
    }
}

#[test]
fn a_ring_reads_out_its_inside_and_its_rim_and_an_undercut_gear_its_shift() {
    let (mut l, _) = load();
    view(&mut l, "start", "g1", &values(json!({"gear": "ring", "teeth": 50, "rim": 4.25})), json!({}));
    assert_eq!(
        panel(&mut l),
        rows(&[("pitch", "100.00 mm"), ("inside", "96.00 mm"), ("outside", "113.50 mm"), ("shift", "0.00")])
    );
    view(&mut l, "values", "g1", &values(json!({"teeth": 10})), json!({}));
    let got = panel(&mut l);
    assert_eq!(got[0], ("panel.pitch".to_owned(), "20.00 mm".to_owned()));
    assert!(got[2].0 == "panel.shift" && got[2].1 != "0.00", "{got:?}");
}

fn pulley_values(more: Value) -> Value {
    let mut v = json!({"type": "beltPulley", "teeth": 20, "clearance": 0.1, "boreClearance": 0.2, "lift": -3.5});
    v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    v
}

#[test]
fn a_pulley_reads_out_its_diameters_and_its_height() {
    let (mut l, _) = load_running("beltPulley");
    let out = view(&mut l, "start", "p1", &pulley_values(json!({})), json!({}));
    assert_eq!(out.panel, Some(("pulley".to_owned(), true)));
    assert_eq!(
        panel_of(&mut l, "pulley"),
        rows(&[("pitch", "12.73 mm"), ("outside", "12.22 mm"), ("flange", "14.22 mm"), ("height", "10.00 mm")])
    );
    let more = json!({"belt": "HTD5M", "teeth": "n", "flange": "none", "hubHeight": 4.5, "beltWidth": 9});
    let event =
        json!({"feature": {"id": "p1", "values": pulley_values(more)}, "params": {"n": 24.0}, "decimalMark": ","});
    assert_eq!(ui(&mut l, "view", "", "values", event).invalidated.into_iter().collect::<Vec<_>>(), ["pulley"]);
    assert_eq!(
        panel_of(&mut l, "pulley"),
        rows(&[("pitch", "38,20 mm"), ("outside", "37,05 mm"), ("height", "14,50 mm")])
    );
    view(&mut l, "values", "p1", &pulley_values(json!({"teeth": 9})), json!({}));
    assert_eq!(panel_of(&mut l, "pulley"), [("help".to_owned(), "panel.unbuiltPulley".to_owned())]);
    let out = view(&mut l, "end", "p1", &json!({}), json!({}));
    assert_eq!(out.panel.map(|p| p.1), Some(false));
}

#[test]
fn a_new_pulley_takes_the_belt_and_bore_clearance_and_not_the_backlash() {
    let (mut l, _) = load_running("beltPulley");
    for (key, v) in [("backlash", 0.4), ("beltClearance", 0.15), ("boreClearance", 0.3)] {
        ui(&mut l, "settings", key, "change", json!(v));
    }
    let start = |l: &mut Logic, new: bool| {
        let feature = json!({"id": "p1", "values": pulley_values(json!({}))});
        ui(l, "view", "", "start", json!({"feature": feature, "params": {}, "first": true, "new": new})).tool_edit
    };
    assert_eq!(start(&mut l, false), None);
    let want = pulley_values(json!({"clearance": 0.15, "boreClearance": 0.3}));
    assert_eq!(start(&mut l, true), want.as_object().cloned());
}

fn bearing_values(more: Value) -> Value {
    let mut v = json!({"type": "printedBearing", "bore": 8, "outer": 22, "clearance": 0.2, "boreClearance": 0.2});
    v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    v
}

#[test]
fn a_bearing_reads_out_its_rollers_and_its_hole() {
    let (mut l, _) = load_running("printedBearing");
    let out = view(&mut l, "start", "b1", &bearing_values(json!({})), json!({}));
    assert_eq!(out.panel, Some(("bearing".to_owned(), true)));
    assert_eq!(panel_of(&mut l, "bearing"), rows(&[("rollers", "12"), ("roller", "3.40 mm"), ("hole", "8.20 mm")]));
    let more = json!({"outer": "d", "clearance": 0.25, "boreClearance": 0.35});
    let event =
        json!({"feature": {"id": "b1", "values": bearing_values(more)}, "params": {"d": 30.0}, "decimalMark": ","});
    assert_eq!(ui(&mut l, "view", "", "values", event).invalidated.into_iter().collect::<Vec<_>>(), ["bearing"]);
    assert_eq!(panel_of(&mut l, "bearing"), rows(&[("rollers", "7"), ("roller", "7,30 mm"), ("hole", "8,35 mm")]));
    view(&mut l, "values", "b1", &bearing_values(json!({"outer": 19})), json!({}));
    assert_eq!(panel_of(&mut l, "bearing"), [("help".to_owned(), "panel.unbuiltBearing".to_owned())]);
    let out = view(&mut l, "end", "b1", &bearing_values(json!({})), json!({}));
    assert_eq!(out.panel, Some(("bearing".to_owned(), false)));
}

#[test]
fn a_new_bearing_takes_its_own_clearance_and_the_bores() {
    let (mut l, _) = load_running("printedBearing");
    for (key, v) in [("backlash", 0.4), ("beltClearance", 0.15), ("bearingClearance", 0.25), ("boreClearance", 0.3)] {
        ui(&mut l, "settings", key, "change", json!(v));
    }
    let start = |l: &mut Logic, new: bool| {
        let feature = json!({"id": "b1", "values": bearing_values(json!({}))});
        ui(l, "view", "", "start", json!({"feature": feature, "params": {}, "first": true, "new": new})).tool_edit
    };
    assert_eq!(start(&mut l, false), None);
    let want = bearing_values(json!({"clearance": 0.25, "boreClearance": 0.3}));
    assert_eq!(start(&mut l, true), want.as_object().cloned());
}

#[test]
fn sizes_that_cannot_be_built_are_said_and_come_back() {
    let (mut l, _) = load();
    let help = [("help".to_owned(), "panel.unbuilt".to_owned())];
    view(&mut l, "start", "g1", &values(json!({"module": -2})), json!({}));
    assert_eq!(panel(&mut l), help);
    view(&mut l, "values", "g1", &values(json!({"module": "gone"})), json!({}));
    assert_eq!(panel(&mut l), help);
    view(&mut l, "values", "g1", &values(json!({})), json!({}));
    assert_eq!(panel(&mut l).len(), 3);
}

#[test]
fn the_sizes_are_gone_while_the_hole_or_the_engine_refuses_the_part() {
    let gone = |l: &mut Logic, surface: &str| panel_of(l, surface)[0].0 == "help";
    let cases = [
        ("gear", "gear", json!({"bore": 33.5}), json!({"bore": 33})),
        // The mate is the smaller of the two.
        ("gear", "gear", json!({"mate": true, "mateTeeth": 12, "bore": 24}), json!({"mate": true, "bore": 24})),
        ("beltPulley", "pulley", json!({"bore": 9}), json!({"bore": 8.5})),
        ("beltPulley", "pulley", json!({"bore": 6, "hubHeight": 5, "hubDiameter": 7.5}), json!({"bore": 6})),
        ("beltPulley", "pulley", json!({"bore": 5, "flatDepth": 2.5}), json!({"bore": 5, "flatDepth": 2})),
    ];
    for (ty, surface, refused, taken) in cases {
        let (mut l, _) = load_running(ty);
        view(&mut l, "start", "n1", &fresh(ty, refused.clone()), json!({}));
        assert!(gone(&mut l, surface), "{ty} {refused}");
        view(&mut l, "values", "n1", &fresh(ty, taken.clone()), json!({}));
        assert!(!gone(&mut l, surface), "{ty} {taken}");
    }
    for (ty, surface) in [("gear", "gear"), ("beltPulley", "pulley"), ("printedBearing", "bearing")] {
        let (mut l, _) = load_running(ty);
        let feature = json!({"id": "n1", "values": fresh(ty, json!({}))});
        view(&mut l, "start", "n1", &feature["values"], json!({}));
        for issue in [json!("the picked face is neither flat nor round"), Value::Null] {
            ui(&mut l, "view", "", "issue", json!({"feature": feature, "params": {}, "issue": issue}));
            assert_eq!(gone(&mut l, surface), !issue.is_null(), "{ty}");
        }
    }
}

#[test]
fn a_new_step_names_its_bodies_in_the_user_s_language_and_a_saved_one_keeps_its_names() {
    let german = [
        ("gear", json!({"gear": "Zahnrad", "ring": "Hohlrad", "mate": "Gegenrad"})),
        ("beltPulley", json!({"pulley": "Riemenscheibe"})),
        ("printedBearing", json!({"outerRing": "Au\u{df}enring", "innerRing": "Innenring", "rollers": "Rollen"})),
    ];
    for (ty, names) in german {
        let (mut l, _) = load_running(ty);
        let start = |l: &mut Logic, new: bool| {
            let feature = json!({"id": "n1", "values": fresh(ty, json!({}))});
            ui(l, "view", "", "start", json!({"feature": feature, "params": {}, "first": true, "new": new})).tool_edit
        };
        assert_eq!(start(&mut l, true), None, "the geometry's own names are the English ones");
        l.on_event(&Event::LocaleChanged("de".into())).unwrap();
        assert_eq!(start(&mut l, false), None);
        assert_eq!(start(&mut l, true), fresh(ty, json!({"bodyNames": names})).as_object().cloned());
        l.on_event(&Event::LocaleChanged("xx".into())).unwrap();
        assert_eq!(start(&mut l, true), None);
    }
}

#[test]
fn saved_clearances_go_into_a_new_step_once_and_never_into_a_reopened_one() {
    let (mut l, _) = load();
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
    let (mut l, _) = load();
    let opens = |l: &mut Logic, first: bool| start(l, "g1", first, false).panel.is_some();
    assert!(opens(&mut l, true));
    assert!(opens(&mut l, false));
    ui(&mut l, "gear", "", "close", Value::Null);
    assert!(!opens(&mut l, false));
    assert!(opens(&mut l, true), "the same step reopened");
    assert!(opens(&mut l, false));
}

#[test]
fn the_settings_hold_what_was_saved_within_their_range() {
    let (mut l, _) = load();
    let held = |l: &mut Logic| -> Vec<Option<Value>> {
        let tree = ui_tree::parse(&l.render("settings").unwrap()).unwrap();
        let Kind::Column(children) = &tree.kind else { panic!("a column") };
        children.iter().filter(|c| c.field().is_some()).map(|c| c.default.clone()).collect()
    };
    assert_eq!(held(&mut l), [0.2, 0.1, 0.2, 0.2].map(|v| Some(json!(v))));
    ui(&mut l, "settings", "boreClearance", "change", json!(0.35));
    ui(&mut l, "settings", "backlash", "change", json!("wide"));
    ui(&mut l, "settings", "beltClearance", "change", json!(0.15000000000000002));
    assert_eq!(held(&mut l), [0.2, 0.15, 0.2, 0.35].map(|v| Some(json!(v))));
    for (key, below, above) in CLEARANCES.map(|(_, key, ..)| (key, json!(-0.1), json!(7.5))) {
        ui(&mut l, "settings", key, "change", below);
        let least = held(&mut l);
        ui(&mut l, "settings", key, "change", above);
        assert_ne!(held(&mut l), least, "{key}");
    }
    assert_eq!(held(&mut l), [1.0, 0.16, 0.32, 1.0].map(|v| Some(json!(v))));
}

/// (tool, setting, field, least, most).
const CLEARANCES: [(&str, &str, &str, f64, f64); 4] = [
    ("gear", "backlash", "backlash", 0.0, 1.0),
    ("beltPulley", "beltClearance", "clearance", 0.0, 0.16),
    ("printedBearing", "bearingClearance", "clearance", 0.01, 0.32),
    ("printedBearing", "boreClearance", "boreClearance", 0.0, 1.0),
];

/// The step a new tool starts with, its form's own values and `more`.
fn fresh(ty: &str, more: Value) -> Value {
    let json = std::fs::read_to_string(package().join(format!("ui/{ty}.json"))).unwrap();
    let (tree, meta) = forms::parse(&json).unwrap();
    let kind = forms::build(ty, tree, meta, Strings::read(&package(), "en")).unwrap();
    let mut f = kind.form.unwrap().start(&crate::selection::Selection::default()).feature;
    f.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    f
}

#[test]
fn no_clearance_that_can_be_saved_makes_a_new_part_start_refused() {
    let dir = std::env::temp_dir().join(format!("funda-gears-settings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("settings.json");
    for (ty, key, field, least, most) in CLEARANCES {
        // What an older version may have kept.
        for (kept, want) in [(-3.0, least), (0.0, least), (2.5, most)] {
            std::fs::write(&file, json!({ key: format!("{kept:?}") }).to_string()).unwrap();
            let (mut l, _) = load_with(ty, Some(file.clone()));
            let belts: &[&str] = if ty == "beltPulley" { &["GT2", "HTD3M", "HTD5M"] } else { &[""] };
            for belt in belts {
                let step = fresh(ty, if belt.is_empty() { json!({}) } else { json!({"belt": belt}) });
                let event = json!({"feature": {"id": "n1", "values": step}, "params": {}, "first": true, "new": true});
                let written = ui(&mut l, "view", "", "start", event).tool_edit;
                assert_eq!(written.expect("it differs from the form's")[field], json!(want), "{ty} {belt} {kept}");
                let surface =
                    ["gear", "pulley", "bearing"].into_iter().find(|s| ty.to_lowercase().contains(s)).unwrap();
                let sizes = panel_of(&mut l, surface);
                assert!(sizes[0].0 != "help", "{ty} {belt} with {key} {want}: {sizes:?}");
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_form_starts_with_what_the_geometry_takes_for_a_missing_field() {
    for (ty, maths, read_there) in [
        ("gear", "gear.rs", [13, 0, 4]),
        ("beltPulley", "pulley.rs", [6, 3, 4]),
        ("printedBearing", "bearing.rs", [6, 0, 4]),
    ] {
        let json = std::fs::read_to_string(package().join(format!("ui/{ty}.json"))).unwrap();
        let (tree, meta) = forms::parse(&json).unwrap();
        let kind = forms::build(ty, tree, meta, Strings::read(&package(), "en")).unwrap();
        let start = kind.form.unwrap().start(&crate::selection::Selection::default());
        assert!(start.need.is_empty() && !kind.form.unwrap().needs_body() && kind.form.unwrap().reopens);
        let sources = [format!("shared/{maths}"), "shared/gear.rs".into(), "geometry-rs/src/stand.rs".into()]
            .map(|p| std::fs::read_to_string(package().join(p)).unwrap());
        let mut checked = [0, 0, 0];
        for (field, v) in start.feature.as_object().unwrap() {
            let Some(n) = v.as_f64() else { continue };
            for (doc, count) in sources.iter().zip(&mut checked) {
                if let Some(read) = doc.split(&format!("f.num(\"{field}\", ")).nth(1) {
                    assert_eq!(read.split(')').next().unwrap().parse::<f64>().unwrap(), n, "{ty} {field}");
                    *count += 1;
                    break;
                }
            }
        }
        assert_eq!(checked, read_there, "{ty}");
    }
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
    let sources = [
        "ui/gear.json",
        "ui/beltPulley.json",
        "ui/printedBearing.json",
        "logic-rs/src/panel.rs",
        "logic-rs/src/lib.rs",
    ]
    .map(|p| std::fs::read_to_string(package().join(p)).unwrap());
    for key in sources.iter().flat_map(|s| s.split('"')) {
        // The settings' labels are put together from their ids.
        if key == "settings.{key}" {
            continue;
        }
        if ["field.", "panel.", "tool.", "settings."].iter().any(|p| key.starts_with(p)) {
            assert!(en.contains_key(key), "{key}");
        }
    }
}
