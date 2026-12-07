use serde_json::{json, Map, Value};

use super::*;
use crate::items::{body_elements, body_tree, elements_of, BodyRef, Trees};

fn doc(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn rig() -> Map<String, Value> {
    doc(json!({
        "features": [{"id": "f1", "type": "box"}, {"id": "s1", "type": "sketch"}, {"id": "p1", "type": "datumPlane"}],
        "elements": [{"id": "e1", "name": "Rig"}, {"id": "e2", "name": "Arm", "parent": "e1"}, {"id": "e3", "name": "Hand", "parent": "e2"}],
        "bodyElement": {"body1": "e1", "body2": "e2", "body3": "e3"},
    }))
}

fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_new_element_takes_the_first_free_id_and_a_name_its_siblings_lack() {
    let els = elements_of(&rig());
    assert_eq!(next_element_id(&els), "e4");
    let gap = vec![ElementDef { id: "e2".into(), name: "A".into(), parent: None }];
    assert_eq!(next_element_id(&gap), "e3");
    assert_eq!(next_element_id(&[]), "e1");
    let named = elements_of(&doc(json!({"elements": [
        {"id": "a", "name": "Element"}, {"id": "b", "name": "element 2"}, {"id": "c", "name": "Element", "parent": "a"},
    ]})));
    assert_eq!(fresh_element_name(&named, None, "Element"), "Element 3");
    assert_eq!(fresh_element_name(&named, Some("a"), "Element"), "Element 2");
    assert_eq!(fresh_element_name(&named, Some("c"), "Element"), "Element");
}

#[test]
fn adding_an_element_files_the_bodies_and_saves_in_the_fc1_shape() {
    let mut d = doc(json!({}));
    add_element(&mut d, "e1", "Rig", None, &ids(&["body1", "body2"])).unwrap();
    add_element(&mut d, "e2", "Arm", Some("e1"), &[]).unwrap();
    assert_eq!(d["elements"], json!([{"id": "e1", "name": "Rig"}, {"id": "e2", "name": "Arm", "parent": "e1"}]));
    assert_eq!(d["bodyElement"], json!({"body1": "e1", "body2": "e1"}));
    assert!(add_element(&mut d, "e1", "Again", None, &[]).is_err());
    // A parent that is not there puts it at the top level.
    add_element(&mut d, "e3", "Loose", Some("gone"), &[]).unwrap();
    assert_eq!(d["elements"][2], json!({"id": "e3", "name": "Loose"}));
}

#[test]
fn moving_bodies_to_the_top_level_drops_the_empty_table() {
    let mut d = rig();
    set_bodies_element(&mut d, &ids(&["body1", "body2"]), Some("e3")).unwrap();
    assert_eq!(body_elements(&d)["body1"], "e3");
    set_bodies_element(&mut d, &ids(&["body1", "body2", "body3"]), None).unwrap();
    assert!(!d.contains_key("bodyElement"));
    // An element that is gone files nothing.
    set_bodies_element(&mut d, &ids(&["body1"]), Some("nope")).unwrap();
    assert!(!d.contains_key("bodyElement"));
}

#[test]
fn an_element_never_goes_inside_itself() {
    let mut d = rig();
    let els = elements_of(&d);
    assert_eq!(subtree_of(&els, "e1"), ["e1", "e2", "e3"].map(String::from).into());
    assert!(!can_reparent(&els, "e1", Some("e3")));
    assert!(!can_reparent(&els, "e2", Some("e2")));
    assert!(can_reparent(&els, "e3", Some("e1")));
    assert!(set_element_parent(&mut d, "e1", Some("e3")).is_err());
    assert_eq!(d, rig());
    set_element_parent(&mut d, "e3", None).unwrap();
    assert_eq!(d["elements"][2], json!({"id": "e3", "name": "Hand"}));
    set_element_parent(&mut d, "e1", Some("e3")).unwrap();
    assert_eq!(d["elements"][0]["parent"], "e3");
}

#[test]
fn deleting_an_element_lifts_its_bodies_and_children_into_its_parent() {
    let mut d = rig();
    remove_element(&mut d, "e2").unwrap();
    assert_eq!(d["elements"], json!([{"id": "e1", "name": "Rig"}, {"id": "e3", "name": "Hand", "parent": "e1"}]));
    assert_eq!(d["bodyElement"], json!({"body1": "e1", "body2": "e1", "body3": "e3"}));
    remove_element(&mut d, "e1").unwrap();
    assert_eq!(d["elements"], json!([{"id": "e3", "name": "Hand"}]));
    assert_eq!(d["bodyElement"], json!({"body3": "e3"}));
    remove_element(&mut d, "e3").unwrap();
    assert!(!d.contains_key("elements") && !d.contains_key("bodyElement"));
    assert!(remove_element(&mut d, "e3").is_err());
}

#[test]
fn a_path_names_every_folder_from_the_root_even_in_a_cycle() {
    let els = elements_of(&rig());
    assert_eq!(element_path(&els, "e3"), "Rig / Arm / Hand");
    assert_eq!(ancestry_of(&els, "e3"), ids(&["e3", "e2", "e1"]));
    let cyc = elements_of(&doc(json!({"elements": [
        {"id": "a", "name": "A", "parent": "b"}, {"id": "b", "name": "B", "parent": "a"},
    ]})));
    assert_eq!(ancestry_of(&cyc, "a"), ids(&["a", "b"]));
}

#[test]
fn bodies_dropped_on_a_loose_body_make_an_element_holding_both() {
    let mut d = doc(json!({}));
    let on = DropOn::Body("body1".into());
    drop_edit(&mut d, &Dragged::Bodies(ids(&["body1", "body2"])), &on, ("e1", "Element")).unwrap();
    assert_eq!(d["elements"], json!([{"id": "e1", "name": "Element"}]));
    assert_eq!(d["bodyElement"], json!({"body1": "e1", "body2": "e1"}));
    // Onto a body already filed, the dragged ones join its element.
    drop_edit(&mut d, &Dragged::Bodies(ids(&["body3"])), &on, ("e2", "Element 2")).unwrap();
    assert_eq!(d["bodyElement"]["body3"], "e1");
    assert_eq!(elements_of(&d).len(), 1);
    // A body dropped on itself alone does nothing.
    assert!(drop_edit(&mut d, &Dragged::Bodies(ids(&["body1"])), &on, ("e2", "x")).is_err());
}

#[test]
fn drops_on_heads_file_bodies_and_move_elements() {
    let mut d = rig();
    let els = elements_of(&d);
    let arm = Dragged::Element("e2".into());
    assert!(!can_drop(&els, &arm, &DropOn::Element("e3".into())));
    assert!(!can_drop(&els, &arm, &DropOn::Body("body1".into())));
    assert!(can_drop(&els, &arm, &DropOn::TopLevel));
    drop_edit(&mut d, &arm, &DropOn::TopLevel, ("", "")).unwrap();
    assert!(d["elements"][1].get("parent").is_none());
    drop_edit(&mut d, &Dragged::Bodies(ids(&["body1"])), &DropOn::Element("e3".into()), ("", "")).unwrap();
    drop_edit(&mut d, &Dragged::Bodies(ids(&["body2"])), &DropOn::TopLevel, ("", "")).unwrap();
    assert_eq!(d["bodyElement"], json!({"body1": "e3", "body3": "e3"}));
}

#[test]
fn deleting_rows_mixes_steps_bodies_and_elements_in_one_edit() {
    let mut d = rig();
    let keys = ids(&["s:s1", "b:body1", "b:body2", "e:e2", "o:XY", "l:light1", "s:s1"]);
    assert_eq!(delete_targets(&keys), (ids(&["s1"]), ids(&["body1", "body2"]), ids(&["e2"])));
    delete_rows(&mut d, &keys).unwrap();
    let types: Vec<&str> = d["features"].as_array().unwrap().iter().map(|f| f["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["box", "datumPlane", "removeBody"]);
    assert_eq!(d["features"][2]["bodies"], json!(["body1", "body2"]));
    assert_eq!(d["elements"], json!([{"id": "e1", "name": "Rig"}, {"id": "e3", "name": "Hand", "parent": "e1"}]));
    assert!(delete_rows(&mut d, &ids(&["o:XY", "f:Bodies"])).is_err());
}

#[test]
fn a_move_target_is_only_spent_when_every_picked_body_is_already_there() {
    let d = rig();
    assert!(all_filed_in(&d, &ids(&["body2"]), Some("e2")));
    assert!(!all_filed_in(&d, &ids(&["body1", "body2"]), Some("e2")));
    assert!(!all_filed_in(&d, &ids(&["body1", "body2"]), Some("e1")));
    assert!(all_filed_in(&d, &ids(&["body9"]), None));
    assert!(!all_filed_in(&d, &ids(&["body9", "body1"]), None));
}

#[test]
fn a_mixed_delete_skips_bodies_its_steps_took_and_never_reuses_their_ids() {
    let mut d = doc(json!({
        "features": [{"id": "f1", "type": "box"}, {"id": "f2", "type": "box"}, {"id": "f3", "type": "box"}],
        "bodyIds": {"f1:0": "body1", "f3:0": "body3"},
    }));
    delete_rows(&mut d, &ids(&["s:f3", "b:body1", "b:body3", "b:loose"])).unwrap();
    let fs = d["features"].as_array().unwrap();
    assert_eq!(fs.len(), 3);
    assert_eq!(fs[2]["type"], "removeBody");
    assert_eq!(fs[2]["bodies"], json!(["body1", "loose"]));
    assert_eq!(fs[2]["id"], "f4");

    let mut d = doc(json!({"features": [{"id": "f1", "type": "box"}], "bodyIds": {"f1:0": "body1"}}));
    delete_rows(&mut d, &ids(&["s:f1", "b:body1"])).unwrap();
    assert_eq!(d["features"], json!([]));
}

#[test]
fn the_tree_shows_what_the_edits_wrote() {
    let mut d = doc(json!({}));
    add_element(&mut d, "e1", "Rig", None, &ids(&["body2"])).unwrap();
    add_element(&mut d, "e2", "Empty", Some("e1"), &[]).unwrap();
    let bodies = [BodyRef::new("body1", "A"), BodyRef::new("body2", "B")];
    let tree = body_tree(&bodies, &Trees::new(), &elements_of(&d), &body_elements(&d));
    assert_eq!(tree.groups.len(), 1);
    assert_eq!(tree.groups[0].children[0].label, "Empty");
    assert_eq!(tree.groups[0].body_ids(), ids(&["body2"]));
    assert_eq!(tree.loose.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["body1"]);
}
