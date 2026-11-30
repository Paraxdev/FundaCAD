use serde_json::json;

use super::*;

fn doc(v: Value) -> serde_json::Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn head(i: usize, m: &str, c: &str) -> ToolheadFilament {
    ToolheadFilament {
        index: i,
        vendor: String::new(),
        material: m.into(),
        sub_type: String::new(),
        color: c.into(),
        present: true,
    }
}

fn palette() -> Value {
    json!([
        {"name": "White", "color": "#FFFFFF", "material": "PLA"},
        {"name": "Red", "color": "#FF0000", "material": "PETG"},
        {"name": "", "color": "#00FF00"},
    ])
}

#[test]
fn a_document_without_a_palette_prints_one_slot() {
    let one = used_slots(None, &["a", "b"]);
    assert_eq!(one.len(), 1);
    assert_eq!((one[0].index, one[0].name.as_str(), one[0].color.as_str()), (0, "Filament 1", "#808080"));
    assert_eq!(one[0].material, None);
    assert_eq!(used_slots(Some(&doc(json!({"bodyColors": {"a": 2}}))), &["a"]).len(), 1);
}

#[test]
fn the_slots_are_the_ones_the_built_bodies_use() {
    let d = doc(json!({"palette": palette(), "bodyColors": {"a": 1, "b": 2, "gone": 0}}));
    let slots = used_slots(Some(&d), &["a", "b"]);
    let picked: Vec<(usize, &str, Option<&str>)> =
        slots.iter().map(|s| (s.index, s.name.as_str(), s.material.as_deref())).collect();
    assert_eq!(picked, [(1, "Red", Some("PETG")), (2, "Filament 3", None)]);
}

#[test]
fn a_body_without_a_slot_prints_with_the_first() {
    let d = doc(json!({"palette": palette(), "bodyColors": {"a": 1, "bad": 9}}));
    let slots = used_slots(Some(&d), &["a", "b", "bad"]);
    assert_eq!(slots.iter().map(|s| s.index).collect::<Vec<_>>(), [0, 1]);
}

#[test]
fn before_a_build_every_assignment_counts() {
    let d = doc(json!({"palette": palette(), "bodyColors": {"a": 2, "b": 2}}));
    assert_eq!(used_slots(Some(&d), &[]).iter().map(|s| s.index).collect::<Vec<_>>(), [2]);
}

#[test]
fn each_slot_starts_on_its_auto_match_and_can_be_moved() {
    let heads = [head(0, "PLA", "#FFFFFF"), head(1, "PETG", "#FF0000"), head(2, "PLA", "#00FF00"), head(3, "", "")];
    let d = doc(json!({"palette": palette(), "bodyColors": {"a": 0, "b": 1}}));
    let mut m = Mapping::new(used_slots(Some(&d), &["a", "b"]), &heads);
    assert_eq!(m.map_table(), [(0, 0), (1, 1)]);
    assert!(m.pick(1, 3, &heads));
    assert_eq!(m.map_table(), [(0, 0), (1, 3)]);
    assert!(!m.pick(0, 7, &heads), "a toolhead the printer lacks is refused");
    assert!(!m.pick(5, 0, &heads));
    assert_eq!(m.map_table(), [(0, 0), (1, 3)]);
}

#[test]
fn without_toolheads_each_slot_keeps_its_index() {
    let d = doc(json!({"palette": palette(), "bodyColors": {"a": 2}}));
    let m = Mapping::new(used_slots(Some(&d), &["a"]), &[]);
    assert_eq!(m.map_table(), [(2, 2)]);
}
