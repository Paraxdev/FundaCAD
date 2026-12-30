use std::collections::{HashMap, HashSet};

use super::model::{face_of, family_of, find, follow_armed, gaps, rows, sketch_rail, Entry, Style};
use super::sketch::tools;

fn rail() -> Vec<Entry> {
    sketch_rail(&|_: &str| None)
}

fn actions(rail: &[Entry], id: &str) -> Vec<String> {
    find(rail, id).expect(id).items.iter().map(|e| e.key().to_string()).collect()
}

#[test]
fn the_rail_keeps_every_tool_once_in_one_flat_column() {
    let actions: Vec<&str> = tools().map(|t| t.action).collect();
    assert_eq!(actions.len(), actions.iter().collect::<HashSet<_>>().len());
    assert_eq!(actions.len(), 44);
    let rail = rail();
    assert_eq!(rows(&rail), 17);
    assert_eq!(gaps(&rail), 3);
    assert!(rail.iter().all(|e| !matches!(e, Entry::Family(f) if f.style != Style::Variants)), "no categories");
}

#[test]
fn the_rail_reads_draw_then_modify_then_transform_then_constrain() {
    let rail = rail();
    let keys: Vec<&str> = rail.iter().filter(|e| !matches!(e, Entry::Gap(_))).map(|e| e.key().as_ref()).collect();
    assert_eq!(
        keys,
        [
            "sketch:line",
            "arc",
            "sketch:spline",
            "sketch:rectangle",
            "sketch:circle",
            "polygon",
            "slot",
            "text",
            "project",
            "sketch:offset",
            "trim",
            "sketch:corner",
            "move-sketch",
            "mirror-sketch",
            "sketch:pattern",
            "dimension",
            "sketch:constrain",
        ]
    );
    assert!(!matches!(rail.first(), Some(Entry::Gap(_))) && !matches!(rail.last(), Some(Entry::Gap(_))));
}

#[test]
fn rectangle_and_circle_name_their_variants_short() {
    let rail = rail();
    assert_eq!(actions(&rail, "sketch:rectangle"), ["rectangle", "centerRectangle", "rectangle3"]);
    assert_eq!(actions(&rail, "sketch:circle"), ["circle", "circle2", "circle3", "ellipse"]);
    let short = |id: &str| -> Vec<String> {
        find(&rail, id)
            .unwrap()
            .items
            .iter()
            .filter_map(|e| if let Entry::Tool(t) = e { Some(t.short().to_string()) } else { None })
            .collect()
    };
    assert_eq!(short("sketch:rectangle"), ["Corner", "Center", "3 Point"]);
    assert_eq!(short("sketch:circle"), ["Center", "2 Point", "3 Point", "Ellipse"]);
    assert_eq!(
        short("sketch:spline"),
        ["Spline", "Control Point Spline"],
        "a variant without a short name keeps its label"
    );
    for id in ["sketch:rectangle", "sketch:circle", "sketch:spline"] {
        assert_eq!(find(&rail, id).unwrap().style, Style::Variants);
    }
}

#[test]
fn a_familys_face_is_the_variant_last_picked_else_its_first() {
    let rail = rail();
    let rect = find(&rail, "sketch:rectangle").expect("rectangle family");
    assert_eq!(face_of(rect, None, |_| true).map(|t| t.action.as_ref()), Some("rectangle"));
    assert_eq!(face_of(rect, Some("rectangle3"), |_| true).map(|t| t.action.as_ref()), Some("rectangle3"));
    assert_eq!(
        face_of(rect, Some("circle"), |_| true).map(|t| t.action.as_ref()),
        Some("rectangle"),
        "a tool from another family leaves the face"
    );
}

#[test]
fn a_face_passes_over_a_variant_this_build_cannot_run() {
    let rail = rail();
    let circle = find(&rail, "sketch:circle").expect("circle family");
    let face = |chosen, built: &[&str]| face_of(circle, chosen, |a| built.contains(&a)).map(|t| t.action.to_string());
    assert_eq!(face(None, &["circle2", "circle3"]).as_deref(), Some("circle2"), "an unbuilt first variant is skipped");
    assert_eq!(face(Some("circle"), &["circle2", "circle3"]).as_deref(), Some("circle2"), "and an unbuilt pick");
    assert_eq!(face(Some("circle3"), &["circle2", "circle3"]).as_deref(), Some("circle3"));
    assert_eq!(face(None, &[]).as_deref(), Some("circle"), "none built keeps the first");
}

#[test]
fn a_hotkey_switches_its_familys_remembered_variant() {
    let rail = rail();
    let mut chosen = HashMap::new();
    let face = |chosen: &HashMap<_, _>, id: &str| {
        let f = find(&rail, id).unwrap();
        face_of(f, chosen.get(&f.id).map(|s: &gpui::SharedString| s.as_ref()), |_| true).unwrap().action.to_string()
    };
    for (key, id) in
        [("circle3", "sketch:circle"), ("centerRectangle", "sketch:rectangle"), ("circle", "sketch:circle")]
    {
        follow_armed(&rail, &mut chosen, key);
        assert_eq!(face(&chosen, id), key);
    }
    assert_eq!(face(&chosen, "sketch:rectangle"), "centerRectangle", "a key on Circle leaves Rectangle's face");
    follow_armed(&rail, &mut chosen, "trim");
    follow_armed(&rail, &mut chosen, "arc");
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
    assert_eq!(family_of(&rail, "centerRectangle").map(|f| f.id.as_ref()), Some("sketch:rectangle"));
    assert_eq!(family_of(&rail, "circle2").map(|f| f.id.as_ref()), Some("sketch:circle"));
    assert_eq!(family_of(&rail, "fix").map(|f| f.id.as_ref()), Some("sketch:constrain"));
    assert_eq!(family_of(&rail, "point").map(|f| f.id.as_ref()), Some("sketch:line"));
    assert_eq!(family_of(&rail, "tie-loose-ends").map(|f| f.id.as_ref()), Some("sketch:constrain"));
    assert!(family_of(&rail, "trim").is_none() && family_of(&rail, "arc").is_none());
}
