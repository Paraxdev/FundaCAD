use serde_json::{json, Map, Value};

use super::*;
use crate::document::Target;

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().expect("an object")
}

fn doc(features: Value) -> Map<String, Value> {
    obj(json!({ "features": features }))
}

fn set(p: options::Patch) -> Map<String, Value> {
    p.into_iter().map(|(k, v)| (k, v.expect("a value, not a removal"))).collect()
}

fn hole_patch(f: Value, field: &str, value: Value) -> Map<String, Value> {
    set(hole::choice_patch(&obj(f), field, &value, |_| false))
}

fn feature<'a>(d: &'a Map<String, Value>, id: &str) -> &'a Map<String, Value> {
    features(d).into_iter().find(|f| id_of(f) == id).expect("the feature")
}

fn choice<'a>(rows: &'a [Row], field: &str) -> &'a ChoiceRow {
    rows.iter()
        .find_map(|r| match r {
            Row::Choice(c) if c.field == field => Some(c),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {field} choice"))
}

fn number<'a>(rows: &'a [Row], field: &str) -> Option<&'a NumRow> {
    rows.iter().find_map(|r| match r {
        Row::Number(n) if n.field == field => Some(n),
        _ => None,
    })
}

fn toggle(rows: &[Row], field: &str) -> Option<bool> {
    rows.iter().find_map(|r| match r {
        Row::Toggle { field: f, on, .. } if *f == field => Some(*on),
        _ => None,
    })
}

fn labels(c: &ChoiceRow) -> Vec<&str> {
    c.options.iter().map(|o| o.label.as_str()).collect()
}

fn m3_counterbore() -> Value {
    json!({ "type": "hole", "holeType": "counterbore", "standard": "clearance", "size": "M3", "fit": "normal",
        "diameter": 3.4, "cbDiameter": 6.5, "cbDepth": 3.4, "extent": "through" })
}

#[test]
fn a_hole_size_rewrites_every_dimension_its_standard_defines() {
    let p = hole_patch(m3_counterbore(), "size", json!("M5"));
    assert_eq!(p, obj(json!({ "size": "M5", "diameter": 5.5, "cbDiameter": 10, "cbDepth": 5.4 })));
}

#[test]
fn a_hole_fit_rewrites_only_the_diameter() {
    assert_eq!(hole_patch(m3_counterbore(), "fit", json!("loose")), obj(json!({ "fit": "loose", "diameter": 3.6 })));
}

#[test]
fn a_fit_nobody_knows_is_the_normal_one_as_the_engine_cuts_it() {
    let f = json!({ "type": "hole", "holeType": "simple", "size": "M3", "fit": "snug", "extent": "through" });
    let engine = fundacad_core::hole_standards::standard_dims("simple", None, Some("M3"), Some("snug")).diameter;
    assert_eq!((Some(hole::diameter(&f)), engine), (Some(3.4), Some(3.4)));
    assert_eq!(hole_patch(f, "size", json!("M4"))["diameter"], json!(4.5));
}

#[test]
fn a_bound_hole_diameter_is_left_to_its_parameter() {
    let f = obj(json!({ "type": "hole", "size": "M3", "diameter": 3.4, "extent": "through" }));
    let p = set(hole::choice_patch(&f, "size", &json!("M5"), |k| k == "diameter"));
    assert_eq!(p, obj(json!({ "size": "M5" })));
}

#[test]
fn a_custom_hole_turned_counterbore_gets_stand_ins_scaled_off_its_diameter() {
    let f = json!({ "type": "hole", "holeType": "simple", "standard": "custom", "diameter": 4, "extent": "through" });
    let p = hole_patch(f, "holeType", json!("counterbore"));
    assert_eq!(p, obj(json!({ "holeType": "counterbore", "cbDiameter": 7.6, "cbDepth": 4 })));
}

#[test]
fn an_insert_is_blind_and_takes_its_bore() {
    let f = json!({ "type": "hole", "holeType": "simple", "size": "M3", "diameter": 3.4, "extent": "through" });
    let p = hole_patch(f, "holeType", json!("insert"));
    let want = json!({ "holeType": "insert", "extent": "blind", "diameter": 4, "depth": 6, "leadIn": 0.5 });
    assert_eq!(p, obj(want));
}

#[test]
fn a_blind_hole_without_a_depth_gets_twice_its_diameter() {
    let f = json!({ "type": "hole", "holeType": "simple", "size": "M3", "diameter": 3.4, "extent": "through" });
    assert_eq!(hole_patch(f, "extent", json!("blind")), obj(json!({ "extent": "blind", "depth": 6.8 })));
}

#[test]
fn a_hole_switch_passes_through() {
    let p = hole_patch(m3_counterbore(), "drillPoint", json!(true));
    assert_eq!(p, obj(json!({ "drillPoint": true })));
}

#[test]
fn hole_rows_follow_the_hole_type_and_standard() {
    let insert = obj(json!({ "holeType": "insert" }));
    assert!(!hole::field_applies("standard", &insert));
    assert!(hole::field_applies("size", &insert));
    assert!(hole::field_applies("leadIn", &insert));
    assert!(hole::field_applies("depth", &insert));
    assert!(!hole::field_applies("drillPoint", &insert));
    let custom = obj(json!({ "standard": "custom", "extent": "through" }));
    assert!(!hole::field_applies("size", &custom));
    assert!(!hole::field_applies("depth", &custom));
    assert!(!hole::field_applies("fit", &custom));
    let tap = obj(json!({ "standard": "tap" }));
    assert!(hole::field_applies("tapped", &tap));
    assert!(!hole::field_applies("fit", &tap));
    assert!(!hole::field_applies("cbDepth", &tap));
}

fn mirror_doc(plane: Value, bodies: Value) -> Map<String, Value> {
    doc(json!([
        { "id": "dp1", "type": "datumPlane", "name": "Shelf" },
        { "id": "dp3", "type": "datumPlane" },
        { "id": "m", "type": "mirror", "plane": plane, "bodies": bodies },
        { "id": "dp4", "type": "datumPlane" },
    ]))
}

#[test]
fn a_mirror_offers_the_datum_planes_above_it_and_keeps_a_missing_one() {
    let d = mirror_doc(json!({ "name": "dp9" }), json!(["b1"]));
    let rows = rows(&d, "m", &[]);
    let c = choice(&rows, "plane");
    assert_eq!(labels(c), ["XY", "XZ", "YZ", "Shelf", "Plane2", "dp9 (missing)"]);
    assert_eq!(c.current, "dp9");
}

#[test]
fn a_mirror_plane_is_wrapped_only_while_it_names_bodies() {
    let mut d = mirror_doc(json!("XY"), json!(["b1"]));
    set_option(&mut d, "m", "plane", &json!("dp1")).unwrap();
    assert_eq!(feature(&d, "m")["plane"], json!({ "name": "dp1" }));
    let mut d = mirror_doc(json!("XY"), json!([]));
    set_option(&mut d, "m", "plane", &json!("dp1")).unwrap();
    assert_eq!(feature(&d, "m")["plane"], json!("dp1"));
    assert_eq!(choice(&rows(&d, "m", &[]), "plane").current, "dp1");
}

fn mechanism(drive: &str) -> Map<String, Value> {
    doc(json!([{ "id": "mech", "type": "mechanism", "drive": drive, "offset": 3, "angle": 10, "joints": [
        { "id": "slide1", "mode": "slider" },
        { "id": "pin1", "mode": "revolute" },
        { "id": "weld", "mode": "fixed" },
    ] }]))
}

#[test]
fn a_mechanism_drives_its_movable_joints_and_shows_the_value_it_reads() {
    let d = mechanism("slide1");
    let rows = rows(&d, "mech", &[]);
    let c = choice(&rows, "drive");
    assert_eq!(labels(c), ["None", "slide1 (slider)", "pin1 (revolute)"]);
    assert_eq!(c.current, "slide1");
    assert!(number(&rows, "offset").is_some());
    assert!(number(&rows, "angle").is_none());
}

fn limited() -> Map<String, Value> {
    let mut d = mechanism("pin1");
    d["features"][0].as_object_mut().unwrap().extend(obj(json!({"min": 5, "max": 40, "activeWhen": 1})));
    d
}

#[test]
fn the_limits_of_a_drive_hold_its_value_alone() {
    let rows = rows(&limited(), "mech", &[]);
    assert!(number(&rows, "activeWhen").unwrap().parse_edit("0").is_ok());
    for (field, wrong, right) in [("angle", "41", "40"), ("min", "11", "10"), ("max", "9", "10")] {
        let n = number(&rows, field).unwrap();
        assert!(n.parse_edit(wrong).is_err() && n.parse_edit(right).is_ok(), "{field}");
    }
}

#[test]
fn only_another_drive_lets_go_of_the_limits() {
    let mut d = limited();
    set_option(&mut d, "mech", "drive", &json!("pin1")).unwrap();
    assert_eq!(feature(&d, "mech")["max"], json!(40));
    set_option(&mut d, "mech", "drive", &json!("slide1")).unwrap();
    assert!(feature(&d, "mech").get("max").is_none());
}

#[test]
fn a_limit_takes_a_formula_until_it_is_removed() {
    let mut d = limited();
    fundacad_core::params::edit::add_param(&mut d, "stop", "30", "deg").unwrap();
    expr::know(Some(&d));
    let n = number(&rows(&d, "mech", &[]), "max").unwrap().clone();
    let (value, formula) = n.parse_edit("stop / 2").unwrap();
    apply_edit(&mut d, n.target.as_ref().unwrap(), n.kind, "stop / 2", value, formula.as_ref()).unwrap();
    assert_eq!(feature(&d, "mech")["max"], json!(15));
    crate::tools::mechanism::set_limits(&mut d, "mech", [None, None]).unwrap();
    fundacad_core::params::edit::set_param_expr(&mut d, "stop", "50").unwrap();
    assert!(feature(&d, "mech").get("max").is_none(), "no formula writes a removed limit back");
}

#[test]
fn a_mechanism_keeps_a_drive_it_cannot_move_and_none_removes_it() {
    let mut d = mechanism("gone");
    let c = choice(&rows(&d, "mech", &[]), "drive").clone();
    assert_eq!(c.current, "gone");
    assert_eq!(c.options.last().map(|o| o.value.as_str()), Some("gone"));
    set_option(&mut d, "mech", "drive", &json!("")).unwrap();
    assert!(!feature(&d, "mech").contains_key("drive"));
}

#[test]
fn an_extrude_defaults_to_a_new_body_and_writes_its_switches() {
    let mut d = doc(json!([{ "id": "e", "type": "extrude", "distance": 10 }, { "id": "l", "type": "loft" }]));
    let r = rows(&d, "e", &[]);
    assert_eq!(choice(&r, "operation").current, "new");
    assert_eq!(toggle(&r, "symmetric"), Some(false));
    assert_eq!(choice(&rows(&d, "l", &[]), "operation").current, "new");
    set_option(&mut d, "e", "symmetric", &json!(true)).unwrap();
    assert_eq!(feature(&d, "e")["symmetric"], json!(true));
    let r = rows(&d, "e", &[]);
    assert_eq!(toggle(&r, "symmetric"), Some(true));
    assert_eq!(toggle(&r, "twoSided"), None);
}

#[test]
fn thin_sets_a_wall_thickness_and_shows_it() {
    let mut d = doc(json!([{ "id": "e", "type": "extrude", "distance": 10 }]));
    assert!(number(&rows(&d, "e", &[]), "thickness").is_none());
    set_option(&mut d, "e", "thin", &json!(true)).unwrap();
    assert_eq!(feature(&d, "e")["thickness"], json!(2));
    assert_eq!(number(&rows(&d, "e", &[]), "thickness").and_then(|n| n.value), Some(2.));
}

#[test]
fn a_two_distance_chamfer_starts_from_its_distance() {
    let mut d = doc(json!([{ "id": "c", "type": "chamfer", "distance": 1.5, "edges": [] }]));
    assert!(number(&rows(&d, "c", &[]), "distance2").is_none());
    set_option(&mut d, "c", "chamferType", &json!("twoDistance")).unwrap();
    assert_eq!(feature(&d, "c")["distance2"], json!(1.5));
}

#[test]
fn a_pattern_axis_datum_is_written_wrapped_and_drops_the_placed_axis() {
    let mut d = doc(json!([
        { "id": "ax1", "type": "datumAxis", "name": " Spindle " },
        { "id": "p", "type": "patternCircular", "axis": "Z", "axisRef": { "edge": 1 }, "count": 4 },
    ]));
    let c = choice(&rows(&d, "p", &[]), "axis").clone();
    assert_eq!(labels(&c), ["X", "Y", "Z", "Spindle", "Picked"]);
    assert_eq!(c.current, "placed");
    set_option(&mut d, "p", "axis", &json!("ax1")).unwrap();
    let p = feature(&d, "p");
    assert_eq!(p["axis"], json!({ "datum": "ax1" }));
    assert!(!p.contains_key("axisRef"));
    assert_eq!(choice(&rows(&d, "p", &[]), "axis").current, "ax1");
}

#[test]
fn a_path_pattern_shows_its_spacing_only_at_a_fixed_distance_and_a_sketch_replaces_its_edges() {
    let mut d = doc(json!([
        { "id": "s1", "type": "sketch" },
        { "id": "p", "type": "patternPath", "count": 4, "edges": [{ "kind": "edge" }] },
    ]));
    let r = rows(&d, "p", &[]);
    assert!(number(&r, "spacing").is_none());
    assert_eq!((choice(&r, "spread").current.as_str(), choice(&r, "orientation").current.as_str()), ("even", "follow"));
    let offset = number(&r, "startOffset").unwrap();
    assert_eq!(offset.value, Some(0.));
    assert!(value_problem("p", offset.rule, -1.).is_some());

    set_option(&mut d, "p", "spread", &json!("distance")).unwrap();
    assert_eq!(number(&rows(&d, "p", &[]), "spacing").unwrap().value, Some(10.));
    let spacing = number(&rows(&d, "p", &[]), "spacing").unwrap().target.clone().unwrap();
    set_number(&mut d, &spacing, 7.5).unwrap();
    set_option(&mut d, "p", "spread", &json!("even")).unwrap();
    assert!(number(&rows(&d, "p", &[]), "spacing").is_none());
    set_option(&mut d, "p", "spread", &json!("distance")).unwrap();
    assert_eq!(feature(&d, "p")["spacing"], json!(7.5), "the distance typed before comes back");

    assert_eq!(option_patch(&d, "p", "path", &json!("")), None);
    set_option(&mut d, "p", "path", &json!("s1")).unwrap();
    assert_eq!((&feature(&d, "p")["path"], feature(&d, "p").get("edges")), (&json!("s1"), None));
}

#[test]
fn a_pipe_shows_its_wall_only_while_hollow() {
    let mut d = doc(json!([
        { "id": "s1", "type": "sketch" },
        { "id": "p", "type": "pipe", "diameter": 24, "edges": [{ "kind": "edge" }] },
    ]));
    let r = rows(&d, "p", &[]);
    assert!(number(&r, "thickness").is_none());
    assert_eq!(number(&r, "bendRadius").unwrap().value, Some(0.));
    assert!(value_problem("p", number(&r, "diameter").unwrap().rule, 0.).is_some());
    set_option(&mut d, "p", "hollow", &json!(true)).unwrap();
    assert_eq!(number(&rows(&d, "p", &[]), "thickness").unwrap().value, Some(2.4));
    set_option(&mut d, "p", "path", &json!("s1")).unwrap();
    assert_eq!((&feature(&d, "p")["path"], feature(&d, "p").get("edges")), (&json!("s1"), None));
    set_option(&mut d, "p", "hollow", &json!(false)).unwrap();
    assert_eq!(feature(&d, "p").get("thickness"), None);
}

#[test]
fn a_loft_end_shows_its_strength_only_while_it_is_held() {
    let mut d = doc(json!([{ "id": "l", "type": "loft", "profiles": [], "operation": "new" }]));
    let r = rows(&d, "l", &[]);
    assert!(number(&r, "startStrength").is_none() && number(&r, "endStrength").is_none());
    set_option(&mut d, "l", "end", &json!("tangent")).unwrap();
    let r = rows(&d, "l", &[]);
    assert!(number(&r, "startStrength").is_none());
    let strength = number(&r, "endStrength").unwrap();
    assert_eq!(strength.value, Some(1.));
    for (v, fits) in [(0., false), (0.2, true), (10., true), (10.5, false)] {
        assert_eq!(value_problem("s", strength.rule, v).is_none(), fits, "{v}");
    }
}

#[test]
fn a_sweep_writes_its_twist_and_end_scale_only_away_from_plain() {
    let mut d = doc(json!([{ "id": "w", "type": "sweep", "profile": "a", "path": "b", "operation": "new" }]));
    let field = |key: &str| Target::Field { feature: "w".into(), key: key.into() };
    let shown = |d: &Map<String, Value>, key| number(&rows(d, "w", &[]), key).unwrap().value;
    assert_eq!((shown(&d, "twist"), shown(&d, "endScale")), (Some(0.), Some(1.)));
    set_number(&mut d, &field("twist"), -90.).unwrap();
    set_number(&mut d, &field("endScale"), 0.5).unwrap();
    assert_eq!((shown(&d, "twist"), shown(&d, "endScale")), (Some(-90.), Some(0.5)));
    assert!(value_problem("s", number(&rows(&d, "w", &[]), "endScale").unwrap().rule, 0.).is_some());
    set_number(&mut d, &field("twist"), 0.).unwrap();
    set_number(&mut d, &field("endScale"), 1.).unwrap();
    assert_eq!((feature(&d, "w").get("twist"), feature(&d, "w").get("endScale")), (None, None));
}

#[test]
fn choose_one_and_a_picked_point_write_nothing() {
    let d = doc(json!([{ "id": "e", "type": "extrude", "startType": "plane", "startPlane": "XZ" }]));
    assert_eq!(option_patch(&d, "e", "startPlane", &json!("")), None);
    assert_eq!(option_patch(&d, "e", "startPoint", &json!("picked")), None);
}

#[test]
fn a_fillet_profile_shows_0_chamfer_through_a_half_round_to_1_sharp() {
    let mut d = doc(json!([{ "id": "f", "type": "fillet", "radius": 2, "edges": [{ "by": "all" }] }]));
    let r = rows(&d, "f", &[]);
    let profile = number(&r, "profile").unwrap();
    assert_eq!(profile.value, Some(0.5));
    assert!(value_problem("p", profile.rule, 1.5).is_some());
    let target = profile.target.clone().unwrap();
    set_number(&mut d, &target, 0.25).unwrap();
    assert_eq!(feature(&d, "f")["profile"], json!(-0.5));
    assert_eq!(number(&rows(&d, "f", &[]), "profile").unwrap().value, Some(0.25));
    set_number(&mut d, &target, 1.).unwrap();
    assert_eq!(feature(&d, "f")["profile"], json!(1));
    set_number(&mut d, &target, 0.).unwrap();
    assert_eq!(feature(&d, "f")["profile"], json!(-1));
    set_number(&mut d, &target, 0.5).unwrap();
    assert!(!feature(&d, "f").contains_key("profile"));
}

#[test]
fn a_fillet_profile_bound_to_a_parameter_shows_and_takes_0_to_1() {
    let mut d = obj(json!({
        "features": [{ "id": "f", "type": "fillet", "radius": 2, "profile": -0.5, "edges": [{ "by": "all" }] }],
        "parameters": { "soft": -0.5 },
        "paramDefs": { "soft": { "expr": "-0.5", "value": -0.5, "unit": "",
            "target": { "kind": "feature", "feature": "f", "field": "profile" } } },
    }));
    let row = number(&rows(&d, "f", &[]), "profile").cloned().unwrap();
    assert_eq!(row.value, Some(0.25));
    assert_eq!(row.target, Some(Target::Def("soft".into())));
    set_number(&mut d, &row.target.unwrap(), 0.9).unwrap();
    assert!((d["paramDefs"]["soft"]["value"].as_f64().unwrap() - 0.8).abs() < 1e-12);
}

#[test]
fn a_fillet_profile_on_an_expression_is_shown_mapped() {
    let d = obj(json!({
        "features": [{ "id": "f", "type": "fillet", "radius": 2, "profile": -0.4, "edges": [{ "by": "all" }] }],
        "paramDefs": { "p": { "expr": "k - 1", "value": -0.4, "unit": "",
            "target": { "kind": "feature", "feature": "f", "field": "profile" } } },
    }));
    let row = number(&rows(&d, "f", &[]), "profile").cloned().unwrap();
    assert!((row.value.unwrap() - 0.3).abs() < 1e-12);
    assert_eq!(row.expr.as_deref(), Some("k - 1"));
}

#[test]
fn a_fuller_profile_keeps_its_shape_and_lands_on_a_shown_hundredth_when_edited() {
    let mut d = doc(json!([{ "id": "f", "type": "fillet", "radius": 2, "profile": 0.5, "edges": [{ "by": "all" }] }]));
    let row = number(&rows(&d, "f", &[]), "profile").cloned().unwrap();
    assert_eq!(row.value, Some(0.75));
    assert_eq!(feature(&d, "f")["profile"], json!(0.5));
    set_number(&mut d, &row.target.unwrap(), 0.333).unwrap();
    assert_eq!(feature(&d, "f")["profile"], json!(-0.34));
}

#[test]
fn a_profile_typed_past_its_range_is_held_to_it() {
    let mut d = doc(json!([{ "id": "f", "type": "fillet", "radius": 2, "edges": [{ "by": "all" }] }]));
    let target = number(&rows(&d, "f", &[]), "profile").unwrap().target.clone().unwrap();
    set_number(&mut d, &target, -3.).unwrap();
    assert_eq!(feature(&d, "f")["profile"], json!(-1));
    set_number(&mut d, &target, 4.).unwrap();
    assert_eq!(feature(&d, "f")["profile"], json!(1));
}

#[test]
fn a_number_is_written_as_the_field_holds_it() {
    let mut d = doc(json!([{ "id": "p", "type": "patternLinear", "count": 3, "spacing": 5 }]));
    let field = |key: &str| Target::Field { feature: "p".into(), key: key.into() };
    set_number(&mut d, &field("spacing"), 12.).unwrap();
    set_number(&mut d, &field("count"), 4.4).unwrap();
    assert_eq!(feature(&d, "p")["spacing"], json!(12));
    assert_eq!(feature(&d, "p")["count"], json!(4));
    assert!(set_number(&mut d, &field("nope"), 1.).is_err());
    assert!(set_number(&mut d, &field("spacing"), f64::NAN).is_err());
}

#[test]
fn impossible_values_are_refused_in_words() {
    let radius = fields::value_rule("fillet", "radius");
    assert_eq!(value_problem("Radius", radius, -1.).as_deref(), Some("Radius must be more than 0"));
    assert_eq!(value_problem("Radius", radius, 1.), None);
    let count = fields::value_rule("patternLinear", "count");
    assert_eq!(value_problem("Count", count, 2.5).as_deref(), Some("Count must be a whole number"));
    assert_eq!(value_problem("Count", count, 0.).as_deref(), Some("Count must be at least 1"));
    assert_eq!(value_problem("Count", count, 3.), None);
    assert_eq!(value_problem("Seed", fields::value_rule("x", "seed"), -40.), None);
}

fn reads(kind: Kind, typed: &str) -> f64 {
    parse(kind, typed).unwrap_or_else(|why| panic!("{typed}: {why}"))
}

#[test]
fn typed_values_read_units_and_fractions() {
    let cases = [
        (Kind::Length, "5in", 127.),
        (Kind::Length, "2 cm", 20.),
        (Kind::Length, " 10 ", 10.),
        (Kind::Length, "-3", -3.),
        (Kind::Length, "10MM", 10.),
        (Kind::Length, "2 meters", 2000.),
        (Kind::Length, "2 metres", 2000.),
        (Kind::Length, "1 centimetre", 10.),
        (Kind::Length, "10 millimeters", 10.),
        (Kind::Length, "10 millimetres", 10.),
        (Kind::Length, "500 micrometres", 0.5),
        (Kind::Length, "1/2\"", 12.7),
        (Kind::Length, "1 1/2 in", 38.1),
        (Kind::Angle, "45 °", 45.),
        (Kind::Angle, "90deg", 90.),
        (Kind::Angle, "3.14159265358979 rad", 180.),
        (Kind::Count, "3", 3.),
    ];
    for (kind, typed, want) in cases {
        assert!((reads(kind, typed) - want).abs() < 1e-9, "{typed}");
    }
}

#[test]
fn typed_values_of_the_wrong_kind_are_refused() {
    assert_eq!(parse(Kind::Angle, "2in"), Err("in is not an angle".into()));
    assert_eq!(parse(Kind::Length, "30deg"), Err("° is not a length".into()));
    assert_eq!(parse(Kind::Count, "3mm"), Err("this field is unitless, write a plain number".into()));
    assert_eq!(parse(Kind::Length, "abc"), Err("not a number or a measurement".into()));
    assert_eq!(parse(Kind::Length, "2 + 3"), Ok(5.));
    assert_eq!(parse(Kind::Length, "2 +"), Err("not a number or a measurement".into()));
    assert_eq!(parse(Kind::Length, "  "), Err("empty value".into()));
}

fn target_text(f: Value, label: &str) -> String {
    let d = doc(json!([f]));
    let id = id_of(&features(&d)[0]).to_string();
    rows(&d, &id, &[])
        .into_iter()
        .find_map(|r| match r {
            Row::Target { label: l, text, .. } if l == label => Some(text),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {label} row"))
}

#[test]
fn targets_are_counted_or_worded() {
    assert_eq!(
        target_text(json!({ "id": "f", "type": "fillet", "edges": [{ "by": "all" }] }), "selectionTarget.edges"),
        "every edge"
    );
    let edges = json!([{ "e": 1 }, { "e": 2 }, { "by": "tangentChain" }]);
    assert_eq!(
        target_text(json!({ "id": "f", "type": "fillet", "edges": edges }), "selectionTarget.edges"),
        "2 edges, 1 tangent chain"
    );
    assert_eq!(
        target_text(json!({ "id": "b", "type": "boolean", "target": "body1" }), "selectionTarget.bodyKept"),
        "1 body"
    );
    assert_eq!(
        target_text(json!({ "id": "s", "type": "shell", "faces": [] }), "selectionTarget.facesToOpen"),
        "sealed hollow"
    );
}

#[test]
fn a_pattern_of_features_lists_them_and_acts_on_no_bodies() {
    let d = doc(json!([
        { "id": "e1", "type": "extrude", "name": "Peg" },
        { "id": "f1", "type": "fillet" },
        { "id": "p", "type": "patternLinear", "features": ["e1", "f1", "gone"], "count": 3 },
    ]));
    let r = rows(&d, "p", &[]);
    assert_eq!(r[0], Row::Repeats { names: "Peg, Fillet, gone".into() });
    assert!(!r.iter().any(|r| matches!(r, Row::Target { .. })));
}

#[test]
fn the_build_note_comes_first() {
    let d = doc(json!([{ "id": "e", "type": "extrude", "distance": 10 }]));
    let issue =
        FeatureIssue { feature_id: "e".into(), message: "the profile is open".into(), warning: false, note: false };
    let r = rows(&d, "e", &[issue]);
    assert_eq!(r[0], Row::Note { text: "the profile is open".into(), warning: false });
    assert!(rows(&d, "missing", &[]).is_empty());
}

#[test]
fn a_bound_literal_is_edited_through_its_parameter_and_an_expression_is_read_only() {
    let mut d = doc(json!([{ "id": "e", "type": "extrude", "distance": 10, "taper": 2 }]));
    d.insert(
        "paramDefs".into(),
        json!({
            "d1": { "expr": "10", "value": 10, "unit": "mm",
                "target": { "kind": "feature", "feature": "e", "field": "distance" } },
            "d2": { "expr": "wall * 2", "value": 2, "unit": "deg",
                "target": { "kind": "feature", "feature": "e", "field": "taper" } },
        }),
    );
    let r = rows(&d, "e", &[]);
    let distance = number(&r, "distance").unwrap();
    assert_eq!((distance.value, distance.expr.as_deref()), (Some(10.), None));
    assert_eq!(distance.target, Some(Target::Def("d1".into())));
    let taper = number(&r, "taper").unwrap();
    assert_eq!((taper.expr.as_deref(), taper.target.as_ref()), (Some("wall * 2"), None));
    set_number(&mut d, &Target::Def("d1".into()), 12.).unwrap();
    assert_eq!(number(&rows(&d, "e", &[]), "distance").and_then(|n| n.value), Some(12.));
}

#[test]
fn the_box_with_lid_cavity_shows_its_choices_switches_and_numbers() {
    let file: Value = serde_json::from_str(include_str!("../../../../examples/templates/box-with-lid.funda")).unwrap();
    let d = obj(file);
    let r = rows(&d, "cavity", &[]);
    assert!(r.contains(&Row::Target {
        label: "selectionTarget.profile",
        text: "the whole sketch".into(),
        empty: true
    }));
    assert!(r.contains(&Row::Target { label: "selectionTarget.actsOn", text: "1 body".into(), empty: false }));
    assert_eq!(choice(&r, "operation").current, "cut");
    assert_eq!(choice(&r, "startType").current, "offset");
    assert_eq!(choice(&r, "endType").current, "throughAll");
    assert!(!r.iter().any(|r| matches!(r, Row::Choice(c) if c.field == "startPlane")));
    assert_eq!((toggle(&r, "symmetric"), toggle(&r, "thin")), (Some(false), Some(false)));
    let offset = number(&r, "startOffset").unwrap();
    assert_eq!((offset.value, offset.expr.as_deref(), offset.target.as_ref()), (Some(2.), Some("floor"), None));
    let taper = number(&r, "taper").unwrap();
    assert_eq!(taper.value, None);
    assert_eq!(taper.target, Some(Target::Field { feature: "cavity".into(), key: "taper".into() }));
    assert!(number(&r, "thickness").is_none());
}

#[test]
fn a_sketch_lists_its_dimensions_and_an_edit_solves_it_again() {
    let mut d = doc(json!([{"id": "s1", "type": "sketch", "plane": "XY",
        "entities": [{"type": "line", "id": "l1", "x1": 0, "y1": 0, "x2": 10, "y2": 0},
                     {"type": "rectangle", "id": "r1", "x": 0, "y": 0, "width": "w", "height": 8}],
        "constraints": [{"type": "horizontal", "line": "l1"}, {"type": "distance", "id": "d1", "line": "l1", "value": 10}]}]));
    d.insert("parameters".into(), json!({"w": 30}));
    let nums: Vec<NumRow> = rows(&d, "s1", &[])
        .into_iter()
        .filter_map(|r| match r {
            Row::Number(n) => Some(n),
            _ => None,
        })
        .collect();
    let labels: Vec<&str> = nums.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(labels, ["Length of Line 1", "Width of Rectangle 1", "Height of Rectangle 1"]);
    assert_eq!(nums[1].expr.as_deref(), Some("w"), "a parameter name reads as its expression");
    let target = nums[0].target.clone().expect("an editable length");
    set_number(&mut d, &target, 25.0).unwrap();
    let l = &feature(&d, "s1")["entities"][0];
    assert_eq!(feature(&d, "s1")["constraints"][1]["value"], json!(25));
    assert!((l["x2"].as_f64().unwrap() - 25.0).abs() < 1e-6, "{l}");
}

#[test]
fn a_circle_diameter_held_by_a_parameter_reads_its_name_and_stays_read_only() {
    let mut d = doc(json!([{"id": "s1", "type": "sketch", "plane": "XY",
        "entities": [{"type": "circle", "id": "c1", "x": 0, "y": 0, "radius": "r"}]}]));
    d.insert("parameters".into(), json!({"r": 6}));
    let dia = rows(&d, "s1", &[])
        .into_iter()
        .find_map(|r| match r {
            Row::Number(n) if n.field == "entities.c1.diameter" => Some(n),
            _ => None,
        })
        .expect("a diameter row");
    assert_eq!((dia.value, dia.expr.as_deref(), dia.target), (Some(12.0), Some("r"), None));
}

#[test]
fn a_polygon_and_a_slot_on_parameters_list_their_dimensions_but_a_slot_length() {
    let mut d = doc(json!([{"id": "s1", "type": "sketch", "plane": "XY",
        "entities": [{"type": "polygon", "id": "p", "x": 0, "y": 0, "radius": "r", "sides": 6, "angle": 0},
                     {"type": "slot", "id": "q", "x1": 0, "y1": 0, "x2": "len", "y2": 0, "width": "w"}]}]));
    d.insert("parameters".into(), json!({"r": 12, "len": 40, "w": 6}));
    let nums: Vec<(String, Option<f64>)> = rows(&d, "s1", &[])
        .into_iter()
        .filter_map(|r| match r {
            Row::Number(n) => Some((n.field, n.value)),
            _ => None,
        })
        .collect();
    let want = [("entities.p.radius", 12.), ("entities.q.width", 6.)];
    assert_eq!(nums, want.map(|(k, v)| (k.to_string(), Some(v))));
}

#[test]
fn a_draft_angle_is_held_to_sixty_degrees_either_way() {
    let field = |key: &str| Target::Field { feature: "f2".into(), key: key.into() };
    let mut d =
        doc(json!([{"id": "f1", "type": "box"}, {"id": "f2", "type": "draft", "faces": [], "angle": 3, "axis": "Z"}]));
    set_number(&mut d, &field("angle"), 75.0).unwrap();
    assert_eq!(feature(&d, "f2").get("angle"), Some(&json!(60)));
    set_number(&mut d, &field("angle"), -61.5).unwrap();
    assert_eq!(feature(&d, "f2").get("angle"), Some(&json!(-60)));
    set_number(&mut d, &field("angle"), 59.5).unwrap();
    assert_eq!(feature(&d, "f2").get("angle"), Some(&json!(59.5)));
}

#[test]
fn the_axis_c_moves_to_the_middle_names_the_world_axis_it_runs_along() {
    let label = |f: Value| {
        let f = obj(f);
        let (options, current) = options::pattern_axis_choice(&f, &[&f]);
        options.into_iter().find(|o| o.value == current).map(|o| o.label.to_string())
    };
    let mid = |dir: Value| json!({"id": "f2", "type": "patternCircular", "axis": {"origin": [4.5, -2, 7], "dir": dir}});
    assert_eq!(label(mid(json!([0, 0, 1]))), Some("Z through the middle".into()));
    assert_eq!(label(mid(json!([1.0, 0.0, 0.0]))), Some("X through the middle".into()));
    assert_eq!(label(mid(json!([0, -1, 0]))), Some("Y through the middle".into()));
    assert_eq!(label(mid(json!([0.6, 0, 0.8]))), Some("Line".into()));
    let mut picked = mid(json!([0, 0, 1]));
    picked["axisRef"] = json!({"kind": "edge"});
    assert_eq!(label(picked), Some("Picked".into()));
}

#[test]
fn text_on_face_types_its_letters_in_a_text_row() {
    let d = doc(json!([{"id": "f1", "type": "box"}, {"id": "f2", "type": "textOnFace", "text": "Hi", "height": 8}]));
    let r = rows(&d, "f2", &[]);
    assert!(r.contains(&Row::Text { field: "text", label: "tool.text", value: "Hi".into() }), "{r:?}");
    assert!(!rows(&d, "f1", &[]).iter().any(|r| matches!(r, Row::Text { .. })));
    let mut d = d;
    set_option(&mut d, "f2", "text", &json!("Bye")).unwrap();
    assert_eq!(feature(&d, "f2")["text"], json!("Bye"));
}

#[test]
fn a_rib_has_its_thickness_depth_kind_side_flip_and_body() {
    let d = doc(json!([{"id": "s1", "type": "sketch", "plane": "XZ", "entities": []},
        {"id": "f2", "type": "rib", "kind": "web", "sketch": "s1", "thickness": 3.5, "side": "outside", "flip": true}]));
    let r = rows(&d, "f2", &[]);
    let number = |key: &str| {
        r.iter().find_map(|r| match r {
            Row::Number(n) if n.field == key => n.value,
            _ => None,
        })
    };
    assert_eq!((number("thickness"), number("depth")), (Some(3.5), Some(0.0)));
    assert_eq!((&*choice(&r, "kind").current, &*choice(&r, "side").current), ("web", "outside"));
    assert!(r.contains(&Row::Toggle { field: "flip", label: "field.flipDirection", on: true }), "{r:?}");
    assert!(r.iter().any(|r| matches!(r, Row::Target { text, empty: true, .. } if text == "the body it reaches")));
    let mut d = d;
    let field = |key: &str| Target::Field { feature: "f2".into(), key: key.into() };
    set_number(&mut d, &field("depth"), 12.0).unwrap();
    assert_eq!(feature(&d, "f2")["depth"], json!(12));
    set_number(&mut d, &field("depth"), 0.0).unwrap();
    assert_eq!(feature(&d, "f2").get("depth"), None, "0 runs up to the part again");
}

#[test]
fn emboss_has_profile_face_depth_scale_angle_engrave_and_flip_rows() {
    let mut d = doc(json!([{"id": "s1", "type": "sketch", "plane": "XZ", "entities": []},
        {"id": "f2", "type": "emboss", "sketch": "s1", "face": {"kind": "face", "body": "body2"},
            "depth": 0.75, "operation": "cut", "flip": true}]));
    let r = rows(&d, "f2", &[]);
    let numbers: Vec<_> = r
        .iter()
        .filter_map(|r| match r {
            Row::Number(n) => Some((n.field.as_str(), n.value)),
            _ => None,
        })
        .collect();
    assert_eq!(numbers, [("depth", Some(0.75)), ("scale", Some(1.0)), ("angle", Some(0.0))]);
    assert_eq!(choice(&r, "operation").current, "cut");
    assert!(r.contains(&Row::Toggle { field: "flip", label: "shell.section.flip", on: true }));
    assert!(r.iter().any(|r| matches!(r, Row::Target { label: "selectionTarget.profile", empty: true, .. })));
    assert!(r.iter().any(|r| matches!(r, Row::Target { label: "selectionTarget.face", empty: false, .. })));
    assert!(fields::value_rule("emboss", "depth").positive);
    assert!(fields::value_rule("emboss", "scale").positive);
    let scale = Target::Field { feature: "f2".into(), key: "scale".into() };
    set_number(&mut d, &scale, 0.375).unwrap();
    assert_eq!(feature(&d, "f2")["scale"], json!(0.375));
    set_number(&mut d, &scale, 1.0).unwrap();
    assert!(!feature(&d, "f2").contains_key("scale"));
}
