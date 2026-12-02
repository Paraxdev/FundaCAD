use std::collections::{HashMap, HashSet};

use super::model::{face_of, family_of, find, follow_armed, rows, sections, sketch_rail, Entry, Style};
use super::sketch::{tools, SLOTS};

fn rail() -> Vec<Entry> {
    sketch_rail(&|_: &str| None)
}

fn actions(rail: &[Entry], id: &str) -> Vec<String> {
    find(rail, id).expect(id).items.iter().map(|e| e.key().to_string()).collect()
}

#[test]
fn the_rail_keeps_every_tool_once_in_about_a_dozen_rows() {
    let actions: Vec<&str> = tools().map(|t| t.action).collect();
    assert_eq!(actions.len(), actions.iter().collect::<HashSet<_>>().len());
    assert_eq!(actions.len(), 43);
    assert_eq!(SLOTS.len(), 16);
    let rail = rail();
    assert_eq!(rows(&rail), 13);
    assert_eq!(sections(&rail), 3);
}

#[test]
fn the_rail_reads_draw_then_modify_then_constrain() {
    let rail = rail();
    let heads: Vec<&str> =
        rail.iter().filter_map(|e| if let Entry::Section { id, .. } = e { Some(id.as_ref()) } else { None }).collect();
    assert_eq!(heads, ["rail.sketch.draw", "rail.sketch.modify", "rail.sketch.constrain"]);
    assert!(matches!(&rail[0], Entry::Section { .. }), "a header opens the list");
    let keys: Vec<&str> = rail.iter().map(|e| e.key().as_ref()).collect();
    let at = |k: &str| keys.iter().position(|x| *x == k).expect(k);
    assert!(at("sketch:curve") < at("rail.sketch.modify"));
    assert!(at("rail.sketch.modify") < at("trim") && at("sketch:pattern") < at("rail.sketch.constrain"));
    assert!(at("rail.sketch.constrain") < at("dimension") && at("tie-loose-ends") == keys.len() - 1);
}

#[test]
fn curve_and_shape_fold_the_drawing_variants() {
    let rail = rail();
    assert_eq!(actions(&rail, "sketch:curve"), ["line", "arc", "spline", "bspline"]);
    let shape = actions(&rail, "sketch:shape");
    for a in ["rectangle", "circle", "polygon", "slot"] {
        assert!(shape.contains(&a.to_string()), "{a} in Shape");
    }
    for id in ["sketch:curve", "sketch:shape"] {
        assert_eq!(find(&rail, id).unwrap().style, Style::Variants);
    }
    assert_eq!(find(&rail, "sketch:shape").unwrap().rows, Some(3), "rectangles, circles and the rest in columns");
    assert_eq!(find(&rail, "sketch:curve").unwrap().rows, None);
}

#[test]
fn a_familys_face_is_the_variant_last_picked_else_its_first() {
    let rail = rail();
    let shape = find(&rail, "sketch:shape").expect("shape family");
    assert_eq!(face_of(shape, None, |_| true).map(|t| t.action.as_ref()), Some("rectangle"));
    assert_eq!(face_of(shape, Some("circle3"), |_| true).map(|t| t.action.as_ref()), Some("circle3"));
    assert_eq!(
        face_of(shape, Some("line"), |_| true).map(|t| t.action.as_ref()),
        Some("rectangle"),
        "a tool from another family leaves the face"
    );
}

#[test]
fn a_face_passes_over_a_variant_this_build_cannot_run() {
    let rail = rail();
    let shape = find(&rail, "sketch:shape").expect("shape family");
    let face = |chosen, built: &[&str]| face_of(shape, chosen, |a| built.contains(&a)).map(|t| t.action.to_string());
    assert_eq!(face(None, &["circle", "slot"]).as_deref(), Some("circle"), "an unbuilt first variant is skipped");
    assert_eq!(face(Some("polygon"), &["circle", "slot"]).as_deref(), Some("circle"), "and an unbuilt pick");
    assert_eq!(face(Some("slot"), &["circle", "slot"]).as_deref(), Some("slot"));
    assert_eq!(face(None, &[]).as_deref(), Some("rectangle"), "none built keeps the first");
}

#[test]
fn a_hotkey_switches_its_familys_remembered_variant() {
    let rail = rail();
    let mut chosen = HashMap::new();
    let face = |chosen: &HashMap<_, _>, id: &str| {
        let f = find(&rail, id).unwrap();
        face_of(f, chosen.get(&f.id).map(|s: &gpui::SharedString| s.as_ref()), |_| true).unwrap().action.to_string()
    };
    for (key, id) in [("arc", "sketch:curve"), ("circle", "sketch:shape"), ("line", "sketch:curve")] {
        follow_armed(&rail, &mut chosen, key);
        assert_eq!(face(&chosen, id), key);
    }
    assert_eq!(face(&chosen, "sketch:shape"), "circle", "a key on Curve leaves Shape's face");
    follow_armed(&rail, &mut chosen, "trim");
    assert_eq!(chosen.len(), 2, "a tool on its own row has no face to move");
}

#[test]
fn the_shipped_sketch_keys_still_name_tools_on_the_rail() {
    let on_rail: HashSet<&str> = tools().map(|t| t.action).collect();
    let keyed: Vec<&str> = crate::commands::keys::table()
        .into_iter()
        .filter(|s| s.combo.is_some() && on_rail.contains(s.action))
        .map(|s| s.action)
        .collect();
    for a in ["line", "arc", "rectangle", "circle", "trim", "offset", "dimension", "fillet-sketch"] {
        assert!(keyed.contains(&a), "{a} keeps its key");
    }
    let rail = rail();
    assert_eq!(family_of(&rail, "centerRectangle").map(|f| f.id.as_ref()), Some("sketch:shape"));
    assert_eq!(family_of(&rail, "arc").map(|f| f.id.as_ref()), Some("sketch:curve"));
    assert_eq!(family_of(&rail, "fix").map(|f| f.id.as_ref()), Some("sketch:constrain"));
    assert!(family_of(&rail, "trim").is_none());
}
