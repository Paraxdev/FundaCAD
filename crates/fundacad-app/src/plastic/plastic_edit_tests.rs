use serde_json::json;

use super::*;

const B1: Faces = Faces { id: "body1", owners: &[], spots: &[] };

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
fn a_box_joined_to_another_body_gets_no_move_of_that_body() {
    let mut d = boxed(json!([
        {"id": "a", "type": "box", "length": 10, "width": 6, "height": 2},
        {"id": "b", "type": "box", "length": 4, "width": 6, "height": 20},
        {"id": "u", "type": "boolean", "operation": "union", "targets": ["body1"], "tools": ["body2"]}
    ]));
    d.insert("bodyIds".into(), json!({"a:0": "body1", "b:0": "body2", "u:0": "body1"}));
    let top = |d: &Doc, owner: &str, z: f32| grip(d, owner, B1, Vec3::Z, Vec3::new(0.0, 0.0, z)).unwrap();
    let joined = top(&d, "b", 10.0);
    assert_eq!((joined.shift.clone(), joined.rate), (None, 2.0));
    joined.apply(&mut d, 24.0).unwrap();
    assert_eq!(d["features"].as_array().unwrap().len(), 3);
    assert!(top(&d, "a", 1.0).shift.is_some_and(|s| s.new.is_some()));
}

#[test]
fn the_far_cap_grips_the_distance() {
    let d = doc(json!(12));
    let g = grip(&d, "ex1", B1, Vec3::Z, Vec3::new(1.0, 1.0, 12.0)).unwrap();
    let want = Grip {
        feature: "ex1".into(),
        driver: field("ex1", "distance"),
        start: 12.0,
        rate: 1.0,
        shift: None,
        mirror: None,
        press_pull: None,
        through: None,
        motion: Motion::Slide,
    };
    assert_eq!(g, want);
    assert!(grip(&d, "ex1", B1, -Vec3::Z, Vec3::new(1.0, 1.0, 0.0)).is_err());
    assert!(grip(&d, "ex1", B1, Vec3::X, Vec3::new(5.0, 1.0, 6.0)).is_err());
    assert!(grip(&d, "f1", B1, Vec3::Z, Vec3::ZERO).is_err());
}

#[test]
fn a_symmetric_extrude_grips_either_end() {
    let mut d = doc(json!(12));
    d["features"][1]["symmetric"] = json!(true);
    let g = grip(&d, "ex1", B1, -Vec3::Z, Vec3::new(1.0, 1.0, -12.0)).unwrap();
    assert_eq!(g.mirror, Some(Vec3::ZERO));
    d["features"][1]["taper"] = json!(5);
    assert!(grip(&d, "ex1", B1, Vec3::Z, Vec3::new(1.0, 1.0, 12.0)).is_err());
}

#[test]
fn a_cut_does_not_grip() {
    let mut d = doc(json!(12));
    d["features"][1]["operation"] = json!("cut");
    assert!(grip(&d, "ex1", B1, Vec3::Z, Vec3::new(1.0, 1.0, 12.0)).is_err());
}

#[test]
fn a_bound_distance_grips_its_parameter() {
    let d = doc(json!("h"));
    let g = grip(&d, "ex1", B1, Vec3::Z, Vec3::new(0.0, 0.0, 12.0)).unwrap();
    assert_eq!(g.driver, Driver::Param("h".into()));
    assert_eq!(g.start, 12.0);
}

#[test]
fn values_snap_and_stop_short_of_zero() {
    let g = grip(&doc(json!(12)), "ex1", B1, Vec3::Z, Vec3::new(0.0, 0.0, 12.0)).unwrap();
    assert_eq!(g.value(3.04), 15.0);
    assert_eq!(g.value(-40.0), 0.1);
    let down = grip(&doc(json!(-12)), "ex1", B1, -Vec3::Z, Vec3::new(0.0, 0.0, -12.0)).unwrap();
    assert_eq!(down.value(2.0), -14.0);
    assert_eq!(down.travel(-14.0), 2.0);
}

#[test]
fn apply_writes_the_field() {
    let mut d = doc(json!(12));
    let g = grip(&d, "ex1", B1, Vec3::Z, Vec3::new(0.0, 0.0, 12.0)).unwrap();
    g.apply(&mut d, 20.5).unwrap();
    assert_eq!(d["features"][1]["distance"], json!(20.5));
}

#[test]
fn a_placed_box_face_grows_and_shifts_its_move() {
    let mut d = boxed(json!([
        {"id": "b", "type": "box", "length": 10, "width": "w", "height": 2},
        {"id": "m", "type": "move", "dx": 5, "dy": 0, "dz": "lift", "rx": 0, "ry": 0, "rz": 0}
    ]));
    let g = grip(&d, "b", B1, -Vec3::X, Vec3::new(0.0, 0.0, 4.0)).unwrap();
    assert_eq!((g.driver.clone(), g.start, g.rate, g.mirror), (field("b", "length"), 10.0, 1.0, None));
    assert_eq!(g.shift, Some(Shift { driver: field("m", "dx"), start: 5.0, per_value: -0.5, new: None }));
    g.apply(&mut d, 14.0).unwrap();
    assert_eq!((d["features"][0]["length"].clone(), d["features"][1]["dx"].clone()), (json!(14.0), json!(3.0)));

    let up = grip(&d, "b", B1, Vec3::Z, Vec3::new(3.0, 0.0, 5.0)).unwrap();
    assert_eq!(up.shift.as_ref().map(|s| (&s.driver, s.per_value)), Some((&Driver::Param("lift".into()), 0.5)));
    up.apply(&mut d, 4.0).unwrap();
    assert_eq!(d["parameters"]["lift"].as_f64(), Some(5.0));

    let side = grip(&d, "b", B1, Vec3::Y, Vec3::new(3.0, 3.0, 5.0)).unwrap();
    assert_eq!(side.driver, Driver::Param("w".into()));
    assert_eq!(side.shift.map(|s| s.driver), Some(field("m", "dy")));
}

#[test]
fn an_unplaced_box_gets_a_move_that_keeps_the_opposite_face() {
    let mut d = boxed(json!([
        {"id": "b", "type": "box", "length": 10, "width": 6, "height": 2},
        {"id": "s", "type": "shell", "thickness": 1}
    ]));
    d.insert("rollback".into(), json!(2));
    let before = d.clone();
    let at = Vec3::new(-5.0, 1.0, 0.0);
    let g = grip(&d, "b", B1, -Vec3::X, at).unwrap();
    assert_eq!((g.rate, g.mirror, g.value(2.0)), (1.0, None, 12.0));
    for (value, x) in [(12.0, -1.0), (13.0, -1.5)] {
        g.apply(&mut d, value).unwrap();
        assert_eq!((d["features"][0]["length"].as_f64(), d["features"][1]["dx"].as_f64()), (Some(value), Some(x)));
        assert_eq!(d["features"][1]["bodies"], json!(["body1"]));
        assert_eq!((d["features"].as_array().unwrap().len(), &d["rollback"]), (3, &json!(3)));
    }
    g.apply(&mut d, 10.0).unwrap();
    assert_eq!((ids(&d), &d["rollback"]), (ids(&before), &before["rollback"]), "back at its start the move is gone");

    let both = g.from_middle(-Vec3::X, at);
    assert_eq!((both.rate, both.shift, both.mirror), (2.0, None, Some(Vec3::new(0.0, 1.0, 0.0))));
}

#[test]
fn a_cylinder_pushes_its_ends_only() {
    let d = boxed(json!([
        {"id": "c", "type": "cylinder", "radius": 2, "height": 8},
        {"id": "m", "type": "move", "dx": 0, "dy": 0, "dz": 4, "rx": 0, "ry": 0, "rz": 0}
    ]));
    let g = grip(&d, "c", B1, -Vec3::Z, Vec3::ZERO).unwrap();
    assert_eq!(g.driver, field("c", "height"));
    assert_eq!(g.shift.map(|s| (s.driver, s.per_value)), Some((field("m", "dz"), -0.5)));
    assert!(grip(&d, "c", B1, Vec3::X, Vec3::new(2.0, 0.0, 4.0)).is_err());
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
    assert!(grip(&rotated, "b", B1, Vec3::X, at).is_err());
    let both = features(json!({"id": "m", "type": "move", "dx": 1, "bodies": ["body1", "body2"]}));
    assert!(grip(&both, "b", B1, Vec3::X, at).is_err());
    let shared = features(json!({"id": "m", "type": "move", "dx": "x"}));
    assert!(grip(&shared, "b", B1, Vec3::X, at).is_err());
    let own = features(json!({"id": "m", "type": "move", "dx": 1, "bodies": ["body1"]}));
    assert!(grip(&own, "b", B1, Vec3::X, at).is_ok());
    assert!(grip(&own, "b", B1, Vec3::new(1.0, 1.0, 0.0).normalize(), at).is_err());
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
    let g = pick(&d, Some("ex1"), B1, Vec3::Z, at, Shape::Flat).unwrap();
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
    assert!(pick(&d, None, B1, Vec3::Z, at, Shape::Flat).is_ok());
}

#[test]
fn a_second_drag_edits_the_press_pull_and_skips_zero() {
    let mut d = doc(json!(12));
    let g = press_pull(&d, "body1", Vec3::X, Vec3::new(5.0, 1.0, 6.0)).unwrap();
    assert_eq!(g.press_pull.as_ref().unwrap().index, 3);
    g.apply(&mut d, 2.0).unwrap();
    assert_eq!(press_pull(&d, "body1", Vec3::X, Vec3::ZERO).unwrap().feature, "pp2");
    let again = pick(&d, Some("pp1"), B1, Vec3::X, Vec3::new(7.0, 1.0, 6.0), Shape::Flat).unwrap();
    assert!(!again.adds());
    assert_eq!((again.feature.as_str(), again.start, again.label()), ("pp1", 2.0, g.label()));
    assert_eq!((again.value(-1.98), again.value(-2.02)), (0.01, -0.01), "an older press-pull steps over zero");
    again.apply(&mut d, -1.5).unwrap();
    assert_eq!(ids(&d), ["sk1", "ex1", "f1", "pp1"]);
    assert_eq!(d["features"][3]["operation"], "cut");
    let wall = pick(&d, Some("pp1"), B1, Vec3::Y, Vec3::new(6.0, 3.0, 6.0), Shape::Flat).unwrap();
    assert!(wall.adds(), "a wall of the press-pull gets its own");
}

#[test]
fn a_float_marker_comes_back_equal_and_new_or_intersect_modes_do_not_push() {
    let mut d = doc(json!(12));
    d.insert("rollback".into(), json!(2.0));
    let g = press_pull(&d, "body1", Vec3::Z, Vec3::ZERO).unwrap();
    let mut e = d.clone();
    g.apply(&mut e, 3.0).unwrap();
    assert_eq!(e["rollback"], json!(3.0));
    g.apply(&mut e, 0.0).unwrap();
    assert_eq!(e, d);
    g.apply(&mut e, 3.0).unwrap();
    e["features"][2]["mode"] = json!("new");
    assert!(grip_shaped(&e, "pp1", B1, Vec3::Z, Vec3::ZERO, Shape::Curved { convex: true }).is_err());
    assert_eq!(pick(&e, Some("pp1"), B1, Vec3::Z, Vec3::ZERO, Shape::Curved { convex: true }).unwrap().feature, "pp2");
    e["features"][2]["mode"] = json!("intersect");
    assert!(grip_shaped(&e, "pp1", B1, Vec3::Z, Vec3::ZERO, Shape::Curved { convex: true }).is_err());
    assert_eq!(pick(&e, Some("pp1"), B1, Vec3::Z, Vec3::ZERO, Shape::Curved { convex: true }).unwrap().feature, "pp2");
    e["features"][2]["mode"] = json!("auto");
    e["features"][2]["taper"] = json!(5);
    assert!(grip_shaped(&e, "pp1", B1, Vec3::Z, Vec3::ZERO, Shape::Curved { convex: true }).is_err());
    assert_eq!(pick(&e, Some("pp1"), B1, Vec3::Z, Vec3::ZERO, Shape::Curved { convex: true }).unwrap().feature, "pp2");
}

fn bossed(distance: f64) -> Doc {
    let v = json!({
        "features": [
            {"id": "sk1", "type": "sketch", "plane": "XY", "entities": []},
            {"id": "ex1", "type": "extrude", "sketch": "sk1", "distance": 5, "operation": "new"},
            {"id": "sk2", "type": "sketch", "plane": {"origin": [3.0, -2.0, 5.0], "normal": [0.0, 0.6, 0.8]}, "entities": []},
            {"id": "ex2", "type": "extrude", "sketch": "sk2", "distance": distance, "operation": "join"},
            {"id": "f1", "type": "fillet", "radius": 1}
        ]
    });
    v.as_object().unwrap().clone()
}

/// A point on the boss's far cap, off its sketch's origin.
fn cap(distance: f32) -> (Vec3, Vec3) {
    let n = Vec3::new(0.0, 0.6, 0.8);
    let side = Vec3::new(1.0, 0.0, 0.0) * 2.5 + Vec3::new(0.0, 0.8, -0.6) * -1.5;
    (n * distance.signum(), Vec3::new(3.0, -2.0, 5.0) + n * distance + side)
}

#[test]
fn a_join_cap_pushed_past_its_sketch_cuts_on_with_a_press_pull() {
    let d = bossed(8.0);
    let (normal, at) = cap(8.0);
    let g = grip(&d, "ex2", B1, normal, at).unwrap();
    assert_eq!(g.through.as_ref().map(|t| (t.feature.as_str(), t.adds())), Some(("pp1", true)));
    assert_eq!([g.value(-2.5), g.value(-7.9), g.value(-8.0), g.value(-8.04)], [5.5, 0.1, 0.1, 0.1]);
    assert_eq!([g.value(-8.1), g.value(-11.0)], [-0.1, -3.0]);

    let mut e = d.clone();
    g.apply(&mut e, g.value(-11.0)).unwrap();
    assert_eq!(ids(&e), ["sk1", "ex1", "sk2", "ex2", "f1", "pp1"]);
    assert_eq!(e["features"][3]["distance"], json!(8.0), "the boss stays whole, the press-pull cuts it away");
    let (p, n) = (
        at.to_array().map(|v| ((v as f64) * 1e4).round() / 1e4),
        normal.to_array().map(|v| ((v as f64) * 1e6).round() / 1e6),
    );
    let want = json!({
        "id": "pp1",
        "type": "press-pull",
        "face": {"kind": "face", "by": "tracked", "point": p, "normal": n},
        "distance": -11.0,
        "operation": "cut",
        "mode": "cut",
        "body": "body1",
        "keepBlends": true,
        "liftBlends": true,
        "readBlends": true,
        "allowFacets": true,
    });
    assert_eq!(e["features"][5], want);
    g.apply(&mut e, g.value(-8.3)).unwrap();
    assert_eq!(e["features"][5]["distance"], json!(-8.3));

    g.apply(&mut e, g.value(-2.5)).unwrap();
    let mut shrunk = d.clone();
    shrunk["features"][3]["distance"] = json!(5.5);
    assert_eq!(e, shrunk, "back inside the boss the press-pull is gone");
}

#[test]
fn a_reversed_join_cap_cuts_on_the_other_way() {
    let d = bossed(-6.0);
    let (normal, at) = cap(-6.0);
    let g = grip(&d, "ex2", B1, normal, at).unwrap();
    assert_eq!((g.value(-5.9), g.value(-6.1), g.value(-9.0)), (-0.1, 0.1, 3.0));
    let mut e = d.clone();
    g.apply(&mut e, g.value(-9.0)).unwrap();
    assert_eq!(e["features"][3]["distance"], json!(-6.0));
    assert_eq!(
        (e["features"][5]["distance"].as_f64(), e["features"][5]["operation"].as_str()),
        (Some(-9.0), Some("cut"))
    );
}

#[test]
fn only_a_one_sided_join_cap_cuts_on() {
    let (normal, at) = cap(8.0);
    let mut d = bossed(8.0);
    d["features"][3]["operation"] = json!("new");
    let new = grip(&d, "ex2", B1, normal, at).unwrap();
    assert_eq!((new.through.is_none(), new.value(-40.0)), (true, 0.1), "a new body has nothing below to cut");
    d["features"][3]["operation"] = json!("join");
    d["features"][3]["symmetric"] = json!(true);
    let both = grip(&d, "ex2", B1, normal, at).unwrap();
    assert_eq!((both.through.is_none(), both.value(-40.0)), (true, 0.1));
}

fn bracket() -> Doc {
    let v = json!({
        "parameters": {"half": 12},
        "features": [
            {"id": "profile", "type": "sketch", "plane": "XZ", "entities": []},
            {"id": "bracket", "type": "extrude", "sketch": "profile", "distance": "half", "symmetric": true, "operation": "new"},
            {"id": "corner", "type": "fillet", "radius": 4},
            {"id": "gProfile", "type": "sketch", "plane": "XZ", "entities": []},
            {"id": "gusset", "type": "extrude", "sketch": "gProfile", "distance": 2.5, "symmetric": true, "operation": "join", "targets": ["body1"]},
            {"id": "gEnds", "type": "fillet", "radius": 2}
        ]
    });
    v.as_object().unwrap().clone()
}

/// The owners of a body whose faces the features `ids` made.
fn owned(ids: &[&str]) -> Vec<Option<String>> {
    ids.iter().map(|i| Some(i.to_string())).collect()
}

#[test]
fn a_cap_a_later_fillet_trimmed_pushes_the_extrude_that_made_it() {
    let d = bracket();
    let owners = owned(&["bracket", "corner", "gusset", "gEnds"]);
    let body = Faces { id: "body1", owners: &owners, spots: &[] };
    let g = grip(&d, "corner", body, Vec3::Y, Vec3::new(30.0, 12.0, 58.0)).unwrap();
    assert_eq!((g.feature.as_str(), g.driver.clone(), g.start), ("bracket", Driver::Param("half".into()), 12.0));
    assert_eq!(g.mirror, Some(Vec3::ZERO));
    let back = grip(&d, "gEnds", body, -Vec3::Y, Vec3::new(30.0, -12.0, 58.0)).unwrap();
    assert_eq!(back.feature, "bracket");
    let gusset = grip(&d, "gEnds", body, Vec3::Y, Vec3::new(20.0, 2.5, 45.0)).unwrap();
    assert_eq!((gusset.feature.as_str(), gusset.driver.clone()), ("gusset", field("gusset", "distance")));
}

#[test]
fn a_trimmed_face_off_every_earlier_cap_is_refused() {
    let d = bracket();
    let owners = owned(&["bracket", "corner"]);
    let body = Faces { id: "body1", owners: &owners, spots: &[] };
    let off = grip(&d, "corner", body, Vec3::Y, Vec3::new(30.0, 7.0, 58.0)).unwrap_err();
    assert!(off.contains("fillet"), "{off}");
    assert!(grip(&d, "corner", body, Vec3::X, Vec3::new(5.0, 0.0, 30.0)).is_err());
    let p = pick(&d, Some("corner"), body, Vec3::Y, Vec3::new(30.0, 7.0, 58.0), Shape::Flat).unwrap();
    assert!(p.adds());
}

#[test]
fn a_cap_of_another_body_is_never_taken() {
    let d = boxed(json!([
        {"id": "sk", "type": "sketch", "plane": "XY", "entities": []},
        {"id": "a", "type": "extrude", "sketch": "sk", "distance": 10, "operation": "new"},
        {"id": "b", "type": "extrude", "sketch": "sk", "distance": 10, "operation": "new"},
        {"id": "f", "type": "fillet", "radius": 1}
    ]));
    let (top, at) = (Vec3::Z, Vec3::new(1.0, 1.0, 10.0));
    let owners = owned(&["a", "f"]);
    let g = grip(&d, "f", Faces { id: "body1", owners: &owners, spots: &[] }, top, at).unwrap();
    assert_eq!(g.feature, "a");
    assert!(grip(&d, "f", Faces { id: "body1", owners: &[], spots: &[] }, top, at).is_err());

    let mut d = bracket();
    d["features"][4]["targets"] = json!(["body2"]);
    let owners = owned(&["bracket", "gusset"]);
    assert!(grip(&d, "gEnds", Faces { id: "body1", owners: &owners, spots: &[] }, Vec3::Y, Vec3::new(20.0, 2.5, 45.0))
        .is_err());
}

#[test]
fn a_suppressed_feature_is_skipped() {
    let mut d = bracket();
    d.insert("suppressed".into(), json!(["gusset"]));
    let owners = owned(&["bracket", "gusset"]);
    let body = Faces { id: "body1", owners: &owners, spots: &[] };
    assert!(grip(&d, "gEnds", body, Vec3::Y, Vec3::new(20.0, 2.5, 45.0)).is_err());
    d.insert("suppressed".into(), json!(["corner"]));
    assert_eq!(grip(&d, "gEnds", body, Vec3::Y, Vec3::new(20.0, 12.0, 45.0)).map(|g| g.feature), Ok("bracket".into()));
}

#[test]
fn a_feature_that_reshapes_or_moves_bodies_ends_the_search() {
    let owners = owned(&["bracket", "b"]);
    let body = Faces { id: "body1", owners: &owners, spots: &[] };
    for between in [
        json!({"id": "m", "type": "move", "dx": 0, "dy": 3, "dz": 0}),
        json!({"id": "s", "type": "scale", "factor": 2}),
        json!({"id": "mi", "type": "mirror", "plane": "XY"}),
        json!({"id": "pl", "type": "patternLinear", "count": 2}),
        json!({"id": "sh", "type": "shell", "thickness": 1}),
        json!({"id": "bo", "type": "boolean", "operation": "join"}),
    ] {
        let mut d = bracket();
        d["features"].as_array_mut().unwrap().insert(2, between.clone());
        assert!(grip(&d, "corner", body, Vec3::Y, Vec3::new(30.0, 12.0, 58.0)).is_err(), "{between}");
    }

    let d = boxed(json!([
        {"id": "b", "type": "box", "length": 10, "width": 6, "height": 2},
        {"id": "m", "type": "move", "dx": 0, "dy": 0, "dz": "lift"},
        {"id": "c", "type": "chamfer", "distance": 1}
    ]));
    let top = grip(&d, "c", body, Vec3::Z, Vec3::new(1.0, 1.0, 5.0)).unwrap();
    assert_eq!((top.feature.as_str(), top.driver.clone()), ("b", field("b", "height")));
    assert!(grip(&d, "c", body, Vec3::Z, Vec3::new(1.0, 1.0, 1.0)).is_err());
    assert!(grip(&d, "c", body, Vec3::Z, Vec3::new(1.0, 1.0, 3.0)).is_err());
}

#[test]
fn only_the_cap_on_the_side_the_extrude_went_matches() {
    let d = doc(json!(12));
    let owners = owned(&["ex1", "f1"]);
    let body = Faces { id: "body1", owners: &owners, spots: &[] };
    assert_eq!(grip(&d, "f1", body, Vec3::Z, Vec3::new(1.0, 1.0, 12.0)).map(|g| g.feature), Ok("ex1".into()));
    assert!(grip(&d, "f1", body, -Vec3::Z, Vec3::new(1.0, 1.0, -12.0)).is_err());
    assert!(grip(&d, "f1", body, -Vec3::Z, Vec3::new(1.0, 1.0, 12.0)).is_err());
    let down = doc(json!(-12));
    let g = grip(&down, "f1", body, -Vec3::Z, Vec3::new(1.0, 1.0, -12.0)).unwrap();
    assert_eq!((g.feature.as_str(), g.rate), ("ex1", -1.0));
    assert!(grip(&down, "f1", body, Vec3::Z, Vec3::new(1.0, 1.0, 12.0)).is_err());
}

#[test]
fn an_owner_that_made_the_face_itself_does_not_hand_it_over() {
    let d = boxed(json!([
        {"id": "b", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "sk", "type": "sketch", "plane": "XY", "entities": []},
        {"id": "ex", "type": "extrude", "sketch": "sk", "distance": 20, "operation": "join", "targets": ["body1"]}
    ]));
    let owners = owned(&["b", "ex"]);
    let body = Faces { id: "body1", owners: &owners, spots: &[] };
    let wall = grip(&d, "ex", body, Vec3::X, Vec3::new(5.0, 0.0, 8.0)).unwrap_err();
    assert!(wall.contains("wall"), "{wall}");
    assert_eq!(grip(&d, "ex", body, Vec3::Z, Vec3::new(1.0, 1.0, 5.0)).map(|g| g.feature), Ok("b".into()));
}

#[test]
fn a_join_on_a_cap_leaves_that_cap_to_the_feature_below() {
    let d = bossed(10.0);
    let owners = owned(&["ex1", "ex2"]);
    let g = grip(&d, "ex2", Faces { id: "body1", owners: &owners, spots: &[] }, Vec3::Z, Vec3::new(-4.0, 1.0, 5.0));
    assert_eq!(g.map(|g| g.feature), Ok("ex1".to_string()));
}

#[test]
fn a_trimmed_press_pull_face_pushes_its_distance() {
    let d = boxed(json!([
        {"id": "b", "type": "box", "length": 10, "width": 6, "height": 2},
        {"id": "pp1", "type": "press-pull", "distance": 3, "operation": "join", "body": "body1",
         "face": {"kind": "face", "by": "tracked", "point": [0, 0, 1], "normal": [0, 0, 1]}},
        {"id": "f", "type": "fillet", "radius": 0.5}
    ]));
    let owners = owned(&["b", "pp1", "f"]);
    let body = Faces { id: "body1", owners: &owners, spots: &[] };
    let g = grip(&d, "f", body, Vec3::Z, Vec3::new(2.0, 1.0, 4.0)).unwrap();
    assert_eq!((g.feature.as_str(), g.start), ("pp1", 3.0));
    assert_eq!(grip(&d, "f", body, Vec3::Z, Vec3::new(2.0, 1.0, 1.0)).map(|g| g.feature), Ok("b".into()));
    assert!(
        grip(&d, "f", Faces { id: "body2", owners: &owners, spots: &[] }, Vec3::Z, Vec3::new(2.0, 1.0, 4.0)).is_err()
    );
}

/// A boss on a sketch that follows the top face of a box 5 tall.
fn face_boss() -> Doc {
    let v = json!({
        "features": [
            {"id": "sk1", "type": "sketch", "plane": "XY", "entities": []},
            {"id": "ex1", "type": "extrude", "sketch": "sk1", "distance": 5, "operation": "new"},
            {"id": "sk2", "type": "sketch", "plane": {"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0]},
             "face": {"kind": "face", "by": "nearest", "point": [0.0, 0.0, 5.0], "body": "body1"}, "entities": []},
            {"id": "ex2", "type": "extrude", "sketch": "sk2", "distance": 4, "operation": "join"}
        ]
    });
    v.as_object().unwrap().clone()
}

#[test]
fn a_boss_on_a_face_cuts_on_from_its_top() {
    let d = face_boss();
    let top = Vec3::new(1.0, 1.0, 9.0);
    let g = pick(&d, Some("ex2"), B1, Vec3::Z, top, Shape::Flat).unwrap();
    assert_eq!((g.feature.as_str(), g.through.is_some()), ("ex2", true));
    let mut e = d.clone();
    g.apply(&mut e, g.value(-7.0)).unwrap();
    assert_eq!(e["features"][3]["distance"], json!(4.0));
    assert_eq!(
        (e["features"][4]["distance"].as_f64(), e["features"][4]["operation"].as_str()),
        (Some(-7.0), Some("cut"))
    );
}

/// The box grown to 25 carries the boss with it, its sketch still says 5.
#[test]
fn a_boss_on_a_face_that_moved_is_pushed_by_its_present_cap() {
    let mut d = face_boss();
    d["features"][1]["distance"] = json!(25.0);
    let owners = owned(&["ex1", "ex2", "ex2", "ex2"]);
    let spots = [0.0, 25.0, 27.0, 29.0].map(|z| Some(Vec3::new(1.0, 1.0, z)));
    let body = Faces { id: "body1", owners: &owners, spots: &spots };
    let gripped = |d: &Doc, z: f32| pick(d, Some("ex2"), body, Vec3::Z, Vec3::new(1.0, 1.0, z), Shape::Flat).unwrap();
    assert_eq!(gripped(&d, 29.0).feature, "ex2");
    assert_eq!(gripped(&d, 25.0).feature, "ex1", "the box top the boss was joined to");
    d["features"][1]["distance"] = json!(2.0);
    let spots = [0.0, 2.0, 4.0, 6.0].map(|z| Some(Vec3::new(1.0, 1.0, z)));
    let body = Faces { id: "body1", owners: &owners, spots: &spots };
    let cap = pick(&d, Some("ex2"), body, Vec3::Z, Vec3::new(1.0, 1.0, 6.0), Shape::Flat).unwrap();
    assert_eq!(cap.feature, "ex2", "a cap that came down to where the sketch was drawn");
}

#[test]
fn the_floor_of_a_pushed_in_boss_top_moves_its_cut_again() {
    let d = face_boss();
    let g = pick(&d, Some("ex2"), B1, Vec3::Z, Vec3::new(1.0, 1.0, 9.0), Shape::Flat).unwrap();
    let mut e = d.clone();
    g.apply(&mut e, g.value(-7.0)).unwrap();
    let floor = Vec3::new(1.0, 1.0, 2.0);
    let g = pick(&e, Some("pp1"), B1, Vec3::Z, floor, Shape::Flat).unwrap();
    assert_eq!((g.feature.as_str(), g.adds()), ("pp1", false));
    let pp = |e: &Doc| (e["features"][4]["distance"].as_f64(), e["features"][4]["mode"].clone());
    g.apply(&mut e, g.value(2.0)).unwrap();
    assert_eq!(pp(&e), (Some(-5.0), json!("cut")));
    assert_eq!(e["features"].as_array().unwrap().len(), 5, "no second press pull");
    g.apply(&mut e, g.value(10.0)).unwrap();
    assert_eq!(pp(&e), (Some(0.0), json!("cut")), "a cut stops at the face it starts from");
    assert_eq!(e["features"][4]["operation"], "cut");
}

#[test]
fn a_wall_of_a_boss_on_a_face_press_pulls_in_as_a_cut() {
    let d = face_boss();
    assert!(grip(&d, "ex2", B1, Vec3::X, Vec3::new(2.0, 0.0, 7.0)).is_err());
    let g = pick(&d, Some("ex2"), B1, Vec3::X, Vec3::new(2.0, 0.0, 7.0), Shape::Flat).unwrap();
    assert!(g.adds());
    let mut e = d.clone();
    g.apply(&mut e, g.value(-1.5)).unwrap();
    let pp = &e["features"][4];
    assert_eq!(
        (pp["type"].as_str(), pp["distance"].as_f64(), pp["operation"].as_str()),
        (Some("press-pull"), Some(-1.5), Some("cut"))
    );
    assert_eq!(e["features"][3]["distance"], json!(4), "the boss is left as it was");
}

#[test]
fn the_base_of_a_boss_on_a_face_is_not_its_cap() {
    let mut d = face_boss();
    d["features"][3]["operation"] = json!("new");
    let err = grip(&d, "ex2", B1, -Vec3::Z, Vec3::new(1.0, 1.0, 5.0)).unwrap_err();
    assert!(err.contains("sits on the sketch"), "{err}");
    let err = grip(&d, "ex2", B1, Vec3::Z, Vec3::new(8.0, 1.0, 5.0)).unwrap_err();
    assert!(err.contains("sits on the sketch"), "the top of the box around the boss is no cap of it: {err}");
}

fn round(axis: Option<Vec3>, radius: f32, convex: bool) -> Shape {
    Shape::Round { axis, radius, convex }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn a_round_primitive_face_drags_its_radius() {
    let d = boxed(json!([
        {"id": "c", "type": "cylinder", "radius": 2, "height": 8},
        {"id": "s", "type": "sphere", "radius": 3},
        {"id": "t", "type": "torus", "majorRadius": 10, "minorRadius": 1.5}
    ]));
    let side = round(Some(Vec3::Z), 2.0, true);
    let g = grip_shaped(&d, "c", B1, Vec3::X, Vec3::new(2.0, 0.0, 1.0), side).unwrap();
    assert_eq!((g.driver, g.start, g.rate, g.motion), (field("c", "radius"), 2.0, 1.0, Motion::Radial));
    let g = grip_shaped(&d, "s", B1, Vec3::Y, Vec3::new(0.0, 3.0, 0.0), round(None, 3.0, true)).unwrap();
    assert_eq!((g.driver, g.rate), (field("s", "radius"), 1.0));
    let g = grip_shaped(&d, "t", B1, Vec3::Z, Vec3::new(10.0, 0.0, 1.5), Shape::Curved { convex: true }).unwrap();
    assert_eq!((g.driver, g.start), (field("t", "minorRadius"), 1.5));
}

#[test]
fn pulling_a_sphere_torus_or_round_side_changes_the_radius_all_the_way_around() {
    let curved = Shape::Curved { convex: true };
    for (mut feature, shape, normal, at, radius, after) in [
        (json!({"type": "sphere", "radius": 3}), round(None, 3., true), Vec3::Y, [0., 3., 0.], "radius", 3.5),
        (
            json!({"type": "torus", "majorRadius": 10, "minorRadius": 1.5}),
            curved,
            Vec3::Z,
            [10., 0., 1.5],
            "minorRadius",
            2.,
        ),
        (
            json!({"type": "cylinder", "height": 8, "radius": 2}),
            round(Some(Vec3::Z), 2., true),
            Vec3::X,
            [2., 0., 2.],
            "radius",
            2.5,
        ),
        (
            json!({"type": "cone", "height": 10, "bottomRadius": 4, "topRadius": 2}),
            curved,
            Vec3::new(1., 0., 0.2).normalize(),
            [2.5, 0., 2.5],
            "topRadius",
            2.7,
        ),
    ] {
        feature["id"] = json!("p");
        feature["operation"] = json!("join");
        let mut doc = boxed(json!([
            {"id": "base", "type": "box", "length": 24, "width": 4, "height": 2},
            feature,
            {"id": "m", "type": "move", "bodies": ["body1"], "dx": 7, "dy": -3, "dz": 4}
        ]));
        let mut expected = doc.clone();
        expected["features"][1][radius] = json!(after);
        let point = Vec3::from_array(at) + Vec3::new(7., -3., 4.);
        let g = pull(&doc, Some("p"), B1, normal, point, shape).unwrap();
        assert_eq!(g.motion, Motion::Radial);
        g.apply(&mut doc, g.value(0.5)).unwrap();
        assert_eq!(doc, expected);
    }
}

#[test]
fn a_cone_side_drags_the_nearer_end_and_keeps_the_point_under_the_cursor() {
    let d = boxed(json!([{"id": "k", "type": "cone", "bottomRadius": 4, "topRadius": 2, "height": 10}]));
    let side = Shape::Curved { convex: true };
    let cos = 10.0 / 104f64.sqrt();
    let low = grip_shaped(&d, "k", B1, Vec3::X, Vec3::new(3.5, 0.0, -2.5), side).unwrap();
    assert_eq!(low.driver, field("k", "bottomRadius"));
    assert!(near(low.rate, 1.0 / (0.75 * cos)));
    let high = grip_shaped(&d, "k", B1, Vec3::X, Vec3::new(2.5, 0.0, 2.5), side).unwrap();
    assert_eq!(high.driver, field("k", "topRadius"));
    assert!(near(high.rate, 1.0 / (0.75 * cos)));
    let cap = grip(&d, "k", B1, Vec3::Z, Vec3::new(0.0, 0.0, 5.0)).unwrap();
    assert_eq!((cap.driver, cap.rate, cap.mirror), (field("k", "height"), 1.0, None));
}

fn turned(angle: Value) -> Doc {
    boxed(json!([
        {"id": "sk", "type": "sketch", "plane": "XZ", "entities": []},
        {"id": "r", "type": "revolve", "sketch": "sk", "axis": "Z", "angle": angle, "operation": "new"}
    ]))
}

#[test]
fn the_far_end_of_a_revolve_turns_its_angle() {
    let d = turned(json!(90));
    let g = grip(&d, "r", B1, -Vec3::X, Vec3::new(0.0, 10.0, 5.0)).unwrap();
    assert_eq!((g.driver.clone(), g.start, g.motion), (field("r", "angle"), 90.0, Motion::Turn));
    assert!(near(g.rate, 18.0 / std::f64::consts::PI));
    assert_eq!(g.value(1000.0), 359.9);
    let back = grip(&turned(json!(-90)), "r", B1, -Vec3::X, Vec3::new(0.0, -10.0, 5.0)).unwrap();
    assert!(near(back.rate, -18.0 / std::f64::consts::PI));
    assert!(grip(&d, "r", B1, -Vec3::Y, Vec3::new(10.0, 0.0, 5.0)).unwrap_err().contains("sketch"));
    assert!(grip(&d, "r", B1, Vec3::Z, Vec3::new(5.0, 5.0, 8.0)).is_err());
    assert!(grip(&turned(json!(360)), "r", B1, -Vec3::X, Vec3::new(0.0, 10.0, 5.0)).is_err());
    let round_side = grip_shaped(&d, "r", B1, Vec3::X, Vec3::new(7.0, 7.0, 5.0), round(Some(Vec3::Z), 10.0, true));
    assert!(round_side.is_err());
}

fn holed(hole: Value) -> Doc {
    boxed(json!([
        {"id": "sk", "type": "sketch", "plane": "XY", "entities": []},
        {"id": "ex", "type": "extrude", "sketch": "sk", "distance": 10, "operation": "new"},
        hole
    ]))
}

#[test]
fn a_hole_wall_drags_its_diameter_and_its_floor_its_depth() {
    let d = holed(json!({"id": "h", "type": "hole", "diameter": 5, "depth": 8, "points": [[0, 0, 10]]}));
    let body = Faces { id: "body1", owners: &owned(&["ex", "h"]), spots: &[] };
    let wall =
        grip_shaped(&d, "h", body, -Vec3::X, Vec3::new(2.5, 0.0, 6.0), round(Some(Vec3::Z), 2.5, false)).unwrap();
    assert_eq!((wall.driver, wall.rate, wall.motion), (field("h", "diameter"), -2.0, Motion::Radial));
    let floor = grip(&d, "h", body, Vec3::Z, Vec3::new(1.0, 0.0, 2.0)).unwrap();
    assert_eq!((floor.driver, floor.rate, floor.motion), (field("h", "depth"), -1.0, Motion::Slide));
    let top = grip(&d, "h", body, Vec3::Z, Vec3::new(4.0, 4.0, 10.0)).unwrap();
    assert_eq!((top.feature.as_str(), top.driver), ("ex", field("ex", "distance")));
}

#[test]
fn a_counterbore_wall_drags_the_diameter_it_sits_at() {
    let d = holed(json!({"id": "h", "type": "hole", "holeType": "counterbore", "diameter": 5, "depth": 8,
        "cbDiameter": 9, "cbDepth": 3, "points": [[0, 0, 10]]}));
    let body = Faces { id: "body1", owners: &owned(&["ex", "h"]), spots: &[] };
    let wide =
        grip_shaped(&d, "h", body, -Vec3::X, Vec3::new(4.5, 0.0, 8.0), round(Some(Vec3::Z), 4.5, false)).unwrap();
    assert_eq!(wide.driver, field("h", "cbDiameter"));
    let shelf = grip(&d, "h", body, Vec3::Z, Vec3::new(4.0, 0.0, 7.0)).unwrap();
    assert_eq!(shelf.driver, field("h", "cbDepth"));
}

#[test]
fn a_hole_without_a_floor_or_a_set_size_is_refused() {
    let through = holed(json!({"id": "h", "type": "hole", "diameter": 5, "extent": "through", "points": [[0, 0, 10]]}));
    assert!(grip(&through, "h", B1, Vec3::Z, Vec3::new(0.0, 0.0, 2.0)).unwrap_err().contains("through"));
    let sized = holed(json!({"id": "h", "type": "hole", "size": "M5", "depth": 8}));
    let wall = grip_shaped(&sized, "h", B1, -Vec3::X, Vec3::new(2.5, 0.0, 6.0), round(Some(Vec3::Z), 2.5, false));
    assert!(wall.unwrap_err().contains("comes from its size"));
    let insert = holed(json!({"id": "h", "type": "hole", "holeType": "insert", "diameter": 5}));
    assert!(grip(&insert, "h", B1, Vec3::Z, Vec3::ZERO).is_err());
}

#[test]
fn a_fillet_face_drags_its_radius_and_the_middle_stays_put() {
    let d = doc(json!(12));
    let k = 1.0 / (std::f64::consts::SQRT_2 - 1.0);
    let outside = grip_shaped(&d, "f1", B1, Vec3::X, Vec3::ZERO, round(Some(Vec3::Y), 1.0, true)).unwrap();
    assert_eq!((outside.driver, outside.motion), (field("f1", "radius"), Motion::Radial));
    assert!(near(outside.rate, -k));
    let inside = grip_shaped(&d, "f1", B1, Vec3::X, Vec3::ZERO, Shape::Curved { convex: false }).unwrap();
    assert!(near(inside.rate, k));
}

#[test]
fn a_cut_primitive_face_moves_its_size_the_other_way() {
    let d = boxed(json!([
        {"id": "b", "type": "box", "length": 10, "width": 6, "height": 2, "operation": "cut"},
        {"id": "c", "type": "cylinder", "radius": 2, "height": 8, "operation": "cut"},
        {"id": "i", "type": "sphere", "radius": 3, "operation": "intersect"}
    ]));
    let face = grip(&d, "b", B1, -Vec3::X, Vec3::new(5.0, 0.0, 0.0)).unwrap();
    assert_eq!((face.driver, face.rate, face.mirror), (field("b", "length"), -2.0, Some(Vec3::ZERO)));
    let wall = grip_shaped(&d, "c", B1, -Vec3::X, Vec3::new(2.0, 0.0, 1.0), round(Some(Vec3::Z), 2.0, false)).unwrap();
    assert_eq!((wall.driver, wall.rate), (field("c", "radius"), -1.0));
    let sphere = grip_shaped(&d, "i", B1, Vec3::X, Vec3::new(3.0, 0.0, 0.0), round(None, 3.0, true));
    assert!(sphere.unwrap_err().contains("intersect"));
}

#[test]
fn pulling_a_cut_floor_leaves_the_move_of_the_whole_part_alone() {
    let mut d = boxed(json!([
        {"id": "a", "type": "box", "length": 30, "width": 24, "height": 14},
        {"id": "base", "type": "move", "bodies": ["body1"], "dz": -5},
        {"id": "c", "type": "cylinder", "radius": 4, "height": 8, "operation": "cut"},
        {"id": "m", "type": "move", "bodies": ["body1"], "dx": 2, "dy": 3, "dz": "lift"}
    ]));
    let before = d.clone();
    let g = pull(&d, Some("c"), B1, Vec3::Z, Vec3::new(2., 3., 0.), Shape::Flat).unwrap();
    g.apply(&mut d, g.value(1.5)).unwrap();
    assert_eq!(d["features"][4]["distance"], 1.5);
    g.apply(&mut d, 0.).unwrap();
    assert_eq!(d, before);
}

#[test]
fn a_counterbore_wall_drags_only_a_diameter_it_sits_at() {
    let wall = |hole: Value, radius: f32| {
        let d = holed(hole);
        let shape = round(Some(Vec3::Z), radius, false);
        grip_shaped(&d, "h", B1, -Vec3::X, Vec3::new(radius, 0.0, 8.0), shape).map(|g| g.driver)
    };
    let sized = json!({"id": "h", "type": "hole", "holeType": "counterbore", "diameter": 5, "depth": 8});
    assert!(wall(sized.clone(), 4.5).unwrap_err().contains("comes from its size"));
    assert_eq!(wall(sized, 2.5), Ok(field("h", "diameter")));
    let set = json!({"id": "h", "type": "hole", "holeType": "counterbore", "diameter": 5, "cbDiameter": 9});
    assert!(wall(set, 3.7).unwrap_err().contains("does not sit"));
}

#[test]
fn a_curved_extrude_end_still_drags_its_distance() {
    let d = doc(json!(12));
    let g = grip_shaped(&d, "ex1", B1, Vec3::Z, Vec3::new(1.0, 1.0, 12.0), Shape::Curved { convex: true }).unwrap();
    assert_eq!(g.driver, field("ex1", "distance"));
}

/// A place on a round face of `radius` about a slanted axis off the origin, with the face's outward normal there.
fn on_round(radius: f32, convex: bool, turn: f32, along: f32) -> (Vec3, Vec3, Shape) {
    let axis = Vec3::new(1.0, 2.0, 2.0) / 3.0;
    let (u, w) = axis.any_orthonormal_pair();
    let out = u * turn.cos() + w * turn.sin();
    let at = Vec3::new(3.0, -2.0, 5.0) + axis * along + out * radius;
    (at, if convex { out } else { -out }, Shape::Round { axis: Some(axis), radius, convex })
}

#[test]
fn a_round_face_nothing_drives_gets_a_press_pull_at_the_marker_and_none_at_zero() {
    let mut d = doc(json!(12));
    d.insert("rollback".into(), json!(2));
    for (convex, stop) in [(true, -3.6), (false, 3.6)] {
        let (at, normal, shape) = on_round(4.0, convex, 0.7, 2.0);
        for owner in [Some("ex1"), None] {
            let g = pick(&d, owner, B1, normal, at, shape).unwrap();
            assert!(g.adds());
            assert_eq!((g.start, g.rate, g.motion), (0.0, 1.0, Motion::Radial));
            let mut e = d.clone();
            g.apply(&mut e, 1.5).unwrap();
            assert_eq!((ids(&e), &e["rollback"]), (vec!["sk1", "ex1", "pp1", "f1"], &json!(3)));
            let want = json!({
                "id": "pp1", "type": "press-pull", "distance": 1.5, "operation": "join", "body": "body1",
                "face": {"kind": "face", "by": "nearest", "point": rounded(at, 1e4), "body": "body1"},
            });
            assert_eq!(e["features"][2], want);
            g.apply(&mut e, 0.0).unwrap();
            assert_eq!(e, d);
            let clamped = g.clamp(stop * 9.0, stop * 9.0);
            assert!((clamped - stop).abs() < 2e-3 && clamped.abs() <= stop.abs() + 1e-9, "{clamped}");
            assert_eq!(g.clamp(-stop * 9.0, -stop * 9.0), -stop * 9.0, "it grows freely");
        }
    }
}

#[test]
fn a_cone_or_freeform_face_gets_a_press_pull_without_a_stop() {
    let d = doc(json!(12));
    let at = Vec3::new(3.0, -2.0, 5.0);
    let g = pick(&d, Some("ex1"), B1, Vec3::new(0.6, 0.0, 0.8), at, Shape::Curved { convex: true }).unwrap();
    let pp = g.press_pull.as_ref().unwrap();
    assert_eq!((pp.stop, pp.feature["face"]["by"].as_str(), g.motion), (None, Some("nearest"), Motion::Radial));
    assert_eq!(pp.feature.get("keepBlends"), None);
    assert_eq!(g.clamp(-40.0, -40.0), -40.0);
}

#[test]
fn a_second_drag_of_a_round_face_goes_on_with_its_press_pull() {
    for (convex, distance, radius) in [(true, 1.5, 5.5), (true, -1.0, 3.0), (false, -1.5, 5.5), (false, 1.0, 3.0)] {
        let mut d = doc(json!(12));
        let (at, normal, shape) = on_round(4.0, convex, 0.7, 2.0);
        pick(&d, Some("ex1"), B1, normal, at, shape).unwrap().apply(&mut d, distance).unwrap();
        let (at, normal, shape) = on_round(radius, convex, 2.9, -3.0);
        let g = pick(&d, Some("pp1"), B1, normal, at, shape).unwrap();
        assert_eq!((g.adds(), g.feature.as_str(), g.start, g.motion), (false, "pp1", distance, Motion::Radial));
        let stop = g.press_pull.as_ref().unwrap().stop.unwrap();
        assert!((stop - if convex { -3.6 } else { 3.6 }).abs() < 2e-3, "of the radius before the press-pull, {stop}");

        let (at, normal, shape) = on_round(radius + 1.0, convex, 2.9, -3.0);
        assert_eq!(pick(&d, Some("pp1"), B1, normal, at, shape).unwrap().feature, "pp2", "another round face");
    }
}

#[test]
fn the_round_wall_a_pushed_disc_raised_gets_its_own_press_pull() {
    let mut d = doc(json!(12));
    let (at, normal, shape) = on_round(4.0, true, 0.7, 2.0);
    let on_axis = at - normal * 4.0;
    let mut g = press_pull(&d, "body1", Vec3::new(1.0, 2.0, 2.0) / 3.0, on_axis).unwrap();
    g.press_pull.as_mut().unwrap().feature["face"] =
        json!({"kind": "face", "by": "nearest", "point": rounded(on_axis, 1e4), "body": "body1"});
    g.apply(&mut d, 3.0).unwrap();
    assert_eq!(pick(&d, Some("pp1"), B1, normal, at, shape).unwrap().feature, "pp2");
}
