use super::*;

#[test]
fn a_reference_to_a_missing_sketch_is_reported() {
    let mut d = doc_with(&[json!({"id": "ex1", "type": "extrude", "sketch": "nope",
                                  "distance": 1, "operation": "new"})]);
    let problems = m::validate(&mut d);
    assert!(problems.iter().any(|p| p.contains("nope")), "{problems:?}");
}

#[test]
fn a_reference_pointing_down_the_timeline_is_reported() {
    // A feature can only use what is above it. This one builds to an error deep
    // in the engine with no explanation, so it is worth catching here.
    let mut d = m::new_document();
    m::add_feature(
        &mut d,
        &json!({"id": "ex1", "type": "extrude", "sketch": "sk1", "distance": 1,
                "operation": "new"}),
        None,
    )
    .unwrap();
    m::add_feature(&mut d, &json!({"id": "sk1", "type": "sketch", "plane": "XY", "entities": []}), None).unwrap();
    let problems = m::validate(&mut d);
    assert!(problems.iter().any(|p| p.contains("AFTER")), "{problems:?}");
}

#[test]
fn a_correct_document_reports_nothing() {
    // The control. A validator that flagged something on a healthy document
    // would be noise an agent learns to ignore.
    let mut d = m::new_document();
    m::set_parameter(&mut d, "h", &json!(12), "mm", None).unwrap();
    m::add_feature(
        &mut d,
        &json!({"id": "sk1", "type": "sketch", "plane": "XY",
                "entities": [{"id": "c", "type": "circle", "radius": 5}]}),
        None,
    )
    .unwrap();
    m::add_feature(
        &mut d,
        &json!({"id": "ex1", "type": "extrude", "sketch": "sk1", "distance": "h",
                "operation": "new"}),
        None,
    )
    .unwrap();
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
}

#[test]
fn a_string_in_a_numeric_field_must_name_a_parameter() {
    let mut d = m::new_document();
    m::add_feature(&mut d, &json!({"id": "bx1", "type": "box", "length": "wide", "width": 1, "height": 1}), None)
        .unwrap();
    let problems = m::validate(&mut d);
    assert!(problems.iter().any(|p| p.contains("wide")), "{problems:?}");
    m::set_parameter(&mut d, "wide", &json!(40), "mm", None).unwrap();
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
}

#[test]
fn a_plugin_features_text_options_are_not_mistaken_for_parameters() {
    let mut d = m::new_document();
    let face = json!({"kind": "face", "by": "nearest", "point": [0, 0, 13], "body": "body1"});
    m::add_feature(
        &mut d,
        &json!({"id": "td1", "type": "teardropHole", "faces": face, "angle": 45,
                "roof": "pointed", "buildDir": "+Z"}),
        None,
    )
    .unwrap();
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
    m::update_feature(&mut d, "td1", &json!({"angle": "lean"}), false).unwrap();
    let problems = m::validate(&mut d);
    assert!(problems.iter().any(|p| p.contains("'lean'")), "{problems:?}");
}

#[test]
fn a_joints_body_id_and_mode_are_not_mistaken_for_parameters() {
    // `moving` and `mode` are not numeric, so a healthy joint reports nothing; the control is that a string
    // in the numeric `offset` naming no parameter still flags.
    fn face(p: [f64; 3], body: &str) -> Value {
        json!({"kind": "face", "by": "nearest", "point": p, "body": body})
    }
    fn boxes() -> m::Doc {
        doc_with(&[
            json!({"id": "a", "type": "box", "length": 20, "width": 20, "height": 20}),
            json!({"id": "b", "type": "box", "length": 6, "width": 6, "height": 6}),
        ])
    }
    let joint = json!({"id": "j", "type": "joint", "moving": "body2", "mode": "revolute",
                       "mate": {"body": "body2", "face": face([50.0, 0.0, -3.0], "body2")},
                       "to": {"body": "body1", "face": face([0.0, 0.0, 10.0], "body1")}});

    let mut d = boxes();
    m::add_feature(&mut d, &joint, None).unwrap();
    assert_eq!(m::validate(&mut d), Vec::<String>::new());

    let mut d2 = boxes();
    let mut with_offset = joint.as_object().unwrap().clone();
    with_offset.insert("offset".into(), json!("nope"));
    m::add_feature(&mut d2, &Value::Object(with_offset), None).unwrap();
    let problems = m::validate(&mut d2);
    assert!(problems.iter().any(|p| p.contains("offset") && p.contains("nope")), "{problems:?}");
}

#[test]
fn text_fields_are_not_mistaken_for_parameters() {
    // A STEP import's colour and a G2 fillet's continuity are text, and must not be reported as problems.
    let mut d = m::new_document();
    m::add_feature(
        &mut d,
        &json!({"id": "f1", "type": "import", "format": "step", "name": "Imported", "geom": "abc",
                "source": "a.step", "solid": true, "color": "#3f0276"}),
        None,
    )
    .unwrap();
    m::add_feature(
        &mut d,
        &json!({"id": "fil1", "type": "fillet", "edges": [], "radius": 1, "continuity": "G2",
                "sizeType": "chord"}),
        None,
    )
    .unwrap();
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
}

#[test]
fn hole_enum_fields_are_not_mistaken_for_parameters() {
    let mut d = m::new_document();
    m::add_feature(
        &mut d,
        &json!({
            "id": "ho1",
            "type": "hole",
            "holeType": "simple",
            "standard": "custom",
            "size": "M3",
            "fit": "normal",
            "extent": "blind",
            "diameter": 3.3,
            "depth": 10.1
        }),
        None,
    )
    .unwrap();
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
}

#[test]
fn a_feature_turned_into_a_join_forgets_the_id_it_had_as_a_new_body() {
    let mut d = m::new_document();
    m::add_feature(
        &mut d,
        &json!({"id": "rv", "type": "revolve", "sketch": "s", "axis": "Z",
                                   "angle": 360, "operation": "new"}),
        None,
    )
    .unwrap();
    d.insert("bodyIds".into(), json!({"bx:0": "body1", "rv:0": "body3"}));
    m::update_feature(&mut d, "rv", &json!({"angle": 180}), false).unwrap();
    assert_eq!(d["bodyIds"], json!({"bx:0": "body1", "rv:0": "body3"}));
    m::update_feature(&mut d, "rv", &json!({"operation": "join", "targets": ["body1"]}), false).unwrap();
    assert_eq!(d["bodyIds"], json!({"bx:0": "body1"}));
}

#[test]
fn a_press_pull_label_that_contradicts_its_sign_is_named() {
    fn push(id: &str, distance: Value, op: &str) -> Value {
        json!({"id": id, "type": "press-pull", "distance": distance, "operation": op,
               "face": {"kind": "face", "by": "nearest", "point": [0, 0, 10]}})
    }
    let mut d = doc_with(&[
        json!({"id": "bx", "type": "box", "length": 20, "width": 20, "height": 20}),
        push("deeper", json!(-5.85), "cut"),
        push("taller", json!(2), "join"),
    ]);
    m::set_parameter(&mut d, "depth", &json!(-3), "mm", None).unwrap();
    m::add_feature(&mut d, &push("named", json!("depth"), "cut"), None).unwrap();
    assert_eq!(m::validate(&mut d), Vec::<String>::new());

    m::add_feature(&mut d, &push("wrong", json!(4), "cut"), None).unwrap();
    m::add_feature(&mut d, &push("wrong_named", json!("depth"), "join"), None).unwrap();
    let problems = m::validate(&mut d);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].starts_with("wrong: operation is 'cut' but distance 4"), "{problems:?}");
    assert!(problems[0].contains("`mode`"), "{problems:?}");
    assert!(problems[1].starts_with("wrong_named: operation is 'join'"), "{problems:?}");
}

#[test]
fn a_build_completes_only_the_tracked_faces_written_without_an_extent() {
    let hole =
        |id: &str, face: Value| json!({"id": id, "type": "hole", "diameter": 3, "points": [[0, 0, 5]], "face": face});
    let tracked = json!({"kind": "face", "by": "tracked", "point": [0, 0, 5], "normal": [0, 0, 1]});
    let mut kept = tracked.clone();
    kept["extent"] = json!([-9, 9, -9, 9]);
    let mut older = tracked.clone();
    older["center"] = json!([0, 0, 5]);
    let near = json!({"kind": "face", "by": "nearest", "point": [0, 0, 5]});
    let mut d = doc_with(&[
        json!({"id": "bx", "type": "box", "length": 10, "width": 10, "height": 10}),
        hole("a", tracked),
        hole("b", kept),
        hole("c", near.clone()),
        hole("d", older.clone()),
    ]);
    let extent = json!({"extent": [-5.0, 5.0, -5.0, 5.0], "point": [0.0, 0.0, 5.0], "points": [[0.0, 0.0, 5.0]]});
    let tracked_faces = json!({"a": extent, "b": extent, "c": extent, "d": extent});
    m::write_tracked_faces(&mut d, tracked_faces.as_object().unwrap());
    let face = |id: &str| m::find_feature(&d, id).unwrap().1["face"].clone();
    assert_eq!(face("a")["extent"], json!([-5.0, 5.0, -5.0, 5.0]));
    assert_eq!(face("b")["extent"], json!([-9, 9, -9, 9]), "a written extent is the author's");
    assert_eq!(face("c"), near, "only a tracked face takes one");
    assert_eq!(face("d"), older, "a centre written by the older form keeps that form");
}

#[test]
fn a_field_is_text_or_a_number_by_its_own_type_not_by_its_name() {
    // `profile` is a sketch id on a sweep and a Num on a fillet, `size` is "M3"
    // on a hole and millimetres on an elephantFootChamfer. A misspelt parameter
    // in the numeric one has to be reported, and the text one must not be.
    let edge = json!({"kind": "edge", "by": "all", "body": "body1"});
    let mut d = doc_with(&[
        json!({"id": "bx1", "type": "box", "length": 20, "width": 20, "height": 20}),
        json!({"id": "f1", "type": "fillet", "edges": edge, "radius": 1, "profile": "soft"}),
        json!({"id": "ef1", "type": "elephantFootChamfer", "size": "squish"}),
    ]);
    let problems = m::validate(&mut d);
    assert!(problems.iter().any(|p| p.contains("f1: profile") && p.contains("'soft'")), "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("ef1: size") && p.contains("'squish'")), "{problems:?}");

    m::set_parameter(&mut d, "soft", &json!(0.5), "", None).unwrap();
    m::set_parameter(&mut d, "squish", &json!(0.4), "mm", None).unwrap();
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
    // And a parameter a fillet's profile uses is a parameter in use.
    assert!(m::remove_parameter(&mut d, "soft").is_err());
}

#[test]
fn every_plugin_features_text_options_pass_validation() {
    let face = json!({"kind": "face", "by": "nearest", "point": [0, 0, 13], "body": "body1"});
    let mut d = doc_with(&[
        json!({"id": "bx1", "type": "box", "length": 20, "width": 20, "height": 20}),
        json!({"id": "td1", "type": "teardropHole", "faces": face, "roof": "flat", "buildDir": "-X"}),
        json!({"id": "rb1", "type": "roofBridge", "faces": face, "buildDir": "+Y"}),
        json!({"id": "sl1", "type": "sacrificialLayer", "faces": face, "side": "top", "buildDir": "-Z"}),
        json!({"id": "tx1", "type": "texture", "kind": "knurl", "faces": face, "body": "body1",
               "direction": "in", "profile": "round", "projection": "box"}),
        json!({"id": "tx2", "type": "texture", "kind": "image", "imagePath": "C:/maps/bark.png"}),
        json!({"id": "og1", "type": "organic", "nodes": [{"id": "n1", "x": 0, "y": 0, "z": 0, "sx": 6}],
               "operation": "join", "targets": ["body1"], "name": "Grip"}),
        json!({"id": "ge1", "type": "gear", "teeth": 24, "gear": "ring", "face": face, "mate": true, "mateTeeth": 12}),
        json!({"id": "bp1", "type": "beltPulley", "belt": "HTD3M", "teeth": 24, "flange": "bottom", "face": face,
               "hubDiameter": 14, "hubHeight": 6}),
        json!({"id": "pb1", "type": "printedBearing", "bore": 10, "outer": 30, "face": face, "clearance": 0.25}),
    ]);
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
}

#[test]
fn a_revolve_about_a_name_that_is_not_an_axis_is_reported() {
    // The build reads any axis name other than X, Y or Z as Z, so a datum axis
    // id there spins the profile about the wrong line without an error.
    let mut d = doc_with(&[
        json!({"id": "s1", "type": "sketch", "plane": "XZ", "entities": []}),
        json!({"id": "ax1", "type": "datumAxis", "origin": [5, 0, 0], "dir": [0, 0, 1]}),
        json!({"id": "rv1", "type": "revolve", "sketch": "s1", "axis": "ax1", "angle": 360}),
    ]);
    let problems = m::validate(&mut d);
    assert!(problems.iter().any(|p| p.contains("rv1: axis 'ax1'")), "{problems:?}");
    m::update_feature(&mut d, "rv1", &json!({"axis": {"origin": [5, 0, 0], "dir": [0, 0, 1]}}), false).unwrap();
    assert_eq!(m::validate(&mut d), Vec::<String>::new());
}

#[test]
fn a_press_pull_takes_the_targets_its_schema_documents() {
    // The build combines a non-auto press-pull's prism with `targets`, so feature_add must accept it.
    let face = json!({"kind": "face", "by": "normal", "dir": [0, 0, 1], "body": "body1"});
    let d = doc_with(&[
        json!({"id": "bx1", "type": "box", "length": 20, "width": 20, "height": 20}),
        json!({"id": "pp1", "type": "press-pull", "face": face, "distance": 5, "mode": "join",
               "targets": ["body1"], "body": "body1"}),
    ]);
    assert_eq!(m::features(&d).len(), 2);
}

#[test]
fn press_pull_and_offset_face_take_the_follow_tangent_their_schema_documents() {
    use fundacad_core::schema::Feature;
    for kind in ["press-pull", "offsetFace"] {
        let doc = crate::schema::features()[kind]["fields"]["followTangent"]
            .as_str()
            .unwrap_or_else(|| panic!("{kind} does not document followTangent"));
        assert!(doc.contains("default true"), "{kind}: {doc}");
    }
    let face = json!({"kind": "face", "by": "nearest", "point": [0, 0, 10], "body": "body1"});
    let mut d = doc_with(&[
        json!({"id": "bx1", "type": "box", "length": 20, "width": 20, "height": 20}),
        json!({"id": "pp1", "type": "press-pull", "face": face, "distance": -1, "body": "body1",
               "followTangent": false}),
        json!({"id": "of1", "type": "offsetFace", "faces": face, "distance": 1, "body": "body1",
               "followTangent": true}),
    ]);
    m::update_feature(&mut d, "of1", &json!({"followTangent": false}), false).unwrap();
    for f in &m::features(&d)[1..] {
        assert_eq!(f["followTangent"], json!(false), "{f}");
        let typed: Feature = serde_json::from_value(f.clone()).unwrap();
        assert!(typed.unread_fields().is_empty(), "{f}");
        assert_eq!(&serde_json::to_value(&typed).unwrap(), f);
    }
    let absent = json!({"id": "pp2", "type": "press-pull", "face": face, "distance": 1});
    let typed: Feature = serde_json::from_value(absent.clone()).unwrap();
    assert_eq!(serde_json::to_value(&typed).unwrap(), absent);
}

#[test]
fn a_document_set_over_this_one_forgets_the_records_of_a_feature_that_became_a_join() {
    // doc_get, edit, doc_set is an edit too: a revolve recorded as body3 and made a join into body1 must merge as
    // body1. Features the old document lacks keep their record, since an older file may rely on a fresh join id.
    let mut before = m::new_document();
    before.insert(
        "features".into(),
        json!([
            {"id": "bx", "type": "box", "length": 20, "width": 20, "height": 20},
            {"id": "rv", "type": "revolve", "sketch": "sk", "axis": "Z", "angle": 360, "operation": "new"},
            {"id": "keep", "type": "revolve", "sketch": "sk", "axis": "Z", "angle": 360,
             "operation": "join", "targets": ["body1"]}
        ]),
    );
    let ids = json!({"bx:0": "body1", "rv:0": "body3", "keep:0": "body1", "old:0": "body4"});
    before.insert("bodyIds".into(), ids.clone());

    let mut after = before.clone();
    after["features"][1]["operation"] = json!("join");
    after["features"][1]["targets"] = json!(["body1"]);
    after["features"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "old", "type": "box", "length": 1, "width": 1, "height": 1, "operation": "join"}));
    m::forget_stale_joins(&before, &mut after);
    assert_eq!(after["bodyIds"], json!({"bx:0": "body1", "keep:0": "body1", "old:0": "body4"}));
}

#[test]
fn a_new_document_is_stamped_with_the_version_the_app_writes() {
    assert_eq!(m::new_document()["version"], json!(fundacad_core::schema::DOCUMENT_VERSION));
}
