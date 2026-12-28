use super::*;

#[test]
fn ids_are_assigned_by_type_and_are_unique() {
    let d = doc_with(&[
        json!({"type": "box", "length": 1, "width": 1, "height": 1}),
        json!({"type": "box", "length": 2, "width": 2, "height": 2}),
        json!({"type": "fillet", "edges": [], "radius": 1}),
    ]);
    assert_eq!(m::feature_ids(&d), ["bx1", "bx2", "fil1"]);
}

#[test]
fn an_explicit_id_is_kept_and_a_duplicate_is_refused() {
    let mut d = doc_with(&[json!({"id": "hub", "type": "cylinder", "radius": 1, "height": 1})]);
    assert_eq!(m::feature_ids(&d), ["hub"]);
    let again =
        m::add_feature(&mut d, &json!({"id": "hub", "type": "box", "length": 1, "width": 1, "height": 1}), None);
    assert!(again.is_err(), "a duplicate id was accepted");
    assert_eq!(m::feature_ids(&d), ["hub"], "the refused add still changed the document");
}

#[test]
fn insert_and_move_put_a_feature_where_asked() {
    let mut d = doc_with(&[
        json!({"id": "a", "type": "box", "length": 1, "width": 1, "height": 1}),
        json!({"id": "c", "type": "box", "length": 1, "width": 1, "height": 1}),
    ]);
    m::add_feature(&mut d, &json!({"id": "b", "type": "box", "length": 1, "width": 1, "height": 1}), Some(1)).unwrap();
    assert_eq!(m::feature_ids(&d), ["a", "b", "c"]);
    m::move_feature(&mut d, "b", 2).unwrap();
    assert_eq!(m::feature_ids(&d), ["a", "c", "b"]);
}

#[test]
fn a_patch_merges_and_a_null_removes() {
    let mut d = doc_with(&[json!({"id": "pp", "type": "press-pull", "face": {},
                                  "distance": 2, "operation": "join",
                                  "upTo": {"kind": "face"}})]);
    m::update_feature(&mut d, "pp", &json!({"distance": 5}), false).unwrap();
    let f = &m::features(&d)[0];
    assert_eq!(f["distance"], json!(5));
    assert!(f.get("upTo").is_some(), "a merge must not drop fields it was not given");
    m::update_feature(&mut d, "pp", &json!({"upTo": null}), false).unwrap();
    assert!(m::features(&d)[0].get("upTo").is_none(), "a null in a patch has to remove the field");
}

#[test]
fn replace_swaps_the_body_but_keeps_the_id() {
    let mut d = doc_with(&[json!({"id": "pp", "type": "press-pull", "face": {},
                                  "distance": 2, "operation": "join",
                                  "upTo": {"kind": "face"}})]);
    m::update_feature(
        &mut d,
        "pp",
        &json!({"type": "press-pull", "face": {}, "distance": 1, "operation": "cut"}),
        true,
    )
    .unwrap();
    let f = &m::features(&d)[0];
    assert_eq!(f["id"], json!("pp"));
    assert!(f.get("upTo").is_none());
    assert_eq!(f["operation"], json!("cut"));
}

fn chute() -> m::Doc {
    doc_with(&[
        json!({"id": "bx", "type": "box", "length": 20, "width": 20, "height": 10}),
        json!({"id": "chute_edges", "type": "fillet", "radius": 1,
               "edges": {"kind": "edge", "by": "all", "body": "body1"}}),
    ])
}

#[test]
fn a_patch_can_change_the_type_when_the_new_fields_come_with_it() {
    let mut d = chute();
    m::update_feature(&mut d, "chute_edges", &json!({"type": "chamfer", "distance": 0.8, "radius": null}), false)
        .unwrap();
    let f = &m::features(&d)[1];
    assert_eq!(f["type"], json!("chamfer"));
    assert_eq!(f["distance"], json!(0.8));
    assert!(f.get("radius").is_none(), "the null had to remove radius");
    assert_eq!(f["edges"]["by"], json!("all"), "the edges carry over");
}

#[test]
fn a_type_change_missing_the_new_types_fields_is_refused_and_changes_nothing() {
    let mut d = chute();
    let before = m::features(&d).to_vec();
    let e = m::update_feature(&mut d, "chute_edges", &json!({"type": "chamfer", "radius": null}), false)
        .expect_err("a chamfer with no distance was accepted");
    assert!(e.0.contains("distance"), "{e}");
    assert!(e.0.contains("chamfer"), "{e}");
    assert_eq!(m::features(&d), &before[..], "the refused update still changed the document");

    let e = m::update_feature(&mut d, "chute_edges", &json!({"type": "press-pull"}), false)
        .expect_err("a press-pull with no face or distance was accepted");
    assert!(e.0.contains("face") && e.0.contains("distance"), "{e}");
    assert_eq!(m::features(&d), &before[..]);
}

#[test]
fn a_replace_that_changes_the_type_is_checked_against_the_new_type() {
    let mut d = chute();
    let e = m::update_feature(
        &mut d,
        "chute_edges",
        &json!({"type": "chamfer", "edges": {"kind": "edge", "by": "all", "body": "body1"}}),
        true,
    )
    .expect_err("a chamfer with no distance was accepted");
    assert!(e.0.contains("distance"), "{e}");
    m::update_feature(
        &mut d,
        "chute_edges",
        &json!({"type": "chamfer", "distance": 1,
                "edges": {"kind": "edge", "by": "all", "body": "body1"}}),
        true,
    )
    .unwrap();
    assert_eq!(m::features(&d)[1]["type"], json!("chamfer"));
}

#[test]
fn a_field_a_core_feature_does_not_read_is_refused_and_changes_nothing() {
    let mut d = chute();
    let before = m::features(&d).to_vec();
    let e = m::add_feature(
        &mut d,
        &json!({"type": "move", "dx": 5, "dy": 0, "dz": 0, "rx": 0, "ry": 0, "rz": 0, "targets": ["body1"]}),
        None,
    )
    .expect_err("a move with targets was accepted");
    assert!(e.0.contains("\"targets\"") && e.0.contains("\"bodies\""), "{e}");
    assert_eq!(m::features(&d), &before[..]);

    let e = m::update_feature(&mut d, "chute_edges", &json!({"radious": 2}), false)
        .expect_err("a misspelt radius was accepted");
    assert!(e.0.contains("\"radious\"") && e.0.contains("fillet"), "{e}");
    let e = m::update_feature(
        &mut d,
        "bx",
        &json!({"type": "box", "length": 1, "width": 1, "height": 1, "depth": 3}),
        true,
    )
    .expect_err("a replace with an unread field was accepted");
    assert!(e.0.contains("\"depth\""), "{e}");
    assert_eq!(m::features(&d), &before[..]);
}

#[test]
fn a_label_a_plugin_field_and_a_field_already_there_are_not_refused() {
    let mut d = chute();
    m::add_feature(
        &mut d,
        &json!({"id": "b2", "type": "box", "length": 1, "width": 1, "height": 1, "name": "Lid"}),
        None,
    )
    .expect("any feature may carry a name");
    m::add_feature(&mut d, &json!({"type": "elephantFootChamfer", "size": 0.4, "anyPluginKey": 1}), None)
        .expect("a plugin's feature is not checked here");
    d.get_mut("features").expect("features")[0]["futureField"] = json!(true);
    m::update_feature(&mut d, "bx", &json!({"length": 30}), false)
        .expect("a field from a newer build that this patch did not send stays");
    assert_eq!(m::features(&d)[0]["futureField"], json!(true));
}

#[test]
fn a_mirror_that_names_bodies_writes_its_plane_as_a_name_object() {
    let mut d = chute();
    m::add_feature(&mut d, &json!({"id": "m1", "type": "mirror", "plane": "YZ", "bodies": ["body1"]}), None).unwrap();
    m::add_feature(&mut d, &json!({"id": "m2", "type": "mirror", "plane": "XZ"}), None).unwrap();
    let f = |d: &m::Doc, id: &str| m::features(d).iter().find(|f| f["id"] == id).cloned().unwrap();
    assert_eq!(f(&d, "m1")["plane"], json!({"name": "YZ"}));
    assert_eq!(f(&d, "m2")["plane"], json!("XZ"), "without bodies the old form stays");
    m::update_feature(&mut d, "m2", &json!({"bodies": ["body1"]}), false).unwrap();
    assert_eq!(f(&d, "m2")["plane"], json!({"name": "XZ"}));
    m::update_feature(&mut d, "m1", &json!({"plane": "XY"}), false).unwrap();
    assert_eq!(f(&d, "m1")["plane"], json!({"name": "XY"}));
}

#[test]
fn a_new_id_is_not_one_a_parameter_still_names() {
    let mut d = doc_with(&[json!({"id": "ex1", "type": "box", "length": 1, "width": 1, "height": 1})]);
    let defs = json!({
        "a": {"expr": "3", "target": {"kind": "feature", "feature": "ex2", "field": "distance"}},
        "b": {"expr": "4", "target": {"kind": "constraint", "sketch": "ex3", "constraint": "d1"}},
        "c": {"expr": "5"},
    });
    d.insert("paramDefs".into(), defs);
    assert_eq!(m::next_id(&d, "ex"), "ex4");
}
