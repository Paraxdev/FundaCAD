use super::*;
use crate::{inspector, tools};

fn face(external: bool, radius: f64) -> Round {
    Round { external, radius, length: 9.5, axis: [0.6, 0.8, 0.] }
}

fn thread(round: Round) -> Doc {
    let (id, mut draft) = tools::started(&TOOL, &Doc::new(), &Selection { picks: vec![] }).unwrap();
    assert_eq!(id, "f1");
    assert_eq!(draft.arm(), Some(super::super::FACE));
    draft.feature["face"] = json!({"kind":"face","body":"b5","point":[2.,-7.,22.]});
    let mut doc = json!({"features":[draft.feature]}).as_object().unwrap().clone();
    super::super::picked(&mut doc, &id, Some(&round)).unwrap();
    doc
}

fn feature(doc: &Doc) -> &Value {
    &doc["features"][0]
}

#[test]
fn the_same_diameter_selects_a_tap_bore_or_a_shaft_and_preserves_the_face() {
    let mut bore = thread(face(false, 2.5));
    let f = feature(&bore);
    assert_eq!(
        f["spec"],
        json!({"tool":"standardThread","radius":2.5,"faceLength":9.5,"external":false,
        "system":"iso","size":"M6","designation":"M6","faceIs":"tap"})
    );
    assert_eq!(f["axis"], json!([0.6, 0.8, 0.]));
    assert_eq!(f["pitch"], 1.);
    assert_eq!(f["operation"], "cut");
    assert_eq!(f["face"], json!({"kind":"face","body":"b5","point":[2.,-7.,22.]}));
    assert_eq!(crate::shell::value_popup::popup_type(f), None);
    let initial = f.clone();
    super::super::keep_groove(&mut bore);
    assert_eq!(feature(&bore), &initial);
    let shaft = thread(face(true, 2.5));
    assert_eq!(feature(&shaft)["spec"]["designation"], "M5");
    assert_eq!(feature(&shaft)["pitch"], 0.8);
    assert_eq!(feature(&shaft)["spec"]["faceIs"], "nominal");
    let rows = inspector::rows(&shaft, "f1", &[]);
    assert!(!rows.iter().any(|r| matches!(r,Row::Choice(c) if c.field=="boreAt")));
    assert!(inspector::option_patch(&shaft, "f1", "boreAt", &json!("tap")).is_none());
    assert_eq!(crate::shell::value_popup::popup_type(&json!({"type":"thread"})), Some("thread"));
}

#[test]
fn the_bore_choice_rebuilds_the_tooth_and_fit_without_resetting_hand_starts_or_length() {
    let mut d = thread(face(false, 3.01));
    d["features"][0]["starts"] = json!(3);
    d["features"][0]["length"] = json!(7.2);
    for (field, val) in [
        ("hand", json!("left")),
        ("threadSize", json!("M6x0.75")),
        ("boreAt", json!("nominal")),
        ("printFit", json!(true)),
    ] {
        inspector::set_option(&mut d, "f1", field, &val).unwrap();
    }
    let f = feature(&d);
    assert_eq!(f["operation"], "join");
    assert_eq!(f["pitch"], 0.75);
    assert_eq!(f["hand"], "left");
    assert_eq!(f["starts"], 3);
    assert_eq!(f["length"], 7.2);
    assert_eq!(f["clearance"], 0.2);
    assert!(f["profile"][1][0].as_f64().unwrap() < 0.);
    let rows = inspector::rows(&d, "f1", &[]);
    assert!(rows.iter().any(|r| matches!(r,Row::Choice(c) if c.field=="threadSize" && c.current=="M6x0.75")));
    assert!(rows.iter().any(|r| matches!(r,Row::Readout(t) if t.contains("2.25"))));
    assert!(rows.iter().any(|r| matches!(r, Row::Toggle { field: "printFit", on: true, .. })));
    assert!(rows.iter().any(|r| matches!(r,Row::Number(n) if n.field=="starts" && n.rule.at_most==Some(8.))));
    assert!(rows.iter().any(|r| matches!(r,Row::Number(n) if n.field=="clearance" && n.value==Some(0.2))));
    assert!(!rows.iter().any(|r| matches!(r,Row::Number(n) if n.field=="pitch")));
    inspector::set_option(&mut d, "f1", "boreAt", &json!("tap")).unwrap();
    inspector::set_option(&mut d, "f1", "printFit", &json!(false)).unwrap();
    assert_eq!(feature(&d)["operation"], "cut");
    assert!(feature(&d)["profile"][1][0].as_f64().unwrap() > 0.);
    assert!(feature(&d).get("clearance").is_none());
}

#[test]
fn switching_systems_selects_the_closest_standard_and_bound_fields_stay_untouched() {
    let mut doc = thread(face(true, 3.175));
    for (system, name) in
        [("unc", "1/4-20 UNC"), ("unf", "1/4-28 UNF"), ("tr", "Tr8x1.5"), ("acme", "1/4-16 ACME"), ("iso", "M6")]
    {
        inspector::set_option(&mut doc, "f1", "threadSystem", &json!(system)).unwrap();
        assert_eq!(feature(&doc)["spec"]["designation"], name);
    }
    doc.insert(
        "paramDefs".into(),
        json!({"p":{"target":{"kind":"feature","feature":"f1","field":"pitch"},"value":1.}}),
    );
    doc["features"][0]["clearance"] = json!("fit");
    for (field, v) in [("threadSize", json!("M8")), ("printFit", json!(false)), ("boreAt", json!("tap"))] {
        assert!(inspector::option_patch(&doc, "f1", field, &v).is_none());
    }
}

#[test]
fn all_catalog_profiles_overlap_the_face_and_leave_room_for_the_next_turn() {
    for s in choices() {
        for (external, tap) in [(true, false), (false, true), (false, false)] {
            let (p, op) = s.profile(external, tap);
            assert_eq!(op, if external || tap { "cut" } else { "join" });
            assert!(p[0][0] * p[1][0] < 0. && p[1][1] < 0. && p[2][1] > 0., "{}", s.designation);
            assert!(p[3][1] - p[0][1] < s.pitch && p[1][0].abs() < s.d / 2.);
        }
    }
}

#[test]
fn tool_refuses_insufficient_run_or_a_tooth_that_reaches_the_axis() {
    let mut doc = thread(face(true, 3.));
    assert!(tools::build::short(&doc, "f1").is_none());
    doc["features"][0]["offset"] = json!(8.51);
    assert!(tools::build::short(&doc, "f1").is_some());
    doc["features"][0]["offset"] = json!(8.5);
    assert!(tools::build::short(&doc, "f1").is_none());
    doc["features"][0]["clearance"] = json!(2.5);
    assert!(tools::build::short(&doc, "f1").is_some());
}
