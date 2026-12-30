//! Copies along a sketch's curves or a chain of model edges, spread evenly or a fixed distance apart, kept square or
//! turned with the path.

use std::f64::consts::PI;

use fundacad_geom::builder::Rebuild;
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use glam::DVec3;
use serde_json::{json, Value};

use super::pattern_features::{build, close, errors, hole_vol, holed, only_body, volume_of, BOX};

const FLAT: [[f64; 3]; 3] = [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];

fn with(mut base: Value, more: Value) -> Value {
    base.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    base
}

fn along(more: Value) -> Value {
    with(json!({"id": "pp", "type": "patternPath", "path": "s"}), more)
}

fn sketch(plane: [[f64; 3]; 3], entities: Value) -> Value {
    json!({"id": "s", "type": "sketch", "entities": entities,
           "plane": {"origin": plane[0], "normal": plane[1], "xdir": plane[2]}})
}

/// A box of `size` with its middle at `at`, the path sketch and the pattern.
fn boxed(size: [f64; 3], at: [f64; 3], sketch: Value, pattern: Value) -> Value {
    json!({"parameters": {"n": 3}, "features": [
        {"id": "b", "type": "box", "length": size[0], "width": size[1], "height": size[2]},
        {"id": "m", "type": "move", "dx": at[0], "dy": at[1], "dz": at[2], "rx": 0, "ry": 0, "rz": 0},
        sketch, pattern]})
}

/// The middle and the size along the world axes of each copy, from the source on.
fn copies(r: &Rebuild, from: [f64; 3]) -> Vec<(DVec3, DVec3)> {
    let mut out: Vec<_> = kernel::subshapes(&only_body(r).shape, Kind::Solid)
        .iter()
        .map(|s| {
            let b = kernel::bbox(s).expect("a box");
            let (lo, hi) = (DVec3::new(b[0], b[1], b[2]), DVec3::new(b[3], b[4], b[5]));
            (DVec3::from_array(kernel::center_of_mass(s).expect("a middle")), hi - lo)
        })
        .collect();
    out.sort_by(|a, b| a.0.distance(from.into()).total_cmp(&b.0.distance(from.into())));
    out
}

fn at(got: &[(DVec3, DVec3)], want: &[[f64; 3]]) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(g.0.distance((*w).into()) < 1e-5, "copy at {}, want {w:?}, all {got:?}", g.0);
    }
}

fn sized(got: DVec3, want: [f64; 3]) {
    assert!((got - DVec3::from_array(want)).length() < 1e-4, "size {got}, want {want:?}");
}

fn refused(raw: &Value) -> String {
    let r = build(raw);
    assert_eq!(r.errors.len(), 1, "one refusal: {:?}", errors(&r));
    assert_eq!(r.errors[0].feature_id.as_deref(), Some("pp"));
    r.errors[0].message.clone()
}

fn on_line(more: Value) -> Value {
    let s = sketch(FLAT, json!([{"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 90, "y2": 0}]));
    boxed([4.0, 2.0, 2.0], [0.0; 3], s, along(more))
}

fn on_line_at(more: Value) -> Vec<f64> {
    copies(&build(&on_line(more)), [0.0; 3]).iter().map(|c| (c.0.x * 1e4).round() / 1e4).collect()
}

#[test]
fn copies_on_a_line_spread_over_it_or_a_distance_apart() {
    assert_eq!(on_line_at(json!({"count": 4})), [0.0, 30.0, 60.0, 90.0]);
    assert_eq!(on_line_at(json!({"count": "n"})), [0.0, 45.0, 90.0]);
    assert_eq!(on_line_at(json!({"count": 4, "spacing": 20})), [0.0, 20.0, 40.0, 60.0]);
    assert_eq!(on_line_at(json!({"count": 4, "spacing": 20, "spread": "even"})), [0.0, 30.0, 60.0, 90.0]);
    assert_eq!(on_line_at(json!({"count": 1})), [0.0]);
    // The source stands 10 mm into the path, the last copy 20 mm before its end.
    assert_eq!(on_line_at(json!({"count": 4, "startOffset": 10, "endOffset": 20})), [0.0, 20.0, 40.0, 60.0]);
    close(volume_of(&on_line(json!({"count": 4}))), 4.0 * 16.0);
}

/// Exactly as many as fit is a pattern, one more is refused and names the number.
#[test]
fn a_copy_past_the_end_is_refused() {
    assert_eq!(on_line_at(json!({"count": 4, "spacing": 30, "edges": []})).last(), Some(&90.0));
    let said = refused(&on_line(json!({"count": 5, "spacing": 30})));
    assert!(said.contains("room for 4 over 90 mm"), "{said}");
    let said = refused(&on_line(json!({"count": 4, "spacing": 30, "endOffset": 1})));
    assert!(said.contains("room for 3 over 89 mm"), "{said}");
    for (more, word) in [
        (json!({"count": 3, "spacing": 0}), "spacing"),
        (json!({"count": 3, "startOffset": -1}), "startOffset"),
        (json!({"count": 3, "startOffset": 60, "endOffset": 40}), "90 mm long"),
        (json!({"count": 3, "spread": "distance"}), "distance between"),
        (json!({"count": 3, "path": ""}), "pick a path"),
        (json!({"count": 3, "path": "", "edges": []}), "pick a path"),
    ] {
        let said = refused(&on_line(more));
        assert!(said.contains(word), "{said}");
    }
}

/// The path starts at the end the source stands at, however the line was drawn, and `reverse` starts at the other.
#[test]
fn copies_run_from_the_source() {
    let drawn = |a: f64, b: f64, more: Value| {
        let s = sketch(FLAT, json!([{"type": "line", "id": "l", "x1": a, "y1": 0, "x2": b, "y2": 0}]));
        copies(&build(&boxed([4.0, 2.0, 2.0], [0.0; 3], s, along(more))), [0.0; 3])
    };
    at(&drawn(0.0, 90.0, json!({"count": 3})), &[[0.0; 3], [45.0, 0.0, 0.0], [90.0, 0.0, 0.0]]);
    at(&drawn(90.0, 0.0, json!({"count": 3})), &[[0.0; 3], [45.0, 0.0, 0.0], [90.0, 0.0, 0.0]]);
    at(&drawn(90.0, 0.0, json!({"count": 3, "reverse": true})), &[[0.0; 3], [-45.0, 0.0, 0.0], [-90.0, 0.0, 0.0]]);
}

fn on_arc(more: Value) -> Vec<(DVec3, DVec3)> {
    let s = sketch(FLAT, json!([{"type": "arc", "id": "a", "x1": 30, "y1": 0, "x2": -30, "y2": 0, "mx": 0, "my": 30}]));
    copies(&build(&boxed([6.0, 2.0, 2.0], [30.0, 0.0, 0.0], s, along(more))), [30.0, 0.0, 0.0])
}

#[test]
fn copies_on_an_arc_turn_with_it_or_stay_square() {
    let want = [[30.0, 0.0, 0.0], [0.0, 30.0, 0.0], [-30.0, 0.0, 0.0]];
    let turned = on_arc(json!({"count": 3}));
    at(&turned, &want);
    sized(turned[1].1, [2.0, 6.0, 2.0]);
    sized(turned[2].1, [6.0, 2.0, 2.0]);
    let square = on_arc(json!({"count": 3, "orientation": "keep"}));
    at(&square, &want);
    sized(square[1].1, [6.0, 2.0, 2.0]);
}

/// A source beside the path keeps its place against it: 5 mm outside the arc stays 5 mm outside.
#[test]
fn a_source_beside_the_path_keeps_its_distance() {
    let s = sketch(FLAT, json!([{"type": "arc", "id": "a", "x1": 30, "y1": 0, "x2": -30, "y2": 0, "mx": 0, "my": 30}]));
    let doc = boxed([2.0, 2.0, 2.0], [35.0, 0.0, 8.0], s, along(json!({"count": 3})));
    let got = copies(&build(&doc), [35.0, 0.0, 8.0]);
    at(&got, &[[35.0, 0.0, 8.0], [0.0, 35.0, 8.0], [-35.0, 0.0, 8.0]]);
}

/// Round a circle the last copy stops a step short of the first, wherever the curve itself starts.
#[test]
fn a_circle_spreads_copies_all_the_way_round() {
    let ring = |from: f64, more: Value| {
        let p = [30.0 * from.cos(), 30.0 * from.sin(), 0.0];
        let s = sketch(FLAT, json!([{"type": "circle", "id": "c", "x": 0, "y": 0, "radius": 30}]));
        build(&boxed([2.0, 2.0, 2.0], p, s, along(more)))
    };
    for from in [0.0, 1.9, -0.001] {
        let r = ring(from, json!({"count": 6}));
        close(kernel::volume(&only_body(&r).shape), 6.0 * 8.0);
        let mut angles: Vec<f64> =
            copies(&r, [0.0; 3]).iter().map(|c| (c.0.y.atan2(c.0.x) - from).rem_euclid(PI / 3.0)).collect();
        angles.retain(|a| a.min(PI / 3.0 - a) > 1e-5);
        assert!(angles.is_empty(), "off the sixths by {angles:?}");
    }
    // Half the loop left empty, as an open path from the source on.
    let half = ring(0.0, json!({"count": 3, "endOffset": 30.0 * PI}));
    at(&copies(&half, [30.0, 0.0, 0.0]), &[[30.0, 0.0, 0.0], [0.0, 30.0, 0.0], [-30.0, 0.0, 0.0]]);
    // Six 60 degree steps close the loop, a seventh copy would lie on the first.
    let step = 10.0 * PI;
    assert_eq!(copies(&ring(0.0, json!({"count": 6, "spacing": step})), [0.0; 3]).len(), 6);
    assert!(errors(&ring(0.0, json!({"count": 7, "spacing": step})))[0].contains("room for 6"));
}

const SLANT: [[f64; 3]; 3] = [[12.0, -7.0, 5.0], [0.6, 0.0, 0.8], [0.8, 0.0, -0.6]];

/// An S shaped spline on a slanted plane off the origin: evenly spaced along the curve, the middle copy on its middle,
/// and turned copies stay flat on the sketch.
#[test]
fn copies_on_an_s_curve_stay_in_its_plane() {
    let pts = [[-40.0, 0.0], [-20.0, 15.0], [0.0, 0.0], [20.0, -15.0], [40.0, 0.0]];
    let points: Vec<Value> = pts.iter().map(|p| json!({"x": p[0], "y": p[1]})).collect();
    let (o, n, x) = (DVec3::from(SLANT[0]), DVec3::from(SLANT[1]), DVec3::from(SLANT[2]));
    let y = n.cross(x);
    let world = |p: [f64; 2]| o + x * p[0] + y * p[1];
    let start = world(pts[0]);
    for orientation in ["follow", "keep"] {
        let s = sketch(SLANT, json!([{"type": "spline", "id": "c", "points": points}]));
        let doc = boxed([6.0, 2.0, 1.0], start.to_array(), s, along(json!({"count": 5, "orientation": orientation})));
        let r = build(&doc);
        close(kernel::volume(&only_body(&r).shape), 5.0 * 12.0);
        let got = copies(&r, start.to_array());
        assert!(got[2].0.distance(o) < 1e-3, "the middle copy at {}", got[2].0);
        assert!(got[4].0.distance(world(pts[4])) < 1e-5);
        for (c, _) in &got {
            assert!((*c - o).dot(n).abs() < 1e-5, "{c} left the plane");
        }
        assert!((got[1].0 + got[3].0 - 2.0 * o).length() < 1e-3, "one side mirrors the other");
        if orientation == "keep" {
            sized(got[2].1, got[0].1.to_array());
        } else {
            // The curve leaves its middle as steeply down as it left its start up, so the copy is turned.
            assert!((got[2].1 - got[0].1).length() > 0.5, "{:?} {:?}", got[0].1, got[2].1);
            sized(got[4].1, got[0].1.to_array());
        }
    }
}

/// Copies past a corner look along the next side, the one on it too.
#[test]
fn copies_turn_at_a_corner() {
    let s = sketch(
        FLAT,
        json!([{"type": "line", "id": "u", "x1": 40, "y1": 0, "x2": 40, "y2": 40},
               {"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 40, "y2": 0}]),
    );
    let got = copies(&build(&boxed([6.0, 2.0, 2.0], [0.0; 3], s, along(json!({"count": 5})))), [0.0; 3]);
    at(&got, &[[0.0; 3], [20.0, 0.0, 0.0], [40.0, 0.0, 0.0], [40.0, 20.0, 0.0], [40.0, 40.0, 0.0]]);
    let long: Vec<bool> = got.iter().map(|c| c.1.y > c.1.x).collect();
    assert_eq!(long, [false, false, true, true, true]);
}

fn hole_along(path: Value, more: Value) -> Value {
    let mut doc = holed([25.0, 0.0], None);
    let list = doc["features"].as_array_mut().unwrap();
    list.push(sketch([[0.0, 0.0, 5.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]], path));
    list.push(along(with(json!({"features": ["h"]}), more)));
    doc
}

#[test]
fn a_hole_repeats_along_a_circle_and_a_line() {
    let circle = json!([{"type": "circle", "id": "c", "x": 0, "y": 0, "radius": 25}]);
    for orientation in ["follow", "keep"] {
        let doc = hole_along(circle.clone(), json!({"count": "n", "orientation": orientation}));
        let r = build(&doc);
        close(kernel::volume(&only_body(&r).shape), BOX - 6.0 * hole_vol());
    }
    let line = json!([{"type": "line", "id": "l", "x1": 25, "y1": 0, "x2": -30, "y2": 0}]);
    close(volume_of(&hole_along(line.clone(), json!({"count": 4, "spacing": 15}))), BOX - 4.0 * hole_vol());
    let r = build(&hole_along(line, json!({"count": 3, "spacing": 25, "reverse": true})));
    close(kernel::volume(&only_body(&r).shape), BOX - hole_vol());
    let note = r.diagnostics.iter().filter_map(|d| d["reason"].as_str()).find(|n| n.contains("check the path"));
    assert!(note.is_some(), "{:?}", r.diagnostics);
}

fn edge_at(p: [f64; 3], body: &str) -> Value {
    json!({"kind": "edge", "by": "nearest", "point": p, "body": body})
}

fn along_edges(edges: Value, more: Value) -> Value {
    let pp = with(json!({"id": "pp", "type": "patternPath", "features": ["h"], "edges": edges}), more);
    holed([-30.0, -30.0], Some(pp))
}

/// Holes 10 mm in from a plate's rim follow one side, or all four, each of which turns the row once.
#[test]
fn a_hole_follows_model_edges() {
    let side = |x: f64, y: f64| edge_at([x, y, 5.0], "body1");
    let one = along_edges(json!([side(0.0, -40.0)]), json!({"count": 4, "startOffset": 10, "endOffset": 10}));
    close(volume_of(&one), BOX - 4.0 * hole_vol());
    let rim = json!([side(0.0, -40.0), side(40.0, 0.0), side(0.0, 40.0), side(-40.0, 0.0)]);
    for from in [-30.0, 30.0] {
        let mut doc = along_edges(rim.clone(), json!({"count": 4}));
        doc["features"][1]["points"] = json!([[from, -30, 5]]);
        close(volume_of(&doc), BOX - 4.0 * hole_vol());
    }
    let apart = along_edges(json!([side(0.0, -40.0), side(0.0, 40.0)]), json!({"count": 4}));
    assert!(refused(&apart).contains("2 separate chains"));
    let gone = along_edges(json!([edge_at([0.0, -40.0, 5.0], "body9")]), json!({"count": 2}));
    assert!(refused(&gone).contains("body9"));
    let both = along_edges(json!([side(0.0, -40.0)]), json!({"count": 4, "path": "s"}));
    assert!(refused(&both).contains("not both"));
}

/// Neither the longest line nor its length may change unsaid when a path sketch holds two.
#[test]
fn a_sketch_with_two_lines_follows_the_longer_and_says_so() {
    let s = sketch(
        FLAT,
        json!([{"type": "line", "id": "u", "x1": 0, "y1": 50, "x2": 10, "y2": 50},
               {"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 40, "y2": 0}]),
    );
    let r = build(&boxed([2.0, 2.0, 2.0], [0.0; 3], s, along(json!({"count": 2}))));
    at(&copies(&r, [0.0; 3]), &[[0.0; 3], [40.0, 0.0, 0.0]]);
    assert!(r
        .diagnostics
        .iter()
        .any(|d| d["feature_id"] == "pp" && d["reason"].as_str().is_some_and(|s| s.contains('2'))));
}

/// Six edges round a cube leave every plane, and each copy still lies along its own edge.
#[test]
fn copies_follow_a_loop_that_leaves_its_plane() {
    let edge = |p: [f64; 3]| edge_at(p, "body1");
    let round = [
        [0.0, -20.0, -20.0],
        [20.0, 0.0, -20.0],
        [20.0, 20.0, 0.0],
        [0.0, 20.0, 20.0],
        [-20.0, 0.0, 20.0],
        [-20.0, -20.0, 0.0],
    ];
    let doc = |edges: Vec<Value>, count: u32| {
        json!({"parameters": {}, "features": [
            {"id": "cube", "type": "box", "length": 40, "width": 40, "height": 40},
            {"id": "b", "type": "box", "length": 6, "width": 2, "height": 2},
            {"id": "m", "type": "move", "dx": 0, "dy": -20, "dz": -20, "rx": 0, "ry": 0, "rz": 0, "bodies": ["body2"]},
            {"id": "pp", "type": "patternPath", "edges": edges, "count": count, "bodies": ["body2"]}]})
    };
    let r = build(&doc(round.map(edge).to_vec(), 6));
    assert!(r.errors.is_empty(), "{:?}", errors(&r));
    let row = r.bodies.iter().find(|b| b.id == "body2").expect("the row");
    let solids = kernel::subshapes(&row.shape, Kind::Solid);
    assert_eq!(solids.len(), 6);
    for s in &solids {
        let at = DVec3::from_array(kernel::center_of_mass(s).unwrap());
        let k = round.iter().position(|e| at.distance((*e).into()) < 1e-5).unwrap_or_else(|| panic!("a copy at {at}"));
        let b = kernel::bbox(s).unwrap();
        let along = (0..3).find(|i| round[k][*i] == 0.0).unwrap();
        assert!((b[along + 3] - b[along] - 6.0).abs() < 1e-4, "copy {k} is {b:?}");
    }
    let fork = vec![edge([0.0, -20.0, -20.0]), edge([20.0, 0.0, -20.0]), edge([20.0, -20.0, 0.0])];
    let said = refused(&doc(fork, 3));
    assert!(said.contains("follow one another"), "{said}");
}
