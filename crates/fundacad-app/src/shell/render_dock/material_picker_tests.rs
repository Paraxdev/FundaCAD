use std::prelude::v1::test;

use serde_json::json;

use super::*;

fn library() -> Vec<Value> {
    let m = |id: &str, name: &str, group: Option<&str>| {
        let mut m = json!({"id": id, "name": name, "color": "#808080", "metalness": 0.0, "roughness": 0.9});
        if let Some(g) = group {
            m["group"] = json!(g);
        }
        m
    };
    vec![
        m("oak", "Oak", Some("wood")),
        m("own", "Mine", None),
        m("tin", "Tin", Some("metal")),
        m("ash", "Ash", Some("wood")),
    ]
}

fn ids(groups: &[(String, Vec<Offer>)]) -> Vec<Vec<&str>> {
    groups.iter().map(|(_, of)| of.iter().map(|o| o.id.as_str()).collect()).collect()
}

#[test]
fn every_other_material_is_offered_in_the_librarys_groups() {
    let library = library();
    let all = offers(&library, "own", "");
    assert_eq!(ids(&all), [vec!["tin"], vec!["oak", "ash"]]);
    assert_eq!(all[1].0, "Wood");
    assert_eq!(ids(&offers(&library, "tin", "")), [vec!["own"], vec!["oak", "ash"]]);
}

#[test]
fn a_search_goes_over_names_and_finishes() {
    let library = library();
    assert_eq!(ids(&offers(&library, "own", " AS")), [vec!["ash"]]);
    assert!(offers(&library, "own", "zebra").is_empty());
    let words = finish_words(&offers(&library, "own", "oak")[0].1[0].look);
    assert_eq!(ids(&offers(&library, "own", &words)).concat().len(), 3, "{words}");
}
