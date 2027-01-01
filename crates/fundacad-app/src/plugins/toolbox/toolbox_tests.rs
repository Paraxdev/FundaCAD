use std::path::{Path, PathBuf};

use gpui::AssetSource as _;
use serde_json::{json, Map, Value};

use super::{set_build_dir, start, KINDS, SPECS};
use crate::inspector::value_problem;
use crate::plugins::features::FeatureKind;
use crate::plugins::forms;
use crate::selection::{Pick, Selection};

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.PrintToolbox")
}

/// The package's form of `ty`, read and held as the host does when it finds the package.
fn form(ty: &str) -> &'static FeatureKind {
    for r in forms::read(&dir(), &[ty.to_owned()], "en") {
        forms::register(r.unwrap());
    }
    forms::kind(ty).unwrap()
}

/// A native text: its toolbox keys left the app with it, the package holds them without the prefix.
fn t(key: &str) -> String {
    match key.strip_prefix("toolbox.") {
        Some(own) => crate::plugins::ui_tree::Strings::read(&dir(), "en").t(own).to_owned(),
        None => crate::i18n::t(key),
    }
}

fn native(ty: &str) -> &'static FeatureKind {
    KINDS.iter().find(|k| k.ty == ty).unwrap()
}

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn face(body: &str, x: f32) -> Pick {
    Pick::Face { body: body.into(), face: 0, point: [x, 0., 0.], normal: [0., 0., 1.] }
}

/// The tools for printed cases, which only the package has: (rail tool, feature type, the least faces it needs).
const CASE_TOOLS: &[(&str, &str, usize)] =
    &[("print-lip-groove", "lipGroove", 2), ("print-screw-boss", "screwBoss", 1), ("print-snap-hook", "snapHook", 2)];

fn spec(ty: &str) -> &'static super::Spec {
    SPECS.iter().find(|s| s.ty == ty).unwrap()
}

fn selections() -> Vec<Selection> {
    vec![
        Selection::default(),
        Selection { picks: vec![face("b1", 1.), face("b2", 2.)] },
        Selection { picks: vec![Pick::Body { body: "b3".into() }, face("b4", 1.), face("b3", 2.)] },
    ]
}

#[test]
fn every_form_has_the_native_rows_name_and_icon() {
    for s in &SPECS {
        let (f, n) = (form(s.ty), native(s.ty));
        assert_eq!(f.name, t(n.name), "{}", s.ty);
        assert_eq!(f.glyph, n.glyph);
        let icon = crate::ui::icon_path(f.glyph);
        assert!(crate::assets::Assets.load(&icon).ok().flatten().is_some(), "{icon}");
        let item = crate::shell::rail::model::ribbon_tool(s.id).unwrap();
        assert_eq!((t(item.label), item.glyph), (f.name.to_owned(), f.glyph));
        let nums = |k: &FeatureKind| k.nums.iter().map(|(f, l, kind)| (f.to_string(), t(l), *kind)).collect::<Vec<_>>();
        assert_eq!(nums(f), nums(n), "{}", s.ty);
        let choices = |k: &FeatureKind| {
            k.choices
                .iter()
                .map(|c| {
                    (c.field, t(c.label), c.fallback, c.options.iter().map(|(v, l)| (*v, t(l))).collect::<Vec<_>>())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(choices(f), choices(n), "{}", s.ty);
        let toggles = |k: &FeatureKind| k.toggles.iter().map(|x| (x.field, t(x.label), x.fallback)).collect::<Vec<_>>();
        assert_eq!(toggles(f), toggles(n), "{}", s.ty);
        let targets = |k: &FeatureKind| {
            k.targets.iter().map(|x| (x.field, t(x.label), x.kind, x.region, x.when_empty.map(t))).collect::<Vec<_>>()
        };
        assert_eq!(targets(f), targets(n), "{}", s.ty);
    }
}

#[test]
fn every_form_checks_shows_and_reads_values_as_the_native_one() {
    let values = [-1., 0., 0.005, 0.2, 1., 1.5, 2., 3., 4., 5., 6., 8., 9., 10., 25., 45., 80., 85., 150.];
    let shapes = [json!({}), json!({"roof": "flat"}), json!({"roof": "pointed"}), json!({"faces": [{"kind": "face"}]})];
    for s in &SPECS {
        let (f, n) = (form(s.ty), native(s.ty));
        for (field, _, _) in n.nums {
            assert_eq!(f.absent(field), (n.absent)(field), "{} {field}", s.ty);
            for v in values {
                let (a, b) = (value_problem("X", f.rule(field), v), value_problem("X", (n.rule)(field), v));
                assert_eq!(a, b, "{} {field} {v}", s.ty);
            }
        }
        for shape in &shapes {
            let v = obj(shape.clone());
            for (field, _, _) in n.nums {
                assert_eq!(f.applies(field, &v), (n.applies)(field, &v), "{} {field} {shape}", s.ty);
            }
            assert_eq!(f.short(&v), (n.short)(&v).map(t), "{} {shape}", s.ty);
        }
    }
}

#[test]
fn every_form_starts_as_the_native_tool_with_the_view_build_direction() {
    for dir in ["+Z", "-Y"] {
        set_build_dir(dir);
        forms::set_build_direction(dir);
        for s in &SPECS {
            let f = form(s.ty).form.unwrap();
            assert!(f.at_once, "{}", s.ty);
            for sel in selections() {
                let (a, b) = (f.start(&sel), start(spec(s.ty), &sel).unwrap());
                assert_eq!(a.feature, b.feature, "{} {dir} {}", s.ty, sel.picks.len());
                let need =
                    |x: &crate::tools::Start| x.need.iter().map(|n| (n.field, n.kind, n.many)).collect::<Vec<_>>();
                assert_eq!(need(&a), need(&b), "{}", s.ty);
            }
        }
    }
    set_build_dir("+Z");
    forms::set_build_direction("+Z");
}

#[test]
fn a_tool_with_its_target_picked_is_added_as_one_step_and_each_later_edit_is_another() {
    use crate::document::Target;
    use crate::tools::run::Run;
    use crate::viewport::UndoStack;

    let tool = &form("teardropHole").form.unwrap().tool;
    let doc = obj(json!({"features": [{"id": "box1", "type": "box"}]}));
    let sel = Selection { picks: vec![face("b1", 1.)] };
    let (id, s) = crate::tools::started(tool, &doc, &sel).unwrap();
    assert!(crate::shell::tool_card_done_at_once(false, true, &s), "added at once, no OK to press");
    let mut now = doc.clone();
    crate::tools::insert(&mut now, s.feature.clone()).unwrap();
    let mut run = Run::new(doc.clone(), "Teardrop".into(), "Add Teardrop 1".into(), id.clone(), s.need.clone());
    let mut undo = UndoStack::default();
    let (before, label) = run.finish(&mut now, true).unwrap().unwrap();
    undo.record(before, None, Some(label));
    assert!(crate::tools::feature(&now, &id).is_some());

    let angle = Target::Field { feature: id.clone(), key: "angle".into() };
    for v in [30., 60.] {
        let before = now.clone();
        crate::inspector::set_number(&mut now, &angle, v).unwrap();
        undo.record(before, None, None);
    }
    assert_eq!(crate::tools::feature(&now, &id).unwrap()["angle"], json!(60));
    let back = undo.undo(now.clone()).unwrap();
    assert_eq!(crate::tools::feature(&back, &id).unwrap()["angle"], json!(30));
    let back = undo.undo(back).unwrap();
    assert_eq!(crate::tools::feature(&back, &id).unwrap()["angle"], json!(45));
    let back = undo.undo(back).unwrap();
    assert_eq!(back, doc, "the add itself is the first step");
    assert!(!undo.can_undo());
}

#[test]
fn a_face_tool_with_nothing_picked_still_waits_for_its_faces() {
    let doc = obj(json!({"features": []}));
    let face_tool = &form("teardropHole").form.unwrap().tool;
    let (_, s) = crate::tools::started(face_tool, &doc, &Selection::default()).unwrap();
    assert!(!crate::shell::tool_card_done_at_once(false, true, &s));
    let body_tool = &form("elephantFootChamfer").form.unwrap().tool;
    let (_, body) = crate::tools::started(body_tool, &doc, &Selection::default()).unwrap();
    assert!(crate::shell::tool_card_done_at_once(false, true, &body), "a body tool takes the active body");
    assert!(!crate::shell::tool_card_done_at_once(false, false, &body), "other tools keep their card");
}

#[test]
fn the_print_tile_lists_the_toolbox_ahead_of_the_printing_commands() {
    use crate::shell::rail::model::print_family;
    let hint = |_: &str| None;
    let built = [("send-to-printer", "Send".into()), ("print-vertical-fillet", "Fillet".into())];
    let f = print_family(&built, "Print".into(), &hint).unwrap();
    let actions: Vec<&str> = f.items.iter().map(|e| e.key().as_ref()).collect();
    assert_eq!(actions, ["print-vertical-fillet", "send-to-printer"]);
}

#[test]
fn a_selection_offers_the_toolbox_by_what_it_consumes() {
    use crate::shell::rail::model::{offers, Counts};
    let faces = offers(Counts { face: 1, ..Default::default() });
    assert!(faces.contains(&"print-teardrop") && !faces.contains(&"print-vertical-fillet"));
    let bodies = offers(Counts { body: 1, ..Default::default() });
    assert!(bodies.contains(&"print-elephant-foot-chamfer") && !bodies.contains(&"print-zip-tie-channel"));
}

/// Builds plugins/FundaCAD.PrintToolbox/logic-rs for wasm32-wasip2 once per test run.
pub(super) fn toolbox_logic() -> &'static [u8] {
    static WASM: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    WASM.get_or_init(|| {
        let crate_dir = dir().join("logic-rs");
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| crate_dir.join("target"))
            .join("printtoolbox-logic");
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let status = std::process::Command::new(cargo)
            .args(["build", "--locked", "--release", "--target", "wasm32-wasip2", "--manifest-path"])
            .arg(crate_dir.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", &target)
            .status()
            .expect("cargo runs");
        assert!(status.success(), "the toolbox logic builds (needs rustup target add wasm32-wasip2)");
        std::fs::read(target.join("wasm32-wasip2").join("release").join("printtoolbox_logic.wasm")).unwrap()
    })
}

#[test]
fn the_package_logic_offers_each_rail_tool_and_starts_its_form() {
    use crate::plugins::logic::{Event, Logic, Setup};
    use crate::plugins::manifest::Manifest;
    let m = Manifest::parse(&std::fs::read_to_string(dir().join("manifest.json")).unwrap()).unwrap();
    assert_eq!(m.logic.as_deref(), Some("logic.wasm"));
    let setup = Setup {
        id: m.id.clone(),
        grants: m.grants.iter().cloned().collect(),
        assets: None,
        settings: None,
        broker: Box::new(crate::plugins::logic::NoDocument),
        generators: Default::default(),
        hosts: Vec::new(),
        ledger: Default::default(),
    };
    let mut logic = Logic::load(toolbox_logic(), setup).unwrap();
    logic.activate("en").unwrap();
    let commands = logic.take_outbox().commands;
    assert_eq!(commands.len(), SPECS.len() + CASE_TOOLS.len());
    let strings = crate::plugins::ui_tree::Strings::read(&dir(), "en");
    for (s, (cmd, label)) in SPECS.iter().zip(&commands) {
        assert_eq!(crate::plugins::command_id(&m.id, cmd), s.id, "the command keeps the rail tool's id");
        assert_eq!(strings.t(label), form(s.ty).name);
        assert!(crate::plugins::running::may_start(&m.feature_types, s.ty));
        logic.on_event(&Event::Command(cmd.clone())).unwrap();
        assert_eq!(logic.take_outbox().tools, [s.ty]);
    }
    for ((id, ty, _), (cmd, label)) in CASE_TOOLS.iter().zip(&commands[SPECS.len()..]) {
        assert_eq!(crate::plugins::command_id(&m.id, cmd), *id);
        assert_eq!(strings.t(label), form(ty).name);
        assert!(crate::plugins::running::may_start(&m.feature_types, ty));
        logic.on_event(&Event::Command(cmd.clone())).unwrap();
        assert_eq!(logic.take_outbox().tools, [*ty]);
    }
    logic.on_event(&Event::Command("texture".into())).unwrap();
    assert!(logic.take_outbox().tools.is_empty(), "another command starts nothing");
    assert!(!crate::plugins::running::may_start(&m.feature_types, "texture"), "nor a type it does not declare");
}

#[test]
fn the_tools_for_cases_have_an_icon_and_the_same_name_on_the_rail_in_every_language() {
    let read = |p: PathBuf| obj(serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap());
    for (id, ty, _) in CASE_TOOLS {
        let f = form(ty);
        let icon = crate::ui::icon_path(f.glyph);
        assert!(crate::assets::Assets.load(&icon).ok().flatten().is_some(), "{icon}");
        let item = crate::shell::rail::model::ribbon_tool(id).unwrap();
        assert_eq!((crate::i18n::t(item.label), item.glyph), (f.name.to_owned(), f.glyph));
        for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
            let own = read(dir().join(format!("locales/{lang}.json")));
            let app = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("src/i18n/locales/{lang}.json"));
            assert_eq!(own[&format!("tool.{ty}")], read(app)[item.label], "{ty} {lang}");
        }
        let offered =
            crate::shell::rail::model::offers(crate::shell::rail::model::Counts { face: 2, ..Default::default() });
        assert!(offered.contains(id), "two picked faces offer {id}");
    }
}

#[test]
fn a_case_tool_keeps_faces_of_two_bodies_in_order_and_waits_for_the_second() {
    for (_, ty, least) in CASE_TOOLS {
        let k = form(ty);
        let form = k.form.unwrap();
        assert!(!form.at_once, "{ty} has two parts to pick and values to set before OK");
        let (one, two) = (vec![face("b1", 1.)], vec![face("b2", 2.), face("b1", 1.)]);
        for picks in [vec![], one, two] {
            let s = form.start(&Selection { picks: picks.clone() });
            let f = s.feature.as_object().unwrap();
            let bodies: Vec<_> =
                f.get("faces").and_then(Value::as_array).into_iter().flatten().map(|x| x["body"].clone()).collect();
            assert_eq!(bodies, picks.iter().map(|p| json!(p.body())).collect::<Vec<_>>());
            assert_eq!(k.short(f).is_some(), picks.len() < *least, "{ty} with {}", picks.len());
            assert_eq!(s.need.len(), 1, "the pick stays armed for the other part");
            assert!(!crate::shell::tool_card_done_at_once(false, form.at_once, &s));
        }
    }
}

#[test]
fn a_case_tool_and_what_was_set_in_it_is_one_step_of_undo() {
    use crate::tools::run::Run;
    use crate::viewport::UndoStack;
    let doc = obj(json!({"features": [{"id": "box1", "type": "box"}]}));
    for (_, ty, _) in CASE_TOOLS {
        let k = form(ty);
        let sel = Selection { picks: vec![face("b1", 1.), face("b2", 2.)] };
        let (id, s) = crate::tools::started(&k.form.unwrap().tool, &doc, &sel).unwrap();
        let mut now = doc.clone();
        crate::tools::insert(&mut now, s.feature.clone()).unwrap();
        let mut run = Run::new(doc.clone(), k.name.into(), format!("Add {}", k.name), id.clone(), s.need.clone());
        let at = crate::document::Target::Field { feature: id.clone(), key: k.nums[0].0.into() };
        crate::inspector::set_number(&mut now, &at, 3.).unwrap();
        let mut undo = UndoStack::default();
        let (before, label) = run.finish(&mut now, true).unwrap().unwrap();
        undo.record(before, None, Some(label));
        assert_eq!(crate::tools::feature(&now, &id).unwrap()[k.nums[0].0], json!(3));
        assert_eq!(undo.undo(now).unwrap(), doc, "{ty}");
        assert!(!undo.can_undo());
    }
}

#[test]
fn a_screw_boss_shows_its_posts_rows_only_when_they_are_placed_by_hand() {
    let k = form("screwBoss");
    let points = json!([{"key": "p1", "x": 3, "y": 4}, {"key": "p4", "x": 0, "y": 0}]);
    let v = obj(json!({"place": "points", "points": points}));
    assert!(!k.applies("inset", &v));
    let rows = k.form.unwrap().more(&v);
    let labels: Vec<&str> = rows.iter().map(|(_, l, _)| l.as_str()).collect();
    assert_eq!(labels, ["Post 1 X", "Post 1 Y", "Post 2 X", "Post 2 Y"]);
    assert_eq!(rows[2].0, "points.p4.x");
    let v = obj(json!({"place": "corners", "points": points}));
    assert!(k.applies("inset", &v) && k.applies("inset", &Map::new()));
    assert!(k.form.unwrap().more(&v).iter().all(|(path, _, _)| !k.applies(path, &v)));
}

#[test]
fn a_screw_boss_hands_the_clicks_to_its_posts_once_the_floor_is_picked_and_they_go_by_hand() {
    use crate::tools::run::Run;
    let k = form("screwBoss");
    let doc = obj(json!({"features": [{"id": "box1", "type": "box"}]}));
    let (id, s) = crate::tools::started(&k.form.unwrap().tool, &doc, &Selection::default()).unwrap();
    let mut now = doc.clone();
    crate::tools::insert(&mut now, s.feature.clone()).unwrap();
    let mut run = Run::new(doc, k.name.into(), "Add".into(), id.clone(), s.need.clone());
    run.set_arm(&mut now, s.arm());
    run.pick(&mut now, face("b1", 1.).selector().unwrap(), None).unwrap();
    run.settle(&mut now);
    assert!(run.arm.is_some(), "in the corners the lid may still be picked");
    let place = |d: &mut crate::tools::Doc, to: &str| {
        let mut f = crate::tools::feature(d, &id).unwrap().clone();
        f["place"] = json!(to);
        crate::tools::replace(d, &id, f).unwrap();
    };
    place(&mut now, "points");
    run.settle(&mut now);
    assert_eq!((run.arm, now.get("rollback")), (None, None));

    run.set_arm(&mut now, s.need.first().copied());
    let floor = face("b1", 1.).selector().unwrap();
    run.pick(&mut now, floor.clone(), Some(floor.clone())).unwrap();
    assert!(run.arm.is_some(), "with the floor taken back a new one is picked");
    run.pick(&mut now, floor, None).unwrap();
    assert_eq!(run.arm, None);
}
