//! Curves in space: what they run through, what follows them and what they refuse.

use std::f64::consts::PI;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

fn build(features: Value) -> Rebuild {
    let raw = json!({"version": 10, "parameters": {"far": 50}, "bodyIds": {}, "features": features});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    assert_eq!(serde_json::to_value(&doc).unwrap(), raw, "the document survives a save");
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

fn curve(more: Value) -> Value {
    let mut f = json!({"id": "c", "type": "curve"});
    f.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    f
}

fn at(points: &[[f64; 3]]) -> Value {
    points.iter().map(|p| json!({"x": p[0], "y": p[1], "z": p[2]})).collect()
}

fn pipe() -> Value {
    json!({"id": "p", "type": "pipe", "path": "c", "diameter": 2, "operation": "new"})
}

fn quiet(r: &Rebuild) {
    let said: Vec<_> = r.errors.iter().map(|e| (&e.message, &e.detail)).collect();
    assert!(said.is_empty() && r.diagnostics.is_empty(), "{said:?} {:?}", r.diagnostics);
}

/// How long the curve is, told by a round pipe of radius 1 along it.
fn length(r: &Rebuild) -> f64 {
    quiet(r);
    assert_eq!(r.bodies.len(), 1);
    kernel::volume_precise(&r.bodies[0].shape) / PI
}

fn refused(c: Value) -> String {
    let r = build(json!([c]));
    assert!(r.bodies.is_empty() && r.datum_marks.is_empty());
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    r.errors[0].message.clone()
}

fn close(got: f64, want: f64) {
    assert!((got - want).abs() < want.abs() * 1e-3, "got {got}, want {want}");
}

/// The line the view draws, one of them.
fn line(r: &Rebuild) -> Vec<[f64; 3]> {
    let lines: Vec<Vec<[f64; 3]>> = serde_json::from_value(r.datum_marks["c"]["lines"].clone()).unwrap();
    assert_eq!((r.datum_marks["c"]["kind"].as_str(), lines.len()), (Some("curve"), 1));
    lines.into_iter().next().unwrap()
}

const BENT: [[f64; 3]; 4] = [[3.0, -5.0, 2.0], [43.0, -5.0, 2.0], [43.0, 25.0, 2.0], [43.0, 25.0, 22.0]];

#[test]
fn a_straight_curve_is_no_body_and_a_pipe_follows_it() {
    let r = build(json!([curve(json!({"points": at(&BENT)}))]));
    quiet(&r);
    assert!(r.bodies.is_empty());
    assert_eq!(line(&r), BENT);
    close(length(&build(json!([curve(json!({"points": at(&BENT)})), pipe()]))), 90.0);
    let round = json!({"points": at(&BENT), "closed": true});
    let r = build(json!([curve(round), pipe()]));
    close(length(&r), 90.0 + (1600.0f64 + 900.0 + 400.0).sqrt());
    assert_eq!(line(&r).last(), BENT.first());
}

#[test]
fn a_smooth_curve_runs_through_every_point_without_a_corner() {
    for closed in [false, true] {
        let r = build(json!([curve(json!({"points": at(&BENT), "smooth": true, "closed": closed})), pipe()]));
        let drawn = line(&r);
        let off = |p: &[f64; 3]| {
            let to = |w: &[[f64; 3]]| {
                let (p, a, b) = (glam::DVec3::from(*p), glam::DVec3::from(w[0]), glam::DVec3::from(w[1]));
                p.distance(a + (b - a) * ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0))
            };
            drawn.windows(2).map(to).fold(f64::INFINITY, f64::min)
        };
        assert!(BENT.iter().all(|p| off(p) < 0.06), "closed {closed}: {:?}", BENT.map(|p| off(&p)));
        assert!(length(&r) > if closed { 144.0 } else { 90.0 });
        let turn = |w: &[[f64; 3]]| {
            let v = |a: [f64; 3], b: [f64; 3]| glam::DVec3::from(b) - glam::DVec3::from(a);
            v(w[0], w[1]).angle_between(v(w[1], w[2]))
        };
        assert!(drawn.windows(3).map(turn).fold(0.0, f64::max) < 0.2, "closed {closed}");
    }
}

#[test]
fn a_sweep_and_a_pattern_follow_a_curve() {
    let profile = json!({"id": "s", "type": "sketch",
        "plane": {"origin": [3, -5, 2], "normal": [1, 0, 0], "xdir": [0, 1, 0]},
        "entities": [{"type": "circle", "id": "k", "radius": 1, "x": 0, "y": 0}]});
    let c = curve(json!({"points": at(&BENT[..2])}));
    let sweep = json!({"id": "w", "type": "sweep", "profile": "s", "path": "c", "operation": "new"});
    close(length(&build(json!([profile, c, sweep]))), 40.0);
    let cube = json!({"id": "b", "type": "box", "length": 2, "width": 2, "height": 2});
    let row = json!({"id": "n", "type": "patternPath", "path": "c", "count": 4, "bodies": ["body1"]});
    let r = build(json!([cube, curve(json!({"points": at(&BENT)})), row]));
    quiet(&r);
    assert_eq!((r.bodies.len(), kernel::count(&r.bodies[0].shape, kernel::Kind::Solid)), (1, 4));
}

/// A point on a corner, one on a sketch and a typed one by a parameter.
#[test]
fn its_points_follow_the_model_and_a_lost_one_stays_where_it_was() {
    let doc = |size: f64, body: &str| {
        let edge = json!({"kind": "edge", "by": "nearest", "point": [10, 0, 10], "body": body});
        json!([
            {"id": "b", "type": "box", "length": size, "width": 20, "height": 20},
            {"id": "s", "type": "sketch",
             "plane": {"origin": [13, -7, 40], "normal": [0, -0.6, 0.8], "xdir": [1, 0, 0]},
             "entities": [{"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 0, "y2": size}]},
            curve(json!({"points": [
                {"x": 1, "y": 2, "z": 3, "on": {"edge": edge, "end": "mid"}},
                {"id": "p2", "x": 0, "y": 0, "z": 0, "on": {"sketch": "s", "entity": "l", "p": 1}},
                {"x": "far", "y": 0, "z": 60},
            ]})),
        ])
    };
    for size in [20.0, 30.0] {
        let r = build(doc(size, "body1"));
        quiet(&r);
        let want = [[size / 2.0, 0.0, 10.0], [13.0, -7.0 + 0.8 * size, 40.0 + 0.6 * size], [50.0, 0.0, 60.0]];
        for (got, want) in line(&r).iter().flatten().zip(want.as_flattened()) {
            assert!((got - want).abs() < 1e-9, "{size}: {:?}", line(&r));
        }
        assert_eq!(r.datum_marks["c"]["points"], json!(line(&r)));
    }
    let r = build(doc(20.0, "body9"));
    assert!(r.errors.is_empty());
    assert_eq!(r.diagnostics.len(), 1, "{:?}", r.diagnostics);
    assert_eq!(
        (&r.diagnostics[0]["feature_id"], &r.diagnostics[0]["code"]),
        (&json!("c"), &json!("referenceNotFound"))
    );
    assert_eq!(line(&r)[0], [1.0, 2.0, 3.0]);
}

#[test]
fn a_curve_that_cannot_be_drawn_says_why() {
    let said = refused(curve(json!({"points": at(&BENT[..1])})));
    assert!(said.contains("at least 2 points, it has 1"), "{said}");
    let said = refused(curve(json!({"points": at(&BENT[..2]), "closed": true})));
    assert!(said.contains("at least 3 points, it has 2"), "{said}");
    let said = refused(curve(json!({"points": at(&[BENT[0], BENT[1], BENT[1]]), "smooth": true})));
    assert!(said.contains("points 2 and 3 are at the same place"), "{said}");
    let said = refused(curve(json!({"points": at(&[BENT[0], BENT[1], BENT[2], BENT[0]]), "closed": true})));
    assert!(said.contains("the last point is at the same place as the first"), "{said}");
    let said = refused(curve(json!({"kind": "helix", "points": at(&BENT)})));
    assert!(said.contains("\"helix\" is not a kind of curve"), "{said}");
}

fn cross(first: Value, second: Value) -> Value {
    curve(json!({"kind": "cross", "first": first, "second": second}))
}

fn lines(r: &Rebuild) -> Vec<Vec<[f64; 3]>> {
    quiet(r);
    serde_json::from_value(r.datum_marks["c"]["lines"].clone()).unwrap()
}

/// How long drawn lines are, a hair under the curve.
fn drawn(lines: &[Vec<[f64; 3]>]) -> f64 {
    let step = |w: &[[f64; 3]]| glam::DVec3::from(w[0]).distance(w[1].into());
    lines.iter().map(|l| l.windows(2).map(step).sum::<f64>()).sum()
}

/// A bar of radius 3 along X lying 1 off the middle of a cube.
fn bar_in_cube(size: f64) -> [Value; 3] {
    [
        json!({"id": "b", "type": "box", "length": size, "width": 20, "height": 20}),
        json!({"id": "k", "type": "cylinder", "radius": 3, "height": 80}),
        json!({"id": "m", "type": "move", "bodies": ["body2"], "dx": 0, "dy": 0, "dz": 1, "rx": 0, "ry": 90, "rz": 0}),
    ]
}

#[test]
fn a_crossing_keeps_every_loop_and_follows_the_model() {
    for size in [20.0, 30.0] {
        let [b, k, m] = bar_in_cube(size);
        let r = build(json!([b, k, m, cross(json!({"body": "body1"}), json!({"body": "body2"}))]));
        let got = lines(&r);
        assert_eq!((got.len(), r.bodies.len()), (2, 2));
        close(drawn(&got), 2.0 * 6.0 * PI);
        let side = |l: &Vec<[f64; 3]>| l.iter().all(|p| (p[0].abs() - size / 2.0).abs() < 1e-6);
        assert!(got.iter().all(side), "{size}");
    }
}

#[test]
fn a_crossing_with_a_slanted_plane_carries_a_pipe() {
    let [_, k, _] = bar_in_cube(20.0);
    let slant = json!({"id": "d", "type": "datumPlane",
        "plane": {"origin": [0, 0, 5], "normal": [0, -0.6, 0.8], "xdir": [1, 0, 0]}});
    let thin = json!({"id": "p", "type": "pipe", "path": "c", "diameter": 1, "operation": "new"});
    let r = build(json!([k, slant, cross(json!({"plane": "d"}), json!({"body": "body1"})), thin]));
    let got = lines(&r);
    let on = |p: &[f64; 3]| (0.8 * (p[2] - 5.0) - 0.6 * p[1]).abs() < 1e-6 && (p[0].hypot(p[1]) - 3.0).abs() < 1e-5;
    assert!(got.len() == 1 && got[0].iter().all(on));
    assert_eq!(r.bodies.len(), 2);
    close(kernel::volume_precise(&r.bodies[1].shape), PI / 4.0 * drawn(&got));
}

#[test]
fn a_crossing_that_is_none_says_why() {
    let said = |second: Value, tz: f64| {
        let [b, k, _] = bar_in_cube(20.0);
        let m = json!({"id": "m", "type": "move", "bodies": ["body2"], "dx": 90, "dy": 0, "dz": tz, "rx": 0, "ry": 0, "rz": 0});
        let r = build(json!([b, k, m, cross(json!({"body": "body1"}), second)]));
        assert!(r.datum_marks.is_empty());
        r.errors[0].message.clone()
    };
    assert!(said(json!({"body": "body2"}), 0.0).contains("do not cross"));
    assert!(said(json!({"body": "body1"}), 0.0).contains("both sides are the same"));
    assert!(said(json!({"body": "body7"}), 0.0).contains("no longer exists"));
    let r = build(json!([cross(json!({"plane": "XY"}), json!({"plane": "XZ"}))]));
    assert!(r.errors[0].message.contains("two planes"), "{}", r.errors[0].message);
}

/// A curve in space `c0` that ends at (40, 0, 0) along X, and an arc of radius 10 in a sketch that starts at (60, 20, 30)
/// along Y.
fn apart() -> [Value; 2] {
    [
        json!({"id": "c0", "type": "curve", "points": at(&[[0.0, 0.0, 0.0], [40.0, 0.0, 0.0]])}),
        json!({"id": "s", "type": "sketch",
            "plane": {"origin": [60, 20, 30], "normal": [1, 0, 0], "xdir": [0, 1, 0]},
            "entities": [{"type": "arc", "id": "a", "x1": 0, "y1": 0, "x2": 10, "y2": 10,
                "mx": 10.0 * 0.5f64.sqrt(), "my": 10.0 - 10.0 * 0.5f64.sqrt()}]}),
    ]
}

fn bridge(more: Value) -> Value {
    let mut c = curve(json!({"kind": "bridge", "from": {"curve": "c0", "end": "end"},
        "to": {"sketch": "s", "entity": "a", "p": 0}}));
    c.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    c
}

/// Where the line starts, its way and its bend there, read from `l` and back from its other end.
fn leaves(l: &[[f64; 3]]) -> (glam::DVec3, glam::DVec3, f64) {
    let p: Vec<glam::DVec3> = l.iter().take(4).map(|p| (*p).into()).collect();
    let bend = |k: usize| {
        let (a, b) = (p[k] - p[k - 1], p[k + 1] - p[k]);
        a.angle_between(b) / (0.5 * (a.length() + b.length()))
    };
    (p[0], (p[1] - p[0]).normalize(), if p.len() < 4 { 0.0 } else { 2.0 * bend(1) - bend(2) })
}

#[test]
fn a_bridge_meets_both_ends_the_way_it_is_asked_to() {
    let along = |more: Value| {
        let [a, b] = apart();
        let l = lines(&build(json!([a, b, bridge(more)])));
        assert_eq!(l.len(), 1);
        let back: Vec<_> = l[0].iter().rev().copied().collect();
        (leaves(&l[0]), leaves(&back))
    };
    let (x, down) = (glam::DVec3::X, -glam::DVec3::Y);
    for (how, turn, bend) in [("tangent", 0.1, None), ("curvature", 0.1, Some((0.0, 0.1)))] {
        let (a, b) = along(json!({"start": how, "end": how}));
        assert!(a.0.distance(glam::dvec3(40.0, 0.0, 0.0)) < 1e-9 && b.0.distance(glam::dvec3(60.0, 20.0, 30.0)) < 1e-9);
        assert!(a.1.angle_between(x) < turn && b.1.angle_between(down) < turn, "{how} {a:?} {b:?}");
        if let Some((at_line, at_arc)) = bend {
            assert!((a.2 - at_line).abs() < 0.03 && (b.2 - at_arc).abs() < 0.03, "{a:?} {b:?}");
        }
    }
    let (a, b) = along(json!({"start": "touch", "end": "touch"}));
    assert!(a.1.angle_between(-b.1) < 1e-9, "straight across");
}

#[test]
fn a_stronger_side_carries_a_bridge_further_and_a_pipe_runs_through() {
    let long = |more: Value| {
        let [a, b] = apart();
        length(&build(json!([a, b, bridge(more), pipe()])))
    };
    assert!(long(json!({"startStrength": 2.5})) > long(json!({})) + 5.0);
    assert!(long(json!({})) > (400.0f64 + 400.0 + 900.0).sqrt());
}

#[test]
fn a_bridge_between_edges_follows_their_bodies() {
    let edge = |body: &str, at: [f64; 3], end: &str| json!({"edge": {"kind": "edge", "by": "nearest", "point": at, "body": body}, "end": end});
    for size in [20.0, 26.0] {
        let c = curve(json!({"kind": "bridge", "from": edge("body1", [0.0, 10.0, size / 2.0], "end"),
            "to": edge("body2", [60.0, 10.0, 10.0], "start")}));
        let r = build(json!([
            {"id": "b", "type": "box", "length": 20, "width": 20, "height": size},
            {"id": "b2", "type": "box", "length": 20, "width": 20, "height": 20},
            {"id": "m", "type": "move", "bodies": ["body2"], "dx": 60, "dy": 0, "dz": 0, "rx": 0, "ry": 0, "rz": 0},
            c]));
        let l = lines(&r);
        let ends = [l[0][0], l[0][l[0].len() - 1]];
        assert!((ends[0][2] - size / 2.0).abs() < 1e-9 && ends[0][0].abs() == 10.0, "{ends:?}");
        assert!((ends[1][2] - 10.0).abs() < 1e-9 && (ends[1][0] - 60.0).abs() == 10.0, "{ends:?}");
        assert_eq!(r.bodies.len(), 2);
    }
}

#[test]
fn a_bridge_that_cannot_be_drawn_says_why() {
    let said = |more: Value| {
        let [a, b] = apart();
        let ring = json!({"id": "o", "type": "curve", "closed": true, "smooth": true, "points": at(&BENT)});
        let r = build(json!([a, b, ring, bridge(more)]));
        assert!(!r.datum_marks.contains_key("c"));
        r.errors[0].message.clone()
    };
    for (more, words) in [
        (json!({"startStrength": 0}), "must be more than 0"),
        (json!({"endStrength": 11}), "at most 10"),
        (json!({"start": "smooth"}), "\"smooth\" is no way"),
        (json!({"to": {"curve": "c0", "end": "end"}}), "already touch"),
        (json!({"to": {"curve": "o", "end": "end"}}), "a closed loop has none"),
        (json!({"to": {"sketch": "s", "entity": "gone", "p": 0}}), "is not there any more"),
        (json!({"to": {"datum": "s"}}), "is not there any more"),
    ] {
        let got = said(more.clone());
        assert!(got.contains(words), "{more}: {got}");
    }
}

#[test]
fn a_bridge_leaves_from_the_line_it_names_and_from_no_other_that_ends_there() {
    let bridged = |across: bool, up: bool| {
        let mut entities = vec![json!({"type": "line", "id": "h", "x1": -10, "y1": 0, "x2": 0, "y2": 0})];
        if !across {
            entities[0]["construction"] = json!(true);
        }
        if up {
            entities.push(json!({"type": "line", "id": "v", "x1": 0, "y1": -10, "x2": 0, "y2": 0}));
        }
        let sketch = json!({"id": "s", "type": "sketch", "plane": "XY", "entities": entities});
        let c0 = json!({"id": "c0", "type": "curve", "points": at(&[[40.0, 30.0, 0.0], [40.0, 50.0, 0.0]])});
        let from = json!({"sketch": "s", "entity": "h", "p": 1});
        build(json!([sketch, c0, bridge(json!({"from": from, "to": {"curve": "c0", "end": "start"}}))]))
    };
    for up in [false, true] {
        let (_, way, _) = leaves(&lines(&bridged(true, up))[0]);
        assert!(way.x > 0.99, "another line there {up}: it sets off along {way}");
    }
    let r = bridged(false, true);
    assert!(r.errors[0].message.contains("is a construction curve"), "{:?}", r.errors);
}

#[test]
fn a_curve_point_follows_each_pole_and_the_ends_of_projected_lines() {
    let poles = [[0.0, 0.0], [5.0, 12.0], [15.0, 9.0], [20.0, 0.0]];
    let run = |entity: Value, refs: &[usize]| {
        let points: Vec<Value> = refs
            .iter()
            .map(|p| json!({"x": 99, "y": 99, "z": 99, "on": {"sketch": "s", "entity": "b", "p": p}}))
            .collect();
        let sketch = json!({"id": "s", "type": "sketch", "plane": "XY", "entities": [entity]});
        let r = build(json!([sketch, curve(json!({"points": points}))]));
        quiet(&r);
        line(&r).iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>()
    };
    for closed in [false, true] {
        let drawn: Vec<Value> = poles.iter().map(|p| json!({"x": p[0], "y": p[1]})).collect();
        let b = json!({"type": "bspline", "id": "b", "poles": drawn, "degree": 3, "closed": closed});
        assert_eq!(run(b, &[0, 2, 3, 1]), poles, "closed {closed}");
    }
    let b = json!({"type": "projected", "id": "b", "curve": {"kind": "poly", "pts": poles},
        "source": {"kind": "sketchCurve", "sketch": "gone", "entity": "e"}});
    assert_eq!(run(b, &[0, 1]), [poles[0], poles[3]]);
}

#[test]
fn a_bridge_cannot_borrow_a_tangent_at_an_interior_pole() {
    let sketch = json!({"id": "s", "type": "sketch", "plane": "XY", "entities": [
        {"type": "bspline", "id": "b", "degree": 3, "poles": [
            {"x": -10, "y": 0}, {"x": 0, "y": 0}, {"x": 5, "y": 12}, {"x": 20, "y": 0}]},
        {"type": "line", "id": "v", "x1": 0, "y1": -10, "x2": 0, "y2": 0}
    ]});
    let c0 = json!({"id": "c0", "type": "curve", "points": at(&[[40.0, 30.0, 0.0], [40.0, 50.0, 0.0]])});
    let from = json!({"sketch": "s", "entity": "b", "p": 2});
    let r = build(json!([sketch, c0, bridge(json!({"from": from, "to": {"curve": "c0", "end": "start"}}))]));
    assert!(r.errors.iter().any(|e| e.message.contains("no free end")), "{:?}", r.errors);
}
