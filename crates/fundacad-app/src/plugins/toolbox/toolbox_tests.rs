use gpui::AssetSource as _;
use serde_json::{json, Map, Value};

use super::{applies, set_build_dir, start, KINDS, SPECS, TOOLS};
use crate::inspector::value_problem;
use crate::plugins::features::kind;
use crate::selection::{Pick, Selection};

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn face(body: &str, x: f32) -> Pick {
    Pick::Face { body: body.into(), face: 0, point: [x, 0., 0.], normal: [0., 0., 1.] }
}

fn spec(ty: &str) -> &'static super::Spec {
    SPECS.iter().find(|s| s.ty == ty).unwrap()
}

#[test]
fn every_tool_has_its_kind_its_rail_entry_and_its_icon() {
    assert_eq!(TOOLS.len(), 8);
    for (tool, s) in TOOLS.iter().zip(&SPECS) {
        assert_eq!(tool.id, s.id);
        let k = kind(s.ty).unwrap();
        assert_eq!(k.name, tool.label);
        let item = crate::shell::rail::model::ribbon_tool(tool.id).unwrap();
        assert_eq!((item.label, item.glyph), (tool.label, k.glyph));
        let icon = crate::ui::icon_path(k.glyph);
        assert!(crate::assets::Assets.load(&icon).ok().flatten().is_some(), "{icon}");
        assert_ne!(crate::i18n::english(tool.label, &[]), tool.label);
    }
    assert_eq!(KINDS.map(|k| k.ty), SPECS.map(|s| s.ty));
}

#[test]
fn faces_picked_first_fill_the_teardrop_with_fc1s_defaults() {
    set_build_dir("-Y");
    let sel = Selection { picks: vec![face("b1", 1.), face("b2", 2.)] };
    let s = start(spec("teardropHole"), &sel).unwrap();
    assert_eq!(s.feature["type"], json!("teardropHole"));
    assert_eq!(s.feature["faces"].as_array().unwrap().len(), 2);
    assert_eq!(s.feature["angle"], json!(45));
    assert_eq!(s.feature["roof"], json!("pointed"));
    assert_eq!(s.feature["buildDir"], json!("-Y"));
    assert!(s.arm().is_none());
    set_build_dir("+Z");
}

#[test]
fn a_face_tool_with_nothing_picked_waits_for_faces() {
    let s = start(spec("threadRibs"), &Selection::default()).unwrap();
    let arm = s.arm().unwrap();
    assert_eq!((arm.field, arm.many), ("faces", true));
    assert!(s.feature.get("buildDir").is_none());
    assert_eq!(s.feature["ribCount"], json!(3));
    let f = s.feature.as_object().unwrap();
    assert_eq!((kind("threadRibs").unwrap().short)(f), Some("toolbox.pick.threadRibs"));
    let picked = obj(json!({"faces": [{"kind": "face"}]}));
    assert_eq!((kind("threadRibs").unwrap().short)(&picked), None);
}

#[test]
fn a_body_tool_takes_the_bodies_picked_or_leaves_the_active_one() {
    let sel = Selection { picks: vec![Pick::Body { body: "b3".into() }, face("b4", 1.), face("b3", 2.)] };
    let s = start(spec("elephantFootChamfer"), &sel).unwrap();
    assert_eq!(s.feature["bodies"], json!(["b3", "b4"]));
    assert_eq!(s.feature["size"], json!(0.4));
    assert!(s.need.is_empty());
    let none = start(spec("verticalFillet"), &Selection::default()).unwrap();
    assert!(none.feature.get("bodies").is_none());
    assert_eq!(none.feature["radius"], json!(2));
    assert_eq!((kind("verticalFillet").unwrap().short)(&Map::new()), None);
}

#[test]
fn every_default_is_what_the_engine_reads_when_left_out() {
    for s in &SPECS {
        let k = kind(s.ty).unwrap();
        for (field, v) in (s.defaults)().as_object().unwrap() {
            if let Some(n) = v.as_f64() {
                assert_eq!((k.absent)(field), Some(n), "{} {field}", s.ty);
                assert_eq!(value_problem("x", (k.rule)(field), n), None, "{} {field}", s.ty);
            }
        }
    }
}

#[test]
fn values_the_engine_refuses_are_refused() {
    let rule = |ty: &str, f: &str| (kind(ty).unwrap().rule)(f);
    let refused = |ty: &str, f: &str, v: f64| value_problem("X", rule(ty, f), v);
    assert_eq!(refused("teardropHole", "angle", 85.).as_deref(), Some("X must be at most 80"));
    assert!(refused("teardropHole", "angle", 5.).is_some());
    assert!(refused("zipTieChannel", "angle", 85.).is_none());
    assert!(refused("counterboreBridge", "layers", 4.).is_some());
    assert!(refused("sacrificialLayer", "layers", 4.).is_none());
    assert!(refused("sacrificialLayer", "layers", 1.5).is_some());
    assert!(refused("threadRibs", "ribCount", 2.).is_some());
    assert!(refused("counterboreBridge", "layerHeight", 6.).is_some());
    assert!(refused("zipTieChannel", "span", 0.).is_some());
    assert!(refused("roofBridge", "height", -1.).is_some());
    assert!(refused("verticalFillet", "radius", 150.).is_some());
    assert!(refused("elephantFootChamfer", "size", 25.).is_some());
}

#[test]
fn the_flat_height_shows_under_a_flat_roof() {
    assert!(!applies("flatHeight", &obj(json!({"roof": "pointed"}))));
    assert!(!applies("flatHeight", &Map::new()));
    assert!(applies("flatHeight", &obj(json!({"roof": "flat"}))));
    assert!(applies("angle", &Map::new()));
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

#[test]
fn a_tool_with_its_target_picked_is_added_as_one_step_and_each_later_edit_is_another() {
    use crate::document::Target;
    use crate::tools::run::Run;
    use crate::viewport::UndoStack;

    let doc = obj(json!({"features": [{"id": "box1", "type": "box"}]}));
    let sel = Selection { picks: vec![face("b1", 1.)] };
    let (id, s) = crate::tools::started(&TOOLS[0], &doc, &sel).unwrap();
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
    let (_, s) = crate::tools::started(&TOOLS[0], &doc, &Selection::default()).unwrap();
    assert!(!crate::shell::tool_card_done_at_once(false, true, &s));
    let (_, body) = crate::tools::started(&TOOLS[6], &doc, &Selection::default()).unwrap();
    assert!(crate::shell::tool_card_done_at_once(false, true, &body), "a body tool takes the active body");
    assert!(!crate::shell::tool_card_done_at_once(false, false, &body), "other tools keep their card");
}
