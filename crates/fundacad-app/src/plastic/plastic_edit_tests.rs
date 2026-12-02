use serde_json::json;

use super::*;

fn doc(distance: Value) -> Doc {
    let v = json!({
        "parameters": {"h": 12},
        "features": [
            {"id": "sk1", "type": "sketch", "plane": "XY", "entities": []},
            {"id": "ex1", "type": "extrude", "sketch": "sk1", "distance": distance, "operation": "new"},
            {"id": "f1", "type": "fillet", "radius": 1}
        ]
    });
    v.as_object().unwrap().clone()
}

fn field(feature: &str, field: &str) -> Driver {
    Driver::Field { feature: feature.into(), field: field.into() }
}

fn boxed(features: Value) -> Doc {
    let v = json!({"parameters": {"w": 6, "lift": 4, "x": 1}, "features": features});
    v.as_object().unwrap().clone()
}

#[test]
fn the_far_cap_grips_the_distance() {
    let d = doc(json!(12));
    let g = grip(&d, "ex1", "body1", Vec3::Z, Vec3::new(1.0, 1.0, 12.0)).unwrap();
    let want = Grip {
        feature: "ex1".into(),
        driver: field("ex1", "distance"),
        start: 12.0,
        rate: 1.0,
        shift: None,
        mirror: None,
        press_pull: None,
    };
    assert_eq!(g, want);
    assert!(grip(&d, "ex1", "body1", -Vec3::Z, Vec3::new(1.0, 1.0, 0.0)).is_err());
    assert!(grip(&d, "ex1", "body1", Vec3::X, Vec3::new(5.0, 1.0, 6.0)).is_err());
    assert!(grip(&d, "f1", "body1", Vec3::Z, Vec3::ZERO).is_err());
}

#[test]
fn a_symmetric_extrude_grips_either_end() {
    let mut d = doc(json!(12));
    d["features"][1]["symmetric"] = json!(true);
    let g = grip(&d, "ex1", "body1", -Vec3::Z, Vec3::new(1.0, 1.0, -12.0)).unwrap();
    assert_eq!(g.mirror, Some(Vec3::ZERO));
    d["features"][1]["taper"] = json!(5);
    assert!(grip(&d, "ex1", "body1", Vec3::Z, Vec3::new(1.0, 1.0, 12.0)).is_err());
}

#[test]
fn a_cut_does_not_grip() {
    let mut d = doc(json!(12));
    d["features"][1]["operation"] = json!("cut");
    assert!(grip(&d, "ex1", "body1", Vec3::Z, Vec3::new(1.0, 1.0, 12.0)).is_err());
}

#[test]
fn a_bound_distance_grips_its_parameter() {
    let d = doc(json!("h"));
    let g = grip(&d, "ex1", "body1", Vec3::Z, Vec3::new(0.0, 0.0, 12.0)).unwrap();
    assert_eq!(g.driver, Driver::Param("h".into()));
    assert_eq!(g.start, 12.0);
}

#[test]
fn values_snap_and_stop_short_of_zero() {
    let g = grip(&doc(json!(12)), "ex1", "body1", Vec3::Z, Vec3::new(0.0, 0.0, 12.0)).unwrap();
    assert_eq!(g.value(3.04), 15.0);
    assert_eq!(g.value(-40.0), 0.1);
    let down = grip(&doc(json!(-12)), "ex1", "body1", -Vec3::Z, Vec3::new(0.0, 0.0, -12.0)).unwrap();
    assert_eq!(down.value(2.0), -14.0);
    assert_eq!(down.travel(-14.0), 2.0);
}

#[test]
fn apply_writes_the_field() {
    let mut d = doc(json!(12));
    let g = grip(&d, "ex1", "body1", Vec3::Z, Vec3::new(0.0, 0.0, 12.0)).unwrap();
    g.apply(&mut d, 20.5).unwrap();
    assert_eq!(d["features"][1]["distance"], json!(20.5));
}

#[test]
fn a_placed_box_face_grows_and_shifts_its_move() {
    let mut d = boxed(json!([
        {"id": "b", "type": "box", "length": 10, "width": "w", "height": 2},
        {"id": "m", "type": "move", "dx": 5, "dy": 0, "dz": "lift", "rx": 0, "ry": 0, "rz": 0}
    ]));
    let g = grip(&d, "b", "body1", -Vec3::X, Vec3::new(0.0, 0.0, 4.0)).unwrap();
    assert_eq!((g.driver.clone(), g.start, g.rate, g.mirror), (field("b", "length"), 10.0, 1.0, None));
    assert_eq!(g.shift, Some(Shift { driver: field("m", "dx"), start: 5.0, per_value: -0.5 }));
    g.apply(&mut d, 14.0).unwrap();
    assert_eq!((d["features"][0]["length"].clone(), d["features"][1]["dx"].clone()), (json!(14.0), json!(3.0)));

    let up = grip(&d, "b", "body1", Vec3::Z, Vec3::new(3.0, 0.0, 5.0)).unwrap();
    assert_eq!(up.shift.as_ref().map(|s| (&s.driver, s.per_value)), Some((&Driver::Param("lift".into()), 0.5)));
    up.apply(&mut d, 4.0).unwrap();
    assert_eq!(d["parameters"]["lift"].as_f64(), Some(5.0));

    let side = grip(&d, "b", "body1", Vec3::Y, Vec3::new(3.0, 3.0, 5.0)).unwrap();
    assert_eq!(side.driver, Driver::Param("w".into()));
    assert_eq!(side.shift.map(|s| s.driver), Some(field("m", "dy")));
}

#[test]
fn an_unplaced_box_grows_from_its_centre() {
    let d = boxed(json!([{"id": "b", "type": "box", "length": 10, "width": 6, "height": 2}]));
    let g = grip(&d, "b", "body1", Vec3::X, Vec3::new(5.0, 1.0, 0.0)).unwrap();
    assert_eq!((g.rate, g.shift.clone(), g.mirror), (2.0, None, Some(Vec3::new(0.0, 1.0, 0.0))));
    assert_eq!(g.value(1.0), 12.0);
    assert_eq!(g.travel(12.0), 1.0);
}

#[test]
fn a_cylinder_pushes_its_ends_only() {
    let d = boxed(json!([
        {"id": "c", "type": "cylinder", "radius": 2, "height": 8},
        {"id": "m", "type": "move", "dx": 0, "dy": 0, "dz": 4, "rx": 0, "ry": 0, "rz": 0}
    ]));
    let g = grip(&d, "c", "body1", -Vec3::Z, Vec3::ZERO).unwrap();
    assert_eq!(g.driver, field("c", "height"));
    assert_eq!(g.shift.map(|s| (s.driver, s.per_value)), Some((field("m", "dz"), -0.5)));
    assert!(grip(&d, "c", "body1", Vec3::X, Vec3::new(2.0, 0.0, 4.0)).is_err());
}

#[test]
fn rotated_or_shared_placement_does_not_grip() {
    let features = |m: Value| {
        boxed(json!([
            {"id": "b", "type": "box", "length": 10, "width": 6, "height": 2},
            m,
            {"id": "other", "type": "move", "dx": "x", "dy": 0, "dz": 0, "bodies": ["body2"]}
        ]))
    };
    let at = Vec3::new(5.0, 0.0, 0.0);
    let rotated = features(json!({"id": "m", "type": "move", "dx": 1, "rz": 90}));
    assert!(grip(&rotated, "b", "body1", Vec3::X, at).is_err());
    let both = features(json!({"id": "m", "type": "move", "dx": 1, "bodies": ["body1", "body2"]}));
    assert!(grip(&both, "b", "body1", Vec3::X, at).is_err());
    let shared = features(json!({"id": "m", "type": "move", "dx": "x"}));
    assert!(grip(&shared, "b", "body1", Vec3::X, at).is_err());
    let own = features(json!({"id": "m", "type": "move", "dx": 1, "bodies": ["body1"]}));
    assert!(grip(&own, "b", "body1", Vec3::X, at).is_ok());
    assert!(grip(&own, "b", "body1", Vec3::new(1.0, 1.0, 0.0).normalize(), at).is_err());
}

fn ids(d: &Doc) -> Vec<&str> {
    d["features"].as_array().unwrap().iter().filter_map(id).collect()
}

#[test]
fn a_face_that_does_not_push_press_pulls_at_the_rollback_marker() {
    let mut d = doc(json!(12));
    d["features"][1]["operation"] = json!("cut");
    d.insert("rollback".into(), json!(2));
    let at = Vec3::new(1.0, 1.0, 12.0);
    let g = pick(&d, Some("ex1"), "body1", Vec3::Z, at, true).unwrap();
    assert!(g.adds());
    assert_eq!((g.feature.as_str(), g.start, g.label().as_str()), ("pp1", 0.0, "pp1 distance"));
    let mut e = d.clone();
    g.apply(&mut e, g.value(-3.0)).unwrap();
    assert_eq!(ids(&e), ["sk1", "ex1", "pp1", "f1"]);
    assert_eq!(e["rollback"], json!(3));
    let pp = &e["features"][2];
    assert_eq!((pp["distance"].as_f64(), pp["operation"].as_str()), (Some(-3.0), Some("cut")));
    assert_eq!(pp["face"]["by"], "tracked");
    assert_eq!(pp["face"]["normal"], json!([0.0, 0.0, 1.0]));
    assert_eq!(pp["keepBlends"], true, "a drag carries the fillets and chamfers around the face");
    g.apply(&mut e, g.value(2.0)).unwrap();
    assert_eq!(e["features"][2]["operation"], "join");
    g.apply(&mut e, g.value(0.02)).unwrap();
    assert_eq!(e, d, "back at zero the press-pull is gone and the marker is where it was");
    assert!(pick(&d, Some("ex1"), "body1", Vec3::Z, at, false).is_err());
    assert!(pick(&d, None, "body1", Vec3::Z, at, true).is_ok());
}

#[test]
fn a_second_drag_edits_the_press_pull_and_skips_zero() {
    let mut d = doc(json!(12));
    let g = press_pull(&d, "body1", Vec3::X, Vec3::new(5.0, 1.0, 6.0)).unwrap();
    assert_eq!(g.press_pull.as_ref().unwrap().index, 3);
    g.apply(&mut d, 2.0).unwrap();
    assert_eq!(press_pull(&d, "body1", Vec3::X, Vec3::ZERO).unwrap().feature, "pp2");
    let again = pick(&d, Some("pp1"), "body1", Vec3::X, Vec3::new(7.0, 1.0, 6.0), true).unwrap();
    assert!(!again.adds());
    assert_eq!((again.feature.as_str(), again.start, again.label()), ("pp1", 2.0, g.label()));
    assert_eq!((again.value(-1.98), again.value(-2.02)), (0.1, -0.1), "an older press-pull steps over zero");
    again.apply(&mut d, -1.5).unwrap();
    assert_eq!(ids(&d), ["sk1", "ex1", "f1", "pp1"]);
    assert_eq!(d["features"][3]["operation"], "cut");
    let wall = pick(&d, Some("pp1"), "body1", Vec3::Y, Vec3::new(6.0, 3.0, 6.0), true).unwrap();
    assert!(wall.adds(), "a wall of the press-pull gets its own");
}

#[test]
fn a_float_marker_comes_back_equal_and_set_modes_do_not_push() {
    let mut d = doc(json!(12));
    d.insert("rollback".into(), json!(2.0));
    let g = press_pull(&d, "body1", Vec3::Z, Vec3::ZERO).unwrap();
    let mut e = d.clone();
    g.apply(&mut e, 3.0).unwrap();
    assert_eq!(e["rollback"], json!(3.0));
    g.apply(&mut e, 0.0).unwrap();
    assert_eq!(e, d);
    g.apply(&mut e, 3.0).unwrap();
    e["features"][2]["mode"] = json!("join");
    assert!(pick(&e, Some("pp1"), "body1", Vec3::Z, Vec3::ZERO, false).is_err());
    e["features"][2]["mode"] = json!("auto");
    e["features"][2]["taper"] = json!(5);
    assert!(pick(&e, Some("pp1"), "body1", Vec3::Z, Vec3::ZERO, false).is_err());
}
