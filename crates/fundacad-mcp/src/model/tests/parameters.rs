use super::*;

#[test]
fn a_parameter_table_evaluates_in_dependency_order() {
    let mut d = m::new_document();
    m::set_parameter(&mut d, "hub_d", &json!(54), "mm", None).unwrap();
    m::set_parameter(&mut d, "wall", &json!(2.4), "mm", None).unwrap();
    m::set_parameter(&mut d, "hub_r", &json!("hub_d/2 - wall"), "mm", None).unwrap();
    assert_eq!(params(&d), json!({"hub_d": 54.0, "hub_r": 24.6, "wall": 2.4}));
}

#[test]
fn the_derived_cache_is_rewritten_when_a_dependency_changes() {
    // The cache is the interface to the engine, which has no evaluator. A
    // dependent left at its old number is a document that builds at a dimension
    // nobody asked for.
    let mut d = m::new_document();
    m::set_parameter(&mut d, "hub_d", &json!(54), "mm", None).unwrap();
    m::set_parameter(&mut d, "hub_r", &json!("hub_d/2"), "mm", None).unwrap();
    m::set_parameter(&mut d, "hub_d", &json!(60), "mm", None).unwrap();
    assert_eq!(params(&d)["hub_r"], json!(30.0));
    assert_eq!(m::param_defs(&d)["hub_r"]["expr"], json!("hub_d/2"), "the expression must survive the edit");
}

#[test]
fn a_bad_definition_is_refused_and_leaves_the_table_as_it_was() {
    let mut d = m::new_document();
    m::set_parameter(&mut d, "a", &json!(3), "mm", None).unwrap();
    let before = params(&d);
    let out = m::set_parameter(&mut d, "b", &json!("a + nope"), "mm", None);
    assert!(out.is_err(), "an expression naming nothing was accepted");
    assert!(!m::param_defs(&d).contains_key("b"), "the refused definition was left behind");
    assert_eq!(params(&d), before);
}

#[test]
fn a_cycle_in_a_loaded_file_is_named_rather_than_looped_on() {
    // set_parameter cannot create a cycle (each name must already resolve), but
    // a hand-edited file can carry one, and the recompute has to terminate and
    // say which parameters are in it.
    let mut d = m::new_document();
    d.insert(
        "paramDefs".into(),
        json!({"x": {"expr": "y + 1", "value": 0, "unit": "mm"},
               "y": {"expr": "x + 1", "value": 0, "unit": "mm"},
               "ok": {"expr": "7", "value": 0, "unit": "mm"}}),
    );
    let issues = m::recompute_parameters(&mut d);
    let named: Vec<&String> = issues.keys().collect();
    assert_eq!(named, ["x", "y"], "{issues:?}");
    assert!(issues["x"].contains("cycle"), "{}", issues["x"]);
    assert_eq!(params(&d)["ok"], json!(7.0), "one bad definition must not take the table down");
}

#[test]
fn a_parameter_still_in_use_cannot_be_removed() {
    let mut d = m::new_document();
    m::set_parameter(&mut d, "a", &json!(3), "mm", None).unwrap();
    m::set_parameter(&mut d, "b", &json!("a * 2"), "mm", None).unwrap();
    let out = m::remove_parameter(&mut d, "a");
    let Err(e) = out else {
        panic!("a parameter with a dependent was removed");
    };
    assert!(e.0.contains('b'), "{}", e.0);
    assert!(m::param_defs(&d).contains_key("a"));
}

#[test]
fn redefining_a_parameter_keeps_how_the_panel_shows_it() {
    // The app's parameters panel stores a control, a group and a hidden flag on the definition;
    // changing the VALUE must not strip them, or the slider turns back into a text box.
    let mut d = m::new_document();
    m::set_parameter(&mut d, "rings", &json!(22), "count", None).unwrap();
    {
        let defs = d.get_mut("paramDefs").unwrap().as_object_mut().unwrap();
        let rings = defs.get_mut("rings").unwrap().as_object_mut().unwrap();
        rings.insert("control".into(), json!({"kind": "slider", "min": 1, "max": 40}));
        rings.insert("group".into(), json!("g1"));
        rings.insert("hidden".into(), json!(true));
    }
    m::set_parameter(&mut d, "rings", &json!(30), "count", None).unwrap();
    let kept = m::param_defs(&d)["rings"].clone();
    assert_eq!(kept["control"], json!({"kind": "slider", "min": 1, "max": 40}));
    assert_eq!(kept["group"], json!("g1"));
    assert_eq!(kept["hidden"], json!(true));
    assert_eq!(kept["value"], json!(30.0));
}

#[test]
fn a_check_blocks_a_removal_and_a_configuration_entry_goes_with_it() {
    let mut d = m::new_document();
    m::set_parameter(&mut d, "gap", &json!(0.5), "mm", None).unwrap();
    m::set_parameter(&mut d, "rings", &json!(22), "count", None).unwrap();
    d.insert(
        "paramExtras".into(),
        json!({
            "checks": [{"id": "k1", "expr": "gap >= 0.3", "message": "gap too small",
                        "level": "warning"}],
            "configurations": [{"id": "c1", "name": "Dense", "values": {"rings": "30"}}]
        }),
    );
    let out = m::remove_parameter(&mut d, "gap");
    let Err(e) = out else {
        panic!("a parameter a check reads was removed");
    };
    assert!(e.0.contains("gap too small"), "{}", e.0);
    m::remove_parameter(&mut d, "rings").unwrap();
    assert_eq!(d["paramExtras"]["configurations"][0]["values"], json!({}), "{:?}", d.get("paramExtras"));
}

#[test]
fn a_reserved_name_is_refused() {
    let mut d = m::new_document();
    for name in ["sin", "mm", "PI"] {
        assert!(
            m::set_parameter(&mut d, name, &json!(1), "mm", None).is_err(),
            "{name} was accepted as a parameter name"
        );
    }
}

fn field(d: &m::Doc, fid: &str, key: &str) -> Value {
    m::find_feature(d, fid).expect("feature").1[key].clone()
}

#[test]
fn a_joint_the_app_bound_to_a_parameter_moves_when_the_parameter_does() {
    // The app turns `angle: "press"` into a number plus a model parameter targeting the field, so once saved
    // the field only moves when the parameter's value is written back into it.
    let mut d = doc_with(&[
        json!({"id": "a", "type": "box", "length": 20, "width": 20, "height": 20}),
        json!({"id": "b", "type": "box", "length": 6, "width": 6, "height": 6}),
    ]);
    let face = |p: [f64; 3], body: &str| json!({"kind": "face", "by": "nearest", "point": p, "body": body});
    m::add_feature(
        &mut d,
        &json!({"id": "j", "type": "joint", "moving": "body2", "mode": "revolute", "angle": 30, "offset": 2,
                "mate": {"body": "body2", "face": face([50.0, 0.0, -3.0], "body2")},
                "to": {"body": "body1", "face": face([0.0, 0.0, 10.0], "body1")}}),
        None,
    )
    .unwrap();
    d.insert(
        "paramDefs".into(),
        json!({"press": {"expr": "30", "value": 30, "unit": "deg"},
               "d1": {"expr": "press", "value": 30, "unit": "deg",
                      "target": {"kind": "feature", "feature": "j", "field": "angle"}},
               "d2": {"expr": "press", "value": 30, "unit": "deg",
                      "target": {"kind": "feature", "feature": "j", "field": "moving"}}}),
    );

    m::set_parameter(&mut d, "press", &json!(75), "deg", None).unwrap();
    assert_eq!(field(&d, "j", "angle"), json!(75));
    assert_eq!(field(&d, "j", "offset"), json!(2), "a field nothing targets moved");
    assert_eq!(field(&d, "j", "moving"), json!("body2"), "a target naming a field the joint does not list was written");
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
}

#[test]
fn a_target_path_names_a_list_entry_by_its_id() {
    // `nodes.n2.sx` is the `sx` of the entry whose id is n2, wherever the list
    // has put it, as the app's `fieldHolder` reads it.
    let mut d = m::new_document();
    d.insert(
        "features".into(),
        json!([{"id": "o1", "type": "someNodes", "blend": 1,
                "nodes": [{"id": "n2", "x": 10, "sx": 3}, {"id": "n1", "x": 0, "sx": 5}]}]),
    );
    d.insert(
        "paramDefs".into(),
        json!({"size": {"expr": "3", "value": 3, "unit": "mm"},
               "d1": {"expr": "size * 2", "value": 6, "unit": "count",
                      "target": {"kind": "feature", "feature": "o1", "field": "nodes.n2.sx"}},
               "d2": {"expr": "size", "value": 3, "unit": "count",
                      "target": {"kind": "feature", "feature": "o1", "field": "nodes.n9.sx"}}}),
    );
    m::set_parameter(&mut d, "size", &json!(4.5), "mm", None).unwrap();
    assert_eq!(field(&d, "o1", "nodes"), json!([{"id": "n2", "x": 10, "sx": 9}, {"id": "n1", "x": 0, "sx": 5}]));
    assert_eq!(field(&d, "o1", "blend"), json!(1));
}

/// A cylinder whose radius the app bound to `r` through the model parameter d1.
fn bound_cylinder() -> m::Doc {
    let mut d = doc_with(&[json!({"id": "cy1", "type": "cylinder", "radius": 5, "height": 4})]);
    d.insert(
        "paramDefs".into(),
        json!({"r": {"expr": "5", "value": 5, "unit": "mm"},
               "d1": {"expr": "r", "value": 5, "unit": "mm",
                      "target": {"kind": "feature", "feature": "cy1", "field": "radius"}}}),
    );
    m::recompute_parameters(&mut d);
    d
}

#[test]
fn redefining_the_bound_parameter_itself_keeps_its_target() {
    // A sweep sets the parameter it is given, and that may be the one holding
    // the target, an app-made dN or a name typed into the field as `crank=30`.
    let mut d = bound_cylinder();
    m::set_parameter(&mut d, "d1", &json!("r * 2"), "mm", None).unwrap();
    assert_eq!(field(&d, "cy1", "radius"), json!(10));
    m::set_parameter(&mut d, "r", &json!(3), "mm", None).unwrap();
    assert_eq!(field(&d, "cy1", "radius"), json!(6), "the field stopped following r");
    m::set_parameter(&mut d, "d1", &json!(25), "mm", None).unwrap();
    assert_eq!(field(&d, "cy1", "radius"), json!(25));
    assert_eq!(m::param_defs(&d)["d1"]["target"], json!({"kind": "feature", "feature": "cy1", "field": "radius"}));
}

#[test]
fn a_binding_goes_with_its_feature_and_never_reaches_one_reusing_the_id() {
    let mut d = bound_cylinder();
    m::remove_feature(&mut d, "cy1").unwrap();
    assert!(!m::param_defs(&d).contains_key("d1"), "the binding outlived its feature");
    let fid = m::add_feature(&mut d, &json!({"type": "cylinder", "radius": 2, "height": 4}), None).unwrap();
    assert_eq!(fid, "cy1");
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
    assert_eq!(field(&d, "cy1", "radius"), json!(2));
}

#[test]
fn a_binding_another_parameter_uses_is_kept_and_named_when_its_feature_goes() {
    let mut d = bound_cylinder();
    m::set_parameter(&mut d, "wall", &json!("d1 / 5"), "mm", None).unwrap();
    m::remove_feature(&mut d, "cy1").unwrap();
    assert!(m::param_defs(&d).contains_key("d1"));
    assert_eq!(m::validate(&mut d), ["parameter d1: its dimension or feature no longer exists"]);
    // Still a parameter to redefine, which a sweep over it does.
    m::set_parameter(&mut d, "d1", &json!(10), "mm", None).unwrap();
    assert_eq!(params(&d)["wall"], json!(2.0));
}

#[test]
fn an_edit_to_a_bound_field_becomes_what_its_parameter_says() {
    let mut d = bound_cylinder();
    let (f, notes) = m::update_feature_noted(&mut d, "cy1", &json!({"radius": 7}), false).unwrap();
    assert_eq!(f["radius"], json!(7));
    assert_eq!(notes, ["radius follows parameter d1, so d1 is now '7'"]);
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
    assert_eq!(field(&d, "cy1", "radius"), json!(7), "the edit was put back");
    assert_eq!(m::param_defs(&d)["d1"]["expr"], json!("7"));

    // A name or an expression goes into the parameter the same way, and the
    // field holds its number.
    m::set_parameter(&mut d, "other", &json!(33), "mm", None).unwrap();
    m::update_feature(&mut d, "cy1", &json!({"radius": "other"}), false).unwrap();
    assert_eq!(field(&d, "cy1", "radius"), json!(33));
    m::update_feature(&mut d, "cy1", &json!({"radius": "r + 1"}), false).unwrap();
    assert_eq!(field(&d, "cy1", "radius"), json!(6));
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
    m::set_parameter(&mut d, "r", &json!(9), "mm", None).unwrap();
    assert_eq!(field(&d, "cy1", "radius"), json!(10));

    // Sending back the value the field holds is not an edit.
    let body = m::find_feature(&d, "cy1").unwrap().1.clone();
    let (_, notes) = m::update_feature_noted(&mut d, "cy1", &body, true).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(m::param_defs(&d)["d1"]["expr"], json!("r + 1"));
}

#[test]
fn validate_reads_a_bound_field_after_its_parameter_is_written() {
    // A document set wholesale may hold anything in a bound field, and the
    // recompute replaces it before a build reads it.
    let mut d = bound_cylinder();
    d.get_mut("features").unwrap()[0]["radius"] = json!("r + 1");
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
    assert_eq!(field(&d, "cy1", "radius"), json!(5));
}

#[test]
fn a_bad_expression_for_a_bound_field_is_refused_and_changes_nothing() {
    let mut d = bound_cylinder();
    let before = d.clone();
    let e = m::update_feature(&mut d, "cy1", &json!({"radius": "nope * 2", "height": 9}), false).unwrap_err();
    assert!(e.0.contains("radius follows parameter d1"), "{e}");
    assert!(e.0.contains("unknown parameter nope"), "{e}");
    assert_eq!(d, before);
}

/// A turned rectangle off the origin whose width the app bound to `w` through the model parameter d1.
fn bound_sketch() -> m::Doc {
    let mut d = m::new_document();
    d.insert(
        "features".into(),
        json!([{"id": "s1", "type": "sketch", "plane": "XY",
                "entities": [{"id": "r1", "type": "rectangle", "x": 11, "y": -6, "width": 40, "height": 9, "angle": 27}],
                "constraints": [{"id": "c1", "type": "distance", "line": "r1~0", "value": 40}]}]),
    );
    d.insert(
        "paramDefs".into(),
        json!({"w": {"expr": "40", "value": 40, "unit": "mm"},
               "d1": {"expr": "w", "value": 40, "unit": "mm",
                      "target": {"kind": "constraint", "sketch": "s1", "constraint": "c1"}}}),
    );
    m::recompute_parameters(&mut d);
    d
}

fn sketched(d: &m::Doc) -> (Value, f64, f64) {
    let s = &m::features(d)[0];
    let size = |key: &str| s["entities"][0][key].as_f64().unwrap();
    (s["constraints"][0]["value"].clone(), size("width"), size("height"))
}

fn assert_width(d: &m::Doc, want: f64) {
    let (value, width, height) = sketched(d);
    assert_eq!(value.as_f64(), Some(want));
    assert!((width - want).abs() < 1e-6 && (height - 9.0).abs() < 1e-6, "{width} x {height}, wanted {want}");
}

#[test]
fn a_sketch_dimension_follows_its_parameter_and_the_sketch_with_it() {
    let mut d = bound_sketch();
    assert_eq!(m::features(&d)[0]["entities"][0]["width"], json!(40), "a dimension already right moved the sketch");
    m::set_parameter(&mut d, "w", &json!(60), "mm", None).unwrap();
    assert_width(&d, 60.0);
    assert_eq!(m::validate(&mut d), Vec::<String>::new());

    let mut sent = m::features(&d)[0]["constraints"].clone();
    sent[0]["value"] = json!(52);
    let (_, notes) = m::update_feature_noted(&mut d, "s1", &json!({"constraints": sent}), false).unwrap();
    assert_width(&d, 52.0);
    assert_eq!(m::param_defs(&d)["d1"]["expr"], json!("52"));
    assert_eq!(notes, ["c1 value follows parameter d1, so d1 is now '52'"]);
}

#[test]
fn a_value_the_sketch_cannot_take_is_refused_by_the_name_of_the_sketch() {
    let mut d = bound_sketch();
    let held = json!([{"id": "c1", "type": "distance", "line": "r1~0", "value": 40},
                      {"id": "f0", "type": "fix", "e": "r1", "p": 0}, {"id": "f1", "type": "fix", "e": "r1", "p": 1}]);
    m::update_feature(&mut d, "s1", &json!({"constraints": held}), false).unwrap();
    let before = d.clone();
    let e = m::set_parameter(&mut d, "w", &json!(70), "mm", None).unwrap_err();
    assert!(e.0.contains("sketch s1"), "{e}");
    assert_eq!(d, before);

    // One that was broken before the call is reported, and does not stand in the way of another parameter.
    d.get_mut("paramDefs").unwrap()["w"]["expr"] = json!("70");
    m::set_parameter(&mut d, "other", &json!(3), "mm", None).unwrap();
    assert!(m::validate(&mut d).iter().any(|p| p.contains("sketch s1")), "{:?}", m::validate(&mut d));
    assert_width(&d, 40.0);
}
