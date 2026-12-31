use serde_json::{json, Value};

use super::super::material::{id_of, library, Doc, LIBRARY_KEY};
use super::{fresh_name, group_of, grouped, members, names, rename_group, set_group};

fn lib() -> Vec<Value> {
    let m = |id: &str, group: Option<&str>| {
        let mut m = json!({"id": id, "name": id, "color": "#336699"});
        if let Some(g) = group {
            m["group"] = json!(g);
        }
        m
    };
    vec![
        m("a", Some("wood")),
        m("b", Some("Lamp")),
        m("c", None),
        m("d", Some("metal")),
        m("e", Some("Lamp")),
        m("f", Some("  ")),
    ]
}

fn doc() -> Doc {
    let mut d = Doc::new();
    d.insert(LIBRARY_KEY.into(), Value::Array(lib()));
    d
}

#[test]
fn a_library_stands_as_loose_then_own_then_shipped_groups() {
    let list = lib();
    let rows: Vec<&Value> = list.iter().collect();
    let got: Vec<(Option<&str>, Vec<&str>)> =
        grouped(&rows).into_iter().map(|(g, of)| (g, of.into_iter().filter_map(id_of).collect())).collect();
    let want =
        [(None, vec!["c", "f"]), (Some("Lamp"), vec!["b", "e"]), (Some("metal"), vec!["d"]), (Some("wood"), vec!["a"])];
    assert_eq!(got, want);
    assert_eq!(names(&list), ["Lamp", "metal", "wood"]);
    assert_eq!(members(&list, None), ["c", "f"]);
}

#[test]
fn materials_move_between_groups_and_out_of_them() {
    let mut d = doc();
    set_group(&mut d, &["a".into(), "c".into()], Some(" Shop "));
    assert_eq!(members(&library(Some(&d)), Some("Shop")), ["a", "c"]);
    set_group(&mut d, &["a".into(), "b".into()], Some(" "));
    assert_eq!(members(&library(Some(&d)), None), ["a", "b", "f"]);
    assert!(library(Some(&d))[0].get("group").is_none());
}

#[test]
fn a_renamed_group_joins_one_of_that_name_and_none_dissolves_it() {
    let mut d = doc();
    rename_group(&mut d, "Lamp", Some("metal"));
    assert_eq!(members(&library(Some(&d)), Some("metal")), ["b", "d", "e"]);
    rename_group(&mut d, "metal", None);
    assert!(library(Some(&d)).iter().all(|m| group_of(m) != Some("metal")));
}

#[test]
fn a_fresh_group_counts_past_the_ones_there_in_any_case() {
    assert_eq!(fresh_name(&lib(), "Group"), "Group");
    assert_eq!(fresh_name(&lib(), "LAMP"), "LAMP 2");
}
