//! Sketch areas mapped onto a selected face. Volumes measure the mark alone
//! so a wall that stays solid or a filled hole cannot hide in a large body.

use std::f64::consts::PI;
use std::path::PathBuf;

use fundacad_core::{schema::Feature, CadDocument};
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::import::{self, blobstore::BlobStore};
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

const SIDE: [f64; 3] = [20.0, 0.0, 0.0];

fn build(features: Vec<Value>) -> Rebuild {
    let raw = json!({"version":6, "parameters":{}, "features":features});
    let doc: CadDocument = serde_json::from_value(raw.clone()).unwrap();
    if let Some(feature) = doc.feature("mark") {
        assert!(matches!(feature, Feature::Emboss(_)));
    }
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

fn volume(r: &Rebuild) -> f64 {
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.bodies.len(), 1);
    assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Solid), 1);
    kernel::volume_precise(&r.bodies[0].shape)
}

fn near(got: f64, expected: f64) {
    assert!((got - expected).abs() < 0.005 * expected.abs(), "{got} vs {expected}");
}

fn cylinder() -> Value {
    json!({"id":"cyl", "type":"cylinder", "height":40, "radius":20})
}

fn logo() -> Value {
    // Deliberately offset, with a round hole inside a rectangular outline.
    json!({"id":"sk", "type":"sketch", "plane":"XZ", "fillRule":"evenodd", "entities":[
        {"id":"r", "type":"rectangle", "width":12, "height":8, "x":40, "y":-32},
        {"id":"c", "type":"circle", "radius":2, "x":40, "y":-32}
    ]})
}

fn mark(point: [f64; 3], operation: &str) -> Value {
    json!({"id":"mark", "type":"emboss", "sketch":"sk", "depth":1, "operation":operation,
        "face":{"kind":"face", "by":"nearest", "body":"body1", "point":point}, "point":point})
}

fn check_both(base: Vec<Value>, point: [f64; 3], curvature: f64) {
    let volume_before = volume(&build(base.clone()));
    let area = 12.0 * 8.0 - PI * 4.0;
    for (op, side) in [("join", 1.0), ("cut", -1.0)] {
        let mut features = base.clone();
        features.extend([logo(), mark(point, op)]);
        // Thickness is one mm measured along the surface normal.
        near(volume(&build(features)) - volume_before, side * area * (1.0 + side * curvature / 2.0));
    }
}

#[test]
fn logo_on_a_slanted_plate_keeps_its_hole() {
    check_both(
        vec![
            json!({"id":"plate", "type":"sketch", "plane":{"origin":[0,0,0], "normal":[0,0.6,0.8],"xdir":[1,0,0]},
            "entities":[{"id":"base","type":"rectangle","width":40,"height":40}]}),
            json!({"id":"ex","type":"extrude","sketch":"plate","distance":10,"operation":"new"}),
        ],
        [0.0, 6.0, 8.0],
        0.0,
    );
}

#[test]
fn logo_wraps_around_a_cylinder() {
    check_both(vec![cylinder()], SIDE, 1.0 / 20.0);
}

#[test]
fn logo_wraps_around_a_cone() {
    let cone = json!({"id":"cone","type":"cone","bottomRadius":20,"topRadius":10,"height":40});
    check_both(vec![cone], [15.0, 0.0, 0.0], (10.0_f64 / 40.0).atan().cos() / 15.0);
}

fn ball() -> Value {
    json!({"id":"s","type":"sphere","radius":20})
}

/// A disc of radius 5 on a ball of radius 20, off the sketch's origin.
fn disc() -> Value {
    json!({"id":"sk","type":"sketch","plane":"XY","entities":[{"type":"circle","id":"c","x":31,"y":-7,"radius":5}]})
}

fn cap(from: f64, to: f64) -> f64 {
    2.0 * PI * (1.0 - (5.0_f64 / 20.0).cos()) * (to.powi(3) - from.powi(3)) / 3.0
}

fn exactly(got: f64, expected: f64, what: &str) {
    assert!((got - expected).abs() < 0.001 * expected.abs(), "{what}: {got} vs {expected}");
}

#[test]
fn a_disc_on_a_ball_keeps_its_radius_at_the_equator_the_seam_and_the_poles() {
    let bare = volume(&build(vec![ball()]));
    for p in [[0.0, 20.0, 0.0], [20.0, 0.0, 0.0], [0.0, 0.0, 20.0], [0.0, 0.0, -20.0], [9.6, -12.8, 12.0]] {
        for (op, reach) in [("join", 21.0), ("cut", 19.0)] {
            let r = build(vec![ball(), disc(), mark(p, op)]);
            exactly(volume(&r) - bare, cap(20.0, reach), &format!("{op} at {p:?}"));
        }
    }
}

#[test]
fn a_disc_goes_on_a_dome_and_into_a_hollow() {
    let block = |z: f64| {
        let corners = json!([{"id":"b","type":"rectangle","width":60,"height":60}]);
        let plane = json!({"origin":[0,0,z],"normal":[0,0,1],"xdir":[1,0,0]});
        json!({"id":"base","type":"sketch","plane":plane,"entities":corners})
    };
    let up = json!({"id":"ex","type":"extrude","sketch":"base","distance":30,"operation":"new"});
    let part = |operation: &str| {
        let cut = json!({"id":"bool","type":"boolean","operation":operation,"target":"body1","tools":["body2"]});
        vec![ball(), block(0.0), up.clone(), cut]
    };
    let dome = part("intersect");
    let bowl = vec![
        block(0.0),
        up.clone(),
        ball(),
        json!({"id":"bool","type":"boolean","operation":"cut","target":"body1","tools":["body2"]}),
    ];
    for (body, side) in [(dome, 1.0), (bowl, -1.0)] {
        let bare = volume(&build(body.clone()));
        for p in [[0.0, 0.0, 20.0], [12.0, 0.0, 16.0]] {
            for (op, sign) in [("join", 1.0), ("cut", -1.0)] {
                let mut steps = body.clone();
                steps.extend([disc(), mark(p, op)]);
                let want = sign * cap(20.0, 20.0 + sign * side).abs();
                exactly(volume(&build(steps)) - bare, want, &format!("{op} at {p:?}, side {side}"));
            }
        }
    }
}

#[test]
fn an_outline_on_a_ball_stays_upright_and_keeps_its_holes() {
    let r = build(vec![ball(), logo(), mark([0.0, 20.0, 0.0], "join")]);
    let on = |x: f64, z: f64| {
        let q = x.hypot(z) / 20.0;
        let side = q.sin() / (q * 20.0);
        let p = [x * side * 21.0, q.cos() * 21.0, z * side * 21.0];
        kernel::distance_to_point(&r.bodies[0].shape, p).unwrap()
    };
    for (x, z, touches) in [(5.9, 0.0, true), (6.1, 0.0, false), (0.0, 3.9, true), (0.0, 4.1, false), (1.9, 0.0, false)]
    {
        assert_eq!(on(x, z) < 0.002, touches, "at {x}, {z}: {}", on(x, z));
    }
}

#[test]
fn an_outline_too_wide_for_a_ball_or_past_its_edge_is_refused() {
    let scaled = |scale: f64| {
        let mut feature = mark([0.0, 20.0, 0.0], "join");
        feature["scale"] = json!(scale);
        feature
    };
    refuses(ball(), disc(), scaled(4.0), "too wide for a ball of 20.00 mm radius");
    let wide = build(vec![ball(), disc(), scaled(3.0)]);
    assert!(wide.errors.is_empty(), "{:?}", wide.errors);
    assert!(wide.diagnostics.iter().any(|d| d["kind"] == "ballNarrows"), "{:?}", wide.diagnostics);
    let mut deep = scaled(1.0);
    deep["operation"] = json!("cut");
    deep["depth"] = json!(20);
    refuses(ball(), disc(), deep, "past the axis");
}

#[test]
fn circle_follows_sketch_edits_and_keeps_surface_dimensions() {
    let base = volume(&build(vec![cylinder()]));
    for radius in [2.0, 4.0] {
        let sk =
            json!({"id":"sk", "type":"sketch", "plane":"XY", "entities":[{"id":"c","type":"circle","radius":radius}]});
        let mut feature = mark(SIDE, "join");
        feature["scale"] = json!(1.5);
        let result = build(vec![cylinder(), sk, feature]);
        let r = radius * 1.5;
        near(volume(&result) - base, PI * r * r * (1.0 + 1.0 / 40.0));
        // At the outer surface, one step inside the rim must touch the mark,
        // one step outside must miss it. Compare arc length, not chord length.
        for (arc, touches) in [(r - 0.02, true), (r + 0.02, false)] {
            let theta = arc / 20.0;
            let p = [21.0 * theta.cos(), 21.0 * theta.sin(), 0.0];
            let distance = kernel::distance_to_point(&result.bodies[0].shape, p).unwrap();
            assert_eq!(distance < 0.002, touches, "distance {distance} at {arc}");
        }
    }
}

#[test]
fn selected_area_keeps_its_hole_and_mirrors_before_rotating() {
    let sk = json!({"id":"sk","type":"sketch","plane":"XY","entities":[
        {"type":"ellipse","id":"e","rx":7,"ry":4},
        {"type":"circle","id":"h","x":3,"radius":1},
        {"type":"circle","id":"extra","x":30,"radius":3}
    ]});
    let mut feature = mark([0.0, 0.0, 20.0], "join");
    feature["regions"] = json!([[-2, 0, 0]]);
    feature["angle"] = json!(90);
    feature["flip"] = json!(true);
    let r = build(vec![cylinder(), sk, feature]);
    near(volume(&r) - volume(&build(vec![cylinder()])), PI * (28.0 - 1.0));
    let distance = |y| kernel::distance_to_point(&r.bodies[0].shape, [0.0, y, 21.0]).unwrap();
    assert!(distance(-3.0) > 0.9 && distance(3.0) < 0.001);
}

#[test]
fn svg_arcs_and_fill_rule_survive_import_and_engraving() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/svg_letter_o.svg");
    let store = BlobStore::open(std::env::temp_dir().join(format!("fundacad-emboss-{}", std::process::id()))).unwrap();
    let data = import::import_geometry(&path.to_string_lossy(), "svg", &store).unwrap();
    let src = &data["sketches"][0];
    let sk = json!({"id":"sk","type":"sketch","plane":"XY","entities":src["entities"],"fillRule":src["fillRule"]});
    let r = build(vec![cylinder(), sk, mark(SIDE, "cut")]);
    near(volume(&build(vec![cylinder()])) - volume(&r), 75.0 * PI * (1.0 - 1.0 / 40.0));
}

fn refuses(base: Value, sk: Value, feature: Value, message: &str) {
    let r = build(vec![base.clone(), sk, feature]);
    let e = r.errors.iter().find(|e| e.feature_id.as_deref() == Some("mark")).expect("emboss must fail");
    assert!(e.message.contains(message), "{}", e.message);
    near(kernel::volume(&r.bodies[0].shape), volume(&build(vec![base])));
}

#[test]
fn missing_references_and_unsupported_faces_are_reported() {
    let mut feature = mark(SIDE, "join");
    feature["sketch"] = json!("lost");
    refuses(cylinder(), logo(), feature, "lost");
    let mut feature = mark(SIDE, "join");
    feature["face"] = json!({"kind":"face","by":"normal","dir":[0.6,0.0,0.8],"body":"body1"});
    refuses(cylinder(), logo(), feature, "re-pick");
    let ring = json!({"id":"t","type":"torus","majorRadius":15,"minorRadius":5});
    refuses(ring, logo(), mark(SIDE, "join"), "flat, a cylinder, a cone or a ball");
}

#[test]
fn open_sketch_excess_width_bad_scale_and_excess_depth_are_refused() {
    let sk = json!({"id":"sk","type":"sketch","plane":"XY","entities":[
        {"type":"line","id":"line","x1":0,"y1":0,"x2":3,"y2":4}
    ]});
    refuses(cylinder(), sk, mark(SIDE, "join"), "closed sketch area");
    for (field, value, message) in
        [("scale", 11, "wrap all the way"), ("scale", 0, "scale"), ("depth", 20, "axis"), ("depth", 0, "depth")]
    {
        let mut feature = mark(SIDE, "cut");
        feature[field] = json!(value);
        refuses(cylinder(), logo(), feature, message);
    }
}
