//! A cut that severs a body keeps every piece and says so, and a round face resize that would sever one is refused.
//! Pushing the spike's 45 degree capping cone deepens its pin channel, only a push out through tip or flank severs it.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, BoolKind, Kind};
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

const CONE: [f64; 3] = [-0.2307, 0.2389, 22.1667];
const CHANNEL: [f64; 3] = [0.7071, 0.7071, 10.0];

fn spike() -> Value {
    let line = |id: &str, a: [f64; 2], b: [f64; 2]| json!({"type": "line", "id": id, "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]});
    let loop_of = |pts: &[[f64; 2]]| -> Vec<Value> {
        (0..pts.len()).map(|i| line(&format!("l{i}"), pts[i], pts[(i + 1) % pts.len()])).collect()
    };
    let flank = [
        [18.0, 2.0],
        [15.6, 5.2],
        [12.3, 7.5],
        [9.2, 10.5],
        [6.8, 14.0],
        [5.0, 17.6],
        [3.7, 21.2],
        [2.7, 24.8],
        [1.95, 27.9],
        [1.4038, 30.5],
    ];
    let spike = vec![
        line("floor", [0.0, 0.0], [60.0, 0.0]),
        line("rim", [60.0, 0.0], [60.0, 2.0]),
        line("foot", [60.0, 2.0], [18.0, 2.0]),
        json!({"type": "spline", "id": "flank",
               "points": flank.iter().map(|p| json!({"x": p[0], "y": p[1]})).collect::<Vec<_>>()}),
        line("cone", [1.4038, 30.5], [0.4688, 34.25]),
        line("tip", [0.4688, 34.25], [0.0, 34.25]),
        line("axis", [0.0, 34.25], [0.0, 0.0]),
    ];
    let channel = [[0.0, 0.0], [1.0, 0.0], [1.0, 21.5], [0.0, 22.5]];
    json!({"parameters": {}, "features": [
        {"id": "sk", "type": "sketch", "plane": "XZ", "entities": spike},
        {"id": "spike", "type": "revolve", "sketch": "sk", "axis": "Z", "angle": 360, "operation": "new"},
        {"id": "pin_sk", "type": "sketch", "plane": "XZ", "entities": loop_of(&channel)},
        {"id": "pin", "type": "revolve", "sketch": "pin_sk", "axis": "Z", "angle": 360,
         "operation": "cut", "targets": ["body1"]},
    ]})
}

fn pushed(at: [f64; 3], distance: f64) -> Value {
    let mut raw = spike();
    raw["features"].as_array_mut().unwrap().push(json!({"id": "push", "type": "press-pull",
        "face": {"kind": "face", "by": "nearest", "point": at},
        "distance": distance, "operation": "cut", "body": "body1"}));
    raw
}

fn build(raw: &Value) -> Rebuild {
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    builder::rebuild(&doc, raw, &NoWatch).expect("not cancelled")
}

fn reasons(r: &Rebuild, feature: &str) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d["feature_id"] == feature)
        .filter_map(|d| d["reason"].as_str().map(str::to_owned))
        .collect()
}

fn refused(at: [f64; 3], distance: f64, what: &str) {
    let before = build(&spike());
    assert!(before.errors.is_empty(), "{:?}", before.errors);
    let r = build(&pushed(at, distance));
    let e = r.errors.iter().find(|e| e.feature_id.as_deref() == Some("push")).expect("the push is refused");
    assert_eq!(e.code.as_deref(), Some("cutsApart"), "{}", e.message);
    assert_eq!(e.message, format!("that size cuts the body apart, try a smaller {what}"));
    assert_eq!(r.bodies.len(), 1);
    assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Solid), 1, "the spike stays whole");
    let (was, now) = (kernel::volume(&before.bodies[0].shape), kernel::volume(&r.bodies[0].shape));
    assert!((now - was).abs() < 1e-6, "{now} against {was}");
}

fn builds_whole(at: [f64; 3], distance: f64) {
    let r = build(&pushed(at, distance));
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Solid), 1);
}

/// The cone rises 5.85 along its normal, its apex 5.85√2, and the r 1 channel follows. The removed volume is measured
/// with booleans since the volume integral of the spline flank is only good to a couple of mm3.
#[test]
fn pushing_the_cone_up_deepens_the_channel() {
    let before = build(&spike());
    assert!(before.errors.is_empty(), "{:?}", before.errors);
    let before = &before.bodies[0].shape;
    let r = build(&pushed(CONE, -5.85));
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let after = &r.bodies[0].shape;
    assert_eq!(kernel::count(after, Kind::Solid), 1);
    let top = kernel::bbox(after).expect("a box")[5];
    assert!((top - 34.25).abs() < 1e-3, "the tip stays: {top}");
    let gone = kernel::volume(&kernel::boolean_op(before, &[after], BoolKind::Cut).expect("cut"));
    let deeper = std::f64::consts::PI * 5.85 * std::f64::consts::SQRT_2;
    assert!((gone - deeper).abs() < 1e-3 * deeper, "removed {gone}, the deeper channel is {deeper}");
    assert!(reasons(&r, "push").is_empty(), "{:?}", reasons(&r, "push"));
}

/// At -7 the cone meets the channel wall at z 31.4, under the spike's top
/// cone, and at -8 at z 32.8, above where that cone narrows to r 1.
#[test]
fn pushing_the_cone_out_through_the_tip_is_refused() {
    builds_whole(CONE, -7.0);
    refused(CONE, -8.0, "offset");
}

/// Grown to r 4 the cone still closes the channel inside the flank, at r 6
/// the channel is wider than the spike below where the cone closes it.
#[test]
fn growing_the_channel_out_through_the_flank_is_refused() {
    builds_whole(CHANNEL, -3.0);
    refused(CHANNEL, -5.0, "radius");
}

/// The control: a push that stays inside the spike neither splits nor breaks out.
#[test]
fn a_press_pull_that_stays_inside_says_nothing() {
    let r = build(&pushed(CONE, -1.0));
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Solid), 1);
    assert!(reasons(&r, "push").is_empty(), "{:?}", reasons(&r, "push"));
}

/// A groove 0.1 short of a plate's end, floor 1 above the bottom, pushed down by 2: the 0.05% strip past it falls
/// off, stays in the body, and the build says the push split it.
#[test]
fn a_press_pull_that_severs_a_strip_keeps_it_and_says_so() {
    let raw = json!({"parameters": {}, "features": [
        {"id": "bar", "type": "box", "length": 200, "width": 200, "height": 10, "operation": "new"},
        {"id": "groove", "type": "box", "length": 0.4, "width": 220, "height": 9, "operation": "new"},
        {"id": "place", "type": "move", "dx": 99.7, "dy": 0, "dz": 0.5, "rx": 0, "ry": 0, "rz": 0, "bodies": ["body2"]},
        {"id": "carve", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body2"]},
        {"id": "push", "type": "press-pull",
         "face": {"kind": "face", "by": "nearest", "point": [99.7, 0.0, -4.0]},
         "distance": -2, "operation": "cut", "body": "body1"},
    ]});
    let r = build(&raw);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.bodies.len(), 1, "the pieces stay one body");
    let solids = kernel::subshapes(&r.bodies[0].shape, Kind::Solid);
    assert_eq!(solids.len(), 2, "both sides of the push stay");
    let total = kernel::volume(&r.bodies[0].shape);
    assert!((total - (400_000.0 - 800.0)).abs() < 1e-3, "{total}");
    assert_eq!(reasons(&r, "push"), vec!["the cut split Box into 2 pieces".to_owned()]);
}

/// An extrude cut that shaves a 0.05% strip off a plate leaves the strip in
/// the body, and the build says the cut split it.
#[test]
fn an_extrude_cut_that_shaves_off_a_strip_keeps_it_and_says_so() {
    let raw = json!({"parameters": {}, "features": [
        {"id": "bar", "type": "box", "length": 200, "width": 200, "height": 10, "operation": "new"},
        {"id": "sk", "type": "sketch", "plane": "XY", "entities": [
            {"type": "rectangle", "id": "r", "x": 99.8, "y": 0, "width": 0.2, "height": 220}]},
        {"id": "cut", "type": "extrude", "sketch": "sk", "distance": 20, "symmetric": true,
         "operation": "cut", "targets": ["body1"]},
    ]});
    let r = build(&raw);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let solids = kernel::subshapes(&r.bodies[0].shape, Kind::Solid);
    assert_eq!(solids.len(), 2, "both sides of the cut stay");
    let total = kernel::volume(&r.bodies[0].shape);
    assert!((total - (400_000.0 - 400.0)).abs() < 1e-3, "{total}");
    assert_eq!(reasons(&r, "cut"), vec!["the cut split Box into 2 pieces".to_owned()]);
    assert!(reasons(&r, "bar").is_empty());
}

/// Three posts of r 6 and height 12 standing apart at x = 3, 23 and 43, one body, the last one's wall pushed.
fn posts(d: f64) -> serde_json::Value {
    json!({"parameters": {}, "features": [
        {"id": "cy", "type": "cylinder", "radius": 6, "height": 12},
        {"id": "mv", "type": "move", "dx": 3, "dy": -4, "dz": 9, "rx": 0, "ry": 0, "rz": 0},
        {"id": "pl", "type": "patternLinear", "count": 3, "spacing": 20, "axis": "X"},
        {"id": "push", "type": "press-pull", "face": {"kind": "face", "by": "nearest", "point": [49.0, -4.0, 9.0]},
         "distance": d, "operation": "join", "body": "body1"},
    ]})
}

#[test]
fn a_round_copy_of_a_pattern_resizes_alone() {
    let disc = |r: f64| std::f64::consts::PI * r * r * 12.0;
    for d in [0.3, 1.0, 3.0, -0.3, -1.0, -3.0] {
        let r = build(&posts(d));
        assert!(r.errors.is_empty(), "{d}: {:?}", r.errors);
        let shape = &r.bodies[0].shape;
        assert!(shape.is_valid().unwrap_or(false), "{d}");
        let mut each: Vec<f64> = kernel::subshapes(shape, Kind::Solid).iter().map(kernel::volume).collect();
        each.sort_by(f64::total_cmp);
        let mut want = vec![disc(6.0), disc(6.0), disc(6.0 + d)];
        want.sort_by(f64::total_cmp);
        assert_eq!(each.len(), 3, "{d}: {each:?}");
        assert!(each.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-3), "{d}: {each:?} against {want:?}");
    }
}

#[test]
fn a_round_copy_grown_into_the_next_one_joins_it() {
    let r = build(&posts(9.0));
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let shape = &r.bodies[0].shape;
    assert!(shape.is_valid().unwrap_or(false));
    assert_eq!(kernel::count(shape, Kind::Solid), 2);
    // The lens two circles r 15 and r 6, 20 apart, share is counted once.
    let (a, b, c) = (15.0f64, 6.0f64, 20.0f64);
    let (x, y) = ((c * c + a * a - b * b) / (2.0 * c), (c * c + b * b - a * a) / (2.0 * c));
    let lens =
        a * a * (x / a).acos() - x * (a * a - x * x).sqrt() + b * b * (y / b).acos() - y * (b * b - y * y).sqrt();
    let want = 12.0 * (std::f64::consts::PI * (a * a + 2.0 * b * b) - lens);
    let got = kernel::volume(shape);
    assert!((got - want).abs() < 1e-2, "{got} against {want}");
}

/// The same count that lets a copy through still refuses a size that parts that copy.
#[test]
fn a_bore_that_parts_one_copy_is_still_refused() {
    let raw = |d: f64| {
        json!({"parameters": {}, "features": [
            {"id": "bx", "type": "box", "length": 30, "width": 24, "height": 14},
            {"id": "cy", "type": "cylinder", "radius": 6, "height": 40},
            {"id": "bo", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body2"]},
            {"id": "pl", "type": "patternLinear", "count": 2, "spacing": 40, "axis": "X"},
            {"id": "push", "type": "press-pull", "face": {"kind": "face", "by": "nearest", "point": [46.0, 0.0, 0.0]},
             "distance": d, "operation": "cut", "body": "body1"},
        ]})
    };
    assert!(build(&raw(-5.0)).errors.is_empty());
    let r = build(&raw(-7.0));
    assert_eq!(r.errors.len(), 1);
    assert!(r.errors[0].message.contains("cuts the body apart"), "{}", r.errors[0].message);
}

#[test]
fn a_whole_ball_and_a_copy_of_one_grow() {
    for copies in [1, 2] {
        let raw = json!({"parameters": {}, "features": [
            {"id": "sp", "type": "sphere", "radius": 9},
            {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 20, "ry": 15, "rz": 0},
            {"id": "pl", "type": "patternLinear", "count": copies, "spacing": 40, "axis": "X"},
            {"id": "push", "type": "press-pull", "face": {"kind": "face", "by": "nearest", "point": [-2.0, -4.0, 9.0]},
             "distance": 1, "operation": "join", "body": "body1"},
        ]});
        let r = build(&raw);
        assert!(r.errors.is_empty(), "{copies}: {:?}", r.errors);
        let ball = |r: f64| 4.0 / 3.0 * std::f64::consts::PI * r.powi(3);
        let want = ball(10.0) + (copies - 1) as f64 * ball(9.0);
        let got = kernel::volume(&r.bodies[0].shape);
        assert!((got - want).abs() < 1e-2, "{copies}: {got} against {want}");
    }
}
